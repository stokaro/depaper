//! Text for search only. Reuse the current worker, its deadline, memory
//! limit, and private folder for the whole tree. No part supplies a path.
mod package;
mod rich;

use super::{
    Context, Error, FileError, Kind, MOST_TEXT, Missing, Result, Viewer, document, plain, read,
    refused,
};
use crate::plain_text;
use depaper_office::{Directory, Recognized};
use std::io::Write;
use std::path::Path;
use tempfile::NamedTempFile;

const DEPTH: usize = 3;
const FILES: usize = 128;
// The office package reader's usual limits. Charge all embedded objects
// together, including intermediate wrappers and nested uncompressed parts.
const PART: u64 = 64 << 20;
const TOTAL: u64 = 256 << 20;

struct Reader<'a, 'b> {
    viewer: &'a Viewer,
    context: &'a Context<'b>,
    text: &'a mut String,
    missing: &'a mut Vec<Missing>,
    unread: u64,
    left: u64,
    files: usize,
}

fn limit(reason: &str) -> Error {
    FileError::OfficeNotReadable {
        reason: format!("embedded files exceed the {reason} limit"),
    }
    .into()
}

fn charge(left: &mut u64, len: u64) -> Result<()> {
    *left = left.checked_sub(len).ok_or_else(|| limit("total size"))?;
    Ok(())
}

#[cfg(test)]
#[test]
fn the_next_part_must_fit_the_remaining_budget() {
    let mut left = 10;
    charge(&mut left, 7).unwrap();
    assert!(charge(&mut left, 4).is_err());
    charge(&mut left, 3).unwrap();
    assert!(charge(&mut left, 1).is_err());
}

pub(super) fn append(
    viewer: &Viewer,
    context: &Context<'_>,
    input: &Path,
    kind: Kind,
    text: &mut String,
    missing: &mut Vec<Missing>,
) -> Result<()> {
    let mut reader = Reader {
        viewer,
        context,
        text,
        missing,
        unread: 0,
        left: TOTAL,
        files: FILES,
    };
    reader.inside(input, kind, 0)?;
    let unread = reader.unread;
    if unread != 0 {
        if let Some(Missing::InsertedFiles { count }) = missing
            .iter_mut()
            .find(|part| matches!(part, Missing::InsertedFiles { .. }))
        {
            *count += unread;
        } else {
            missing.push(Missing::InsertedFiles { count: unread });
        }
    }
    Ok(())
}

impl Reader<'_, '_> {
    fn inside(&mut self, path: &Path, kind: Kind, depth: usize) -> Result<()> {
        match kind {
            Kind::Docx | Kind::Pptx | Kind::Xlsx => package::scan(self, path, depth),
            Kind::Rtf => rich::scan(self, path, depth),
            _ => Ok(()),
        }
    }

    fn part(&mut self, dir: &Directory, id: usize) -> Result<Option<Vec<u8>>> {
        let most = self.left.min(PART);
        match dir.bytes(id, most) {
            Ok(data) => {
                charge(&mut self.left, data.len() as u64)?;
                Ok(Some(data))
            }
            Err(uturis_base::Error::Limit { .. }) => Err(limit("uncompressed size")),
            Err(uturis_base::Error::Read(error)) => Err(error.into()),
            Err(_) => {
                self.unread += 1;
                Ok(None)
            }
        }
    }

    fn add(&mut self, name: &str, words: &str) -> Result<()> {
        let name = plain(name.rsplit(['/', '\\']).next().unwrap_or_default());
        let next = self.text.len() as u64
            + words.len() as u64
            + name.len() as u64
            + if name.is_empty() { 2 } else { 3 };
        if next > MOST_TEXT {
            return Err(FileError::TextTooLong { limit: MOST_TEXT }.into());
        }
        self.text.push_str("\n\n");
        if !name.is_empty() {
            self.text.push_str(&name);
            self.text.push('\n');
        }
        self.text.push_str(words);
        Ok(())
    }

    fn file(&mut self, name: &str, data: &[u8], depth: usize) -> Result<()> {
        if depth >= DEPTH {
            return Err(limit("nesting depth"));
        }
        self.files = self
            .files
            .checked_sub(1)
            .ok_or_else(|| limit("file count"))?;
        let temp = self.temp(data)?;
        if let Some(dir) = Directory::compound(temp.path()) {
            // A modern package or PDF stored as an OLE stream. A native
            // Word, PowerPoint or Excel file goes to its regular reader.
            for (id, stream, _) in dir.files() {
                if matches!(stream, "Package" | "CONTENTS" | "[1]Ole10Native") {
                    if let Some(data) = self.part(&dir, id)? {
                        if stream == "[1]Ole10Native" {
                            if let Some((label, bytes)) = rich::native_stream(&data) {
                                return self.content(&label, bytes, depth);
                            }
                            self.unread += 1;
                            return Ok(());
                        }
                        return self.content(name, &data, depth);
                    }
                    return Ok(());
                }
            }
        }
        self.read_file(name, temp.path(), data, depth)
    }
    fn temp(&self, data: &[u8]) -> Result<NamedTempFile> {
        let mut file = NamedTempFile::new_in(self.context.folder)?;
        file.write_all(data)?;
        Ok(file)
    }
    fn content(&mut self, name: &str, data: &[u8], depth: usize) -> Result<()> {
        let temp = self.temp(data)?;
        self.read_file(name, temp.path(), data, depth)
    }
    fn office(&mut self, path: &Path, kind: Kind) -> Result<String> {
        let mut book = read(path, kind).map_err(refused)?;
        // Apply the same page comparison and text fallback to the inner
        // file, without ever joining its pages to those of the parent.
        let temp = NamedTempFile::new_in(self.context.folder)?;
        super::write(self.viewer, &book.pdfs, temp.path())?;
        drop(book.pdfs);
        let pages = super::drawn(self.viewer, self.context, temp.path())?;
        let text = super::compare(
            book.text,
            &book.shown,
            book.source.as_deref(),
            &pages,
            &mut book.missing,
        )?;
        for part in super::limited(book.missing) {
            if let Missing::InsertedFiles { count } = part {
                self.unread += count;
            } else {
                self.missing.push(part);
            }
        }
        Ok(text)
    }

    fn read_file(&mut self, name: &str, path: &Path, data: &[u8], depth: usize) -> Result<()> {
        let directory = match Directory::for_objects(path) {
            Ok(dir) => dir,
            Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                self.unread += 1;
                return Ok(());
            }
            Err(error) => return Err(error.into()),
        };
        if let Some(dir) = directory {
            for (_, _, size) in dir.files() {
                charge(
                    &mut self.left,
                    size.ok_or_else(|| limit("known uncompressed size"))?,
                )?;
            }
        }
        let kind = if data.starts_with(br"{\rtf") {
            Some(Kind::Rtf)
        } else if let Some(Recognized::Type(mime)) = depaper_office::recognize(path) {
            Kind::of(&mime)
        } else {
            None
        };
        let result = if let Some(kind) = kind {
            self.office(path, kind)
        } else if data.starts_with(b"%PDF-") {
            document::text_on_paper(self.viewer, self.context, path)
        } else if name.rsplit_once('.').is_some_and(|(_, ext)| {
            ["txt", "text", "csv"]
                .iter()
                .any(|typ| ext.eq_ignore_ascii_case(typ))
        }) && plain_text::is_text(path)?
        {
            plain_text::read(path)
        } else {
            self.unread += 1;
            return Ok(());
        };
        match result {
            Ok(words) => {
                self.add(name, &words)?;
                if let Some(kind) = kind {
                    self.inside(path, kind, depth + 1)?;
                }
            }
            Err(error @ Error::File(FileError::TextTooLong { .. })) => return Err(error),
            Err(Error::File(_)) => self.unread += 1,
            Err(error) => return Err(error),
        }
        Ok(())
    }
}
