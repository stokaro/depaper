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
use std::time::Duration;

use depaper_child::{Error as ProcessError, Limits, Stop, Worker, work};
use rustix::time::{ClockId, clock_gettime};
use serde::{Deserialize, Serialize};

use super::{Expression, Mistake, NoAnswer, has_turkish, translate::translate};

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
/// The last words of a process whose time is over.
const TOO_LONG: &str = "the search took too long";
/// How often the process looks at its time.
const LOOK: Duration = Duration::from_millis(5);

/// How much processor time the searches in one text may take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit {
    pub for_each: Duration,
    pub for_all: Duration,
}

impl Limit {
    /// So many slow expressions are too many for one document.
    const SLOW_ONES: u32 = 100;

    #[must_use]
    pub fn new(for_each: Duration) -> Self {
        Self {
            for_each,
            for_all: for_each.saturating_mul(Self::SLOW_ONES),
        }
    }
}

/// What a search for one expression says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Finding {
    Is(bool),
    Mistake(Mistake),
    TooLong,
    /// The process needed too much of something else, for example memory.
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
    limit: Limit,
    pub(crate) stop: Stop,
}

impl Runner {
    /// `own` is the program that calls [`child_process`] for [`TASK`]. After a stop, the
    /// rules that are left are not tried.
    #[must_use]
    pub fn new(own: PathBuf, limit: Limit, stop: Stop) -> Self {
        Self { own, limit, stop }
    }

    fn start(&self, text: &str) -> Result<Worker, ProcessError> {
        let limits = Limits {
            memory: MEMORY + COPIES * text.len() as u64,
            // The process looks at its time itself. These two are for the case that it does
            // not come to that.
            seconds: self.limit.for_each.as_secs() + 5,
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
        let error = self.search_each(text, waiting, &mut findings).err();
        (findings, error)
    }

    fn search_each(
        &self,
        text: &str,
        expressions: Vec<(usize, Expression)>,
        findings: &mut [Finding],
    ) -> Result<(), ProcessError> {
        let mut left = self.limit.for_all;
        let mut process = None;
        for (number, expression) in expressions {
            if left.is_zero() || self.stop.is_stopped() {
                break;
            }
            let mut worker = match process.take() {
                Some(worker) => worker,
                None => self.start(text)?,
            };
            let time = self.limit.for_each.min(left);
            let (finding, used) = match worker.ask(&question(&expression, time)?) {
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
                Err(ProcessError::Answer { reason, .. }) if reason == TOO_LONG => {
                    (Finding::TooLong, time)
                }
                // The system has ended it, and the reason is this expression.
                Err(
                    error @ (ProcessError::TookTooLong { .. }
                    | ProcessError::OutOfMemory { .. }
                    | ProcessError::Stopped { .. }
                    | ProcessError::Killed { .. }),
                ) => (Finding::Stopped(error.to_string()), time),
                Err(error) => return Err(error),
            };
            findings[number] = finding;
            left = left.saturating_sub(used);
        }
        Ok(())
    }
}

fn question(expression: &Expression, time: Duration) -> Result<Vec<u8>, ProcessError> {
    let mut question = vec![EXPRESSION];
    let time = u64::try_from(time.as_micros()).unwrap_or(u64::MAX);
    serde_json::to_writer(&mut question, &(expression, time)).map_err(unreadable)?;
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
                eprintln!("{TOO_LONG}");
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
        Some((&EXPRESSION, question)) => {
            // The process has given up its rights now, and this thread gets none.
            let watcher = watcher.get_or_insert_with(|| std::thread::spawn(watch));
            let begin = used();
            let result = serde_json::from_slice::<(Expression, u64)>(question)
                .map_err(|error| NoAnswer::Stopped(error.to_string()))
                .and_then(|(expression, time)| {
                    END.store(begin.saturating_add(time).max(1), Ordering::Release);
                    watcher.thread().unpark();
                    expression.is_in(&text)
                });
            if END.swap(0, Ordering::AcqRel) == 0 && result.is_ok() {
                // The watcher was faster, and ends the process.
                loop {
                    std::thread::park();
                }
            }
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
        assert_eq!(Engine::Linear.min(Engine::Steps), Engine::Linear);
    }
}
