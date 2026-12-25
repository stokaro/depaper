//! What an office file says about itself. The keys are the names that clients
//! of the API know.

use std::path::Path;

use craft_cfb::CompoundFile;
use encoding_rs::Encoding;
use jiff::Timestamp;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use super::package::Package;
use super::rich_text;
use super::source::letter;
use crate::Property;

/// These parts have some hundred bytes, and nobody needs a longer one.
const LONGEST_PART: u64 = 1 << 20;

/// The file decides how many properties it has and how long they are.
const MOST: usize = 200;
const LONGEST_VALUE: usize = 10_000;

pub const CREATED: &str = "dcterms:created";
pub const MODIFIED: &str = "dcterms:modified";
pub const PAGES: [&str; 2] = ["meta:page-count", "xmpTPg:NPages"];

/// The properties of a file in one of the formats of `Kind`. The list is empty
/// if there are none, or if they are damaged.
pub fn read(file: &Path) -> Vec<Property> {
    let mut list = List::default();
    if let Some(package) = Package::open(file) {
        of_package(&package, &mut list);
    } else if let Ok(content) = std::fs::read(file) {
        of_file(&content, &mut list);
    }
    list.finished()
}

fn of_file(content: &[u8], list: &mut List) {
    if craft_rtf::is_rtf(content) {
        for (key, value) in rich_text::read(content).properties {
            list.add(key, &value);
        }
    } else if let Ok(compound) = CompoundFile::open(content) {
        for (stream, keys) in [
            ("\u{5}SummaryInformation", &SUMMARY[..]),
            ("\u{5}DocumentSummaryInformation", &DOCUMENT_SUMMARY[..]),
        ] {
            let content = compound.read_path(stream).unwrap_or_default();
            of_stream(&content, keys, list);
        }
    }
}

/// The properties in the order of the file. Two values with one key are one text.
#[derive(Default)]
struct List(Vec<Property>);

impl List {
    fn add(&mut self, key: &str, value: &str) {
        let value = value.trim();
        if value.is_empty() {
            return;
        }
        if let Some(known) = self.0.iter_mut().find(|property| property.key == key) {
            known.value.push(' ');
            known.value += value;
            cut(&mut known.value);
        } else if self.0.len() < MOST {
            let mut value = value.to_owned();
            cut(&mut value);
            self.0.push(Property {
                key: key.into(),
                value,
            });
        }
    }

    fn get(&self, key: &str) -> Option<String> {
        let found = self.0.iter().find(|property| property.key == key);
        found.map(|property| property.value.clone())
    }

    /// Clients find the keywords in the subject too.
    fn finished(mut self) -> Vec<Property> {
        if let Some(keywords) = self.get("meta:keyword") {
            self.add("dc:subject", &keywords);
        }
        self.0
    }
}

fn cut(value: &mut String) {
    value.truncate(value.floor_char_boundary(LONGEST_VALUE));
}

fn of_package(package: &Package, list: &mut List) {
    let names = package.names();
    let is_core = |name: &&String| {
        let name = name.to_ascii_lowercase();
        name.starts_with("docprops/core") || name.ends_with(".psmdcp")
    };
    let core = names.iter().find(is_core).map(String::as_str);
    for name in [core, Some("docProps/app.xml"), Some("meta.xml")] {
        let content = name.and_then(|name| package.read(name, LONGEST_PART));
        if let Some(content) = content {
            of_part(&String::from_utf8_lossy(&content), list);
        }
    }
    // In OpenDocument, the creator is the last author, if there is a first one.
    if let Some(first) = list.get("initial-creator") {
        for property in &mut list.0 {
            if property.key == "dc:creator" {
                property.key = "meta:last-author".into();
            }
        }
        list.add("dc:creator", &first);
        list.0.retain(|property| property.key != "initial-creator");
    }
}

/// Reads the elements that have a value and no parts.
fn of_part(content: &str, list: &mut List) {
    let mut reader = Reader::from_str(content);
    let mut open = String::new();
    let mut value = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(start)) => {
                statistics(&start, list);
                open = start.local_name().as_ref().to_owned();
                value.clear();
            }
            Ok(Event::Empty(empty)) => statistics(&empty, list),
            Ok(Event::Text(text)) => value += &text.xml10_content(),
            Ok(Event::CData(text)) => value += &text.xml10_content(),
            Ok(Event::GeneralRef(name)) => value.extend(letter(&name)),
            Ok(Event::End(_)) => {
                for key in keys_of_element(&open) {
                    list.add(key, &value);
                }
                open.clear();
                value.clear();
            }
            Ok(Event::Eof) | Err(_) => return,
            _ => {}
        }
    }
}

fn keys_of_element(name: &str) -> &'static [&'static str] {
    match name {
        // Dublin Core, in all of these formats.
        "title" => &["dc:title"],
        "creator" => &["dc:creator"],
        "subject" => &["dc:subject"],
        "description" => &["dc:description"],
        "language" => &["dc:language"],
        "created" | "creation-date" => &[CREATED],
        "modified" | "date" => &[MODIFIED],
        "keywords" | "keyword" => &["meta:keyword"],
        "lastModifiedBy" => &["meta:last-author"],
        "lastPrinted" | "print-date" => &["meta:print-date"],
        "category" => &["cp:category"],
        "revision" | "editing-cycles" => &["cp:revision"],
        "Application" => &["extended-properties:Application"],
        "AppVersion" => &["extended-properties:AppVersion"],
        "Company" => &["extended-properties:Company"],
        "Manager" => &["extended-properties:Manager"],
        "Template" => &["extended-properties:Template"],
        "Pages" => &PAGES,
        "Slides" => &["meta:slide-count", "xmpTPg:NPages"],
        "Words" => &["meta:word-count"],
        "Characters" => &["meta:character-count"],
        "Paragraphs" => &["meta:paragraph-count"],
        "generator" => &["generator"],
        "initial-creator" => &["initial-creator"],
        _ => &[],
    }
}

/// OpenDocument has the numbers as attributes of one element.
fn statistics(element: &BytesStart<'_>, list: &mut List) {
    if element.local_name().as_ref() != "document-statistic" {
        return;
    }
    for attribute in element.attributes().flatten() {
        let keys: &[_] = match attribute.key.local_name().as_ref() {
            "page-count" => &PAGES,
            "word-count" => &["meta:word-count"],
            "character-count" => &["meta:character-count"],
            "paragraph-count" => &["meta:paragraph-count"],
            "table-count" => &["meta:table-count"],
            _ => &[],
        };
        for key in keys {
            list.add(key, &attribute.value);
        }
    }
}

/// The numbers of the properties in the two streams of the formats before 2007,
/// as [MS-OLEPS] and [MS-DOC] name them.
const SUMMARY: [(u32, &[&str]); 15] = [
    (2, &["dc:title"]),
    (3, &["dc:subject"]),
    (4, &["dc:creator"]),
    (5, &["meta:keyword"]),
    (6, &["dc:description"]),
    (7, &["extended-properties:Template"]),
    (8, &["meta:last-author"]),
    (9, &["cp:revision"]),
    (11, &["meta:print-date"]),
    (12, &[CREATED]),
    (13, &[MODIFIED]),
    (14, &PAGES),
    (15, &["meta:word-count"]),
    (16, &["meta:character-count"]),
    (18, &["extended-properties:Application"]),
];
const DOCUMENT_SUMMARY: [(u32, &[&str]); 4] = [
    (2, &["cp:category"]),
    (7, &["meta:slide-count", "xmpTPg:NPages"]),
    (14, &["extended-properties:Manager"]),
    (15, &["extended-properties:Company"]),
];

fn of_stream(content: &[u8], keys: &[(u32, &[&str])], list: &mut List) {
    // The first set of a stream has the properties that every program knows.
    const PLACE_OF_FIRST: usize = 44;
    const MOST_ENTRIES: u32 = 1000;
    const CODE_PAGE: u32 = 1;
    let is_valid = content.starts_with(&[0xfe, 0xff]);
    let set = number(content, PLACE_OF_FIRST).filter(|_| is_valid);
    let Some(set) = set.and_then(|at| content.get(at as usize..)) else {
        return;
    };
    let count = number(set, 4).unwrap_or_default().min(MOST_ENTRIES);
    let entries = (0..count as usize).map_while(|index| {
        let (id, at) = (number(set, 8 + index * 8)?, number(set, 12 + index * 8)?);
        Some((id, set.get(at as usize..)?))
    });
    let entries: Vec<(u32, &[u8])> = entries.collect();
    let find = |id| entries.iter().find(|(other, _)| *other == id);
    let page = find(CODE_PAGE).and_then(|(_, value)| value.get(4..6));
    let page = page.map_or(1252, |page| u16::from_le_bytes([page[0], page[1]]));
    for (id, keys) in keys {
        let value = find(*id).and_then(|(_, value)| value_of(value, page));
        if let Some(value) = value {
            keys.iter().for_each(|key| list.add(key, &value));
        }
    }
}

fn number(content: &[u8], at: usize) -> Option<u32> {
    let number = content.get(at..)?.first_chunk()?;
    Some(u32::from_le_bytes(*number))
}

/// A value has its type before it.
fn value_of(content: &[u8], page: u16) -> Option<String> {
    let value = content.get(4..)?;
    match number(content, 0)? {
        // A whole number.
        3 => Some(number(value, 0)?.to_string()),
        30 => {
            let text = value.get(4..)?.get(..number(value, 0)? as usize)?;
            let encoding = encoding_of(page);
            // The end of the text is a zero, and more of them can follow.
            let (text, _) = encoding.decode_without_bom_handling(text);
            Some(text.split('\0').next()?.to_owned())
        }
        31 => {
            let length = (number(value, 0)? as usize).checked_mul(2)?;
            let text = value.get(4..)?.get(..length)?;
            let (text, _) = encoding_rs::UTF_16LE.decode_without_bom_handling(text);
            Some(text.split('\0').next()?.to_owned())
        }
        64 => time(u64::from_le_bytes(*value.first_chunk()?)),
        _ => None,
    }
}

fn encoding_of(page: u16) -> &'static Encoding {
    match page {
        874 | 1250..=1258 => Encoding::for_label(format!("windows-{page}").as_bytes()),
        932 => Some(encoding_rs::SHIFT_JIS),
        936 => Some(encoding_rs::GBK),
        949 => Some(encoding_rs::EUC_KR),
        950 => Some(encoding_rs::BIG5),
        1200 => Some(encoding_rs::UTF_16LE),
        10000 => Some(encoding_rs::MACINTOSH),
        65001 => Some(encoding_rs::UTF_8),
        _ => None,
    }
    .unwrap_or(encoding_rs::WINDOWS_1252)
}

/// The time counts steps of 100 nanoseconds since 1601.
fn time(steps: u64) -> Option<String> {
    const STEPS: u64 = 10_000_000;
    const SECONDS_TO_1970: i64 = 11_644_473_600;
    let seconds = i64::try_from(steps / STEPS).ok()? - SECONDS_TO_1970;
    // A program writes 0 for a time that it does not know.
    let time = Timestamp::from_second(seconds).ok().filter(|_| steps > 0)?;
    Some(time.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(list: List) -> Vec<(String, String)> {
        let list = list.finished().into_iter();
        list.map(|property| (property.key, property.value))
            .collect()
    }

    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        let expected = expected.iter();
        expected
            .map(|(key, value)| ((*key).into(), (*value).into()))
            .collect()
    }

    #[test]
    fn a_part_has_a_value_in_each_element() {
        let mut list = List::default();
        let part = "<?xml version=\"1.0\"?><cp:coreProperties>\n  <dc:title>A &amp; B</dc:title>\
                    <dc:creator/><cp:keywords>one, two</cp:keywords><dc:subject>Boats</dc:subject>\
                    <dcterms:created>2013-12-23T10:15:00Z</dcterms:created><cp:own>x</cp:own>\
                    </cp:coreProperties>";
        of_part(part, &mut list);
        of_part("<Properties><Pages>3</Pages><Words>42</Words>", &mut list);
        let expected = pairs(&[
            ("dc:title", "A & B"),
            ("meta:keyword", "one, two"),
            ("dc:subject", "Boats one, two"),
            (CREATED, "2013-12-23T10:15:00Z"),
            ("meta:page-count", "3"),
            ("xmpTPg:NPages", "3"),
            ("meta:word-count", "42"),
        ]);
        assert_eq!(found(list), expected);
    }

    #[test]
    fn a_letter_of_opendocument_counts_its_words_in_attributes() {
        let mut list = List::default();
        let part = "<office:meta><meta:creation-date>2013-12-23T10:15:00</meta:creation-date>\
                    <meta:document-statistic meta:page-count=\"2\" meta:word-count=\"7\"/>\
                    <meta:keyword>one</meta:keyword><meta:keyword>two</meta:keyword></office:meta>";
        of_part(part, &mut list);
        let expected = pairs(&[
            (CREATED, "2013-12-23T10:15:00"),
            ("meta:page-count", "2"),
            ("xmpTPg:NPages", "2"),
            ("meta:word-count", "7"),
            ("meta:keyword", "one two"),
            ("dc:subject", "one two"),
        ]);
        assert_eq!(found(list), expected);
    }

    /// A stream with one set of properties.
    fn stream(properties: &[(u32, u32, &[u8])]) -> Vec<u8> {
        let mut table = Vec::new();
        let mut values = Vec::new();
        for (id, kind, value) in properties {
            let at = 8 + properties.len() * 8 + values.len();
            table.extend([*id, at as u32].map(u32::to_le_bytes).concat());
            values.extend(kind.to_le_bytes());
            values.extend(*value);
            values.resize(values.len().next_multiple_of(4), 0);
        }
        let mut content = vec![0xfe, 0xff];
        content.resize(44, 0);
        content.extend(48u32.to_le_bytes());
        content.extend([0, properties.len() as u32].map(u32::to_le_bytes).concat());
        [content, table, values].concat()
    }

    #[test]
    fn an_old_file_has_its_properties_in_a_stream() {
        let time = 130_322_673_000_000_000_u64.to_le_bytes();
        let content = stream(&[
            (1, 2, &1251u32.to_le_bytes()),
            // "Дом" in the code page for Cyrillic letters.
            (2, 30, b"\x04\0\0\0\xc4\xee\xec\0"),
            (4, 31, b"\x03\0\0\0A\0b\0\0\0"),
            (12, 64, &time),
            (13, 64, &[0; 8]),
            (14, 3, &3u32.to_le_bytes()),
        ]);
        let mut list = List::default();
        of_stream(&content, &SUMMARY, &mut list);
        let expected = pairs(&[
            ("dc:title", "\u{414}\u{43e}\u{43c}"),
            ("dc:creator", "Ab"),
            (CREATED, "2013-12-23T10:15:00Z"),
            ("meta:page-count", "3"),
            ("xmpTPg:NPages", "3"),
        ]);
        assert_eq!(found(list), expected);
    }

    #[test]
    fn a_damaged_stream_ends_the_list() {
        let whole = stream(&[(2, 30, b"\xff\xff\xff\xff"), (4, 30, b"\x02\0\0\0A\0")]);
        for length in 0..whole.len() {
            of_stream(&whole[..length], &SUMMARY, &mut List::default());
        }
        let mut list = List::default();
        of_stream(&whole, &SUMMARY, &mut list);
        assert_eq!(found(list), pairs(&[("dc:creator", "A")]));
    }

    #[test]
    fn nobody_gets_an_endless_list() {
        let mut list = List::default();
        for number in 0..2 * MOST {
            list.add(&format!("key {number}"), "a");
        }
        list.add("key 0", &"\u{e4}".repeat(LONGEST_VALUE));
        let list = found(list);
        assert_eq!(list.len(), MOST);
        assert!(list[0].1.len() <= LONGEST_VALUE);
    }
}
