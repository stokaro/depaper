//! Searches for expressions in a process of their own.
//!
//! An expression can need more time than anybody has, and a thread cannot be stopped. So a
//! child process does the search, and ends itself when the time is over. The next
//! expression gets a new process.
//!
//! The limits count the time of the processor. A busy server would find less than an idle
//! one otherwise, and nobody could see why a document has no tag.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use depaper_child::{Error as ProcessError, Limits, Stop, Worker, work};
use rustix::time::{ClockId, clock_gettime};
use serde::{Deserialize, Serialize};

use super::{Expression, MappingError, Mistake, NoAnswer, has_turkish, translate::translate};

/// The task of the child process, see [`depaper_child::CHILD_PROCESS`].
pub const TASK: &str = "expressions";
const PROGRAM: &str = "the process for expressions";

/// The memory for the expressions, in bytes. The text comes on top of it.
const MEMORY: u64 = 256 << 20;
/// How often the process can have the text in its memory.
const COPIES: u64 = 3;
/// The first byte of a question says what it is.
const TEXT: u8 = b't';
const EXPRESSION: u8 = b'e';
const MAPPING: u8 = b'm';
/// The last words of a process whose time is over. The time of the processor follows, in
/// microseconds.
const TOO_LONG: &str = "the search took too long: ";
/// How much processor time the preparation of an expression may take. That depends on the
/// computer and not on the text, so it does not count as a part of the search.
const PREPARATION: Duration = Duration::from_secs(5);
/// How often a process may end before it has the text. Then no expression is the reason, and
/// the next one can live.
const STARTS: usize = 3;
/// How often the process looks at its time.
const LOOK: Duration = Duration::from_millis(5);

/// How much time the searches in one text may take: time of the processor, except for the last
/// one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit {
    /// For one expression, without its preparation.
    pub for_each: Duration,
    /// For all expressions.
    pub for_all: Duration,
    /// For all similar texts.
    pub for_similar: Duration,
    /// For everything together, by the clock, because somebody waits for it. The rules that
    /// are left then are not tried.
    pub in_all: Option<Duration>,
}

impl Limit {
    /// So many slow expressions are too many for one document.
    const SLOW_ONES: u32 = 100;

    #[must_use]
    pub fn new(for_each: Duration) -> Self {
        Self {
            for_each,
            for_all: for_each.saturating_mul(Self::SLOW_ONES),
            for_similar: Duration::from_mins(1),
            in_all: None,
        }
    }

    #[must_use]
    pub fn within(self, time: Duration) -> Self {
        let in_all = Some(time);
        Self { in_all, ..self }
    }
}

/// What is left until this moment. Without one, there is no hurry.
fn until(end: Option<Instant>) -> Duration {
    end.map_or(Duration::MAX, |end| {
        end.saturating_duration_since(Instant::now())
    })
}

/// What a search for one expression says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Finding {
    Is(bool),
    Mistake(Mistake),
    TooLong,
    /// The process has ended for another reason, for example because it needed too much
    /// memory or met a fault in a library.
    Stopped(String),
    /// The other expressions of this text have used up the time.
    NotTried,
}

#[derive(Serialize, Deserialize)]
struct Answer {
    result: Result<bool, NoAnswer>,
    /// The processor time, in microseconds.
    used: u64,
}

/// Starts the processes. Everything here blocks the thread.
#[derive(Debug)]
pub struct Runner {
    own: PathBuf,
    pub(crate) limit: Limit,
    pub(crate) stop: Stop,
}

impl Runner {
    /// `own` is the program that calls [`child_process`] for [`TASK`]. After a stop, the
    /// rules that are left are not tried.
    #[must_use]
    pub fn new(own: PathBuf, limit: Limit, stop: Stop) -> Self {
        Self { own, limit, stop }
    }

    /// Validate a transformed zone in the same child process and time limits
    /// as a matching rule. An invalid expression or a timeout rejects the value.
    #[must_use]
    pub fn fits(&self, pattern: &str, text: &str) -> bool {
        let end = self.limit.in_all.map(|time| Instant::now() + time);
        let Ok(mut expression) = translate(pattern, false, has_turkish(text)) else {
            return false;
        };
        // Anchor after translation so that flags at the start keep their scope.
        // The extra group cannot change the numbers of backreferences.
        expression.source = format!(r"\A(?:{})\z", expression.source);
        let mut findings = [Finding::NotTried];
        self.search_each(text, vec![(0, expression)], &mut findings, end)
            .is_ok()
            && matches!(findings, [Finding::Is(true)])
    }

    /// Apply the first matching expression at the start of one label. An error
    /// says nothing about the label, which can contain private text.
    pub fn map_first(
        &self,
        text: &str,
        pairs: &[(String, String)],
    ) -> Result<Option<String>, MappingError> {
        let limit = self
            .limit
            .for_each
            .min(self.limit.in_all.unwrap_or(Duration::MAX));
        if self.stop.is_stopped() || limit.is_zero() {
            return Err(MappingError);
        }
        let mut question = vec![MAPPING];
        serde_json::to_writer(&mut question, &(pairs, micros(limit))).map_err(|_| MappingError)?;
        let mut worker = self.start(text).map_err(|_| MappingError)?;
        let reply = worker.ask(&question).map_err(|_| MappingError)?;
        serde_json::from_slice(&reply).map_err(|_| MappingError)?
    }

    fn start(&self, text: &str) -> Result<Worker, ProcessError> {
        let mut process = self.try_to_start(text);
        for _ in 1..STARTS {
            if process.is_ok() || self.stop.is_stopped() {
                break;
            }
            process = self.try_to_start(text);
        }
        process
    }

    fn try_to_start(&self, text: &str) -> Result<Worker, ProcessError> {
        let limits = Limits {
            memory: MEMORY + COPIES * text.len() as u64,
            // The process looks at its time itself. These two are for the case that it does
            // not come to that.
            seconds: (self.limit.for_each + PREPARATION).as_secs() + 5,
            wait: self.limit.for_each.saturating_mul(20) + Duration::from_secs(60),
        };
        let mut process = Worker::start(&self.own, TASK, PROGRAM, limits)?;
        let mut question = vec![TEXT];
        question.extend(text.as_bytes());
        process.ask(&question)?;
        Ok(process)
    }

    /// Searches for all of them in one text. The answers have the order of the
    /// expressions. If the process does not run, that is not the fault of an expression, so
    /// the error is there beside the answers until then.
    pub(crate) fn search<'a>(
        &self,
        text: &str,
        patterns: impl IntoIterator<Item = (&'a str, bool)>,
        end: Option<Instant>,
    ) -> (Vec<Finding>, Option<ProcessError>) {
        let has_turkish = has_turkish(text);
        let mut findings = Vec::new();
        let mut waiting = Vec::new();
        for (number, (pattern, ignores_case)) in patterns.into_iter().enumerate() {
            match translate(pattern, ignores_case, has_turkish) {
                Ok(expression) => {
                    waiting.push((number, expression));
                    findings.push(Finding::NotTried);
                }
                Err(mistake) => findings.push(Finding::Mistake(mistake)),
            }
        }
        // Those that can take long come last, so they take the time from nobody else.
        waiting.sort_by_key(|(_, expression)| expression.engine);
        let error = self.search_each(text, waiting, &mut findings, end).err();
        (findings, error)
    }

    fn search_each(
        &self,
        text: &str,
        expressions: Vec<(usize, Expression)>,
        findings: &mut [Finding],
        end: Option<Instant>,
    ) -> Result<(), ProcessError> {
        let mut left = self.limit.for_all;
        let mut process = None;
        for (number, expression) in expressions {
            if left.is_zero() || until(end).is_zero() || self.stop.is_stopped() {
                break;
            }
            let mut worker = match process.take() {
                Some(worker) => worker,
                None => self.start(text)?,
            };
            let rest = until(end);
            let time = self.limit.for_each.min(left).min(rest);
            let question = question(&expression, time, PREPARATION.min(rest))?;
            let (finding, used) = match worker.ask(&question) {
                Ok(answer) => {
                    process = Some(worker);
                    let answer: Answer = serde_json::from_slice(&answer).map_err(unreadable)?;
                    let finding = match answer.result {
                        Ok(is_there) => Finding::Is(is_there),
                        Err(NoAnswer::Mistake(mistake)) => Finding::Mistake(mistake),
                        Err(NoAnswer::Stopped(reason)) => Finding::Stopped(reason),
                    };
                    (finding, Duration::from_micros(answer.used))
                }
                // Whatever has ended it, the others must not lose their turn. It counts as the
                // whole time, so an expression cannot start processes without an end.
                // It did not have its whole time, so this says nothing about it.
                Err(_) if until(end).is_zero() => break,
                Err(ProcessError::Answer { reason, .. }) => match reason.strip_prefix(TOO_LONG) {
                    // A shared CPU budget or the wall clock shortened the
                    // search. The child can use that time before the parent
                    // sees the deadline. The rule never got its own limit.
                    Some(_) if time < self.limit.for_each => break,
                    Some(used) => {
                        let used = used.parse().map_or(time, Duration::from_micros);
                        (Finding::TooLong, used)
                    }
                    None => {
                        let reason = format!("{PROGRAM} ended with an error: {reason}");
                        (Finding::Stopped(reason), time)
                    }
                },
                Err(error) => (Finding::Stopped(error.to_string()), time),
            };
            findings[number] = finding;
            left = left.saturating_sub(used);
        }
        Ok(())
    }
}

fn question(
    expression: &Expression,
    time: Duration,
    preparation: Duration,
) -> Result<Vec<u8>, ProcessError> {
    let mut question = vec![EXPRESSION];
    let content = (expression, micros(time), micros(preparation));
    serde_json::to_writer(&mut question, &content).map_err(unreadable)?;
    Ok(question)
}

fn unreadable(error: serde_json::Error) -> ProcessError {
    ProcessError::Answer {
        program: PROGRAM.into(),
        reason: error.to_string(),
    }
}

/// The processor time of this process, in microseconds.
fn used() -> u64 {
    let time = clock_gettime(ClockId::ProcessCPUTime);
    let [seconds, nanoseconds] = [time.tv_sec, time.tv_nsec].map(|n| u64::try_from(n).unwrap_or(0));
    seconds * 1_000_000 + nanoseconds / 1000
}

/// The processor time at which the search has to be over. There is none for 0.
static END: AtomicU64 = AtomicU64::new(0);
/// The processor time at which the work on the expression began.
static BEGIN: AtomicU64 = AtomicU64::new(0);

/// Another end, unless the time is over already. Then the watcher ends the process, and
/// nobody may give an answer any more.
fn set_end(end: u64) {
    if END.swap(end, Ordering::AcqRel) == 0 {
        loop {
            std::thread::park();
        }
    }
}

fn micros(time: Duration) -> u64 {
    u64::try_from(time.as_micros()).unwrap_or(u64::MAX)
}

/// Ends the process when the time of a search is over.
fn watch() {
    loop {
        let end = END.load(Ordering::Acquire);
        if end == 0 {
            std::thread::park();
            continue;
        }
        let left = Duration::from_micros(end.saturating_sub(used()));
        if left.is_zero() {
            // The search can have come to its end just now.
            if END
                .compare_exchange(end, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                let used = used().saturating_sub(BEGIN.load(Ordering::Acquire));
                eprintln!("{TOO_LONG}{used}");
                std::process::exit(1);
            }
            continue;
        }
        std::thread::sleep(left.clamp(Duration::from_micros(200), LOOK));
    }
}

/// The whole work of the child process. `arguments` are those behind [`TASK`]. The
/// program calls this function before it reads settings or opens files.
pub fn child_process(arguments: impl IntoIterator<Item = OsString>) -> ExitCode {
    let mut watcher = None;
    let mut text = String::new();
    work(arguments, move |question| match question.split_first() {
        Some((&TEXT, content)) => {
            text = String::from_utf8(content.to_vec()).unwrap_or_default();
            Vec::new()
        }
        Some((&MAPPING, question)) => {
            let Ok((pairs, time)) =
                serde_json::from_slice::<(Vec<(String, String)>, u64)>(question)
            else {
                return Vec::new();
            };
            let watcher = watcher.get_or_insert_with(|| std::thread::spawn(watch));
            let begin = used();
            BEGIN.store(begin, Ordering::Release);
            END.store(begin.saturating_add(time).max(1), Ordering::Release);
            watcher.thread().unpark();
            let result = super::translate::mapping::map_first(&text, &pairs);
            set_end(0);
            serde_json::to_vec(&result).unwrap_or_default()
        }
        Some((&EXPRESSION, question)) => {
            // The process has given up its rights now, and this thread gets none.
            let watcher = watcher.get_or_insert_with(|| std::thread::spawn(watch));
            let begin = used();
            BEGIN.store(begin, Ordering::Release);
            let result = serde_json::from_slice::<(Expression, u64, u64)>(question)
                .map_err(|error| NoAnswer::Stopped(error.to_string()))
                .and_then(|(expression, time, preparation)| {
                    END.store((begin + preparation).max(1), Ordering::Release);
                    watcher.thread().unpark();
                    let ready = expression.ready(&text);
                    set_end(used().saturating_add(time).max(1));
                    let found = ready.and_then(|ready| ready.is_in(&text));
                    set_end(0);
                    found
                });
            let used = used().saturating_sub(begin);
            serde_json::to_vec(&Answer { result, used }).unwrap_or_default()
        }
        None | Some(_) => Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::super::Engine;
    use super::*;

    /// The tests are no program with a child process, so `tests/expressions.rs` has the
    /// rest.
    #[test]
    fn the_limit_for_a_text_follows_the_one_for_an_expression() {
        let limit = Limit::new(Duration::from_millis(100));
        assert_eq!(limit.for_all, Duration::from_secs(10));
        assert_eq!(limit.in_all, None);
        assert_eq!(Engine::Linear.min(Engine::Steps), Engine::Linear);
    }
}
