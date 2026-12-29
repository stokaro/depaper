//! The ZIP files that Depaper reads and writes. This crate knows about files and
//! nothing about documents and permissions.

mod names;
mod unpack;
mod verify;
mod zip;

/// Every ZIP we publish must fit the entry limit used during restore.
const MAX_EXPORT_ENTRIES: u64 = 2_000_000;

fn is_zip(archive: &arcforge_sdk::Archive) -> bool {
    matches!(archive.format(), "zip" | "zip64")
}

pub use arcforge_sdk::{CancelHandle, ErrorCode, Job, ZipMethod};
pub use names::portable;
pub use unpack::{ExportIndex, export_index, unpack_export, verify_export};
pub use verify::member_checksums;
pub use zip::{FileToPack, Zip, pack_export};
