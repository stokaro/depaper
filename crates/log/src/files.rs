//! Writes to the log files and turns them over.
//!
//! Several processes can write to the same files, for example the server and a command. Each
//! line is one call that appends to the file, so lines never mix, and nobody waits for
//! another process. Only turning a file over needs a lock. Whoever does not get it writes to
//! the file as it is.
//!
//! A line can get into a file that another process has just renamed. It is then at the end
//! of the older file, and not lost.

use std::fs::{self, File, Metadata, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::{Log, older};

/// The file for the lock. It stays in the folder, and it is empty.
const LOCK: &str = "depaper.lock";

/// How much the log files hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// A file does not grow beyond this number of bytes. With 0, it has no limit.
    pub size: u64,
    /// How many older files stay for each log.
    pub older_files: u32,
}

/// The files of the three logs, as one process sees them.
pub(crate) struct Writer {
    folder: PathBuf,
    limits: Limits,
    files: [LogFile; Log::ALL.len()],
}

struct LogFile {
    path: PathBuf,
    open: Option<Open>,
    /// The file ends in the middle of a line, so the next one needs a new line first.
    is_cut: bool,
    /// How many lines are missing since the last one that was written.
    missing: u64,
    /// The file is full, and nobody can turn it over. So it grows.
    is_stuck: bool,
}

struct Open {
    file: File,
    identity: (u64, u64),
}

/// What a line did to its log.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Nothing,
    /// From now on, lines are missing or the file grows beyond its limit.
    Broken(String),
    /// The log works again, and this number of lines is missing.
    Works(u64),
}

impl Writer {
    /// Creates the folder if it is missing, and fails if this process cannot write there.
    pub fn open(folder: &Path, limits: Limits) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        lock_file(folder)?;
        // A file that belongs to somebody else must not wait for its first line.
        for log in Log::ALL {
            let path = log.path(folder);
            if path.try_exists()? {
                Open::at(&path)?;
            }
        }
        Ok(Self {
            folder: folder.into(),
            limits,
            files: Log::ALL.map(|log| LogFile {
                path: log.path(folder),
                open: None,
                is_cut: false,
                missing: 0,
                is_stuck: false,
            }),
        })
    }

    /// Writes one line, which has its end already. It never fails: a full disk must not stop
    /// anything. `note` makes the line about those that are missing.
    pub fn write(&mut self, log: Log, line: &str, note: impl FnOnce(u64) -> String) -> Change {
        let index = Log::ALL.iter().position(|one| *one == log);
        let file = &mut self.files[index.unwrap_or(0)];
        let missing = file.missing;
        let written = match missing {
            0 => file.append(line, self.limits, &self.folder),
            _ => file.append(&(note(missing) + line), self.limits, &self.folder),
        };
        match written {
            Ok(trouble) => {
                file.missing = 0;
                match (missing, trouble) {
                    (0, None) => Change::Nothing,
                    (0, Some(error)) => {
                        Change::Broken(format!("cannot rename {:?}: {error}", file.path))
                    }
                    (missing, _) => Change::Works(missing),
                }
            }
            Err(error) => {
                // Perhaps another try helps: the folder can be a new one.
                file.open = None;
                file.missing += 1;
                match missing {
                    0 => Change::Broken(format!("cannot write to {:?}: {error}", file.path)),
                    _ => Change::Nothing,
                }
            }
        }
    }
}

impl LogFile {
    /// The result has the reason when the file could not be turned over, but only the first
    /// time.
    fn append(
        &mut self,
        line: &str,
        limits: Limits,
        folder: &Path,
    ) -> io::Result<Option<io::Error>> {
        let mut size = self.follow()?;
        let length = line.len() as u64;
        let is_full = |size: u64| limits.size > 0 && size > 0 && size + length > limits.size;
        let mut trouble = None;
        if is_full(size) {
            match turn_over(&self.path, folder, limits, is_full) {
                Ok(true) => {
                    self.is_stuck = false;
                    size = self.follow()?;
                }
                Ok(false) => {}
                // The line is more important than the limit.
                Err(error) => {
                    let is_known = std::mem::replace(&mut self.is_stuck, true);
                    trouble = (!is_known).then_some(error);
                }
            }
        }
        let start = if self.is_cut && size > 0 { "\n" } else { "" };
        let bytes = [start, line].concat().into_bytes();
        let Some(open) = &mut self.open else {
            return Err(ErrorKind::NotFound.into());
        };
        let mut rest = &bytes[..];
        while !rest.is_empty() {
            match open.file.write(rest) {
                Ok(0) => return Err(ErrorKind::WriteZero.into()),
                Ok(count) => rest = &rest[count..],
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => {
                    self.is_cut |= rest.len() < bytes.len();
                    return Err(error);
                }
            }
        }
        self.is_cut = false;
        Ok(trouble)
    }

    /// Opens the file that has the name now, if it is another one than before. Somebody can
    /// have renamed or deleted the old one. The result is its size.
    fn follow(&mut self) -> io::Result<u64> {
        let found = match fs::metadata(&self.path) {
            Ok(found) => Some(found),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        if let (Some(open), Some(found)) = (&self.open, &found)
            && open.identity == identity(found)
        {
            return Ok(found.len());
        }
        let (open, size) = Open::at(&self.path)?;
        // The power can have failed, or the disk was full for another process.
        self.is_cut = open.ends_in_a_line(size).unwrap_or(self.is_cut);
        self.open = Some(open);
        Ok(size)
    }
}

impl Open {
    fn at(path: &Path) -> io::Result<(Self, u64)> {
        let mut options = OpenOptions::new();
        let file = options.read(true).append(true).create(true).open(path)?;
        let found = file.metadata()?;
        let identity = identity(&found);
        Ok((Self { file, identity }, found.len()))
    }

    /// Whether the last line has no end, and nobody is writing it.
    fn ends_in_a_line(&self, size: u64) -> io::Result<bool> {
        let Some(place) = size.checked_sub(1) else {
            return Ok(false);
        };
        let mut last = [0];
        self.file.read_exact_at(&mut last, place)?;
        if last == *b"\n" {
            return Ok(false);
        }
        // Another process can be in the middle of a long line, because its parts become visible
        // one by one. The system changes the time of a file only when no write is on its way.
        // So a line that has not grown until then has no more parts.
        self.file.set_modified(SystemTime::now())?;
        Ok(self.file.metadata()?.len() == size)
    }
}

fn identity(found: &Metadata) -> (u64, u64) {
    (found.dev(), found.ino())
}

fn lock_file(folder: &Path) -> io::Result<File> {
    OpenOptions::new()
        .append(true)
        .create(true)
        .open(folder.join(LOCK))
}

/// Gives each file the next number, and removes what is more than the limit. Says whether
/// the name can have another file now.
fn turn_over(
    path: &Path,
    folder: &Path,
    limits: Limits,
    is_full: impl Fn(u64) -> bool,
) -> io::Result<bool> {
    let lock = lock_file(folder)?;
    match lock.try_lock() {
        Ok(()) => {}
        // Another process does it now.
        Err(TryLockError::WouldBlock) => return Ok(false),
        // Some network folders have no locks. `docs/logs.md` says what this means.
        Err(TryLockError::Error(_)) => {}
    }
    // Another process can have done it just before. Then the name can have no file yet.
    match fs::metadata(path) {
        Ok(found) if is_full(found.len()) => {}
        Ok(_) => return Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(true),
        Err(error) => return Err(error),
    }
    let most = limits.older_files;
    if most == 0 {
        fs::remove_file(path)?;
    } else {
        // A missing number has place, so no file behind it moves.
        let mut free = 1;
        while free < most && older(path, free).try_exists()? {
            free += 1;
        }
        for number in (1..free).rev() {
            fs::rename(older(path, number), older(path, number + 1))?;
        }
        fs::rename(path, older(path, 1))?;
    }
    // The limit can have been greater before.
    let mut rest = most.checked_add(1);
    while let Some(number) = rest
        && fs::remove_file(older(path, number)).is_ok()
    {
        rest = number.checked_add(1);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn note(missing: u64) -> String {
        format!("missing: {missing}\n")
    }

    fn names(folder: &Path) -> BTreeSet<String> {
        let files = fs::read_dir(folder).unwrap();
        let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
        names.filter(|name| name != LOCK).collect()
    }

    fn read(folder: &Path, name: &str) -> String {
        fs::read_to_string(folder.join(name)).unwrap()
    }

    #[test]
    fn a_full_file_gets_the_next_number() {
        let folder = tempfile::tempdir().unwrap();
        // The folder above it is missing too.
        let folder = &folder.path().join("new").join("log");
        let limits = Limits {
            size: 10,
            older_files: 3,
        };
        let mut writer = Writer::open(folder, limits).unwrap();
        assert!(names(folder).is_empty(), "a log without a line has no file");
        for line in [
            "1234\n",
            "5678\n",
            "two\n",
            "a line that is longer\n",
            "4\n",
        ] {
            assert_eq!(writer.write(Log::Mail, line, note), Change::Nothing);
        }
        assert_eq!(read(folder, "mail.log"), "4\n");
        assert_eq!(read(folder, "mail.log.1"), "a line that is longer\n");
        assert_eq!(read(folder, "mail.log.2"), "two\n");
        assert_eq!(read(folder, "mail.log.3"), "1234\n5678\n");
        for number in 5..9 {
            writer.write(Log::Mail, &format!("the number {number}\n"), note);
        }
        let expected = ["mail.log", "mail.log.1", "mail.log.2", "mail.log.3"];
        assert_eq!(names(folder), expected.map(String::from).into());
        assert_eq!(read(folder, "mail.log.3"), "the number 5\n");

        // With a smaller limit, the next turn removes the rest. Other files stay.
        fs::write(folder.join("mail.log.old"), "mine").unwrap();
        let limits = Limits {
            older_files: 1,
            ..limits
        };
        let mut writer = Writer::open(folder, limits).unwrap();
        writer.write(Log::Mail, "the number 9\n", note);
        let expected = ["mail.log", "mail.log.1", "mail.log.old"];
        assert_eq!(names(folder), expected.map(String::from).into());
        assert_eq!(read(folder, "mail.log.1"), "the number 8\n");
    }

    #[test]
    fn the_limits_can_be_zero() {
        let folder = tempfile::tempdir().unwrap();
        let write = |size, older_files, count: u32| {
            let limits = Limits { size, older_files };
            let mut writer = Writer::open(folder.path(), limits).unwrap();
            for number in 0..count {
                writer.write(Log::Application, &format!("{number}\n"), note);
            }
            read(folder.path(), "paperless.log")
        };
        assert_eq!(write(4, 0, 5), "4\n");
        assert_eq!(write(0, 0, 3), "4\n0\n1\n2\n");
        assert_eq!(names(folder.path()).len(), 1);
    }

    /// Each writer has its own open files and its own lock, as in another process. A line that
    /// is longer than a page of the memory is visible in parts.
    #[test]
    fn several_processes_lose_no_line_and_mix_none() {
        write_together(3000, 1500, 1);
        write_together(100_000, 400, 100);
    }

    fn write_together(size: u64, lines: usize, width: usize) {
        let folder = tempfile::tempdir().unwrap();
        let limits = Limits {
            size,
            older_files: 100_000,
        };
        let writers = 6;
        std::thread::scope(|scope| {
            for writer in 0..writers {
                let folder = folder.path();
                scope.spawn(move || {
                    let mut own = Writer::open(folder, limits).unwrap();
                    for number in 0..lines {
                        // A command begins while the others write.
                        if number % 10 == 0 {
                            own = Writer::open(folder, limits).unwrap();
                        }
                        let rest = "x".repeat(number % 90 * width);
                        let line = format!("{writer} {number} {rest}\n");
                        assert_eq!(own.write(Log::Tasks, &line, note), Change::Nothing);
                    }
                });
            }
        });
        let mut found = BTreeSet::new();
        let files = names(folder.path());
        for file in &files {
            for line in read(folder.path(), file).lines() {
                let parts: Vec<_> = line.split(' ').collect();
                let [writer, number, rest] = parts[..] else {
                    panic!("{line:?} is not one line");
                };
                let number: usize = number.parse().unwrap();
                assert_eq!(rest, "x".repeat(number % 90 * width), "{line:?}");
                assert!(found.insert((writer.to_owned(), number)), "{line:?} twice");
            }
        }
        assert_eq!(found.len(), writers * lines);
        // While one of them has the lock, the others make the file longer.
        assert!(files.len() > 5, "{} files", files.len());
        // Two of them never turn the same file over.
        let small = files.iter().filter(|file| {
            let length = read(folder.path(), file).len();
            length < limits.size as usize - 500 * width && *file != "celery.log"
        });
        assert_eq!(small.count(), 0);
    }

    #[test]
    fn a_process_that_stops_in_the_middle_stops_nobody_else() {
        let folder = tempfile::tempdir().unwrap();
        let limits = Limits {
            size: 4,
            older_files: 2,
        };
        let mut writer = Writer::open(folder.path(), limits).unwrap();
        let lock = lock_file(folder.path()).unwrap();
        lock.lock().unwrap();
        for line in ["one\n", "two\n", "three\n"] {
            assert_eq!(writer.write(Log::Mail, line, note), Change::Nothing);
        }
        assert_eq!(read(folder.path(), "mail.log"), "one\ntwo\nthree\n");
        drop(lock);
        writer.write(Log::Mail, "four\n", note);
        assert_eq!(read(folder.path(), "mail.log"), "four\n");
    }

    #[test]
    fn a_log_follows_what_others_do_with_its_file() {
        let folder = tempfile::tempdir().unwrap();
        let limits = Limits {
            size: 1000,
            older_files: 2,
        };
        let mut writer = Writer::open(folder.path(), limits).unwrap();
        let place = |name: &str| folder.path().join(name);
        let mut write = |line| writer.write(Log::Mail, line, note);
        write("one\n");
        fs::rename(place("mail.log"), place("kept")).unwrap();
        write("two\n");
        assert_eq!(read(folder.path(), "mail.log"), "two\n");
        fs::remove_file(place("mail.log")).unwrap();
        write("three\n");
        assert_eq!(read(folder.path(), "mail.log"), "three\n");
        // `logrotate` can empty the file and keep it.
        fs::write(place("mail.log"), "").unwrap();
        write("four\n");
        assert_eq!(read(folder.path(), "mail.log"), "four\n");
        assert_eq!(read(folder.path(), "kept"), "one\n");
    }

    #[test]
    fn a_failure_is_told_once_and_the_file_says_what_is_missing() {
        let folder = tempfile::tempdir().unwrap();
        let limits = Limits {
            size: 1000,
            older_files: 2,
        };
        let mut writer = Writer::open(folder.path(), limits).unwrap();
        let mut write = |line| writer.write(Log::Mail, line, note);
        assert_eq!(write("one\n"), Change::Nothing);
        let place = folder.path().join("mail.log");
        fs::remove_file(&place).unwrap();
        fs::create_dir(&place).unwrap();
        let Change::Broken(reason) = write("two\n") else {
            panic!("the file is a folder");
        };
        assert!(reason.contains("mail.log"), "{reason}");
        assert_eq!(write("three\n"), Change::Nothing);
        fs::remove_dir(&place).unwrap();
        assert_eq!(write("four\n"), Change::Works(2));
        assert_eq!(write("five\n"), Change::Nothing);
        assert_eq!(read(folder.path(), "mail.log"), "missing: 2\nfour\nfive\n");
    }

    /// After a power failure, or when the disk was full for another process.
    #[test]
    fn half_a_line_at_the_end_stays_alone() {
        let folder = tempfile::tempdir().unwrap();
        let limits = Limits {
            size: 1000,
            older_files: 2,
        };
        for (content, start) in [("one\nhalf", "one\nhalf\n"), ("one\n", "one\n"), ("", "")] {
            fs::write(folder.path().join("mail.log"), content).unwrap();
            let mut writer = Writer::open(folder.path(), limits).unwrap();
            for line in ["two\n", "three\n"] {
                assert_eq!(writer.write(Log::Mail, line, note), Change::Nothing);
            }
            assert_eq!(
                read(folder.path(), "mail.log"),
                format!("{start}two\nthree\n")
            );
        }
    }

    #[test]
    fn a_file_that_nobody_can_turn_over_grows() {
        let folder = tempfile::tempdir().unwrap();
        let limits = Limits {
            size: 5,
            older_files: 1,
        };
        let mut writer = Writer::open(folder.path(), limits).unwrap();
        let mut write = |line| writer.write(Log::Mail, line, note);
        fs::create_dir(folder.path().join("mail.log.1")).unwrap();
        assert_eq!(write("one\n"), Change::Nothing);
        let two = write("two\n");
        assert!(matches!(two, Change::Broken(reason) if reason.contains("rename")));
        assert_eq!(write("three\n"), Change::Nothing);
        assert_eq!(read(folder.path(), "mail.log"), "one\ntwo\nthree\n");
        fs::remove_dir(folder.path().join("mail.log.1")).unwrap();
        assert_eq!(write("four\n"), Change::Nothing);
        assert_eq!(read(folder.path(), "mail.log"), "four\n");
    }

    /// `/dev/full` answers as a full disk does.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_stops_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("paperless.log");
        std::os::unix::fs::symlink("/dev/full", &place).unwrap();
        let limits = Limits {
            size: 10,
            older_files: 2,
        };
        let mut writer = Writer::open(folder.path(), limits).unwrap();
        let mut write = |line| writer.write(Log::Application, line, note);
        let first = write("one\n");
        assert!(matches!(first, Change::Broken(reason) if reason.contains("space")));
        assert_eq!(write("two\n"), Change::Nothing);
        fs::remove_file(&place).unwrap();
        assert_eq!(write("three\n"), Change::Works(2));
        let text = read(folder.path(), "paperless.log");
        assert_eq!(text, "missing: 2\nthree\n");
    }
}
