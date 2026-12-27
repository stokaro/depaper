//! Reads the current file of a log in parts, so that a large one does not fill the memory.

use std::fs::File;
use std::io::{self, ErrorKind};
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

use crate::{Log, older};

/// How much of the file is in the memory, if no line is longer.
const PART: usize = 128 * 1024;

/// The logs that have a file.
pub fn existing(folder: &Path) -> io::Result<Vec<Log>> {
    let mut found = Vec::new();
    for log in Log::ALL {
        if open(folder, log)?.is_some() {
            found.push(log);
        }
    }
    Ok(found)
}

/// The file has no name for a moment when another process turns it over.
fn open(folder: &Path, log: Log) -> io::Result<Option<File>> {
    let path = log.path(folder);
    for _ in 0..5 {
        match File::open(&path) {
            // Otherwise it would look like an empty log on some systems.
            Ok(file) if file.metadata()?.is_dir() => return Err(ErrorKind::IsADirectory.into()),
            Ok(file) => return Ok(Some(file)),
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            Err(_) if !older(&path, 1).try_exists()? => return Ok(None),
            Err(_) => sleep(Duration::from_millis(2)),
        }
    }
    Ok(None)
}

/// The last lines of a log, the oldest first. What comes later is not among them.
#[derive(Debug)]
pub struct Lines {
    file: File,
    place: u64,
    end: u64,
}

impl Lines {
    /// Without `limit`, the whole file. The result is empty without a file.
    pub fn open(folder: &Path, log: Log, limit: Option<u64>) -> io::Result<Option<Self>> {
        let Some(file) = open(folder, log)? else {
            return Ok(None);
        };
        let end = file.metadata()?.len();
        let place = match limit {
            Some(limit) => start_of_last(&file, end, limit)?,
            None => 0,
        };
        Ok(Some(Self { file, place, end }))
    }

    pub fn is_at_end(&self) -> bool {
        self.place >= self.end
    }

    /// Some of the next lines, or nothing at the end.
    pub fn next_part(&mut self) -> io::Result<Option<Vec<String>>> {
        let mut size = PART;
        while self.place < self.end {
            let rest = self.end - self.place;
            let length = usize::try_from(rest).unwrap_or(usize::MAX).min(size);
            let mut part = vec![0; length];
            let count = read(&self.file, &mut part, self.place)?;
            part.truncate(count);
            let is_last = count < length || length as u64 == rest;
            let complete = match part.iter().rposition(|byte| *byte == b'\n') {
                Some(last) => last + 1,
                None if is_last => part.len(),
                // The line is longer than the part.
                None => {
                    size = size.saturating_mul(2);
                    continue;
                }
            };
            let complete = if is_last { part.len() } else { complete };
            part.truncate(complete);
            self.place = match is_last {
                true => self.end,
                false => self.place + complete as u64,
            };
            // Somebody has emptied the file.
            if part.is_empty() {
                return Ok(None);
            }
            if part.last() == Some(&b'\n') {
                part.pop();
            }
            let lines = part.split(|byte| *byte == b'\n');
            let line = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim_end().to_owned();
            return Ok(Some(lines.map(line).collect()));
        }
        Ok(None)
    }
}

/// Reads until the buffer is full or the file ends. Somebody can have emptied the file.
fn read(file: &File, buffer: &mut [u8], place: u64) -> io::Result<usize> {
    let mut count = 0;
    while count < buffer.len() {
        match file.read_at(&mut buffer[count..], place + count as u64) {
            Ok(0) => break,
            Ok(more) => count += more,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(count)
}

/// Where the last lines begin. It looks from the end, so a large file costs nothing.
fn start_of_last(file: &File, end: u64, limit: u64) -> io::Result<u64> {
    // The end of the last line is not the start of another one.
    let mut before = end.saturating_sub(1);
    let mut left = limit;
    let mut part = vec![0; PART];
    while before > 0 {
        let start = before.saturating_sub(PART as u64);
        let length = usize::try_from(before - start).unwrap_or(PART);
        let count = read(file, &mut part[..length], start)?;
        for index in (0..count).rev().filter(|index| part[*index] == b'\n') {
            left -= 1;
            if left == 0 {
                return Ok(start + index as u64 + 1);
            }
        }
        before = start;
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn all(folder: &Path, limit: Option<u64>) -> Vec<String> {
        let mut lines = Lines::open(folder, Log::Mail, limit).unwrap().unwrap();
        let mut found = Vec::new();
        while let Some(part) = lines.next_part().unwrap() {
            assert!(!part.is_empty());
            found.extend(part);
        }
        found
    }

    #[test]
    fn the_last_lines_come_in_their_order() {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("mail.log");
        let check = |content: &[u8], expected: &[&str]| {
            fs::write(&place, content).unwrap();
            assert_eq!(all(folder.path(), None), expected);
            for limit in 1..6 {
                let last = expected.len().saturating_sub(limit);
                let found = all(folder.path(), Some(limit as u64));
                assert_eq!(found, expected[last..], "{limit} of {expected:?}");
            }
            assert_eq!(all(folder.path(), Some(u64::MAX)), expected);
        };
        check(b"", &[]);
        check(b"\n", &[""]);
        check(b"one", &["one"]);
        check(b"one\n", &["one"]);
        check(
            b"one\n\n  two \t\r\nthree\n",
            &["one", "", "  two", "three"],
        );
        check(b"one\ntwo\nthr", &["one", "two", "thr"]);
        check(b"a \xff b\n", &["a \u{fffd} b"]);
    }

    #[test]
    fn a_large_file_comes_in_parts() {
        let folder = tempfile::tempdir().unwrap();
        let line = |number: usize| match number {
            // Longer than several parts.
            700 => "ü".repeat(PART * 2),
            _ => format!("{number}:{}", "é".repeat(number % 300)),
        };
        let expected: Vec<_> = (0..3000).map(line).collect();
        let content = expected.join("\n") + "\n";
        fs::write(folder.path().join("mail.log"), content).unwrap();
        assert!(all(folder.path(), None) == expected);
        for limit in [1, 5, 1000, 2299, 2300, 2301, 2999, 3000, 3001] {
            let last = expected.len().saturating_sub(limit);
            assert!(
                all(folder.path(), Some(limit as u64)) == expected[last..],
                "{limit}"
            );
        }
        let mut lines = Lines::open(folder.path(), Log::Mail, None)
            .unwrap()
            .unwrap();
        let first = lines.next_part().unwrap().unwrap();
        assert!(first.iter().map(String::len).sum::<usize>() < PART);
    }

    #[test]
    fn a_file_that_gets_empty_while_somebody_reads_ends() {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("mail.log");
        fs::write(&place, "a line\n".repeat(PART)).unwrap();
        let mut lines = Lines::open(folder.path(), Log::Mail, None)
            .unwrap()
            .unwrap();
        assert!(lines.next_part().unwrap().is_some());
        fs::write(&place, "").unwrap();
        assert_eq!(lines.next_part().unwrap(), None);
        assert_eq!(lines.next_part().unwrap(), None);
    }

    #[test]
    fn only_logs_with_a_file_are_there() {
        let folder = tempfile::tempdir().unwrap();
        let missing = folder.path().join("missing");
        assert_eq!(existing(&missing).unwrap(), []);
        assert!(Lines::open(&missing, Log::Mail, None).unwrap().is_none());
        fs::write(folder.path().join("celery.log"), "").unwrap();
        fs::write(folder.path().join("paperless.log"), "").unwrap();
        fs::write(folder.path().join("other.log"), "").unwrap();
        // An older file alone is no log.
        fs::write(folder.path().join("mail.log.1"), "").unwrap();
        let expected = [Log::Application, Log::Tasks];
        assert_eq!(existing(folder.path()).unwrap(), expected);
        assert_eq!(Log::named("celery"), Some(Log::Tasks));
        for name in ["", "other", "../paperless", "paperless.log", "Mail"] {
            assert_eq!(Log::named(name), None, "{name:?}");
        }
    }
}
