//! The files that got a name in the target before the export was complete.
//!
//! The list of a complete export does not have them. Without a note, nobody could tell the
//! files of a killed export from files of a user, and each one would leave some for good. So a
//! line goes to the disk before the file gets its name. A line without a file does no harm.
//!
//! The lines have the form of `sha256sum`, like those of the list of a complete export.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use rustix::fs::OFlags;

use super::FILE_MODE;
use crate::Error;

/// The first line. A file of somebody else does not have it.
const HEAD: &str = "# Files of a Depaper export that is not complete\n";

/// More than a path can have. A longer line is from no export.
const LONGEST_LINE: u64 = 64 * 1024;

/// The line for a file. `sha256sum` puts a backslash before it if the name has a sign that
/// would break it.
pub fn written_line(name: &str, sha256: &str) -> String {
    match name.contains(['\\', '\n', '\r']) {
        true => {
            let name = name.replace('\\', "\\\\");
            let name = name.replace('\n', "\\n").replace('\r', "\\r");
            format!("\\{sha256}  {name}\n")
        }
        false => format!("{sha256}  {name}\n"),
    }
}

/// Gives the name and the checksum of each line. It leaves out everything else.
pub fn each_written(source: impl Read, take: &mut dyn FnMut(&str, &str)) -> io::Result<()> {
    let mut lines = BufReader::new(source);
    let mut line = Vec::new();
    loop {
        line.clear();
        let mut part = (&mut lines).take(LONGEST_LINE);
        if part.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if let Some((name, sha256)) = str::from_utf8(&line).ok().and_then(parsed) {
            take(&name, sha256);
        }
    }
}

/// An old release of paperless-ngx has MD5 in its manifest. That proves nothing here.
pub fn is_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|sign| matches!(sign, b'0'..=b'9' | b'a'..=b'f'))
}

fn parsed(line: &str) -> Option<(String, &str)> {
    let line = line.strip_suffix('\n')?;
    let (is_escaped, line) = match line.strip_prefix('\\') {
        Some(line) => (true, line),
        None => (false, line),
    };
    let (sha256, name) = line.split_once("  ")?;
    if !is_sha256(sha256) {
        return None;
    }
    if !is_escaped {
        return Some((name.into(), sha256));
    }
    let mut plain = String::new();
    let mut signs = name.chars();
    while let Some(sign) = signs.next() {
        plain.push(match sign {
            '\\' => match signs.next()? {
                'n' => '\n',
                'r' => '\r',
                '\\' => '\\',
                _ => return None,
            },
            sign => sign,
        });
    }
    Some((plain, sha256))
}

/// Whether the rest of a file has only zeros.
fn is_zero(file: &mut File) -> io::Result<bool> {
    let mut signs = BufReader::new(file);
    loop {
        let part = signs.fill_buf()?;
        let length = part.len();
        if length == 0 {
            return Ok(true);
        }
        if part.iter().any(|sign| *sign != 0) {
            return Ok(false);
        }
        signs.consume(length);
    }
}

/// The notes of all exports since the last complete one.
#[derive(Debug)]
pub(super) struct Placed {
    path: PathBuf,
    /// The first note opens it.
    file: Mutex<Option<File>>,
}

impl Placed {
    /// Refuses a file that is not from an export.
    pub fn new(path: PathBuf) -> Result<Self, Error> {
        let placed = Self {
            path,
            file: Mutex::default(),
        };
        placed.open()?;
        Ok(placed)
    }

    /// The second value says whether the first line is cut, so that no note is there.
    fn open(&self) -> Result<Option<(File, bool)>, Error> {
        let failed = |error| Error::at(&self.path, error);
        let foreign = || Error::NotAnExportMark {
            path: self.path.clone(),
            is_needed: false,
        };
        match fs::symlink_metadata(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            there if !there.as_ref().map_err(|_| foreign())?.is_file() => return Err(foreign()),
            _ => {}
        }
        let mut options = OpenOptions::new();
        options.read(true).append(true);
        options.custom_flags(OFlags::NOFOLLOW.bits().cast_signed());
        let mut file = options.open(&self.path).map_err(failed)?;
        let mut head = Vec::new();
        let read = (&mut file).take(HEAD.len() as u64).read_to_end(&mut head);
        read.map_err(failed)?;
        // A full disk or a kill can have cut the first line. After a loss of power, some disks
        // have zeros in the place of what was not written.
        let is_cut = head.len() < HEAD.len() && HEAD.as_bytes().starts_with(&head)
            || head.iter().all(|sign| *sign == 0) && is_zero(&mut file).map_err(failed)?;
        let is_own = is_cut || head == HEAD.as_bytes();
        match is_own && file.metadata().map_err(failed)?.nlink() <= 1 {
            true => Ok(Some((file, is_cut))),
            false => Err(foreign()),
        }
    }

    /// Writes lines before their files get their names.
    pub fn note(&self, lines: &str) -> Result<(), Error> {
        if lines.is_empty() {
            return Ok(());
        }
        let failed = |error| Error::at(&self.path, error);
        let mut own = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        let file = match &mut *own {
            Some(file) => file,
            none => none.insert(self.begin()?),
        };
        file.write_all(lines.as_bytes()).map_err(failed)
    }

    fn begin(&self) -> Result<File, Error> {
        let failed = |error| Error::at(&self.path, error);
        let Some((mut file, is_cut)) = self.open()? else {
            let mut options = OpenOptions::new();
            options.append(true).create_new(true).mode(FILE_MODE);
            let mut file = options.open(&self.path).map_err(failed)?;
            file.write_all(HEAD.as_bytes()).map_err(failed)?;
            return Ok(file);
        };
        if is_cut {
            file.set_len(0).map_err(failed)?;
            file.write_all(HEAD.as_bytes()).map_err(failed)?;
            return Ok(file);
        }
        // A full disk can have cut the last line. The next one must not become a part of it.
        file.seek(SeekFrom::End(-1)).map_err(failed)?;
        let mut last = [0];
        file.read_exact(&mut last).map_err(failed)?;
        if last != *b"\n" {
            file.write_all(b"\n").map_err(failed)?;
        }
        Ok(file)
    }

    /// Whether an export has written notes that none has forgotten.
    pub fn is_there(&self) -> bool {
        !matches!(self.open(), Ok(None))
    }

    pub fn each(&self, take: &mut dyn FnMut(&str, &str)) -> Result<(), Error> {
        match self.open()? {
            Some((file, _)) => {
                each_written(file, take).map_err(|error| Error::at(&self.path, error))
            }
            None => Ok(()),
        }
    }

    /// The list of a complete export has the files now.
    pub fn forget(&self) {
        *self.file.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if matches!(self.open(), Ok(Some(_))) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(placed: &Placed) -> Vec<String> {
        let mut names = Vec::new();
        placed
            .each(&mut |name, _| names.push(name.to_owned()))
            .unwrap();
        names
    }

    #[test]
    fn a_line_gives_its_name_back() {
        let sha256 = "0123456789abcdef".repeat(4);
        for name in [
            "Rent.pdf",
            "2024/Acme  Inc./Rent.pdf",
            "a\\nb\n\r\\.pdf",
            " Rent ",
        ] {
            let line = written_line(name, &sha256);
            assert_eq!(line.matches('\n').count(), 1);
            assert_eq!(parsed(&line), Some((name.into(), sha256.as_str())));
        }
        for wrong in [
            format!("{sha256}  Rent.pdf"),
            format!("{}  Rent.pdf\n", &sha256[1..]),
            format!("{}  Rent.pdf\n", sha256.to_uppercase()),
            format!("\\{sha256}  Rent\\x.pdf\n"),
            "Rent.pdf\n".into(),
        ] {
            assert_eq!(parsed(&wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_notes_of_several_runs_stay_until_one_is_complete() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("placed");
        let sha256 = "0".repeat(64);
        let begin = || Placed::new(path.clone()).unwrap();
        begin().note(&written_line("a.pdf", &sha256)).unwrap();
        // The disk was full.
        begin().note(&sha256[..20]).unwrap();
        let last = begin();
        last.note(&written_line("b.pdf", &sha256)).unwrap();
        last.note(&written_line("c.pdf", &sha256)).unwrap();
        assert_eq!(all(&last), ["a.pdf", "b.pdf", "c.pdf"]);
        last.forget();
        assert!(!path.exists());
        assert!(all(&begin()).is_empty());
    }

    /// Otherwise one full disk would stop each later backup.
    #[test]
    fn a_cut_first_line_does_not_stop_the_next_export() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("placed");
        let zeros = "\0".repeat(4096);
        for text in [
            &HEAD[..0],
            &HEAD[..1],
            &HEAD[..20],
            &HEAD[..HEAD.len() - 1],
            &zeros,
        ] {
            fs::write(&path, text).unwrap();
            let placed = Placed::new(path.clone()).unwrap();
            assert!(all(&placed).is_empty());
            placed
                .note(&written_line("a.pdf", &"0".repeat(64)))
                .unwrap();
            assert_eq!(all(&placed), ["a.pdf"], "{}", text.len());
            placed.forget();
            assert!(!path.exists());
        }
    }

    #[test]
    fn a_file_of_somebody_else_is_no_note() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("placed");
        let other = folder.path().join("other");
        let begin = || Placed::new(path.clone());
        let lines = format!("{HEAD}{}", written_line("photo.jpg", &"0".repeat(64)));
        fs::write(&other, &lines).unwrap();
        let after_zeros = format!("{}my notes", "\0".repeat(200));
        for text in [
            "my notes",
            "# Files of my own\n",
            &lines[HEAD.len()..],
            &after_zeros,
        ] {
            fs::write(&path, text).unwrap();
            assert!(
                matches!(begin(), Err(Error::NotAnExportMark { .. })),
                "{text}"
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&other, &path).unwrap();
        assert!(matches!(begin(), Err(Error::NotAnExportMark { .. })));
        fs::remove_file(&path).unwrap();
        fs::hard_link(&other, &path).unwrap();
        assert!(matches!(begin(), Err(Error::NotAnExportMark { .. })));
        assert_eq!(fs::read_to_string(&other).unwrap(), lines);
    }
}
