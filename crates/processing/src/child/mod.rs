//! Child processes: how they start, what they may use, and how they end.
//!
//! Each program runs with an empty environment, without input, in a private
//! folder, with limits of the operating system, and in a process group that
//! ends with the call. No shell takes part.
//!
//! A program that is about to start cannot set its own limits, and Rust has no
//! safe function that runs between `fork` and `exec`. So Depaper starts itself
//! first, sets the limits there, and then becomes the wanted program.

mod gate;
mod limited;
mod run;
mod stop;

use std::ffi::OsString;
use std::process::ExitCode;

pub(crate) use gate::{Gate, Places};
pub(crate) use run::{Bounds, Call, Ended, plain, run};
pub use stop::Stop;

/// The first argument of the program when Depaper starts itself as a child
/// process. The rest belongs to [`child_process`].
pub const CHILD_PROCESS: &str = "child-process";

const LIMITED: &str = "limited";
pub(crate) const DOCUMENT: &str = "document";
/// The last message of a process that ended itself, because a library got no
/// memory.
pub(crate) const OUT_OF_MEMORY: &str = "a library got no memory";

/// The whole work of a child process. The program calls this function with the
/// arguments behind [`CHILD_PROCESS`], before it reads settings or opens files.
/// The arguments are not meant for people.
pub fn child_process(arguments: impl IntoIterator<Item = OsString>) -> ExitCode {
    let mut arguments = arguments.into_iter();
    match arguments.next().as_deref().and_then(|task| task.to_str()) {
        Some(LIMITED) => limited::become_program(arguments),
        Some(DOCUMENT) => crate::job::run(),
        _ => {
            eprintln!("this command is only for Depaper itself");
            ExitCode::from(2)
        }
    }
}
