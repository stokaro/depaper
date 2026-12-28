//! Write one file at a time to an open, empty temporary file.

use std::fs::File;
use std::io::{self, Read, Write};
use std::time::SystemTime;

use arcforge_sdk::{EntryOptions, ErrorCode, Job, ZipMethod, ZipOptions, ZipWriter};

use crate::names::Names;

/// A file on its way into the ZIP file.
#[derive(Debug)]
pub struct FileToPack {
    /// A path with '/' between folders. The writer makes it portable and unique.
    pub name: String,
    /// A short name without a title or a path, for names that ZIP cannot store.
    pub plain_name: String,
    pub modified: Option<SystemTime>,
    pub file: File,
    pub size: u64,
}

/// A ZIP file that grows. Only the owner of the finished file can read it.
pub struct Zip<W: Write = File> {
    writer: ZipWriter<W>,
    options: EntryOptions,
    report: String,
    names: Names,
}

// Only the error code can leave this crate. ArcForge's message can include a
// document title or the name of a private folder.
impl Zip {
    pub fn new(
        target: File,
        method: ZipMethod,
        job: &Job,
        report: &str,
    ) -> Result<Self, ErrorCode> {
        let writer = ZipWriter::new(target, &ZipOptions::default(), job);
        let mut names = Names::default();
        // A stored file or folder must never take the place of the report.
        let report = names.take(report);
        let mut options = EntryOptions::default().with_method(method);
        if method == ZipMethod::Lzma {
            // Higher levels need at least 90 MB per download.
            options = options.with_level(1);
        }
        Ok(Self {
            writer: writer.map_err(|error| error.code())?,
            options,
            report,
            names,
        })
    }
}

impl<W: Write> Zip<W> {
    /// A bundle supplies a draft with its own disk reserve. If any member
    /// fails the entire bundle fails, so it never needs a report.
    pub fn bundle(target: W, job: &Job) -> Result<Self, ErrorCode> {
        let writer = ZipWriter::stream(target, &ZipOptions::default(), job);
        Ok(Self {
            writer: writer.map_err(|error| error.code())?,
            options: EntryOptions::default().with_method(ZipMethod::Deflate),
            report: String::new(),
            names: Names::default(),
        })
    }

    /// Rejects a file that became shorter while we read it.
    pub fn add(&mut self, file: FileToPack) -> Result<(), ErrorCode> {
        let mut options = self.options.clone();
        if let Some(modified) = file.modified {
            options = options.with_modified(modified);
        }
        let mut content = Whole {
            file: file.file,
            left: file.size,
        };
        let name = self.names.take(&file.name);
        let mut added = self.writer.add(&name, &mut content, &options);
        if added
            .as_ref()
            .is_err_and(|error| error.code() == ErrorCode::InvalidName)
        {
            // ArcForge checks the name before the first read.
            let name = self.names.take(&file.plain_name);
            added = self.writer.add(&name, &mut content, &options);
        }
        added.map_err(|error| error.code())?;
        Ok(())
    }

    /// The list of files the server could not read.
    pub fn add_report(&mut self, text: &str) -> Result<(), ErrorCode> {
        if self.report.is_empty() {
            return Err(ErrorCode::InvalidName);
        }
        let options = self.options.clone().with_modified(SystemTime::now());
        let added = self.writer.add(&self.report, text.as_bytes(), &options);
        added.map_err(|error| error.code())?;
        Ok(())
    }

    /// The finished file and its size in bytes.
    pub fn finish(self) -> Result<(W, u64), ErrorCode> {
        let (file, summary) = self.writer.finish().map_err(|error| error.code())?;
        Ok((file, summary.bytes_written))
    }
}

/// Reads as many bytes as the file had when it was opened, and fails if it got
/// shorter.
struct Whole {
    file: File,
    left: u64,
}

impl Read for Whole {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let most = usize::try_from(self.left).unwrap_or(usize::MAX);
        let length = most.min(buffer.len());
        let read = self.file.read(&mut buffer[..length])?;
        if read == 0 && length > 0 {
            let text = "it became shorter while somebody read it";
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, text));
        }
        self.left -= read as u64;
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::{Seek, Write};

    #[test]
    fn cancellation_stops_the_writer() {
        let job = Job::new();
        let file = tempfile::tempfile().unwrap();
        let mut zip = Zip::new(file, ZipMethod::Stored, &job, "test.txt").unwrap();
        job.cancel_handle().cancel();
        assert_eq!(zip.add_report("a text"), Err(ErrorCode::Canceled));
    }

    #[test]
    fn the_report_keeps_its_name() {
        let target = tempfile::tempfile().unwrap();
        let mut zip = Zip::new(target, ZipMethod::Stored, &Job::new(), "list.txt").unwrap();
        for name in ["list.txt", "List.txt"] {
            let mut file = tempfile::tempfile().unwrap();
            file.write_all(b"content").unwrap();
            io::Seek::rewind(&mut file).unwrap();
            let file = FileToPack {
                name: name.into(),
                plain_name: "plain".into(),
                modified: None,
                file,
                size: 7,
            };
            zip.add(file).unwrap();
        }
        zip.add_report("a text").unwrap();
        let (mut file, length) = zip.finish().unwrap();
        file.rewind().unwrap();
        let mut zipped = Vec::new();
        file.read_to_end(&mut zipped).unwrap();
        assert_eq!(length, zipped.len() as u64);
        for name in ["list.txt", "list_01.txt", "List_02.txt"] {
            let mut parts = zipped.windows(name.len());
            assert!(parts.any(|part| part == name.as_bytes()), "{name}");
        }
    }

    #[test]
    fn a_file_that_gets_shorter_or_longer_is_noticed() {
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(b"content").unwrap();
        for (left, result) in [(7, Some("content")), (3, Some("con")), (8, None)] {
            io::Seek::rewind(&mut file).unwrap();
            let file = file.try_clone().unwrap();
            let mut text = String::new();
            let read = Whole { file, left }.read_to_string(&mut text);
            assert_eq!(read.ok().map(|_| &*text), result);
        }
    }
}
