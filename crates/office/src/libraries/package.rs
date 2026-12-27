//! Reads single parts of an office file that is a ZIP file. The libraries read
//! the packages that they convert themselves.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use arcforge_sdk::{Archive, Entry, EntryKind, Job, Limits, OpenOptions};
use tempfile::NamedTempFile;

/// A large presentation has a few thousand parts.
const MOST_PARTS: u64 = 100_000;
const MOST_MEMORY: u64 = 64 << 20;

/// Gives every reader the same copy of a conventional ZIP with extra bytes.
/// The ordinary ArcForge validation still applies to the whole package it reads.
pub(super) fn without_trailer(path: &Path) -> io::Result<Option<NamedTempFile>> {
    const END: &[u8; 4] = b"PK\x05\x06";
    const FIXED_END: usize = 22;
    const MOST_TRAILER: u64 = 1 << 20;
    let mut input = File::open(path)?;
    let mut head = [0; 4];
    let length = input.metadata()?.len();
    if length < 4 {
        return Ok(None);
    }
    input.read_exact(&mut head)?;
    if &head != b"PK\x03\x04" {
        return Ok(None);
    }
    let start = length.saturating_sub(MOST_TRAILER + u64::from(u16::MAX) + FIXED_END as u64);
    input.seek(SeekFrom::Start(start))?;
    let mut tail = Vec::new();
    (&mut input).take(length - start).read_to_end(&mut tail)?;
    let ends = tail
        .windows(4)
        .enumerate()
        .filter(|(_, marker)| *marker == END);
    let mut candidate = None;
    for (offset, _) in ends {
        let Some(record) = tail.get(offset..offset + FIXED_END) else {
            continue;
        };
        let word = |at| u16::from_le_bytes([record[at], record[at + 1]]);
        let long = |at| u32::from(word(at)) | (u32::from(word(at + 2)) << 16);
        let end = offset + FIXED_END + usize::from(word(20));
        if word(4) != 0
            || word(6) != 0
            || word(8) != word(10)
            || word(10) == 0
            || u64::from(long(16)) + u64::from(long(12)) != start + offset as u64
            || end > tail.len()
            || (tail.len() - end) as u64 > MOST_TRAILER
        {
            continue;
        }
        if candidate.replace(end).is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "ambiguous ZIP directory",
            ));
        }
    }
    let Some(end) = candidate.filter(|end| *end < tail.len()) else {
        return Ok(None);
    };
    if tail[end..].windows(4).any(|bytes| {
        matches!(
            bytes,
            b"PK\x03\x04" | b"PK\x01\x02" | b"PK\x05\x06" | b"PK\x06\x06" | b"PK\x06\x07"
        )
    }) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "ambiguous data after the ZIP directory",
        ));
    }
    let mut clean = NamedTempFile::new_in(".")?;
    input.rewind()?;
    let size = start + end as u64;
    if io::copy(&mut input.take(size), &mut clean)? != size {
        return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
    }
    if Package::open(clean.path()).is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the office ZIP is damaged",
        ));
    }
    Ok(Some(clean))
}

pub struct Package {
    archive: Archive,
    job: Job,
}

impl Package {
    /// Nothing if it is no ZIP file, or a damaged one. ArcForge opens the
    /// formats of Office 97 too, and many others.
    pub fn open(file: &Path) -> Option<Self> {
        let mut start = [0; 4];
        File::open(file).ok()?.read_exact(&mut start).ok()?;
        if start != *b"PK\x03\x04" {
            return None;
        }
        let limits = Limits::default()
            .with_max_entries(MOST_PARTS)
            .with_max_memory_bytes(MOST_MEMORY);
        let job = Job::new().with_limits(limits);
        let archive = Archive::open(file, &OpenOptions::default(), &job).ok()?;
        Some(Self { archive, job })
    }

    /// The names of all parts.
    pub fn names(&self) -> Vec<String> {
        let files = self.archive.entries().iter();
        let files = files.filter(|entry| entry.kind == EntryKind::File);
        files.map(|entry| entry.path.replace('\\', "/")).collect()
    }

    /// The names of parts have no case, and some programs write the folders in
    /// the way of Windows.
    fn entry(&self, name: &str) -> Option<&Entry> {
        let is_it = |path: &str| path.replace('\\', "/").eq_ignore_ascii_case(name);
        let mut entries = self.archive.entries().iter();
        entries.find(|entry| entry.kind == EntryKind::File && is_it(&entry.path))
    }

    /// How many bytes a part has, as the file says. Nothing if it is not there.
    pub fn size(&self, name: &str) -> Option<u64> {
        self.entry(name).map(|entry| entry.size.unwrap_or(0))
    }

    /// The content of a part. Nothing if it is not there, if it is larger than
    /// `most` bytes, or if it is damaged.
    pub fn read(&self, name: &str, most: u64) -> Option<Vec<u8>> {
        let entry = self.entry(name)?;
        let mut copies = self.archive.decoded_cache(1, most, &self.job).ok()?;
        copies.prepare(&[entry.id], &self.job).ok()?;
        let mut content = Vec::new();
        loop {
            let at = content.len() as u64;
            let part = copies.read_at(entry.id, at, 1 << 17, &self.job).ok()??;
            if part.is_empty() {
                return Some(content);
            }
            content.extend(part);
        }
    }
}
