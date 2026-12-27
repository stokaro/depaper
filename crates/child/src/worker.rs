//! A child process of Depaper that answers questions.
//!
//! The start of a process costs more than most answers, so one process can
//! answer many questions. Its memory has one limit, and its processor time has
//! one for each question. Questions and answers go through pipes, each with its
//! length in front, so nothing of them is ever on the disk.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{ChildStderr, ChildStdin, ChildStdout, Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{OFlags, fcntl_setfl};
use rustix::io::Errno;
use rustix::process::Resource;
use rustix::time::{ClockId, clock_gettime};

use crate::limited::{limit, set_limits};
use crate::rights::give_up;
use crate::run::{MOST_MESSAGES, Running, ended_by_system};
use crate::start::start;
use crate::{Bounds, CHILD_PROCESS, Error, Result, plain};

/// The number of bytes before a question or an answer.
const LENGTH: usize = size_of::<u64>();
/// The longest answer. A process with a defect must not fill the memory here.
const MOST_ANSWER: u64 = 1 << 20;
/// How long the system may need to end a process that has closed its output.
const LONGEST_END: Duration = Duration::from_secs(5);

/// What a worker may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// In bytes, for all questions together.
    pub memory: u64,
    /// The seconds of processor time for each question.
    pub seconds: u64,
    /// The time for each answer on the clock. A busy machine needs much more
    /// than the processor time, so this is only for a process that hangs.
    pub wait: Duration,
}

impl Limits {
    /// A worker writes no files.
    fn bounds(self) -> Bounds {
        Bounds {
            memory: self.memory,
            file: 0,
        }
    }
}

/// Ends its process when it goes out of scope. The process also ends with the
/// thread that has started it, so that nothing stays if the server is killed.
#[derive(Debug)]
pub struct Worker {
    /// For messages.
    name: &'static str,
    limits: Limits,
    process: Running,
    input: ChildStdin,
    output: ChildStdout,
    messages: ChildStderr,
}

impl Worker {
    /// Starts `own`, which is Depaper or another program that calls [`work`]
    /// for this task.
    ///
    /// # Errors
    ///
    /// If the system does not start the program.
    pub fn start(own: &Path, task: &str, name: &'static str, limits: Limits) -> Result<Self> {
        let Limits {
            memory, seconds, ..
        } = limits;
        let numbers = [memory, seconds, u64::from(std::process::id())];
        let mut command = Command::new(own);
        command
            .args([CHILD_PROCESS, task])
            .args(numbers.map(|number| number.to_string()))
            .env_clear()
            .env("LC_ALL", "C.UTF-8")
            .env("MALLOC_ARENA_MAX", "2")
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let mut child = start(command).map_err(|error| Error::NotStarted {
            program: name.into(),
            reason: error.to_string(),
        })?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let process = Running::new(child, true);
        let (Some(input), Some(output), Some(messages)) = pipes else {
            return Err(io::Error::other("a pipe is missing").into());
        };
        // Otherwise a long question waits for a process that does not read.
        fcntl_setfl(&input, OFlags::NONBLOCK).map_err(io::Error::from)?;
        Ok(Self {
            name,
            limits,
            process,
            input,
            output,
            messages,
        })
    }

    /// Gives a question to the process, and waits for the answer. After an
    /// error, the process gives no answers anymore.
    ///
    /// # Errors
    ///
    /// If the process needed too much for the answer, or ended for another
    /// reason.
    pub fn ask(&mut self, question: &[u8]) -> Result<Vec<u8>> {
        let start = Instant::now();
        match self.exchange(question, start + self.limits.wait)? {
            Some(answer) => Ok(answer),
            None => Err(self.reason(start)?),
        }
    }

    /// Nothing if the process closed its output.
    fn exchange(&mut self, question: &[u8], end: Instant) -> Result<Option<Vec<u8>>> {
        let mut to_write = (question.len() as u64).to_le_bytes().to_vec();
        to_write.extend_from_slice(question);
        let mut to_write = to_write.as_slice();
        let mut read = Vec::new();
        let mut part = [0; 64 * 1024];
        loop {
            if let Some(length) = read.first_chunk::<LENGTH>() {
                let length = u64::from_le_bytes(*length);
                if length > MOST_ANSWER {
                    return Err(self.unreadable("it is too long"));
                }
                if read.len() as u64 >= LENGTH as u64 + length {
                    return Ok(Some(read.split_off(LENGTH)));
                }
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::TookTooLong {
                    program: self.name.into(),
                    seconds: self.limits.wait.as_secs(),
                    worked: None,
                    was_idle: false,
                });
            }
            let mut places = vec![PollFd::new(&self.output, PollFlags::IN)];
            if !to_write.is_empty() {
                places.push(PollFd::new(&self.input, PollFlags::OUT));
            }
            let left = Timespec::try_from(left).map_err(io::Error::other)?;
            match poll(&mut places, Some(&left)) {
                Ok(_) | Err(Errno::INTR) => {}
                Err(error) => return Err(io::Error::from(error).into()),
            }
            let is_ready = |place: usize| {
                let place = places.get(place);
                place.is_some_and(|place| !place.revents().is_empty())
            };
            let (can_read, can_write) = (is_ready(0), is_ready(1));
            if can_write {
                match rustix::io::write(&self.input, to_write) {
                    Ok(count) => to_write = &to_write[count..],
                    Err(Errno::INTR | Errno::AGAIN) => {}
                    // The process has ended, and its output says so too.
                    Err(Errno::PIPE) => to_write = &[],
                    Err(error) => return Err(io::Error::from(error).into()),
                }
            }
            if can_read {
                match self.output.read(&mut part) {
                    Ok(0) => return Ok(None),
                    Ok(count) => read.extend_from_slice(&part[..count]),
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
    }

    fn unreadable(&self, reason: impl Into<String>) -> Error {
        Error::Answer {
            program: self.name.into(),
            reason: reason.into(),
        }
    }

    /// Why the process has ended.
    fn reason(&mut self, start: Instant) -> Result<Error> {
        let closed = Instant::now();
        while !self.process.has_ended()? && closed.elapsed() < LONGEST_END {
            std::thread::sleep(Duration::from_millis(1));
        }
        let status = self.process.finish()?;
        let mut messages = Vec::new();
        let _ = (&mut self.messages)
            .take(MOST_MESSAGES)
            .read_to_end(&mut messages);
        let messages = String::from_utf8_lossy(&messages);
        Ok(match status.code() {
            Some(_) => self.unreadable(plain(&last_words(&messages))),
            None => ended_by_system(status, self.name, self.limits.bounds(), &messages, start),
        })
    }
}

/// The first line of the messages. After a fault in the program, the standard library writes
/// an empty line, the place, and then what happened.
fn last_words(messages: &str) -> String {
    let mut lines = messages.lines().filter(|line| !line.trim().is_empty());
    match (lines.next(), lines.next()) {
        (Some(place), Some(what)) if place.ends_with(':') => format!("{place} {what}"),
        (Some(line), _) => line.into(),
        (None, _) => "it gave no answer".into(),
    }
}

/// The whole work of a [`Worker`]. The program calls this function with the
/// arguments behind the task, before it reads settings, opens files or starts threads.
pub fn work(
    arguments: impl IntoIterator<Item = OsString>,
    answer: impl FnMut(Vec<u8>) -> Vec<u8>,
) -> ExitCode {
    after_preparation(arguments, |seconds| answer_all(seconds, answer))
}

/// Like [`work`], for answers that need a stack of this size. The administrator decides
/// about the stack of the first thread.
pub fn work_with_stack(
    arguments: impl IntoIterator<Item = OsString>,
    stack: usize,
    answer: impl FnMut(Vec<u8>) -> Vec<u8> + Send,
) -> ExitCode {
    after_preparation(arguments, |seconds| {
        std::thread::scope(|scope| {
            let thread = std::thread::Builder::new().stack_size(stack);
            let thread = thread.spawn_scoped(scope, || answer_all(seconds, answer))?;
            // The message with the reason is on its way already.
            let ended = |_| Err(io::Error::other("the thread for the answers has ended"));
            thread.join().unwrap_or_else(ended)
        })
    })
}

/// Sets the limits and gives up the rights, and then does the work.
fn after_preparation(
    arguments: impl IntoIterator<Item = OsString>,
    work: impl FnOnce(u64) -> io::Result<()>,
) -> ExitCode {
    let mut arguments = arguments.into_iter();
    let mut number = || arguments.next()?.to_str()?.parse::<u64>().ok();
    let (Some(memory), Some(seconds), Some(parent)) = (number(), number(), number()) else {
        eprintln!("the limits of the child process are missing");
        return ExitCode::from(2);
    };
    if has_other_threads() {
        eprintln!("a thread of the child process would keep its rights");
        return ExitCode::from(2);
    }
    // It has the text of a user, and needs no file for its answers.
    let result = set_limits(Bounds { memory, file: 0 }, parent)
        .and_then(|()| give_up(None, &[]))
        .and_then(|()| work(seconds));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// A process gives up its rights for the thread that asks for it, and for the threads that
/// this one starts later. So a program may start its first thread only for a question, or
/// with [`work_with_stack`].
fn has_other_threads() -> bool {
    // Only Linux has this folder, and only there the process gives up its rights.
    let threads = std::fs::read_dir("/proc/self/task");
    threads.is_ok_and(|threads| threads.count() > 1)
}

/// Answers the questions until the input ends.
fn answer_all(seconds: u64, mut answer: impl FnMut(Vec<u8>) -> Vec<u8>) -> io::Result<()> {
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    loop {
        let mut length = [0; LENGTH];
        match input.read_exact(&mut length) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error),
        }
        let length = u64::from_le_bytes(length);
        let mut question = Vec::with_capacity(usize::try_from(length).unwrap_or(usize::MAX));
        (&mut input).take(length).read_to_end(&mut question)?;
        // The system counts the time of the whole process.
        let used = clock_gettime(ClockId::ProcessCPUTime).tv_sec;
        let used = u64::try_from(used).unwrap_or(0);
        limit(Resource::Cpu, used + 1 + seconds, None)?;
        let answer = answer(question);
        output.write_all(&(answer.len() as u64).to_le_bytes())?;
        output.write_all(&answer)?;
        output.flush()?;
    }
}
