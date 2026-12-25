//! Files inside of a Word file that are a part of its text (`w:altChunk`). Word
//! takes them in when it opens the file. WordCraft reads those that are Word
//! files too, and asks for the others.

use std::cell::Cell;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::Event;
use wordcraft_doc::Document;
use wordcraft_docx::AltChunk;
use wordcraft_formats::{html, mht, rtf, txt};

use super::package::Package;

/// WordCraft reads no more of them, and does not say so.
const MOST_FILES: u64 = 256;
/// A larger part has no second look.
const MOST_BYTES: u64 = 256 << 20;

/// Counts the files whose text or pictures are not all in the document.
#[derive(Default)]
pub struct Inserted {
    incomplete: Cell<u64>,
}

impl Inserted {
    pub fn read(&self, file: &AltChunk<'_>) -> Option<Document> {
        let (kind, parameters) = file.content_type.split_once(';').unwrap_or_default();
        let kind = if kind.is_empty() {
            file.content_type
        } else {
            kind
        };
        let kind = kind.trim().to_ascii_lowercase();
        let ending = Path::new(file.part).extension().unwrap_or_default();
        let ending = ending.to_string_lossy().to_ascii_lowercase();
        let is = |kinds: &[&str], endings: &[&str]| {
            kinds.iter().any(|name| kind.contains(name)) || endings.contains(&&*ending)
        };
        let is_complete = Cell::new(true);
        let content = file.bytes;
        let document = if is(
            &["message/", "multipart/", "mimearchive"],
            &["mht", "mhtml"],
        ) || mht::is_mht(content)
        {
            mht::import(content).ok()
        } else if is(&["rtf"], &["rtf"]) || content.starts_with(b"{\\rtf") {
            // It loses the pictures of the file without a word.
            is_complete.set(false);
            rtf::import(content).ok()
        } else if is(&["html"], &["html", "htm", "xhtml"]) {
            let charset = parameters.trim().strip_prefix("charset=");
            let charset = charset.map(|name| name.trim_matches('"'));
            // The picture is not in the page, and Depaper loads nothing.
            let picture = |_: &str| {
                is_complete.set(false);
                None
            };
            html::import_page(&html::decode_as(content, charset), &picture).ok()
        } else if is(&["text/plain"], &["txt"]) {
            Some(txt::import(content))
        } else {
            None
        };
        if document.is_none() || !is_complete.get() {
            self.incomplete.set(self.incomplete.get() + 1);
        }
        document
    }

    /// The same number with the files that WordCraft leaves out without a
    /// question: damaged and missing ones, and those that are too many.
    pub fn incomplete(&self, file: &Path) -> u64 {
        self.incomplete.get() + left_out(file).unwrap_or_default()
    }
}

fn left_out(file: &Path) -> Option<u64> {
    let package = Package::open(file)?;
    // The text has a list of links, and so has each header, footer and note.
    let is_list = |name: &String| name.starts_with("word/_rels/");
    let lists = package.names().into_iter().filter(is_list);
    let lists = lists.filter_map(|name| String::from_utf8(package.read(&name, MOST_BYTES)?).ok());
    let files: Vec<_> = lists.flat_map(|links| inserted(&links)).collect();
    let too_many = (files.len() as u64).saturating_sub(MOST_FILES);
    let is_lost = |file: &&String| {
        let content = package.read(file, MOST_BYTES);
        content.is_none_or(|content| {
            content.starts_with(b"PK\x03\x04") && wordcraft_docx::read(&content).is_err()
        })
    };
    let lost = files.iter().take(MOST_FILES as usize).filter(is_lost);
    Some(lost.count() as u64 + too_many)
}

/// The names of the inserted files in a list of links.
fn inserted(links: &str) -> Vec<String> {
    let mut files = Vec::new();
    let mut reader = Reader::from_str(links);
    while let Ok(event) = reader.read_event() {
        let (Event::Empty(link) | Event::Start(link)) = event else {
            if event == Event::Eof {
                break;
            }
            continue;
        };
        let value = |name: &str| {
            let mut attributes = link.attributes().flatten();
            let found = attributes.find(|it| it.key.local_name().as_ref() == name)?;
            Some(found.value.into_owned())
        };
        if value("Type").is_some_and(|kind| kind.ends_with("/aFChunk"))
            && let Some(target) = value("Target")
        {
            files.push(place(&target));
        }
    }
    files
}

/// Where a part is that a part in the folder `word` names.
fn place(target: &str) -> String {
    let start = (!target.starts_with('/')).then_some("word");
    let mut place = Vec::from_iter(start);
    for step in target.split('/') {
        match step {
            "" | "." => {}
            ".." => _ = place.pop(),
            step => place.push(step),
        }
    }
    place.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_links_names_the_inserted_files() {
        let kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let links = format!(
            "<Relationships><Relationship Id=\"a\" Type=\"{kind}/aFChunk\" Target=\"a.htm\"/>\
             <Relationship Id=\"b\" Type=\"{kind}/image\" Target=\"b.png\"/>\
             <Relationship Id=\"c\" Type=\"{kind}/aFChunk\" Target=\"/other/c.rtf\"/>\
             </Relationships>"
        );
        assert_eq!(inserted(&links), ["word/a.htm", "other/c.rtf"]);
        assert_eq!(place("../a.htm"), "a.htm");
        assert_eq!(place("./sub/../more/a.htm"), "word/more/a.htm");
    }
}
