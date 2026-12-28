//! Verify an existing ZIP without writing any member under its own name.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use arcforge_sdk::{Archive, EntryKind, Job, Limits, OpenOptions};
use sha2::{Digest, Sha256};

const MAX_OUTPUT: u64 = 64 * 1024 * 1024 * 1024;
const BUFFER: usize = 128 * 1024;

/// SHA-256 of each file, or no answer for an unreadable or ambiguous ZIP.
/// An old share contains only files. The cache holds one decoded file at a time.
pub fn member_checksums(path: &Path, members: usize) -> Option<Vec<String>> {
    if members == 0 {
        return None;
    }
    let job = Job::new().with_limits(
        Limits::default()
            .with_max_entries(members as u64)
            .with_max_memory_bytes(128 * 1024 * 1024)
            .with_max_output_bytes(MAX_OUTPUT)
            .with_timeout(Duration::from_secs(600)),
    );
    let archive = Archive::open(path, &OpenOptions::default(), &job).ok()?;
    if archive.format() != "zip"
        || archive.entries().is_empty()
        || archive.entries().len() > members
    {
        return None;
    }
    let mut copies = archive.decoded_cache(1, MAX_OUTPUT, &job).ok()?;
    let mut names = BTreeSet::new();
    let mut left = MAX_OUTPUT;
    let mut checksums = Vec::new();
    for entry in archive.entries() {
        if entry.kind != EntryKind::File
            || !names.insert(&entry.path)
            || entry.path.contains('\\')
            || entry
                .path
                .split('/')
                .any(|part| matches!(part, "" | "." | ".."))
        {
            return None;
        }
        let size = entry.size?;
        left = left.checked_sub(size)?;
        copies.clear();
        copies.prepare(&[entry.id], &job).ok()?;
        let mut hash = Sha256::new();
        let mut at = 0;
        loop {
            let bytes = copies.read_at(entry.id, at, BUFFER, &job).ok()??;
            if bytes.is_empty() {
                break;
            }
            at += bytes.len() as u64;
            if at > size {
                return None;
            }
            hash.update(bytes);
        }
        if at != size {
            return None;
        }
        checksums.push(
            hash.finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        );
    }
    Some(checksums)
}
