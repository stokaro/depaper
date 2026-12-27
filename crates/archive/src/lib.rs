//! The ZIP files that Depaper makes. This crate knows how a file gets into one, and
//! nothing about documents and permissions.

mod names;
mod zip;

pub use arcforge_sdk::{CancelHandle, Job, ZipMethod};
pub use names::portable;
pub use zip::{FileToPack, Zip};
