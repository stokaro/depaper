//! An export can come from another installation. Its names and sizes are untrusted.

use std::collections::HashSet;
use std::path::Path;

use arcforge_sdk::{Archive, EntryKind, ErrorCode, ExtractOptions, Job, Limits, OpenOptions};

/// Unpack into a new directory under the caller's private scratch directory.
/// Only error codes may leave this crate. The SDK's messages can include file names.
pub fn unpack_export(
    source: &Path,
    destination: &Path,
    free: u64,
    job: Job,
) -> Result<(), ErrorCode> {
    let room = free
        .checked_sub(512 << 20)
        .ok_or(ErrorCode::InsufficientSpace)?;
    let limits = Limits::default()
        .with_max_output_bytes(room)
        .with_max_memory_bytes(256 << 20)
        .with_max_entries(crate::MAX_EXPORT_ENTRIES);
    let job = job.with_limits(limits);
    let archive =
        Archive::open(source, &OpenOptions::default(), &job).map_err(|error| error.code())?;
    if !crate::is_zip(&archive) {
        return Err(ErrorCode::InvalidArchive);
    }
    let mut names = HashSet::new();
    let mut remaining = room;
    let mut files = 0;
    for entry in archive.entries() {
        let name = match entry.kind {
            EntryKind::File => {
                let size = entry.size.ok_or(ErrorCode::InvalidArchive)?;
                remaining = remaining
                    .checked_sub(size)
                    .ok_or(ErrorCode::InsufficientSpace)?;
                files += 1;
                entry.path.as_str()
            }
            EntryKind::Directory => entry.path.strip_suffix('/').unwrap_or(&entry.path),
            _ => return Err(ErrorCode::UnsafePath),
        };
        if name.contains('\\') || name.split('/').any(|part| matches!(part, "" | "." | "..")) {
            return Err(ErrorCode::UnsafePath);
        }
        if !names.insert(name) {
            return Err(ErrorCode::DuplicateName);
        }
    }
    let options = ExtractOptions::default().with_strict_names();
    let result = archive
        .extract(destination, &options, &job)
        .map_err(|error| error.code())?;
    if !result.verified
        || result.skipped != 0
        || result.links_created != 0
        || !result.changed_names.is_empty()
        || result.files_written != files
        || result.bytes_written != room - remaining
    {
        return Err(ErrorCode::InvalidArchive);
    }
    Ok(())
}
