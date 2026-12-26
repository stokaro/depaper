//! Finds the new files in the consumption folder, and offers each one to the
//! archive when nobody writes to it any more.
//!
//! What counts is always a look at the folder. A notification of the system is
//! only a hint where to look, so a lost one costs time and never a file. The
//! state of a file is compared with its own earlier state, and never with the
//! clock of the server: the clock of a network share can be wrong.
//!
//! This crate reads names, sizes and times. It never opens, changes or deletes a
//! file. The archive does that, see `docs/imports.md`.

mod choice;
mod look;
#[cfg(target_os = "linux")]
mod notices;
#[cfg(not(target_os = "linux"))]
#[path = "no_notices.rs"]
mod notices;
mod watcher;

pub use choice::{Choice, WrongPattern};
pub use watcher::{Answer, Archive, Away, Check, Found, Leftover, Settings, Watcher};
