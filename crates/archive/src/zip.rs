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

/// Pack a finished export in a private directory. The manifest already refers to
/// these exact names. The list has one NUL byte after every name.
pub fn pack_export(
    folder: &std::path::Path,
    mut names: impl io::BufRead,
    target: File,
    method: ZipMethod,
    level: Option<u8>,
    job: Job,
) -> Result<File, ErrorCode> {
    let mut options = EntryOptions::default()
        .with_method(method)
        .with_unix_mode(0o600);
    if let Some(level) = level {
        options = options.with_level(level);
    }
    let mut limits = job.limits().clone();
    limits.max_entries = Some(
        limits
            .max_entries
            .unwrap_or(u64::MAX)
            .min(crate::MAX_EXPORT_ENTRIES),
    );
    let job = job.with_limits(limits);
    let mut writer =
        ZipWriter::new(target, &ZipOptions::default(), &job).map_err(|error| error.code())?;
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        if names.read_until(0, &mut bytes).map_err(|_| ErrorCode::Io)? == 0 {
            break;
        }
        if bytes.pop() != Some(0) {
            return Err(ErrorCode::Io);
        }
        let name = std::str::from_utf8(&bytes).map_err(|_| ErrorCode::InvalidName)?;
        if name.contains('\\') || name.split('/').any(|part| matches!(part, "" | "." | "..")) {
            return Err(ErrorCode::UnsafePath);
        }
        let path = folder.join(name);
        let metadata = path.symlink_metadata().map_err(|_| ErrorCode::Io)?;
        if !metadata.is_file() {
            return Err(ErrorCode::UnsafePath);
        }
        let file = File::open(&path).map_err(|_| ErrorCode::Io)?;
        let mut member = options.clone();
        if let Ok(time) = metadata.modified() {
            member = member.with_modified(time);
        }
        let mut content = Whole {
            file,
            left: metadata.len(),
        };
        writer
            .add(name, &mut content, &member)
            .map_err(|error| error.code())?;
    }
    writer
        .finish()
        .map(|(file, _)| file)
        .map_err(|error| error.code())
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
    fn a_split_export_can_have_explicit_directory_entries() {
        let target = tempfile::NamedTempFile::new().unwrap();
        let job = Job::new();
        let mut writer =
            ZipWriter::new(target.reopen().unwrap(), &ZipOptions::default(), &job).unwrap();
        let entry = EntryOptions::default();
        writer.add_folder("json/", &entry).unwrap();
        for name in ["metadata.json", "manifest.json", "json/doc-manifest.json"] {
            writer.add(name, b"[]".as_slice(), &entry).unwrap();
        }
        writer.finish().unwrap();
        let private = tempfile::tempdir().unwrap();
        let mut index =
            crate::export_index(target.path(), &private.path().join("index"), job).unwrap();
        assert!(index.take("json/doc-manifest.json", None));
        assert!(index.only(&std::collections::HashSet::new()));
    }

    #[test]
    fn verification_checks_the_list_sizes_and_bytes_before_publication() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("export.zip");
        let original = folder.path().join("one");
        std::fs::write(&original, b"preserved text").unwrap();
        let names = b"one\0".as_slice();
        let mut zip = pack_export(
            folder.path(),
            names,
            File::create(&path).unwrap(),
            ZipMethod::Stored,
            None,
            Job::new(),
        )
        .unwrap();
        let check = |list: &[u8]| crate::verify_export(&path, folder.path(), list, Job::new());
        check(names).unwrap();
        assert!(check(b"one\0two\0").is_err());
        assert!(check(b"").is_err());
        assert!(check(b"two\0").is_err());
        std::fs::write(&original, b"short").unwrap();
        assert!(check(names).is_err());
        std::fs::write(&original, b"preserved text").unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let start = bytes
            .windows(14)
            .position(|s| s == b"preserved text")
            .unwrap();
        zip.seek(std::io::SeekFrom::Start(start as u64)).unwrap();
        zip.write_all(b"X").unwrap();
        assert!(check(names).is_err());
    }

    #[test]
    fn an_export_must_fit_the_readers_entry_limit() {
        let folder = tempfile::tempdir().unwrap();
        let write = |n| {
            let job = Job::new().with_limits(arcforge_sdk::Limits::default().with_max_entries(n));
            pack_export(
                folder.path(),
                b"one\0two\0three\0".as_slice(),
                tempfile::tempfile().unwrap(),
                ZipMethod::Stored,
                None,
                job,
            )
        };
        for name in ["one", "two", "three"] {
            std::fs::write(folder.path().join(name), name).unwrap();
        }
        write(3).unwrap();
        assert_eq!(write(2).unwrap_err(), ErrorCode::LimitExceeded);
    }

    #[test]
    fn packing_refuses_a_truncated_list_a_missing_file_and_cancellation() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("one"), "one").unwrap();
        let write = |names: &[u8], job| {
            pack_export(
                folder.path(),
                names,
                tempfile::tempfile().unwrap(),
                ZipMethod::Stored,
                None,
                job,
            )
        };
        for names in [b"one".as_slice(), b"one\0lost\0"] {
            assert_eq!(write(names, Job::new()).unwrap_err(), ErrorCode::Io);
        }
        for names in [b"/one\0".as_slice(), b"../one\0", b"one\\two\0"] {
            assert_eq!(write(names, Job::new()).unwrap_err(), ErrorCode::UnsafePath);
        }
        let job = Job::new();
        job.cancel_handle().cancel();
        assert_eq!(write(b"one\0", job).unwrap_err(), ErrorCode::Canceled);
    }

    #[test]
    #[ignore = "writes 65,538 entries to disk twice"]
    fn export_uses_zip64_for_many_files() {
        zip64_round_trip(65_536, 1);
    }

    #[test]
    #[ignore = "writes and restores an original larger than 4 GiB"]
    fn export_uses_zip64_for_a_large_original() {
        zip64_round_trip(0, (1_u64 << 32) + 1);
    }

    #[test]
    #[ignore = "writes and restores a 4 GiB ZIP with over 65,535 entries"]
    fn export_uses_zip64_for_a_large_original_and_many_files() {
        zip64_round_trip(65_536, (1_u64 << 32) + 1);
    }

    fn zip64_round_trip(small: usize, size: u64) {
        let folder = tempfile::tempdir().unwrap();
        let mut list = Vec::new();
        for index in 0..small {
            let name = format!("{index}.pdf");
            File::create(folder.path().join(&name)).unwrap();
            write!(&mut list, "{name}\0").unwrap();
        }
        File::create(folder.path().join("large.pdf"))
            .unwrap()
            .set_len(size)
            .unwrap();
        list.extend_from_slice(b"large.pdf\0");
        std::fs::write(folder.path().join("last.txt"), "after the large file").unwrap();
        list.extend_from_slice(b"last.txt\0");
        let target = tempfile::NamedTempFile::new().unwrap();
        let output = pack_export(
            folder.path(),
            list.as_slice(),
            target.reopen().unwrap(),
            ZipMethod::Stored,
            None,
            Job::new(),
        )
        .unwrap();
        assert!(output.metadata().unwrap().len() > size);
        drop(output);
        crate::verify_export(target.path(), folder.path(), list.as_slice(), Job::new()).unwrap();
        let archive = arcforge_sdk::Archive::open(
            target.path(),
            &arcforge_sdk::OpenOptions::default(),
            &Job::new(),
        )
        .unwrap();
        assert_eq!(archive.entries().len(), small + 2);
        assert_eq!(archive.format(), "zip64");
        let large = archive
            .entries()
            .iter()
            .find(|entry| entry.path == "large.pdf")
            .unwrap();
        assert_eq!(large.size, Some(size));
        drop(archive);
        if small == 0 {
            use sha2::{Digest, Sha256};
            let sums = crate::member_checksums(target.path(), 2).unwrap();
            assert_eq!(sums.len(), 2);
            let last: String = Sha256::digest(b"after the large file")
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert!(sums.contains(&last));
            assert!(crate::member_checksums(target.path(), 1).is_none());
        }
        let restored = folder.path().join("restored");
        crate::unpack_export(target.path(), &restored, 6 << 30, Job::new()).unwrap();
        assert_eq!(std::fs::read_dir(&restored).unwrap().count(), small + 2);
        assert_eq!(restored.join("large.pdf").metadata().unwrap().len(), size);
        assert_eq!(
            std::fs::read_to_string(restored.join("last.txt")).unwrap(),
            "after the large file"
        );
    }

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
