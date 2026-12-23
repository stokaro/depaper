//! Starts a program, waits for its end, and says how it ended.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
use serde::{Deserialize, Serialize};

use super::{CHILD_PROCESS, LIMITED, OUT_OF_MEMORY, Stop, limited};
use crate::error::{Error, InstallationError, Result};

/// The most output that is read. The list of words of a page has less than one
/// megabyte.
const MOST_OUTPUT: u64 = 64 << 20;
const MOST_MESSAGES: u64 = 64 << 10;

/// What one process may use, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    pub memory: u64,
    /// For each file that it writes.
    pub file: u64,
}

pub struct Call<'a> {
    /// The name for messages.
    pub name: &'a str,
    /// Depaper itself, see the documentation of the module.
    pub own: &'a Path,
    pub program: &'a Path,
    pub arguments: Vec<OsString>,
    pub environment: Vec<(&'static str, OsString)>,
    /// The working directory. Output goes there too.
    pub folder: &'a Path,
    pub bounds: Bounds,
    pub end: Instant,
    /// How many threads can use a processor at the same time.
    pub threads: u64,
    /// Whether the program gets a process group of its own. A program that a
    /// child process starts belongs to the group of this process.
    pub leads_group: bool,
}

#[derive(Debug)]
pub struct Ended {
    pub code: i32,
    pub output: Vec<u8>,
    pub messages: String,
}

pub fn run(call: Call<'_>, stop: &Stop) -> Result<Ended> {
    let Call { name, folder, .. } = call;
    let started = Instant::now();
    let too_long = |worked| InstallationError::TookTooLong {
        program: name.into(),
        seconds: started.elapsed().as_secs(),
        worked,
    };
    let left = call.end.saturating_duration_since(started);
    if left.is_zero() {
        return Err(too_long(None).into());
    }
    let output = OutputFile::new(folder, "out");
    let messages = OutputFile::new(folder, "messages");
    let mut command = Command::new(call.own);
    command
        .args([CHILD_PROCESS, LIMITED])
        .args(limited::arguments(
            call.bounds,
            (left.as_secs() + 1).saturating_mul(call.threads),
            call.program.as_os_str(),
        ))
        .args(call.arguments)
        .env_clear()
        .env("LC_ALL", "C.UTF-8")
        .env("TMPDIR", folder)
        // Each thread would otherwise reserve an area of its own.
        .env("MALLOC_ARENA_MAX", "2")
        .envs(call.environment)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(output.create()?)
        .stderr(messages.create()?);
    if call.leads_group {
        command.process_group(0);
    }
    let child = command.spawn().map_err(|error| {
        Error::from(InstallationError::NotStarted {
            program: name.into(),
            reason: error.to_string(),
        })
    })?;
    let mut child = Running {
        child,
        leads_group: call.leads_group,
    };
    let mut pause = Duration::from_millis(1);
    while !child.has_ended()? {
        if stop.is_stopped() {
            return Err(Error::Canceled);
        }
        if Instant::now() >= call.end {
            return Err(too_long(child.seconds_of_work()).into());
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(20));
    }
    let status = child.finish()?;
    let messages = messages.text()?;
    let stopped = |reason: String| -> Error {
        let program = name.into();
        InstallationError::Stopped { program, reason }.into()
    };
    match status.code() {
        // The codes of a program that is not there, that may not be started, or
        // that misses one of its libraries.
        Some(126 | 127) => {
            let error = InstallationError::NotStarted {
                program: name.into(),
                reason: plain(messages.lines().next().unwrap_or("no reason")),
            };
            Err(error.into())
        }
        Some(code) => Ok(Ended {
            code,
            output: output.bytes(name)?,
            messages,
        }),
        None => {
            use std::os::unix::process::ExitStatusExt;
            let signal = status.signal().unwrap_or(0);
            Err(match Signal::from_named_raw(signal) {
                Some(Signal::XCPU) => too_long(Some(started.elapsed().as_secs())).into(),
                Some(Signal::XFSZ) => {
                    let most = call.bounds.file;
                    stopped(format!("it wrote more than {most} bytes into a file"))
                }
                Some(Signal::KILL) => {
                    stopped("signal 9, for example because the machine ran out of memory".into())
                }
                _ if is_out_of_memory(&messages) => InstallationError::OutOfMemory {
                    program: name.into(),
                    megabytes: call.bounds.memory >> 20,
                }
                .into(),
                _ => {
                    let megabytes = call.bounds.memory >> 20;
                    stopped(format!(
                        "signal {signal}, for example because it needed more than its limit of \
                         {megabytes} MB of memory"
                    ))
                }
            })
        }
    }
}

/// What a program says before it ends itself: Depaper, the standard library of
/// Rust, and the one of C++.
fn is_out_of_memory(messages: &str) -> bool {
    let signs = [OUT_OF_MEMORY, "memory allocation of", "std::bad_alloc"];
    signs.iter().any(|sign| messages.contains(sign))
}

/// Ends the process and its group when it goes out of scope.
struct Running {
    child: Child,
    leads_group: bool,
}

impl Running {
    /// Looks for the end without a removal from the table of processes. The
    /// number of the group stays valid until then.
    fn has_ended(&self) -> io::Result<bool> {
        let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        loop {
            match waitid(WaitId::Pid(Pid::from_child(&self.child)), options) {
                Ok(status) => return Ok(status.is_some()),
                Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// How long the processor worked for the process and its group. A process
    /// that hangs has far less than the time since its start.
    fn seconds_of_work(&self) -> Option<u64> {
        let group = self.child.id();
        let ticks = |process: std::io::Result<std::fs::DirEntry>| {
            let text = std::fs::read_to_string(process.ok()?.path().join("stat")).ok()?;
            // The name of the program can contain spaces. The fields behind it
            // start with the third one.
            let fields: Vec<_> = text.rsplit_once(')')?.1.split_whitespace().collect();
            let field = |number: usize| fields.get(number - 3)?.parse::<u64>().ok();
            (field(5)? == u64::from(group)).then_some(())?;
            // The own time, and the one of processes that have ended.
            (14..=17).map(field).sum::<Option<u64>>()
        };
        let processes = std::fs::read_dir("/proc").ok()?;
        let all: u64 = processes.filter_map(ticks).sum();
        Some(all / rustix::param::clock_ticks_per_second())
    }

    fn finish(&mut self) -> io::Result<std::process::ExitStatus> {
        self.end_group();
        self.child.wait()
    }

    fn end_group(&self) {
        if self.leads_group {
            // It fails only when nothing is left of the group.
            let _ = kill_process_group(Pid::from_child(&self.child), Signal::KILL);
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // Without an effect after `finish`.
        if matches!(self.child.try_wait(), Ok(None)) {
            self.end_group();
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// A file for the output of a program. A file needs no thread that reads, and
/// the limit for written files holds for it too.
struct OutputFile(PathBuf);

impl OutputFile {
    fn new(folder: &Path, kind: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        // A child process has files in the same folder.
        let process = std::process::id();
        Self(folder.join(format!("{process}-{number}.{kind}")))
    }

    fn create(&self) -> io::Result<File> {
        File::options().write(true).create_new(true).open(&self.0)
    }

    fn bytes(&self, name: &str) -> Result<Vec<u8>> {
        let mut data = Vec::new();
        File::open(&self.0)?
            .take(MOST_OUTPUT + 1)
            .read_to_end(&mut data)?;
        if data.len() as u64 > MOST_OUTPUT {
            return Err(Error::answer(name, "it is too long"));
        }
        Ok(data)
    }

    fn text(&self) -> io::Result<String> {
        let mut data = Vec::new();
        File::open(&self.0)?
            .take(MOST_MESSAGES)
            .read_to_end(&mut data)?;
        Ok(String::from_utf8_lossy(&data).into_owned())
    }
}

impl Drop for OutputFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A text of a program or of a file for one line of the log: short, and without
/// signs that would change how the log looks.
pub fn plain(text: &str) -> String {
    const LONGEST: usize = 200;
    let is_shown = |sign: char| {
        !sign.is_control() && !matches!(sign, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    let text = text.trim();
    let mut short: String = text
        .chars()
        .map(|sign| if is_shown(sign) { sign } else { '\u{fffd}' })
        .take(LONGEST)
        .collect();
    if text.chars().nth(LONGEST).is_some() {
        short.push_str("...");
    }
    short
}
