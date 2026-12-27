//! Reads single parts of an office file that is a ZIP file. The libraries read
//! the packages that they convert themselves.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use arcforge_sdk::{Archive, EntryKind, Job, Limits, OpenOptions};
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
    if Package::open(clean.path(), None).is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the office ZIP is damaged",
        ));
    }
    Ok(Some(clean))
}

pub struct Package {
    archive: Archive,
    kind: Option<crate::Kind>,
}

impl Package {
    /// Nothing if it is no ZIP file, or a damaged one. ArcForge opens the
    /// formats of Office 97 too, and many others.
    pub fn open(file: &Path, kind: Option<crate::Kind>) -> Option<Self> {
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
        Some(Self { archive, kind })
    }
}

use uturis_base::{LimitKind, Stop};
use uturis_office::package::{Budget, Entry, Failure, Parts, Result};

fn failure(error: arcforge_sdk::Error) -> Failure {
    use arcforge_sdk::ErrorCode;
    match error.code() {
        ErrorCode::PasswordRequired | ErrorCode::WrongPassword => Failure::PasswordNeeded,
        _ => Failure::damaged("cannot read the office package"),
    }
}

// WordCraft draws a DOCX from the original bytes. ArcForge reads its XML
// separately for comparison. An unreadable comparison part leaves the name
// in the directory, so Uturis reports NotCompared. Required reads in other
// formats and all budget, password and checksum errors still fail.
fn part_failure(kind: Option<crate::Kind>, error: arcforge_sdk::Error) -> Failure {
    if kind == Some(crate::Kind::Docx) && error.code() == arcforge_sdk::ErrorCode::InvalidArchive {
        return Failure::MissingPart;
    }
    failure(error)
}

impl Parts for Package {
    fn list(&self, budget: Budget, stop: &Stop) -> Result<Vec<Entry>> {
        let mut files = Vec::new();
        for (id, entry) in self.archive.entries().iter().enumerate() {
            stop.check()?;
            if entry.kind != EntryKind::File {
                continue;
            }
            if files.len() == budget.entries {
                return Err(Failure::Limit {
                    kind: LimitKind::Objects,
                    most: budget.entries as u64,
                    needed: None,
                });
            }
            files.push(Entry {
                id,
                name: entry.path.clone(),
                size: entry.size,
            });
        }
        Ok(files)
    }

    fn read(&self, id: usize, most: u64, stop: &Stop) -> Result<Vec<u8>> {
        stop.check()?;
        let entry = self.archive.entries().get(id).ok_or(Failure::MissingPart)?;
        let limit = || Failure::Limit {
            kind: LimitKind::WorkBytes,
            most,
            needed: entry.size,
        };
        if entry.size.is_some_and(|size| size > most) {
            return Err(limit());
        }
        let job = Job::new().with_limits(
            Limits::default()
                .with_max_output_bytes(most)
                .with_max_memory_bytes(MOST_MEMORY),
        );
        let mut copies = self.archive.decoded_cache(1, most, &job).map_err(failure)?;
        copies
            .prepare(&[entry.id], &job)
            .map_err(|error| part_failure(self.kind, error))?;
        let mut bytes = Vec::new();
        loop {
            stop.check()?;
            let at = bytes.len() as u64;
            let part = copies
                .read_at(entry.id, at, 1 << 17, &job)
                .map_err(failure)?
                .ok_or(Failure::EndMissing)?;
            if part.is_empty() {
                return Ok(bytes);
            }
            if part.len() as u64 > most - at {
                return Err(limit());
            }
            bytes.extend(part);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use depaper_test_documents::office::pack;

    #[test]
    fn only_a_docx_comparison_can_skip_an_unreadable_part() {
        use crate::Kind;
        use arcforge_sdk::{Error, ErrorCode};
        let error = |code| Error::new(code, "part");
        let invalid = || error(ErrorCode::InvalidArchive);
        assert!(matches!(
            part_failure(Some(Kind::Docx), invalid()),
            Failure::MissingPart
        ));
        for kind in [None, Some(Kind::Odt), Some(Kind::Ods)] {
            assert!(matches!(
                part_failure(kind, invalid()),
                Failure::Damaged { .. }
            ));
        }
        for code in [
            ErrorCode::PasswordRequired,
            ErrorCode::LimitExceeded,
            ErrorCode::ChecksumMismatch,
        ] {
            assert!(!matches!(
                part_failure(Some(Kind::Docx), error(code)),
                Failure::MissingPart
            ));
        }
    }

    #[test]
    fn the_directory_obeys_limits_and_reads_entries_by_id() {
        let bytes = pack(&vec![
            ("word/one.xml".into(), b"first".to_vec()),
            ("word/two.xml".into(), b"second".to_vec()),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("parts.docx");
        std::fs::write(&path, bytes).unwrap();
        let directory = Package::open(&path, None).unwrap();
        let stop = Stop::new();
        let budget = Budget {
            entries: 1,
            ..Budget::default()
        };
        assert!(matches!(
            directory.list(budget, &stop),
            Err(Failure::Limit { .. })
        ));
        let files = directory.list(Budget::default(), &stop).unwrap();
        let id = files.iter().find(|f| f.name == "word/two.xml").unwrap().id;
        assert!(matches!(
            directory.read(id, 5, &stop),
            Err(Failure::Limit { .. })
        ));
        assert_eq!(directory.read(id, 6, &stop).unwrap(), b"second");
    }

    #[test]
    fn the_worker_keeps_numbers_and_does_not_change_the_original() {
        let mut bytes = pack(&depaper_test_documents::contract::docx());
        bytes.extend_from_slice(b"\n");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("contract.docx");
        std::fs::write(&path, &bytes).unwrap();
        let result = crate::convert(&path, crate::Kind::Docx).unwrap();
        assert!(result.text.contains("1.1.2 Das zweite Zimmer"));
        assert!(result.pdfs[0].starts_with(b"%PDF-"));
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}
