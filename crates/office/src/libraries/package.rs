//! Reads single parts of an office file that is a ZIP file. The libraries read
//! the packages that they convert themselves.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use arcforge_sdk::{Archive, Entry, EntryKind, Job, Limits, OpenOptions};

/// A large presentation has a few thousand parts.
const MOST_PARTS: u64 = 100_000;
const MOST_MEMORY: u64 = 64 << 20;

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
