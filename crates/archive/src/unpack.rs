//! An export can come from another installation. Its names and sizes are untrusted.

use std::collections::{HashMap, HashSet};
use std::io::BufRead;
use std::path::Path;
use std::time::Duration;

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
    let (files, bytes) = contents(&archive, room)?;
    let options = ExtractOptions::default().with_strict_names();
    extract(&archive, destination, options, &job, files, bytes)
}

fn contents(archive: &Archive, room: u64) -> Result<(u64, u64), ErrorCode> {
    if !crate::is_zip(archive) {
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
    Ok((files, room - remaining))
}

fn extract(
    archive: &Archive,
    destination: &Path,
    options: ExtractOptions,
    job: &Job,
    files: u64,
    bytes: u64,
) -> Result<(), ErrorCode> {
    let result = archive
        .extract(destination, &options, job)
        .map_err(|error| error.code())?;
    if !result.verified
        || result.skipped != 0
        || result.links_created != 0
        || !result.changed_names.is_empty()
        || result.files_written != files
        || result.bytes_written != bytes
    {
        return Err(ErrorCode::InvalidArchive);
    }
    Ok(())
}

fn test(archive: &Archive, job: &Job, bytes: u64) -> Result<(), ErrorCode> {
    let report = archive.test(job).map_err(|error| error.code())?;
    if report.outcome != arcforge_sdk::TestOutcome::Verified
        || report.stopped.is_some()
        || report.damaged != 0
        || report.unverified != 0
        || report.not_tested != 0
        // Testing counts explicit directory entries too. Extraction counts files.
        || report.verified != archive.entries().len() as u64
        || report.bytes_verified != bytes
    {
        return Err(ErrorCode::InvalidArchive);
    }
    Ok(())
}

/// Reopen the private ZIP before publication. A valid but incomplete ZIP
/// would pass a checksum test, so also compare the writer's list and sizes.
pub fn verify_export(
    path: &Path,
    folder: &Path,
    mut names: impl BufRead,
    job: Job,
) -> Result<(), ErrorCode> {
    let limits = Limits::default()
        .with_max_memory_bytes(256 << 20)
        .with_max_entries(crate::MAX_EXPORT_ENTRIES);
    let job = job.with_limits(limits);
    let archive = Archive::open(path, &OpenOptions::default(), &job).map_err(|e| e.code())?;
    let (files, bytes) = contents(&archive, u64::MAX)?;
    let mut name = Vec::new();
    for member in archive.entries() {
        name.clear();
        names.read_until(0, &mut name).map_err(|_| ErrorCode::Io)?;
        if member.kind != EntryKind::File || name.pop() != Some(0) || name != member.path.as_bytes()
        {
            return Err(ErrorCode::InvalidArchive);
        }
        let file = folder
            .join(&member.path)
            .symlink_metadata()
            .map_err(|_| ErrorCode::Io)?;
        if !file.is_file() || Some(file.len()) != member.size {
            return Err(ErrorCode::InvalidArchive);
        }
    }
    if files == 0 || !names.fill_buf().map_err(|_| ErrorCode::Io)?.is_empty() {
        return Err(ErrorCode::InvalidArchive);
    }
    test(&archive, &job, bytes)
}

/// The names still to account for and a cache for checking the manifest's
/// checksums one member at a time.
pub struct ExportIndex {
    files: HashMap<String, (arcforge_sdk::EntryId, u64)>,
    copies: arcforge_sdk::DecodedCache,
    job: Job,
}

impl ExportIndex {
    pub fn contains(&self, name: &str) -> bool {
        self.files.contains_key(name)
    }

    pub fn take(&mut self, name: &str, expected: Option<&str>) -> bool {
        let Some((id, size)) = self.files.remove(name) else {
            return false;
        };
        expected.is_none_or(|sum| {
            crate::verify::checksum(&mut self.copies, id, size, &self.job).as_deref() == Some(sum)
        })
    }

    pub fn only(&self, names: &HashSet<String>) -> bool {
        self.files.len() == names.len() && self.files.keys().all(|n| names.contains(n))
    }
}

/// For an older ZIP, check every checksum and unpack only the candidate
/// manifests into private space. The caller must account for every file.
pub fn export_index(path: &Path, destination: &Path, job: Job) -> Result<ExportIndex, ErrorCode> {
    const INDEX: u64 = 512 << 20;
    let limits = Limits::default()
        .with_max_memory_bytes(256 << 20)
        .with_max_entries(crate::MAX_EXPORT_ENTRIES)
        .with_timeout(Duration::from_secs(3600));
    let job = job.with_limits(limits.clone());
    let archive = Archive::open(path, &OpenOptions::default(), &job).map_err(|e| e.code())?;
    let (_, bytes) = contents(&archive, u64::MAX)?;
    let mut names = HashMap::new();
    let mut selected = Vec::new();
    let mut size = 0_u64;
    for entry in archive
        .entries()
        .iter()
        .filter(|e| e.kind == EntryKind::File)
    {
        let name = entry.path.as_str();
        if matches!(name, "metadata.json" | "manifest.json") || name.ends_with("-manifest.json") {
            size = size
                .checked_add(entry.size.ok_or(ErrorCode::InvalidArchive)?)
                .ok_or(ErrorCode::LimitExceeded)?;
            if size > INDEX || (name == "metadata.json" && entry.size > Some(1 << 20)) {
                return Err(ErrorCode::LimitExceeded);
            }
            selected.push(entry.id);
        }
        names.insert(
            name.to_owned(),
            (entry.id, entry.size.ok_or(ErrorCode::InvalidArchive)?),
        );
    }
    if names.remove("manifest.json").is_none() || names.remove("metadata.json").is_none() {
        return Err(ErrorCode::InvalidArchive);
    }
    let count = selected.len() as u64;
    let options = ExtractOptions::default()
        .with_strict_names()
        .with_entries(selected);
    extract(
        &archive,
        destination,
        options,
        &job.clone().with_limits(limits.with_max_output_bytes(INDEX)),
        count,
        size,
    )?;
    test(&archive, &job, bytes)?;
    let copies = archive
        .decoded_cache(1, crate::verify::MAX_OUTPUT, &job)
        .map_err(|error| error.code())?;
    Ok(ExportIndex {
        files: names,
        copies,
        job,
    })
}
