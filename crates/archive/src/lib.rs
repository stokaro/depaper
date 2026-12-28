//! The ZIP files that Depaper makes and checks. This crate knows how a file gets into one, and
//! nothing about documents and permissions.

mod names;
mod verify;
mod zip;

pub use arcforge_sdk::{CancelHandle, ErrorCode, Job, ZipMethod};
pub use names::portable;
pub use verify::member_checksums;
pub use zip::{FileToPack, Zip};
