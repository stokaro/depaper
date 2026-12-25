//! The words of a presentation of PowerPoint 97 to 2003, read without the
//! library, to find what it loses. [MS-PPT] describes the format.
//!
//! The stream of a file is a list of records. A program that saves changes can
//! write the changed slides behind the old ones, so only the list of the current
//! slides says what counts.

use std::collections::HashMap;

use craft_cfb::CompoundFile;

const DOCUMENT: u16 = 0x03e8;
const SLIDE: u16 = 0x03ee;
const NOTES: u16 = 0x03f0;
const SLIDE_OF_LIST: u16 = 0x03f3;
const PLACEHOLDER: u16 = 0x0bc3;
const WIDE_TEXT: u16 = 0x0fa0;
const NARROW_TEXT: u16 = 0x0fa8;
const LIST_OF_SLIDES: u16 = 0x0ff0;
const EDIT: u16 = 0x0ff5;
const PLACES: u16 = 0x1772;
const SHAPE: u16 = 0xf004;

/// Real files have about ten levels.
const DEEPEST: usize = 50;
/// A file is saved many times, and each time can add an edit.
const MOST_EDITS: usize = 10_000;

/// Nothing if the parts of the file do not fit together.
pub fn words(content: &[u8]) -> Option<String> {
    let file = CompoundFile::open(content).ok()?;
    let stream = file.read_path("PowerPoint Document").ok()?;
    let user = file.read_path("Current User").ok()?;
    of_streams(&stream, &user)
}

fn of_streams(stream: &[u8], user: &[u8]) -> Option<String> {
    let mut edit = number(user, 16)?;
    let mut places = HashMap::new();
    let mut document = None;
    for _ in 0..MOST_EDITS {
        let record = Record::at(stream, edit).filter(|record| record.kind == EDIT)?;
        document = document.or(number(record.body, 16));
        let list = Record::at(stream, number(record.body, 12)?)?;
        add_places(list, &mut places);
        edit = number(record.body, 8)?;
        if edit == 0 {
            break;
        }
    }
    // Each record counts once, also if a damaged list names it again.
    let mut find = |id: u32| Record::at(stream, places.remove(&id)?);
    let document = find(document?).filter(|record| record.kind == DOCUMENT)?;
    let mut text = String::new();
    for list in document.parts().filter(|part| part.kind == LIST_OF_SLIDES) {
        // The list with number 1 has the masters.
        if list.instance == 1 {
            continue;
        }
        // A list can have the texts of its slides too.
        add_text(list, 0, &mut text);
        for part in list.parts().filter(|part| part.kind == SLIDE_OF_LIST) {
            let slide = number(part.body, 0).and_then(&mut find);
            if let Some(slide) = slide.filter(|it| [SLIDE, NOTES].contains(&it.kind)) {
                add_text(slide, 0, &mut text);
            }
        }
    }
    Some(text)
}

/// Where the records of the slides begin. The newest list comes first.
fn add_places(list: Record<'_>, places: &mut HashMap<u32, u32>) {
    let mut at = 0;
    while list.kind == PLACES
        && let Some(head) = number(list.body, at)
    {
        let (first, count) = (head & 0xf_ffff, head >> 20);
        for index in 0..count {
            let Some(place) = number(list.body, at + 4 + index as usize * 4) else {
                return;
            };
            places.entry(first + index).or_insert(place);
        }
        at += 4 + count as usize * 4;
    }
}

fn add_text(record: Record<'_>, depth: usize, text: &mut String) {
    if depth > DEEPEST {
        return;
    }
    match record.kind {
        WIDE_TEXT => {
            let units = record.body.as_chunks::<2>().0.iter();
            let units = units.map(|unit| u16::from_le_bytes(*unit));
            text.extend(char::decode_utf16(units).flatten());
            text.push('\n');
        }
        NARROW_TEXT => {
            text.extend(record.body.iter().map(|byte| char::from(*byte)));
            text.push('\n');
        }
        SHAPE if is_about_the_page(record) => {}
        _ => {
            for part in record.parts() {
                add_text(part, depth + 1, text);
            }
        }
    }
}

/// Whether the shape is the place for a date, a number, a header or a footer.
/// The master decides whether a page shows them.
fn is_about_the_page(shape: Record<'_>) -> bool {
    let parts = shape.parts().flat_map(Record::parts);
    let mut kinds = parts.filter(|part| part.kind == PLACEHOLDER);
    let kind = kinds.next().and_then(|part| part.body.get(4).copied());
    matches!(kind, Some(7..=10))
}

fn number(content: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*content.get(at..)?.first_chunk()?))
}

#[derive(Clone, Copy)]
struct Record<'a> {
    kind: u16,
    instance: u16,
    is_container: bool,
    body: &'a [u8],
}

impl<'a> Record<'a> {
    fn at(content: &'a [u8], at: u32) -> Option<Self> {
        Self::first(content.get(at as usize..)?)
    }

    fn first(content: &'a [u8]) -> Option<Self> {
        let (head, rest) = content.split_first_chunk::<8>()?;
        let form = u16::from_le_bytes([head[0], head[1]]);
        Some(Self {
            kind: u16::from_le_bytes([head[2], head[3]]),
            instance: form >> 4,
            is_container: form & 0xf == 0xf,
            body: rest.get(..number(head, 4)? as usize)?,
        })
    }

    /// The records inside of a container.
    fn parts(self) -> impl Iterator<Item = Record<'a>> {
        let mut rest = if self.is_container { self.body } else { &[] };
        std::iter::from_fn(move || {
            let record = Self::first(rest)?;
            rest = &rest[8 + record.body.len()..];
            Some(record)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTAINER: u16 = 0xf;

    fn record(form: u16, kind: u16, body: &[u8]) -> Vec<u8> {
        let mut record = [form.to_le_bytes(), kind.to_le_bytes()].concat();
        record.extend((body.len() as u32).to_le_bytes());
        record.extend(body);
        record
    }

    fn numbers(numbers: &[u32]) -> Vec<u8> {
        numbers.iter().flat_map(|it| it.to_le_bytes()).collect()
    }

    fn text(text: &str) -> Vec<u8> {
        record(0, NARROW_TEXT, text.as_bytes())
    }

    /// A place for a date, a number, a title and so on, with a text.
    fn shape(kind: u8, content: &str) -> Vec<u8> {
        let place = record(0, PLACEHOLDER, &[0, 0, 0, 0, kind, 0, 0, 0]);
        let place = record(CONTAINER, 0xf011, &place);
        let content = record(CONTAINER, 0xf00d, &text(content));
        record(CONTAINER, SHAPE, &[place, content].concat())
    }

    /// Two slides, and then a second save that changes the first of them.
    fn streams() -> (Vec<u8>, Vec<u8>) {
        let mut stream = Vec::new();
        let mut add = |record: Vec<u8>| {
            let place = stream.len() as u32;
            stream.extend(record);
            place
        };
        let list = [
            record(0, SLIDE_OF_LIST, &numbers(&[2, 0])),
            text("Listword"),
            record(0, SLIDE_OF_LIST, &numbers(&[3, 0])),
        ];
        let masters = record(0, SLIDE_OF_LIST, &numbers(&[4, 0]));
        let lists = [
            record(1 << 4 | CONTAINER, LIST_OF_SLIDES, &masters),
            record(CONTAINER, LIST_OF_SLIDES, &list.concat()),
        ];
        let document = add(record(CONTAINER, DOCUMENT, &lists.concat()));
        let old = add(record(CONTAINER, SLIDE, &shape(1, "Oldword")));
        let wide: Vec<u8> = "Größe".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let wide = [record(0, WIDE_TEXT, &wide), shape(8, "Numberword")].concat();
        let second = add(record(CONTAINER, SLIDE, &wide));
        let master = add(record(CONTAINER, SLIDE, &text("Masterword")));
        let places = numbers(&[4 << 20 | 1, document, old, second, master]);
        let places = add(record(0, PLACES, &places));
        let first_edit = add(record(0, EDIT, &numbers(&[0, 0, 0, places, 1])));
        let new = add(record(CONTAINER, SLIDE, &shape(1, "Newword")));
        let places = add(record(0, PLACES, &numbers(&[1 << 20 | 2, new])));
        let edit = add(record(0, EDIT, &numbers(&[0, 0, first_edit, places, 1])));
        (stream, numbers(&[0, 0, 0, 0, edit]))
    }

    #[test]
    fn only_the_newest_slides_count() {
        let (stream, user) = streams();
        let text = of_streams(&stream, &user).unwrap();
        assert_eq!(text, "Listword\nNewword\nGröße\n");
    }

    #[test]
    fn a_damaged_file_has_no_words_and_no_end_without_a_limit() {
        let (stream, user) = streams();
        assert_eq!(of_streams(&stream, &numbers(&[0, 0, 0, 0, u32::MAX])), None);
        assert_eq!(of_streams(&stream, &[]), None);
        for length in 0..stream.len() {
            let _ = of_streams(&stream[..length], &user);
        }
        // An edit that names itself as the one before.
        let edit = record(0, EDIT, &numbers(&[0, 0, 28, 0, 1]));
        let places = record(0, PLACES, &[0; 20]);
        let stream = [places, edit].concat();
        assert_eq!(of_streams(&stream, &numbers(&[0, 0, 0, 0, 28])), None);
    }

    #[test]
    fn deep_records_do_not_fill_the_stack() {
        let mut slide = text("Deepword");
        for _ in 0..10_000 {
            slide = record(CONTAINER, SLIDE, &slide);
        }
        let mut found = String::new();
        add_text(Record::first(&slide).unwrap(), 0, &mut found);
        assert_eq!(found, "");
    }
}
