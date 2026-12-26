//! The child processes of this crate. `depaper-child` starts them and sets
//! their limits.

use std::ffi::OsString;
use std::process::ExitCode;

pub(crate) use depaper_child::{
    Bounds, Call, Ended, Gate, OUT_OF_MEMORY, Places, plain, rights_left, run,
};
pub use depaper_child::{CHILD_PROCESS, Rights, Stop};

pub(crate) const DOCUMENT: &str = "document";

/// The whole work of a child process. The program calls this function with the
/// arguments behind [`CHILD_PROCESS`], before it reads settings or opens files.
pub fn child_process(arguments: impl IntoIterator<Item = OsString>) -> ExitCode {
    let mut arguments = arguments.into_iter();
    match arguments.next().as_deref().and_then(|task| task.to_str()) {
        Some(depaper_child::LIMITED) => depaper_child::become_program(arguments),
        Some(depaper_child::RIGHTS) => depaper_child::try_rights(arguments),
        Some(DOCUMENT) => crate::job::run(),
        _ => {
            eprintln!("this command is only for Depaper itself");
            ExitCode::from(2)
        }
    }
}
