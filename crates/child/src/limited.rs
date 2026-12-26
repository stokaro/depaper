//! The step between the start of a child process and the wanted program.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

use crate::Bounds;
use crate::rights::{give_up, own_variables};

/// The exit code of a shell for a program that it cannot start.
pub const NOT_STARTED: u8 = 126;

/// The libraries of a program and the areas that an allocator reserves need
/// addresses, but no memory.
const RESERVED: u64 = 4 << 30;

/// The arguments before the ones of the program.
pub(crate) fn arguments(bounds: Bounds, seconds: u64, program: &OsStr) -> [OsString; 5] {
    [
        bounds.memory.to_string().into(),
        bounds.file.to_string().into(),
        seconds.to_string().into(),
        std::process::id().to_string().into(),
        program.into(),
    ]
}

/// The work of a child process with the task [`LIMITED`](crate::LIMITED): it
/// sets the limits and becomes the program. It returns only if this fails.
pub fn become_program(mut arguments: impl Iterator<Item = OsString>) -> ExitCode {
    let mut number = || arguments.next()?.to_str()?.parse::<u64>().ok();
    let numbers = (number(), number(), number(), number());
    let (Some(memory), Some(file), Some(seconds), Some(parent)) = numbers else {
        eprintln!("the limits of the child process are missing");
        return ExitCode::from(2);
    };
    let Some(program) = arguments.next() else {
        eprintln!("the program of the child process is missing");
        return ExitCode::from(2);
    };
    let limits = set_limits(Bounds { memory, file }, parent).and_then(|()| {
        // The first limit sends a signal of its own, and the second one kills.
        limit(Resource::Cpu, seconds, Some(seconds.saturating_add(5)))
    });
    let own = own_variables();
    let read: Vec<_> = own.iter().map(|(_, path)| path.clone()).collect();
    let ready = limits.and_then(|()| give_up(Some(&std::env::current_dir()?), &read));
    let error = match ready {
        Ok(()) => {
            let mut command = Command::new(program);
            for (name, _) in &own {
                command.env_remove(name);
            }
            command.args(arguments).exec()
        }
        Err(error) => error,
    };
    eprintln!("{error}");
    ExitCode::from(NOT_STARTED)
}

/// Without a maximum, the process can give itself more later.
pub(crate) fn limit(resource: Resource, current: u64, maximum: Option<u64>) -> io::Result<()> {
    let maximum = maximum.or_else(|| getrlimit(resource).maximum);
    let limit = Rlimit {
        current: Some(maximum.map_or(current, |maximum| current.min(maximum))),
        maximum,
    };
    Ok(setrlimit(resource, limit)?)
}

/// Sets all limits but the one for the processor time.
pub(crate) fn set_limits(bounds: Bounds, parent: u64) -> io::Result<()> {
    let limit = |resource, most: u64| limit(resource, most, Some(most));
    // A picture of the memory would contain the document. Linux gives it to a
    // program such as systemd-coredump also with a limit of 0, and never with 1.
    // No file is that small, so nothing is written either.
    limit(Resource::Core, 1)?;
    limit(Resource::Fsize, bounds.file)?;
    // macOS does not know limits for the memory of a process.
    if cfg!(target_os = "linux") {
        limit(Resource::Data, bounds.memory)?;
        limit(Resource::As, bounds.memory + RESERVED)?;
    }
    // Sign-in, lists and search go first.
    let _ = rustix::process::nice(10);
    // If the machine or the container has too little memory, Linux ends this
    // process and not the server. Not every system has the file.
    let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
    end_with_parent(parent)
}

/// A server that is killed cannot end its child processes. On Linux, the
/// system does it. The setting stays when the process becomes the program.
#[cfg(target_os = "linux")]
fn end_with_parent(parent: u64) -> io::Result<()> {
    use rustix::process::{Signal, getppid, set_parent_process_death_signal};
    set_parent_process_death_signal(Some(Signal::KILL))?;
    let is_there = getppid().is_some_and(|now| now.as_raw_nonzero().get() as u64 == parent);
    if is_there {
        Ok(())
    } else {
        Err(io::Error::other("the parent process has ended"))
    }
}

#[cfg(not(target_os = "linux"))]
fn end_with_parent(_: u64) -> io::Result<()> {
    Ok(())
}
