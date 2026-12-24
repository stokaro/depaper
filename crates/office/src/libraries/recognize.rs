//! Says what an office file is, by the parts in it.

use std::fs::File;
use std::path::Path;

use craft_cfb::{CompoundFile, EntryKind};

use super::package::Package;
use crate::Recognized;

const WORD: &str = "application/msword";
const EXCEL: &str = "application/vnd.ms-excel";
const POWERPOINT: &str = "application/vnd.ms-powerpoint";
const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const PPTX: &str = "application/vnd.openxmlformats-officedocument.presentationml.presentation";
const PPSX: &str = "application/vnd.openxmlformats-officedocument.presentationml.slideshow";

/// The types that a file of OpenDocument has in its part `mimetype`.
const OPEN_DOCUMENT: [&str; 4] = [
    "application/vnd.oasis.opendocument.graphics",
    "application/vnd.oasis.opendocument.presentation",
    "application/vnd.oasis.opendocument.spreadsheet",
    "application/vnd.oasis.opendocument.text",
];

/// The list of the types in a package needs a few thousand bytes, and a large
/// table with a part for each sheet some more.
const LONGEST_LIST: u64 = 8 << 20;

pub fn recognize(file: &Path) -> Option<Recognized> {
    let mut content = File::open(file).ok()?;
    let mut start = [0; craft_cfb::SIGNATURE.len()];
    std::io::Read::read_exact(&mut content, &mut start).ok()?;
    if craft_cfb::sniff(&start) {
        return compound(content);
    }
    if is_oldest_table(&start) {
        return Some(Recognized::Type(EXCEL.into()));
    }
    Some(Recognized::Type(package(file)?.into()))
}

/// Excel 2 to 4 wrote a table without a container. It begins with the record for
/// the start of a sheet: its number with the version, and its length.
fn is_oldest_table(start: &[u8]) -> bool {
    let [9, version, length, 0, ..] = start else {
        return false;
    };
    matches!((version, length), (0, 4) | (2 | 4, 6))
}

/// The format of Office 97. Files with a password from later versions have it
/// too, and then nobody can say what is inside.
fn compound(content: File) -> Option<Recognized> {
    let file = CompoundFile::open_reader(content, craft_cfb::Limits::default()).ok()?;
    let children = file.root().children.iter();
    let names: Vec<_> = children
        .filter_map(|id| file.entry(*id))
        .filter(|entry| entry.kind == EntryKind::Stream)
        .map(|entry| entry.name.as_str())
        .collect();
    let has = |name: &str| names.iter().any(|other| other.eq_ignore_ascii_case(name));
    if has("EncryptedPackage") {
        return Some(Recognized::NeedsPassword);
    }
    // The second names are those of versions before 97. The converter refuses
    // these files with a reason of their own.
    let types = [
        (WORD, &["WordDocument"][..]),
        (EXCEL, &["Workbook", "Book"]),
        (POWERPOINT, &["PowerPoint Document", "PP40"]),
    ];
    let found = types
        .into_iter()
        .find(|(_, streams)| streams.iter().any(|name| has(name)));
    found.map(|(media_type, _)| Recognized::Type(media_type.into()))
}

fn package(file: &Path) -> Option<&'static str> {
    let package = Package::open(file)?;
    if let Some(list) = package.read("[Content_Types].xml", LONGEST_LIST) {
        return main_part(&String::from_utf8_lossy(&list));
    }
    let own = package.read("mimetype", LONGEST_LIST)?;
    let own = String::from_utf8_lossy(&own);
    let known = OPEN_DOCUMENT.into_iter();
    known
        .into_iter()
        .find(|media_type| own.trim() == *media_type)
}

/// A package names the type of each part. Only the main one has a type with this
/// end. Templates and files with macros have other words before it, and `file`
/// gives them the type of the usual file too.
fn main_part(list: &str) -> Option<&'static str> {
    let types = [
        (DOCX, "wordprocessingml.document.main+xml"),
        (DOCX, "wordprocessingml.template.main+xml"),
        (DOCX, "ms-word.document.macroEnabled.main+xml"),
        (DOCX, "ms-word.template.macroEnabledTemplate.main+xml"),
        (XLSX, "spreadsheetml.sheet.main+xml"),
        (XLSX, "spreadsheetml.template.main+xml"),
        (XLSX, "ms-excel.sheet.macroEnabled.main+xml"),
        (XLSX, "ms-excel.template.macroEnabled.main+xml"),
        (PPTX, "presentationml.presentation.main+xml"),
        (PPTX, "presentationml.template.main+xml"),
        (PPTX, "ms-powerpoint.presentation.macroEnabled.main+xml"),
        (PPSX, "presentationml.slideshow.main+xml"),
        (PPSX, "ms-powerpoint.slideshow.macroEnabled.main+xml"),
    ];
    let found = types.into_iter().find(|(_, name)| list.contains(name));
    found.map(|(media_type, _)| media_type)
}
