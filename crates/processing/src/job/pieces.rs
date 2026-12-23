//! What each operation of a page shows, if its font is not in the file.

use std::collections::HashMap;
use std::ptr::from_ref;
use std::rc::Rc;

use super::content::Operations;
use super::keep::{LARGEST_CONTENT, page_content};
use super::named_fonts::{UNKNOWN, is_unicode};
use super::public_lists::Letters;
use super::source::inherited;
use crate::pdf::{Dictionary, Object, PdfFile};

/// What one operation for text shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// One letter, and nothing for one that nobody knows.
    Letter {
        unicode: Option<char>,
        /// As a part of the font size.
        width: f32,
    },
    Space,
    Several,
    /// Something in a font that is in the file.
    Known,
}

/// What a page shows in the fonts that are not in the file.
#[derive(Clone, Debug, Default)]
pub struct Pieces {
    /// The operations for text in their order.
    pub operations: Vec<Piece>,
    pub joined: Vec<Joined>,
}

/// A visible sign for several letters, such as "ffi". PDFium has all of them in
/// its text, also if it shows only the first one or nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Joined {
    /// The name of the font in PDFium.
    pub font: String,
    /// The one letter for all of them, if there is one.
    pub letter: Option<char>,
}

/// What is known about the codes of a font that is not in the file.
pub struct Meaning {
    pub codes: Codes,
    /// By the code, or by the number in a public list.
    pub widths: HashMap<u16, f64>,
    pub default_width: f64,
    pub name: String,
    /// The codes for several letters, with the one letter for all of them.
    pub joined: HashMap<u32, Option<char>>,
}

pub enum Codes {
    /// One byte for each letter.
    Short(Vec<Option<char>>),
    /// Codes of two bytes or of different lengths.
    Long {
        texts: HashMap<u32, String>,
        /// The name of the way from the codes to the letters.
        encoding: String,
        /// What this way says, for codes that are not in the table.
        public: Rc<Letters>,
    },
}

impl Meaning {
    /// The signs for several letters in a text.
    fn joined(&self, codes: &[u8]) -> impl Iterator<Item = Joined> {
        let is_long = match &self.codes {
            Codes::Short(_) => Some(false),
            Codes::Long { encoding, .. } if is_fixed(encoding) => Some(true),
            // The first byte tells how long a code is.
            Codes::Long { .. } => None,
        };
        let mut left = if self.joined.is_empty() { &[] } else { codes };
        let numbers = std::iter::from_fn(move || {
            let length = match is_long.unwrap_or(*left.first()? > 0x80) {
                true => left.len().min(2),
                false => 1,
            };
            let (code, rest) = left.split_at_checked(length).filter(|_| !left.is_empty())?;
            left = rest;
            Some(number(code))
        });
        let letters = numbers.filter_map(|code| self.joined.get(&code));
        letters.map(|letter| Joined {
            font: self.name.clone(),
            letter: *letter,
        })
    }

    fn piece(&self, codes: &[u8]) -> Piece {
        let (code, unicode) = match &self.codes {
            Codes::Short(letters) => {
                let [code] = codes else {
                    return Piece::Several;
                };
                let letter = letters.get(usize::from(*code)).copied().flatten();
                // Signs such as the end of a line show nothing.
                let letter = letter.or((*code < b' ').then_some(' '));
                (u32::from(*code), letter)
            }
            Codes::Long {
                texts,
                encoding,
                public,
            } => {
                let is_unicode = is_unicode(encoding);
                // In other encodings, a letter can have one byte.
                let is_one = match codes.len() {
                    1 => true,
                    2 => is_fixed(encoding) || !codes.is_ascii(),
                    4 => is_unicode && matches!(codes[0], 0xd8..=0xdb),
                    _ => false,
                };
                if !is_one {
                    return Piece::Several;
                }
                let code = number(codes);
                let letter = match texts.get(&code) {
                    Some(text) => Some(first_letter(text)),
                    None if is_unicode => {
                        let units = codes.as_chunks::<2>().0;
                        let units: Vec<_> = units.iter().copied().map(u16::from_be_bytes).collect();
                        String::from_utf16(&units)
                            .ok()
                            .map(|text| first_letter(&text))
                    }
                    None => {
                        let known = public.get(&code).copied();
                        known.or(is_public_space(code).then_some(' '))
                    }
                };
                (code, letter)
            }
        };
        if unicode.is_some_and(is_blank) {
            return Piece::Space;
        }
        let unicode = unicode.filter(|letter| *letter != UNKNOWN);
        // Without a list, all letters have the same width.
        let is_code = match &self.codes {
            _ if self.widths.is_empty() => true,
            Codes::Short(_) => true,
            Codes::Long { encoding, .. } => encoding.starts_with("Identity"),
        };
        let width = if is_code {
            let width = u16::try_from(code)
                .ok()
                .and_then(|code| self.widths.get(&code));
            *width.unwrap_or(&self.default_width)
        } else if unicode.is_some_and(|letter| letter < '\u{2e80}') {
            500.0
        } else {
            1000.0
        };
        Piece::Letter {
            unicode,
            width: (width / 1000.0) as f32,
        }
    }
}

fn number(code: &[u8]) -> u32 {
    code.iter().fold(0, |a, b| a << 8 | u32::from(*b))
}

/// Whether all codes of an encoding have two bytes.
fn is_fixed(encoding: &str) -> bool {
    is_unicode(encoding) || encoding.starts_with("Identity")
}

/// A space for a text with nothing else. PDFium has only the first letter if a
/// code stands for several ones without ink.
fn first_letter(text: &str) -> char {
    let mut letters = text.chars().filter(|letter| !is_blank(*letter));
    letters.next().unwrap_or(' ')
}

/// The codes of the narrow and the wide space in the public encodings, and
/// their numbers in the public lists.
fn is_public_space(code: u32) -> bool {
    matches!(
        code,
        0..=1 | 0x20 | 96 | 99 | 101 | 633 | 0x8140 | 0xa140 | 0xa1a1
    )
}

fn is_blank(letter: char) -> bool {
    letter.is_whitespace() || letter.is_control()
}

/// The fonts by their place in the file that is in memory.
pub type Meanings = HashMap<*const Dictionary, Meaning>;

/// What each page shows. Without fonts, there are no pages.
pub fn pieces(file: &PdfFile, pages: &[u32], fonts: &Meanings) -> Vec<Pieces> {
    if fonts.is_empty() {
        return Vec::new();
    }
    let mut reader = Reader {
        file,
        fonts,
        drawings: HashMap::new(),
    };
    let pages = pages.iter().map(|page| {
        let mut pieces = Pieces::default();
        if let Some(entries) = file.object(*page).as_dictionary() {
            let resources = inherited(file, *page, "Resources").and_then(Object::as_dictionary);
            let content = page_content(file, entries).unwrap_or_default();
            reader.read(&content, resources, 0, &mut pieces);
        }
        pieces
    });
    pages.collect()
}

struct Reader<'a> {
    file: &'a PdfFile,
    fonts: &'a Meanings,
    /// The same drawing can be on each page.
    drawings: HashMap<u32, Pieces>,
}

impl Reader<'_> {
    fn read(
        &mut self,
        content: &[u8],
        resources: Option<&Dictionary>,
        depth: usize,
        pieces: &mut Pieces,
    ) {
        let (file, known) = (self.file, self.fonts);
        let list = |key| resources.and_then(|resources| file.dictionary(resources, key));
        let (fonts, drawings) = (list("Font"), list("XObject"));
        let (mut font, mut is_hidden) = (None, false);
        let mut saved = Vec::new();
        let mut operations = Operations::of(content);
        while let Ok(Some(operation)) = operations.next() {
            let name = operation.operands.first().and_then(Object::as_name);
            match operation.operator {
                b"q" => saved.push((font, is_hidden)),
                b"Q" => (font, is_hidden) = saved.pop().unwrap_or((font, is_hidden)),
                b"Tr" => {
                    const INVISIBLE: i64 = 3;
                    let mode = operation.operands.first().and_then(Object::as_integer);
                    is_hidden = mode == Some(INVISIBLE);
                }
                b"Tf" => {
                    let entry = name.and_then(|name| fonts?.get_name(name));
                    let entry = entry.and_then(|entry| file.resolve(entry).as_dictionary());
                    font = entry.and_then(|entry| known.get(&from_ref(entry)));
                }
                b"Tj" | b"TJ" | b"'" | b"\"" => {
                    let Some(shown) = operation.operands.last() else {
                        continue;
                    };
                    let parts = shown.as_array().unwrap_or(std::slice::from_ref(shown));
                    let codes: Vec<_> = parts.iter().filter_map(Object::as_text).collect();
                    let codes = codes.concat();
                    // PDFium has no text for it.
                    if codes.is_empty() {
                        continue;
                    }
                    let piece = font.map_or(Piece::Known, |font| font.piece(&codes));
                    pieces.operations.push(piece);
                    if let Some(font) = font.filter(|_| !is_hidden) {
                        pieces.joined.extend(font.joined(&codes));
                    }
                }
                b"Do" => {
                    let drawing = name.and_then(|name| drawings?.get_name(name));
                    if let Some(id) = drawing.and_then(Object::as_reference) {
                        self.follow(id, resources, depth, pieces);
                    }
                }
                _ => {}
            }
        }
    }

    fn follow(
        &mut self,
        id: u32,
        resources: Option<&Dictionary>,
        depth: usize,
        pieces: &mut Pieces,
    ) {
        const DEEPEST: usize = 16;
        if !self.drawings.contains_key(&id) {
            // A drawing that contains itself finds this.
            self.drawings.insert(id, Pieces::default());
            let file = self.file;
            let drawing = file.stream(&Object::Reference(id)).filter(|drawing| {
                let kind = file.entry(drawing.dictionary, "Subtype");
                kind.and_then(Object::as_name) == Some(b"Form") && depth < DEEPEST
            });
            if let Some(drawing) = drawing {
                let content = drawing.decoded(LARGEST_CONTENT).unwrap_or_default();
                let own = file.dictionary(drawing.dictionary, "Resources");
                let mut inner = Pieces::default();
                self.read(&content, own.or(resources), depth + 1, &mut inner);
                self.drawings.insert(id, inner);
            }
        }
        let drawing = &self.drawings[&id];
        pieces.operations.extend_from_slice(&drawing.operations);
        pieces.joined.extend_from_slice(&drawing.joined);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font(codes: Codes) -> Meaning {
        Meaning {
            codes,
            widths: HashMap::from([(5, 600.0)]),
            default_width: 300.0,
            name: "Font".into(),
            joined: HashMap::from([(5, None), (0xd6d0, Some('ﬁ'))]),
        }
    }

    fn letter(unicode: impl Into<Option<char>>, width: f32) -> Piece {
        Piece::Letter {
            unicode: unicode.into(),
            width,
        }
    }

    #[test]
    fn a_piece_is_a_letter_a_space_or_more() {
        let mut letters = vec![None; 256];
        letters[5] = Some('✓');
        letters[usize::from(b' ')] = Some(' ');
        let short = font(Codes::Short(letters));
        assert_eq!(short.piece(b"\x05"), letter('✓', 0.6));
        assert_eq!(short.piece(b"b"), letter(None, 0.3));
        assert_eq!(short.piece(b" "), Piece::Space);
        assert_eq!(short.piece(b"\r"), Piece::Space);
        assert_eq!(short.piece(b"\x05 "), Piece::Several);
    }

    #[test]
    fn signs_for_several_letters_are_found_in_a_text() {
        let long = |encoding: &str| {
            font(Codes::Long {
                texts: HashMap::new(),
                encoding: encoding.into(),
                public: Rc::default(),
            })
        };
        let letters = |font: &Meaning, codes: &[u8]| -> Vec<Option<char>> {
            font.joined(codes).map(|joined| joined.letter).collect()
        };
        let short = font(Codes::Short(vec![None; 256]));
        assert_eq!(letters(&short, b"\x05a\x05\xd6\xd0"), [None, None]);
        let same = long("Identity-H");
        assert_eq!(letters(&same, b"\0\x05\x05\0\xd6\xd0\0"), [None, Some('ﬁ')]);
        let mixed = long("GBK-EUC-H");
        assert_eq!(letters(&mixed, b"a\xd6\xd0\x05\xd6"), [Some('ﬁ'), None]);
    }

    #[test]
    fn a_letter_can_have_several_bytes() {
        let long = |encoding: &str| {
            font(Codes::Long {
                texts: HashMap::from([(5, "✓".into()), (6, "\u{fffd}".into()), (7, " ".into())]),
                encoding: encoding.into(),
                public: Rc::new(Letters::from([(9, 'A'), (0xd6d0, '中')])),
            })
        };
        let own = long("Identity-H");
        assert_eq!(own.piece(b"\0\x05"), letter('✓', 0.6));
        assert_eq!(own.piece(b"\0\x06"), letter(None, 0.3));
        assert_eq!(own.piece(b"\0\x07"), Piece::Space);
        assert_eq!(own.piece(b"\0\x08"), letter(None, 0.3));
        assert_eq!(own.piece(b"\0\x09"), letter('A', 0.3));
        assert_eq!(own.piece(b"\0\x05\0\x05"), Piece::Several);
        let unicode = long("UniGB-UTF16-H");
        assert_eq!(unicode.piece(b"\0\x31"), letter('1', 0.5));
        assert_eq!(
            unicode.piece("中".encode_utf16().next().unwrap().to_be_bytes().as_slice()),
            letter('中', 1.0)
        );
        assert_eq!(unicode.piece(b"\x30\x00"), Piece::Space);
        assert_eq!(unicode.piece(b"\xd8\x40\xdc\x0b"), letter('\u{2000b}', 1.0));
        let mut same = long("UniGB-UTF16-H");
        same.widths.clear();
        assert_eq!(same.piece(b"\0\x31"), letter('1', 0.3));
        let old = long("GBK-EUC-H");
        assert_eq!(old.piece(b"\xd6\xd0"), letter('中', 1.0));
        assert_eq!(old.piece(b"\xd6\xd1"), letter(None, 1.0));
        assert_eq!(old.piece(b"\xa1\xa1"), Piece::Space);
        // Two letters of one byte.
        assert_eq!(old.piece(b"AB"), Piece::Several);
    }
}
