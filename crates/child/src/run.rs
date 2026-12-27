//! Starts a program, waits for its end, and says how it ended.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rustix::process::{
    Pid, Signal, WaitId, WaitIdOptions, kill_process_group, test_kill_process_group, waitid,
};
use serde::{Deserialize, Serialize};

use crate::rights::variables;
use crate::start::start;
use crate::{CHILD_PROCESS, Error, LIMITED, OUT_OF_MEMORY, Result, Stop, limited};

/// The most output that is read. The list of words of a page has less than one
/// megabyte.
const MOST_OUTPUT: u64 = 64 << 20;
pub(crate) const MOST_MESSAGES: u64 = 64 << 10;
/// How long the end of a killed group may take. Usually it needs less than a
/// millisecond, but a process can wait for a slow disk.
const LONGEST_END: Duration = Duration::from_secs(10);
/// The time between two looks at what a process does, and how many of them must
/// find nothing.
const BETWEEN_LOOKS: Duration = Duration::from_millis(100);
const IDLE_LOOKS: u32 = 5;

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
    /// What the program reads from its standard input, for example a password.
    /// Everybody on the computer can see arguments, and nobody sees this.
    pub input: Vec<u8>,
    /// The working directory. Output goes there too, and the program can write nowhere
    /// else.
    pub folder: &'a Path,
    /// What the program may read beside the system, its folder and itself. A link counts
    /// as the place where it leads.
    pub read: Vec<PathBuf>,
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

/// Runs a program to its end.
///
/// # Errors
///
/// If the program did not start or was stopped. An exit code of its own is no
/// error here.
pub fn run(call: Call<'_>, stop: &Stop) -> Result<Ended> {
    let Call { name, folder, .. } = call;
    let started = Instant::now();
    let too_long = |work: Option<Work>| Error::TookTooLong {
        program: name.into(),
        seconds: started.elapsed().as_secs(),
        worked: work.as_ref().map(|work| work.seconds),
        was_idle: work.is_some_and(|work| work.was_idle),
    };
    let left = call.end.saturating_duration_since(started);
    if left.is_zero() {
        return Err(too_long(None));
    }
    let mut read = call.read;
    read.extend([call.own.into(), call.program.into()]);
    let output = Output::create(folder)?;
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
        .envs(variables(&read))
        .current_dir(folder)
        .stdin(match call.input.is_empty() {
            true => Stdio::null(),
            false => Stdio::piped(),
        })
        .stdout(output.file.try_clone()?)
        .stderr(messages.create()?);
    if call.leads_group {
        command.process_group(0);
    }
    let mut child = start(command).map_err(|error| {
        let reason = error.to_string();
        Error::NotStarted {
            program: name.into(),
            reason,
        }
    })?;
    let input = child.stdin.take();
    let mut child = Running::new(child, call.leads_group);
    if let Some(mut input) = input {
        // A pipe takes only a part before the program reads it. This thread ends
        // with the program at the latest. A program that has not read everything
        // says why.
        let write = move || _ = input.write_all(&call.input);
        std::thread::Builder::new().spawn(write)?;
    }
    let mut pause = Duration::from_millis(1);
    let mut watch = Watch::default();
    while !child.has_ended()? {
        if stop.is_stopped() {
            return Err(Error::Canceled);
        }
        output.check(name)?;
        let left = call.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(too_long(watch.result(&child)));
        }
        if left <= BETWEEN_LOOKS * (IDLE_LOOKS * 2) {
            watch.look(&child);
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(20));
    }
    let status = child.finish()?;
    let messages = messages.text()?;
    match status.code() {
        // The codes of a program that is not there, that may not be started, or
        // that misses one of its libraries.
        Some(126 | 127) => {
            let reason = plain(messages.lines().next().unwrap_or("no reason"));
            Err(Error::NotStarted {
                program: name.into(),
                reason,
            })
        }
        Some(code) => Ok(Ended {
            code,
            output: output.bytes(name)?,
            messages,
        }),
        None => Err(ended_by_system(
            status,
            name,
            call.bounds,
            &messages,
            started,
        )),
    }
}

/// Why the system ended a process that did not end itself.
pub(crate) fn ended_by_system(
    status: ExitStatus,
    name: &str,
    bounds: Bounds,
    messages: &str,
    started: Instant,
) -> Error {
    let program = name.into();
    let stopped = |program, reason| Error::Stopped { program, reason };
    let megabytes = bounds.memory >> 20;
    let signal = status.signal().unwrap_or(0);
    match Signal::from_named_raw(signal) {
        Some(Signal::XCPU) => Error::TookTooLong {
            program,
            seconds: started.elapsed().as_secs(),
            worked: Some(started.elapsed().as_secs()),
            was_idle: false,
        },
        Some(Signal::XFSZ) => {
            let most = bounds.file;
            stopped(
                program,
                format!("it wrote more than {most} bytes into a file"),
            )
        }
        Some(Signal::KILL) => Error::Killed { program },
        _ if is_out_of_memory(messages) => Error::OutOfMemory { program, megabytes },
        _ => stopped(
            program,
            format!(
                "signal {signal}, for example because it needed more than its limit of \
                 {megabytes} MB of memory"
            ),
        ),
    }
}

/// What a program says before it ends itself: Depaper, the standard library of
/// Rust, and the one of C++.
fn is_out_of_memory(messages: &str) -> bool {
    let signs = [OUT_OF_MEMORY, "memory allocation of", "std::bad_alloc"];
    signs.iter().any(|sign| messages.contains(sign))
}

/// What a process did until its time was over.
struct Work {
    /// How long a processor worked for it. On a busy machine this can be much
    /// less than the time since its start.
    seconds: u64,
    /// It waited for something, so more time would not have helped.
    was_idle: bool,
}

/// Looks at a process before its time is over. A single look at the end can be
/// wrong: a child process has the same end as the program that it waits for, so
/// it stops the program just then, and nothing of the two is ready to run.
#[derive(Default)]
struct Watch {
    last: Option<Instant>,
    ticks: u64,
    /// How many looks in a row found nothing that works.
    idle: u32,
}

impl Watch {
    fn look(&mut self, process: &Running) {
        if self.last.is_some_and(|last| last.elapsed() < BETWEEN_LOOKS) {
            return;
        }
        self.last = Some(Instant::now());
        let Some(now) = process.activity() else {
            self.idle = 0;
            return;
        };
        let is_idle = !now.is_busy && now.ticks == self.ticks;
        self.idle = if is_idle { self.idle + 1 } else { 0 };
        self.ticks = now.ticks;
    }

    /// Nothing if the system does not tell what the process did.
    fn result(&self, process: &Running) -> Option<Work> {
        // The time of a program that has just ended can be lost.
        let ticks = process.activity()?.ticks.max(self.ticks);
        Some(Work {
            seconds: ticks / rustix::param::clock_ticks_per_second(),
            was_idle: self.idle >= IDLE_LOOKS,
        })
    }
}

/// What a process does at one moment.
struct Activity {
    /// The processor time since its start.
    ticks: u64,
    /// A part of it is ready to run.
    is_busy: bool,
}

/// The file `stat` of a process or a thread, as Linux writes it.
struct Status {
    group: u64,
    /// The own time, and the one of processes that have ended.
    ticks: u64,
    /// It runs, waits for a processor, or waits for the disk.
    is_busy: bool,
    /// Nothing of it runs anymore, and only its parent has not asked for its
    /// end yet. The first thread can end before the others.
    is_dead: bool,
}

impl Status {
    fn read(folder: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(folder.join("stat")).ok()?;
        // The name of the program can contain spaces. The fields behind it
        // start with the third one.
        let fields: Vec<_> = text.rsplit_once(')')?.1.split_whitespace().collect();
        let number = |field: usize| fields.get(field - 3)?.parse::<u64>().ok();
        let state = *fields.first()?;
        Some(Self {
            group: number(5)?,
            ticks: (14..=17).map(number).sum::<Option<u64>>()?,
            is_busy: matches!(state, "R" | "D"),
            is_dead: matches!(state, "Z" | "X") && number(20)? <= 1,
        })
    }
}

/// Ends the process and its group when it goes out of scope.
#[derive(Debug)]
pub(crate) struct Running {
    pub child: Child,
    leads_group: bool,
    /// `finish` was successful. The numbers of the process and of its group can
    /// belong to others since then.
    is_finished: bool,
}

impl Running {
    pub fn new(child: Child, leads_group: bool) -> Self {
        Self {
            child,
            leads_group,
            is_finished: false,
        }
    }

    /// Looks for the end without a removal from the table of processes. The
    /// number of the group stays valid until then.
    pub fn has_ended(&self) -> io::Result<bool> {
        let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        loop {
            match waitid(WaitId::Pid(Pid::from_child(&self.child)), options) {
                Ok(status) => return Ok(status.is_some()),
                Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// What the process does now, with its group if it leads one. Nothing if
    /// the system does not tell it.
    fn activity(&self) -> Option<Activity> {
        let own = self.child.id();
        let (mut ticks, mut is_busy, mut is_found) = (0, false, false);
        for process in std::fs::read_dir("/proc").ok()?.flatten() {
            let folder = process.path();
            let is_own = process.file_name() == *own.to_string();
            // A program that Depaper's child process starts is in the group of
            // that process.
            let belongs =
                |status: &Status| is_own || (self.leads_group && status.group == u64::from(own));
            let Some(status) = Status::read(&folder).filter(belongs) else {
                continue;
            };
            is_found = true;
            ticks += status.ticks;
            // The process itself only shows what its first thread does.
            let threads = std::fs::read_dir(folder.join("task")).into_iter().flatten();
            let mut threads = threads.flatten().filter_map(|it| Status::read(&it.path()));
            is_busy |= threads.any(|thread| thread.is_busy);
        }
        is_found.then_some(Activity { ticks, is_busy })
    }

    pub fn finish(&mut self) -> io::Result<ExitStatus> {
        self.end_group();
        let status = self.child.wait()?;
        self.is_finished = true;
        self.wait_for_group();
        Ok(status)
    }

    fn end_group(&self) {
        if self.leads_group {
            // It fails only when nothing is left of the group.
            let _ = kill_process_group(Pid::from_child(&self.child), Signal::KILL);
        }
    }

    /// Waits until the programs that the process started are gone too. A killed
    /// one finishes its system call first, and that can create a file. Then the
    /// private folder could not be removed, with parts of the document in it.
    fn wait_for_group(&self) {
        let group = Pid::from_child(&self.child);
        let start = Instant::now();
        while self.leads_group
            && test_kill_process_group(group).is_ok()
            && is_running(group)
            && start.elapsed() < LONGEST_END
        {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if self.is_finished {
            return;
        }
        // The process itself can be dead already, and the others in its group
        // still run. The number of the group is valid until the wait.
        self.end_group();
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.wait_for_group();
    }
}

/// Whether a process of the group still does something. Nobody may ever ask for
/// the end of an orphan, for example in a container, and then its number stays.
fn is_running(group: Pid) -> bool {
    let Ok(processes) = std::fs::read_dir("/proc") else {
        // A system without this folder removes orphans itself.
        return true;
    };
    let group = group.as_raw_nonzero().get() as u64;
    let mut all = processes.flatten();
    all.any(|process| {
        Status::read(&process.path()).is_some_and(|it| it.group == group && !it.is_dead)
    })
}

/// The output of a program. A file needs no thread that reads, and the limit for
/// written files holds for it too.
///
/// Linux keeps this one in the memory. Many programs do not notice that a disk is
/// full, and end as if they had written everything.
struct Output {
    file: File,
    /// The name, if the file is on a disk.
    _named: Option<OutputFile>,
}

impl Output {
    fn create(folder: &Path) -> io::Result<Self> {
        #[cfg(target_os = "linux")]
        if let Ok(file) =
            rustix::fs::memfd_create("depaper-output", rustix::fs::MemfdFlags::CLOEXEC)
        {
            return Ok(Self {
                file: file.into(),
                _named: None,
            });
        }
        let named = OutputFile::new(folder, "out");
        Ok(Self {
            file: named.create()?,
            _named: Some(named),
        })
    }

    /// Ends a program that writes and writes, before the memory is full.
    fn check(&self, name: &str) -> Result<()> {
        if self.file.metadata()?.len() <= MOST_OUTPUT {
            return Ok(());
        }
        Err(Error::Answer {
            program: name.into(),
            reason: "it is too long".into(),
        })
    }

    fn bytes(mut self, name: &str) -> Result<Vec<u8>> {
        self.check(name)?;
        let mut data = Vec::new();
        self.file.rewind()?;
        self.file.read_to_end(&mut data)?;
        Ok(data)
    }
}

/// A file with the messages of a program. Without a place for them, the program
/// goes on.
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
        let mut options = File::options();
        options.read(true).write(true).create_new(true);
        options.open(&self.0)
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn start(line: &str, leads_group: bool) -> Running {
        let mut command = Command::new("sh");
        command
            .args(["-c", line])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if leads_group {
            command.process_group(0);
        }
        Running::new(command.spawn().unwrap(), leads_group)
    }

    /// The first process of a group can die alone, for example when the system
    /// has no memory left. The others would go on forever.
    #[test]
    fn the_group_ends_also_when_its_first_process_is_dead() {
        let mut running = start("sleep 600 & echo $!; wait", true);
        let mut output = std::io::BufReader::new(running.child.stdout.take().unwrap());
        let mut other = String::new();
        std::io::BufRead::read_line(&mut output, &mut other).unwrap();
        let other = Path::new("/proc").join(other.trim());
        running.child.kill().unwrap();
        while !running.has_ended().unwrap() {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(Status::read(&other).is_some());
        drop(running);
        // Its new parent can need a moment to remove it from the table.
        let is_running = || {
            let text = std::fs::read_to_string(other.join("stat"));
            text.is_ok_and(|text| !text.contains(") Z "))
        };
        let start = Instant::now();
        while is_running() {
            assert!(start.elapsed() < Duration::from_secs(5), "{other:?} runs");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// A private folder is removed right after the end of a call.
    #[test]
    fn nothing_writes_into_the_folder_after_the_end() {
        // Each process creates files without a pause.
        let line = "for n in 1 2 3 4 5 6 7 8 9; do \
                    (while :; do i=$((i + 1)); : > $n-$i; done) & \
                    done; echo; wait";
        for round in 0..40 {
            let folder = tempfile::tempdir().unwrap();
            let line = format!("cd '{}' && {line}", folder.path().display());
            let mut running = start(&line, true);
            let mut output = running.child.stdout.take().unwrap();
            output.read_exact(&mut [0]).unwrap();
            std::thread::sleep(Duration::from_millis(5));
            drop(running);
            let removed = folder.close();
            assert!(removed.is_ok(), "round {round}: {removed:?}");
        }
    }

    /// Waits until the process has written an empty line.
    fn wait_for_line(running: &mut Running) {
        let output = running.child.stdout.as_mut().unwrap();
        output.read_exact(&mut [0]).unwrap();
    }

    /// Lets the process go on to its next step, and waits until it is there.
    fn next_step(running: &mut Running) {
        let input = running.child.stdin.as_mut().unwrap();
        input.write_all(b"\n").unwrap();
        wait_for_line(running);
    }

    /// Says after a number of looks whether the process is idle. Each look
    /// counts, because enough time is between them. So the result does not
    /// depend on how much time a busy machine gives to the process.
    fn is_idle_after(looks: u32, watch: &mut Watch, running: &Running) -> bool {
        for _ in 0..looks {
            std::thread::sleep(BETWEEN_LOOKS);
            watch.look(running);
        }
        watch.result(running).unwrap().was_idle
    }

    /// A process on a busy machine can need a while until it waits. The limit
    /// is only there so that a failure has an end.
    fn becomes_idle(watch: &mut Watch, running: &Running) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(60) {
            if is_idle_after(1, watch, running) {
                return true;
            }
        }
        false
    }

    /// Each process writes a line as soon as it does what the test looks for.
    #[test]
    fn a_process_that_hangs_is_told_apart_from_a_busy_one() {
        for (line, leads_group, is_idle) in [
            ("echo; exec sleep 600", true, true),
            // Here and in the fourth line, the shell itself only waits.
            ("sleep 600 & echo; wait", true, true),
            ("echo; while :; do :; done", true, false),
            ("(while :; do :; done) & echo; wait", true, false),
            // A program in the group of the process that started it.
            ("echo; exec sleep 600", false, true),
            ("echo; while :; do :; done", false, false),
        ] {
            let start_time = Instant::now();
            let mut running = start(line, leads_group);
            wait_for_line(&mut running);
            let mut watch = Watch::default();
            if is_idle {
                assert!(becomes_idle(&mut watch, &running), "{line}, {leads_group}");
            } else {
                let was_idle = is_idle_after(IDLE_LOOKS * 2, &mut watch, &running);
                assert!(!was_idle, "{line}, {leads_group}");
            }
            let seconds = watch.result(&running).unwrap().seconds;
            let most = if is_idle {
                0
            } else {
                start_time.elapsed().as_secs() + 1
            };
            assert!(seconds <= most, "{line}, {leads_group}: {seconds} seconds");
        }
    }

    /// The program that a child process waits for can stop just before the time
    /// is over. The input decides when the process works, and not a clock.
    #[test]
    fn a_process_that_has_just_stopped_working_is_not_idle() {
        let line = "read -r _; (while :; do :; done) & echo; \
                    read -r _; kill $!; wait $!; echo; read -r _";
        let mut running = start(line, true);
        let mut watch = Watch::default();
        assert!(becomes_idle(&mut watch, &running), "before its work");
        next_step(&mut running);
        assert!(!is_idle_after(1, &mut watch, &running), "at its work");
        next_step(&mut running);
        assert!(!is_idle_after(3, &mut watch, &running), "after its work");
        assert!(becomes_idle(&mut watch, &running), "long after its work");
    }
}
