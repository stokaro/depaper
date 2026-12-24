//! Reads the words of a file without the libraries, to find what they lose.

use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::{BytesRef, BytesStart, Event};

use super::old_slides;
use super::package::Package;
use crate::{Kind, Missing, Names};

/// All parts together. A file with more has no comparison.
const MOST_BYTES: u64 = 256 << 20;

/// WordCraft reads no deeper text boxes, and draws no deeper tables.
const DEEPEST_TEXT_BOX: usize = 4;
const DEEPEST_TABLE: usize = 9;

#[derive(Default)]
pub struct Source {
    pub text: String,
    pub missing: Vec<Missing>,
}

/// Nothing for a format that is no package of XML files, for a table, and for a
/// file whose parts are damaged or too large.
pub fn read(file: &Path, kind: Kind) -> Option<Source> {
    let has_words = match kind {
        Kind::Docx => is_part_of_text,
        Kind::Pptx => is_part_of_slides,
        Kind::Odt => |name: &str| name == "content.xml",
        Kind::Ppt => {
            let text = old_slides::words(&std::fs::read(file).ok()?)?;
            let missing = Vec::new();
            return Some(Source { text, missing });
        }
        _ => return None,
    };
    let package = Package::open(file)?;
    let mut left = MOST_BYTES;
    let mut words = Words::new(kind);
    for name in package.names() {
        if !has_words(&name) {
            continue;
        }
        let content = package.read(&name, left)?;
        left -= content.len() as u64;
        words.read(&content)?;
    }
    let mut missing = Vec::new();
    let mut not_drawn = Names::default();
    for object in std::mem::take(&mut words.objects) {
        let content = package.read(&format!("{object}/content.xml"), left);
        let content = content.unwrap_or_default();
        left -= content.len() as u64;
        let has = |name: &str| {
            content
                .windows(name.len())
                .any(|part| part == name.as_bytes())
        };
        // WordCraft draws formulas and charts itself, and for all others it has
        // only their picture. LibreOffice writes it in a format of its own.
        if has("<math") || has("<office:chart") || has_usual_picture(&package, &object) {
            continue;
        }
        not_drawn.count += 1;
        not_drawn.names.push(object);
        words.text.push('\n');
        // The object is lost in any case, and not only its words.
        let _ = words.read(&content);
    }
    if not_drawn.count > 0 {
        missing.push(Missing::Pictures(not_drawn));
    }
    if words.deepest_text_box > DEEPEST_TEXT_BOX {
        missing.push(Missing::DeepTextBoxes);
    }
    if words.deepest_table > DEEPEST_TABLE {
        missing.push(Missing::DeepTables);
    }
    Some(Source {
        text: words.text,
        missing,
    })
}

fn has_usual_picture(package: &Package, object: &str) -> bool {
    let picture = package.read(&format!("ObjectReplacements/{object}"), MOST_BYTES);
    picture.is_some_and(|picture| !picture.is_empty() && !picture.starts_with(b"VCLMTF"))
}

/// Headers and footers are not here: a file can have some that no page uses.
fn is_part_of_text(name: &str) -> bool {
    let parts = ["document", "footnotes", "endnotes", "comments"];
    let is_drawing =
        |name: &str| name.starts_with("diagrams/data") || name.starts_with("charts/chart");
    let name = name
        .strip_prefix("word/")
        .filter(|name| name.ends_with(".xml"));
    name.is_some_and(|name| parts.iter().any(|part| name.starts_with(part)) || is_drawing(name))
}

fn is_part_of_slides(name: &str) -> bool {
    let parts = [
        "slides/slide",
        "notesSlides/notesSlide",
        "comments/",
        "diagrams/data",
        "charts/chart",
    ];
    let name = name
        .strip_prefix("ppt/")
        .filter(|name| name.ends_with(".xml"));
    name.is_some_and(|name| parts.iter().any(|part| name.starts_with(part)))
}

struct Words {
    kind: Kind,
    text: String,
    deepest_text_box: usize,
    deepest_table: usize,
    /// The places of the documents inside of an OpenDocument file.
    objects: Vec<String>,
}

impl Words {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            text: String::new(),
            deepest_text_box: 0,
            deepest_table: 0,
            objects: Vec::new(),
        }
    }

    /// Adds the words of one part. Nothing if it is no XML file.
    fn read(&mut self, content: &[u8]) -> Option<()> {
        let content = std::str::from_utf8(content).ok()?;
        let mut reader = Reader::from_str(content);
        let (mut text_boxes, mut tables, mut inside, mut skipped) = (0_usize, 0_usize, 0_usize, 0);
        loop {
            match reader.read_event().ok()? {
                Event::Start(start) => {
                    let name = start.local_name();
                    let name = name.as_ref();
                    if skipped > 0 || self.is_skipped(name) {
                        skipped += 1;
                        continue;
                    }
                    match name {
                        // These stand inside of a paragraph.
                        "txbxContent" | "text-box" => {
                            text_boxes += 1;
                            self.text.push('\n');
                        }
                        "note" => self.text.push('\n'),
                        "object" | "object-ole" => self.add_object(&start),
                        "tbl" | "table" => tables += 1,
                        _ if self.has_text(name) => inside += 1,
                        _ => {}
                    }
                    self.deepest_text_box = self.deepest_text_box.max(text_boxes);
                    self.deepest_table = self.deepest_table.max(tables);
                }
                Event::End(end) => {
                    if skipped > 0 {
                        skipped -= 1;
                        continue;
                    }
                    let name = end.local_name();
                    match name.as_ref() {
                        "txbxContent" | "text-box" => text_boxes -= 1,
                        "tbl" | "table" => tables -= 1,
                        "p" | "h" | "tc" | "pt" | "note-citation" => self.text.push('\n'),
                        name if self.has_text(name) => {
                            inside -= 1;
                            if name != "t" {
                                self.text.push('\n');
                            }
                        }
                        _ => {}
                    }
                }
                Event::Empty(empty) if skipped == 0 => {
                    let name = empty.local_name();
                    if matches!(name.as_ref(), "object" | "object-ole") {
                        self.add_object(&empty);
                    }
                    if matches!(
                        name.as_ref(),
                        "tab" | "br" | "cr" | "s" | "line-break" | "p"
                    ) {
                        self.text.push(' ');
                    }
                }
                Event::Text(text) if self.is_read(inside, skipped) => {
                    self.text += &text.xml10_content();
                }
                Event::CData(text) if self.is_read(inside, skipped) => {
                    self.text += &text.xml10_content();
                }
                Event::GeneralRef(name) if self.is_read(inside, skipped) => {
                    self.text.extend(letter(&name));
                }
                Event::Eof => return Some(()),
                _ => {}
            }
        }
    }

    fn add_object(&mut self, element: &BytesStart<'_>) {
        let mut attributes = element.attributes().flatten();
        let place = attributes.find(|attribute| attribute.key.local_name().as_ref() == "href");
        if let Some(place) = place.filter(|_| self.kind == Kind::Odt) {
            let place = place.value.trim_start_matches("./").trim_end_matches('/');
            self.objects.push(place.into());
        }
    }

    /// In OpenDocument, everything between the elements is text.
    fn is_read(&self, inside: usize, skipped: usize) -> bool {
        skipped == 0 && (inside > 0 || self.kind == Kind::Odt)
    }

    /// `t` has the text of paragraphs and formulas, `v` the names in a chart,
    /// and `text` the old comments of slides. Deleted text has another name.
    fn has_text(&self, name: &str) -> bool {
        self.kind != Kind::Odt && matches!(name, "t" | "v" | "text")
    }

    /// The numbers of slides and today's date are fields. The others are about
    /// the file, or deleted.
    fn is_skipped(&self, name: &str) -> bool {
        match self.kind {
            Kind::Odt => matches!(
                name,
                "tracked-changes"
                    | "creator"
                    | "date"
                    | "title"
                    | "desc"
                    | "forms"
                    | "scripts"
                    | "automatic-styles"
                    | "font-face-decls"
                    | "binary-data"
            ),
            Kind::Pptx => matches!(name, "fld" | "numCache" | "numLit"),
            _ => matches!(name, "numCache" | "numLit"),
        }
    }
}

pub fn letter(name: &BytesRef<'_>) -> Option<char> {
    if let Ok(Some(letter)) = name.resolve_char_ref() {
        return Some(letter);
    }
    Some(match &*name.xml10_content() {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(kind: Kind, content: &str) -> Words {
        let mut words = Words::new(kind);
        words.read(content.as_bytes()).unwrap();
        words
    }

    #[test]
    fn the_runs_of_a_word_stay_together() {
        let words = read(
            Kind::Docx,
            "<w:p><w:r><w:t>Con</w:t></w:r><w:r><w:t>tract A&amp;B &#8364;</w:t><w:tab/>\
             <w:t>4711</w:t></w:r></w:p><w:p><w:t>End</w:t></w:p>",
        );
        assert_eq!(words.text, "Contract A&B \u{20ac} 4711\nEnd\n");
    }

    #[test]
    fn deleted_text_and_fields_are_no_words() {
        let deleted = "<w:p><w:del><w:r><w:delText>old</w:delText></w:r></w:del>\
                       <w:instrText>PAGE</w:instrText><w:t>new</w:t></w:p>";
        assert_eq!(read(Kind::Docx, deleted).text, "new\n");
        let slide = "<a:p><a:fld><a:rPr/><a:t>7</a:t></a:fld><a:r><a:t>Talk</a:t></a:r></a:p>";
        assert_eq!(read(Kind::Pptx, slide).text, "Talk\n");
        let letter = "<office:text><text:tracked-changes><text:p>old</text:p>\
                      </text:tracked-changes><text:p>new<text:s/>word</text:p></office:text>";
        assert_eq!(read(Kind::Odt, letter).text, "new word\n");
    }

    #[test]
    fn a_note_is_not_a_part_of_the_word_before_it() {
        let letter = "<text:p>word<text:note><text:note-citation>1</text:note-citation>\
                      <text:note-body><text:p>Below</text:p></text:note-body></text:note></text:p>";
        assert_eq!(read(Kind::Odt, letter).text, "word\n1\nBelow\n\n");
    }

    #[test]
    fn a_letter_names_the_documents_inside_of_it() {
        let letter = "<draw:frame><draw:object xlink:href=\"./Object 1\"/><draw:image \
                      xlink:href=\"./ObjectReplacements/Object 1\"/></draw:frame>\
                      <draw:object-ole xlink:href=\"./Object 2/\"></draw:object-ole>";
        assert_eq!(read(Kind::Odt, letter).objects, ["Object 1", "Object 2"]);
    }

    #[test]
    fn the_depth_counts_only_what_is_inside_each_other() {
        let boxes = |count: usize| {
            let (start, end) = ("<w:txbxContent>", "</w:txbxContent>");
            format!("{}<w:t>a</w:t>{}", start.repeat(count), end.repeat(count))
        };
        assert_eq!(read(Kind::Docx, &boxes(5)).deepest_text_box, 5);
        let beside = format!("<w:p>{}{}</w:p>", boxes(3), boxes(2));
        assert_eq!(read(Kind::Docx, &beside).deepest_text_box, 3);
        let tables = format!("{}{}", "<w:tbl>".repeat(10), "</w:tbl>".repeat(10));
        assert_eq!(read(Kind::Docx, &tables).deepest_table, 10);
    }
}
