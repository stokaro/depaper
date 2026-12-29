//! Changes of the pages of PDF files: turn them, choose them, join files, and
//! take a password away. qpdf does the work, and keeps everything else that it
//! can keep.
//!
//! No child process of Depaper stands in between, as for all other work with
//! documents. Its task would be a file, and a password must not be in one. qpdf
//! has the same limits here, and Depaper reads only two short lists that it
//! writes.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::child::{Ended, Stop};
use crate::error::{Error, FileError, Result};
use crate::folder::{ArchiveFile, PrivateFolder};
use crate::job::qpdf::{SHOW_PAGES, check_access, check_whole, shown_pages, warnings};
use crate::processing::{Processing, QPDF, cannot_read, copy_for_qpdf};

const RESULT: &str = "result.pdf";
/// qpdf reads the password from its standard input.
const PASSWORD: &str = "--password-file=-";
/// The standard passwords of PDF files have at most 127 bytes.
const LONGEST_PASSWORD: usize = 1 << 10;

/// A page for a new file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageChoice {
    /// Counted from 1.
    pub page: u32,
    /// How far the page turns to the right, in degrees and a multiple of 90. It
    /// counts from how the page looks now.
    pub turn: i32,
}

/// Several files in one.
#[derive(Debug)]
pub struct Merged {
    /// Nothing if no file could be used.
    pub file: Option<ArchiveFile>,
    /// The files that are not in the result, by their place in the list.
    pub left_out: Vec<(usize, FileError)>,
    /// The files whose pages are in the result, but not their bookmarks. A PDF
    /// has one list of bookmarks, and qpdf cannot join two of them.
    pub without_bookmarks: Vec<usize>,
}

/// What qpdf says about the parts of a file beside its pages.
#[derive(Deserialize)]
struct Parts {
    #[serde(default)]
    outlines: Vec<IgnoredAny>,
    #[serde(default)]
    attachments: BTreeMap<String, IgnoredAny>,
}

/// One call after the other, in one folder and with one time limit.
struct Calls<'a> {
    processing: &'a Processing,
    folder: PrivateFolder,
    /// The stored files that qpdf may read.
    files: RefCell<Vec<PathBuf>>,
    end: Instant,
    stop: &'a Stop,
}

impl Calls<'_> {
    /// The path of a stored file for a program that has another working
    /// directory, or of a copy if this program may not open the file. It says
    /// early that the file is not there.
    fn input(&self, file: &Path, index: usize) -> Result<PathBuf> {
        std::fs::File::open(file).map_err(|error| cannot_read(&error))?;
        let file = std::path::absolute(file)?;
        self.files.borrow_mut().push(file.clone());
        let question = vec!["--is-encrypted".into(), file.clone().into()];
        if check_access(&self.run(question, Vec::new())?.messages).is_ok() {
            return Ok(file);
        }
        copy_for_qpdf(&file, self.folder.path(), index)
    }

    fn run(&self, arguments: Vec<OsString>, input: Vec<u8>) -> Result<Ended> {
        let program = &self.processing.programs.qpdf;
        let folder = self.folder.path();
        let read = self.files.borrow();
        self.processing.run(
            QPDF, program, arguments, input, &read, folder, self.end, 1, self.stop,
        )
    }

    /// Writes the result. What qpdf had to repair goes to the log.
    ///
    /// The old files can go to the trash after this. So the end of qpdf is not
    /// enough: the new file must be complete, with this number of pages.
    fn write(
        &self,
        file: &Path,
        mut arguments: Vec<OsString>,
        input: Vec<u8>,
        pages: usize,
    ) -> Result<()> {
        arguments.push(RESULT.into());
        let ended = self.run(arguments, input)?;
        for warning in self.warnings(&ended, file)? {
            tracing::warn!("qpdf repaired a file before a change of its pages: {warning}");
        }
        let folder = self.folder.path();
        let result = folder.join(RESULT);
        check_whole(&result, folder)?;
        match self.page_count(&result, Vec::new()) {
            Ok(found) if found == pages => Ok(()),
            // The file is not the one of the user.
            Err(Error::File(_)) => Err(Error::incomplete(QPDF, folder)),
            Err(error) => Err(error),
            Ok(found) => Err(Error::answer(
                QPDF,
                format!("the new file has {found} pages in place of {pages}"),
            )),
        }
    }

    /// `input` is empty, or the password of the file.
    fn page_count(&self, file: &Path, input: Vec<u8>) -> Result<usize> {
        let password = (!input.is_empty()).then(|| PASSWORD.into());
        let question = [SHOW_PAGES.into(), file.into()];
        let ended = self.run(password.into_iter().chain(question).collect(), input)?;
        self.warnings(&ended, file)?;
        Ok(shown_pages(&ended))
    }

    fn warnings(&self, ended: &Ended, file: &Path) -> Result<Vec<String>> {
        let warnings = warnings(ended, &file.to_string_lossy());
        warnings.map_err(|error| error.unless_full(self.folder.path()))
    }

    fn finish(self) -> ArchiveFile {
        ArchiveFile::new(self.folder, RESULT)
    }

    fn parts(&self, file: &Path) -> Result<Parts> {
        let keys = ["--json", "--json-key=outlines", "--json-key=attachments"];
        let arguments = keys.map(Into::into).into_iter();
        let arguments = arguments.chain([file.into()]).collect();
        let ended = self.run(arguments, Vec::new())?;
        self.warnings(&ended, file)?;
        serde_json::from_slice(&ended.output).map_err(|error| Error::answer(QPDF, error))
    }
}

impl Processing {
    /// Turns all pages of a PDF to the right. `degrees` is a multiple of 90.
    pub fn turn_pages(&self, file: &Path, degrees: i32, stop: &Stop) -> Result<ArchiveFile> {
        let _place = self.place(stop)?;
        let calls = self.calls(self.usual_end(), stop)?;
        let file = calls.input(file, 0)?;
        let turn = turn(degrees).map(|turn| format!("--rotate=+{turn}").into());
        let arguments = turn.into_iter().chain([file.clone().into()]).collect();
        let pages = calls.page_count(&file, Vec::new())?;
        calls.write(&file, arguments, Vec::new(), pages)?;
        Ok(calls.finish())
    }

    /// Makes a file of these pages in this order. A page can be there several
    /// times, or not at all.
    pub fn choose_pages(
        &self,
        file: &Path,
        pages: &[PageChoice],
        stop: &Stop,
    ) -> Result<ArchiveFile> {
        let _place = self.place(stop)?;
        let calls = self.calls(self.usual_end(), stop)?;
        let file = calls.input(file, 0)?;
        let chosen: Vec<_> = pages.iter().map(|choice| choice.page.to_string()).collect();
        let mut lines = vec![
            "--pages".to_owned(),
            ".".into(),
            chosen.join(","),
            "--".into(),
        ];
        // These numbers count the pages of the result.
        let mut turns: BTreeMap<u16, Vec<String>> = BTreeMap::new();
        for (index, choice) in pages.iter().enumerate() {
            if let Some(turn) = turn(choice.turn) {
                turns.entry(turn).or_default().push((index + 1).to_string());
            }
        }
        lines.extend(
            turns
                .into_iter()
                .map(|(turn, pages)| format!("--rotate=+{turn}:{}", pages.join(","))),
        );
        // The list can be too long for a command line. A file would need a name
        // that every security profile allows.
        let arguments = vec![file.clone().into(), "@-".into()];
        calls.write(&file, arguments, lines.join("\n").into(), pages.len())?;
        Ok(calls.finish())
    }

    /// Alternate fronts with the backs in reverse order. A shorter second
    /// stack leaves the remaining fronts at the end. The two source PDFs
    /// keep their own attachments and other document properties.
    pub fn collate(&self, fronts: &Path, backs: &Path, stop: &Stop) -> Result<ArchiveFile> {
        let _place = self.place(stop)?;
        let calls = self.calls(self.usual_end(), stop)?;
        let first = calls.input(fronts, 0)?;
        let second = calls.input(backs, 1)?;
        let fronts = calls.page_count(&first, Vec::new())?;
        let backs = calls.page_count(&second, Vec::new())?;
        if fronts == 0 || backs == 0 {
            return Err(FileError::NoPagesLeft.into());
        }
        if backs > fronts {
            return Err(FileError::ExtraBackPages { fronts, backs }.into());
        }
        let arguments = vec![
            "--collate".into(),
            "--empty".into(),
            "--pages".into(),
            first.clone().into(),
            "1-z".into(),
            second.into(),
            "z-1".into(),
            "--".into(),
        ];
        calls.write(&first, arguments, Vec::new(), fronts + backs)?;
        Ok(calls.finish())
    }

    /// A scan can send different parts to different readers. Build a new
    /// PDF so document-wide attachments stay only with the original.
    pub fn scan_range(
        &self,
        file: &Path,
        first: u32,
        last: u32,
        stop: &Stop,
    ) -> Result<ArchiveFile> {
        let _place = self.place(stop)?;
        let calls = self.calls(self.usual_end(), stop)?;
        let file = calls.input(file, 0)?;
        if first == 0 || last < first || last as usize > calls.page_count(&file, Vec::new())? {
            return Err(FileError::NoSuchPage {
                page: last as usize,
            }
            .into());
        }
        let arguments = vec![
            "--empty".into(),
            "--pages".into(),
            file.clone().into(),
            format!("{first}-{last}").into(),
            "--".into(),
        ];
        calls.write(&file, arguments, Vec::new(), (last - first + 1) as usize)?;
        Ok(calls.finish())
    }

    /// Extracts one inclusive range. Check the actual file before passing the
    /// range to qpdf. A large number in a request never expands into a list.
    pub fn page_range(
        &self,
        file: &Path,
        first: u32,
        last: u32,
        stop: &Stop,
    ) -> Result<ArchiveFile> {
        self.copy_ranges(file, stop, |count| {
            let (first, last) = (first as usize, last as usize);
            if first == 0 || last < first || last > count {
                return Err(FileError::NoSuchPage { page: last });
            }
            Ok((format!("{first}-{last}"), last - first + 1))
        })
    }

    /// Makes a new PDF with all pages except the given ones. Counting from
    /// the file also works for an import with no stored page count.
    pub fn without_pages(&self, file: &Path, pages: &[u32], stop: &Stop) -> Result<ArchiveFile> {
        self.copy_ranges(file, stop, |count| {
            let mut omitted = pages.to_vec();
            omitted.sort_unstable();
            omitted.dedup();
            let mut ranges = Vec::new();
            let mut first = 1;
            for &page in &omitted {
                let page = page as usize;
                if page == 0 || page > count {
                    return Err(FileError::NoSuchPage { page });
                }
                if first < page {
                    ranges.push(format!("{first}-{}", page - 1));
                }
                first = page + 1;
            }
            if first <= count {
                ranges.push(format!("{first}-{count}"));
            }
            if ranges.is_empty() {
                return Err(FileError::NoPagesLeft);
            }
            Ok((ranges.join(","), count - omitted.len()))
        })
    }

    fn copy_ranges(
        &self,
        file: &Path,
        stop: &Stop,
        select: impl FnOnce(usize) -> std::result::Result<(String, usize), FileError>,
    ) -> Result<ArchiveFile> {
        let _place = self.place(stop)?;
        let calls = self.calls(self.usual_end(), stop)?;
        let file = calls.input(file, 0)?;
        let (ranges, count) = select(calls.page_count(&file, Vec::new())?)?;
        let arguments = vec![file.clone().into(), "@-".into()];
        let input = format!("--pages\n.\n{ranges}\n--");
        calls.write(&file, arguments, input.into(), count)?;
        Ok(calls.finish())
    }

    /// Writes a PDF without its password. The result is nothing for a file that
    /// has none. Somebody waits for this answer.
    ///
    /// # Errors
    ///
    /// [`FileError::WrongPassword`]
    pub fn without_password(
        &self,
        file: &Path,
        password: &str,
        stop: &Stop,
    ) -> Result<Option<ArchiveFile>> {
        let _place = self.short_place(stop)?;
        let calls = self.calls(self.short_end(), stop)?;
        let file = calls.input(file, 0)?;
        let question = vec!["--is-encrypted".into(), file.clone().into()];
        if calls.run(question, Vec::new())?.code == 2 {
            // The code is the same for a file that is no PDF.
            calls.parts(&file)?;
            return Ok(None);
        }
        // qpdf reads one line.
        if password.len() > LONGEST_PASSWORD || password.contains(['\n', '\r', '\0']) {
            return Err(FileError::WrongPassword.into());
        }
        let arguments = [PASSWORD, "--decrypt"].map(Into::into).into_iter();
        let arguments = arguments.chain([file.clone().into()]).collect();
        let pages = calls.page_count(&file, password.into());
        let written = pages.and_then(|pages| calls.write(&file, arguments, password.into(), pages));
        written.map_err(|error| match error {
            Error::File(FileError::NeedsPassword) => FileError::WrongPassword.into(),
            error => error,
        })?;
        Ok(Some(calls.finish()))
    }

    /// Joins the pages of several PDF files, with their form fields and attached
    /// files. The bookmarks come from the first file that has some.
    ///
    /// A file that cannot be read is left out, and the result names it.
    pub fn merge(&self, files: &[PathBuf], stop: &Stop) -> Result<Merged> {
        let _place = self.place(stop)?;
        let calls = self.calls(self.usual_end(), stop)?;
        let mut left_out = Vec::new();
        let mut used = Vec::new();
        let mut pages = 0;
        for (index, file) in files.iter().enumerate() {
            let file = calls.input(file, index)?;
            let count = calls.page_count(&file, Vec::new());
            match count.and_then(|count| Ok((count, calls.parts(&file)?))) {
                Ok((count, parts)) => {
                    pages += count;
                    used.push((index, file, parts));
                }
                Err(Error::File(error)) => left_out.push((index, error)),
                Err(error) => return Err(error),
            }
        }
        let has_bookmarks = |(_, _, parts): &&(usize, PathBuf, Parts)| !parts.outlines.is_empty();
        let main = used.iter().find(has_bookmarks).or(used.first());
        let Some((main, first, main_parts)) = main else {
            return Ok(Merged {
                file: None,
                left_out,
                without_bookmarks: Vec::new(),
            });
        };
        let without_bookmarks = used.iter().filter(has_bookmarks);
        let without_bookmarks = without_bookmarks.map(|(index, ..)| *index);
        let without_bookmarks = without_bookmarks.filter(|index| index != main).collect();

        let mut arguments: Vec<OsString> = vec![first.into(), "--pages".into()];
        for (_, file, _) in &used {
            arguments.extend([file.into(), "1-z".into()]);
        }
        arguments.push("--".into());
        let mut names: HashSet<_> = main_parts.attachments.keys().cloned().collect();
        for (index, file, parts) in &used {
            if index == main || parts.attachments.is_empty() {
                continue;
            }
            // The name in the list, which nobody sees. The attached file keeps its
            // own name.
            let prefixes = (0..).map(|number| match number {
                0 => String::new(),
                number => format!("{number}-"),
            });
            let mut prefixes = prefixes.map(|prefix| {
                let named = parts.attachments.keys();
                let named: Vec<_> = named.map(|name| format!("{prefix}{name}")).collect();
                (prefix, named)
            });
            let free = prefixes.find(|(_, named)| !named.iter().any(|name| names.contains(name)));
            let Some((prefix, named)) = free else {
                unreachable!("there is always another number");
            };
            names.extend(named);
            arguments.extend(["--copy-attachments-from".into(), file.into()]);
            arguments.extend([format!("--prefix={prefix}").into(), "--".into()]);
        }
        calls.write(first, arguments, Vec::new(), pages)?;
        Ok(Merged {
            file: Some(calls.finish()),
            left_out,
            without_bookmarks,
        })
    }

    fn calls<'a>(&'a self, end: Instant, stop: &'a Stop) -> Result<Calls<'a>> {
        Ok(Calls {
            processing: self,
            folder: self.folder()?,
            files: RefCell::default(),
            end,
            stop,
        })
    }
}

/// The same turn with a number that qpdf knows, or nothing if the page stays.
fn turn(degrees: i32) -> Option<u16> {
    let turn = u16::try_from(degrees.rem_euclid(360)).unwrap_or_default();
    (turn != 0).then_some(turn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_has_only_three_values() {
        for (degrees, expected) in [
            (0, None),
            (90, Some(90)),
            (-90, Some(270)),
            (360, None),
            (450, Some(90)),
            (-720, None),
            (-2_147_483_610, Some(270)),
        ] {
            assert_eq!(turn(degrees), expected, "{degrees}");
        }
    }
}
