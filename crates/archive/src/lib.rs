//! The ZIP files that Depaper reads and writes. This crate knows about files and
//! nothing about documents and permissions.

mod names;
mod unpack;
mod verify;
mod zip;

pub use arcforge_sdk::{CancelHandle, ErrorCode, Job, ZipMethod};
pub use names::portable;
pub use unpack::unpack_export;
pub use verify::member_checksums;
pub use zip::{FileToPack, Zip};
