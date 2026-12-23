//! Fonts that a PDF names and does not contain.
//!
//! PDFium has a guess for each code of such a font. For the usual fonts for
//! text it is right. But it reads the codes of `SymbolMT` as Latin letters: the
//! "µ" of "5 µg" becomes "m" in the picture, and is not in the text at all.
//!
//! So Depaper decides first what the codes mean. The result is in a copy of the
//! file, which only PDFium reads: there each code has its letter, or U+FFFD if
//! nobody can know it. A page with such a letter gets no archive file.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::ptr::from_ref;

use super::edit::{copy_objects, keep_numbers};
use super::fonts::{child, composite_widths, differences, simple_widths};
use super::glyph_names::{Named, dingbat, name_of, named_letter, symbol, usual_letter};
use super::pieces::{self, Meaning, Meanings, Pieces, pieces};
use super::source::pages;
use crate::error::{Error, Result};
use crate::pdf::{Dictionary, Object, Parser, PdfFile, Stream, Token, Writer, compressed};

/// PDFium takes its own font `Symbol` for this name too. A font for codes of
/// several bytes gets it, because PDFium looks for its signs by the letter and
/// not by the code. This way it does not find all of them.
pub const SYMBOL_BY_LETTER: &str = "SymbolMT";

/// Stands in the text for a letter that nobody knows.
pub const UNKNOWN: char = '\u{fffd}';

/// The largest table of letters. The one of a font for Chinese has 1 MB.
const LARGEST_TABLE: usize = 16 << 20;

#[derive(Default)]
pub struct Explained {
    /// Without the copy, PDFium shows other letters than the PDF means.
    pub is_needed: bool,
    /// The copy says more about unknown codes than the file.
    pub is_written: bool,
    /// The fonts for which the PDF says two different things, or whose codes
    /// PDFium reads in its own way. The copy does not help here.
    pub doubtful: HashSet<String>,
    /// For each page, or nothing if all fonts are in the file.
    pub pieces: Vec<Pieces>,
}

/// Writes a copy of `file`, one that qpdf wrote, in which the codes of all
/// fonts have a meaning. There is no copy if all fonts are in the file.
pub fn explain(file: &Path, copy: &Path) -> Result<Explained> {
    let source = PdfFile::open(file).map_err(Error::damaged)?;
    let mut search = Search {
        file: &source,
        first: source.ids().max().map_or(1, |last| last + 1),
        tables: Vec::new(),
        meanings: Meanings::new(),
        result: Explained::default(),
    };
    let mut changed = BTreeMap::new();
    for id in places_of_fonts(&source)? {
        let object = search.explained(source.object(id));
        changed.extend(object.map(|object| (id, object)));
    }
    let Search {
        first,
        tables,
        meanings,
        mut result,
        ..
    } = search;
    result.pieces = pieces(&source, &pages(&source)?, &meanings);
    if changed.is_empty() {
        return Ok(result);
    }
    result.is_written = true;
    let mut target = Writer::create(copy, "1.7")?;
    keep_numbers(&source, &mut target);
    copy_objects(&source, &mut target, |id| changed.contains_key(&id))?;
    for (id, object) in changed {
        match (source.stream(&Object::Reference(id)), object) {
            (Some(stream), Object::Dictionary(dictionary)) => {
                let data = stream.data();
                target.write_stream(id, &Stream { dictionary, data })?;
            }
            (_, object) => target.write(id, &object)?,
        }
    }
    for (id, table) in (first..).zip(tables) {
        let made = target.add_stream(&compressed(Dictionary::new(), table.as_bytes())?)?;
        debug_assert_eq!(made, id);
    }
    let mut trailer = Dictionary::new();
    for key in ["Root", "Info"] {
        if let Some(value) = source.trailer().get(key) {
            trailer.set(key, value.clone());
        }
    }
    target.finish(trailer)?;
    Ok(result)
}

/// The objects that have the fonts of the pages, of the drawings on them and of
/// the notes above them, either as a part or as the whole object.
fn places_of_fonts(file: &PdfFile) -> Result<BTreeSet<u32>> {
    let mut waiting = pages(file)?;
    let mut places = BTreeSet::new();
    if let Some(form) = file
        .catalog()
        .and_then(|catalog| file.dictionary(catalog, "AcroForm"))
        .and_then(|form| form.get("DR"))
    {
        follow(file, form, &mut waiting);
    }
    while let Some(id) = waiting.pop() {
        if places.insert(id)
            && let Some(entries) = file.object(id).as_dictionary()
        {
            follow_entries(file, entries, &mut waiting);
        }
    }
    Ok(places)
}

fn follow(file: &PdfFile, object: &Object, waiting: &mut Vec<u32>) {
    match object {
        Object::Reference(id) => waiting.push(*id),
        Object::Dictionary(entries) => follow_entries(file, entries, waiting),
        _ => {}
    }
}

fn follow_entries(file: &PdfFile, entries: &Dictionary, waiting: &mut Vec<u32>) {
    for key in ["Parent", "Resources", "AP"] {
        if let Some(object) = entries.get(key) {
            follow(file, object, waiting);
        }
    }
    // The appearances of a note can be lists for its states.
    for key in ["XObject", "Font", "Pattern", "N", "D", "R", "Annots"] {
        let Some(list) = entries.get(key) else {
            continue;
        };
        waiting.extend(list.as_reference());
        match file.resolve(list) {
            Object::Dictionary(list) => {
                for (_, object) in list.iter() {
                    follow(file, object, waiting);
                }
            }
            Object::Array(list) => {
                for object in list {
                    follow(file, object, waiting);
                }
            }
            _ => {}
        }
    }
}

struct Search<'a> {
    file: &'a PdfFile,
    /// The number of the first new table.
    first: u32,
    tables: Vec<String>,
    meanings: Meanings,
    result: Explained,
}

impl Search<'_> {
    /// The object with a meaning for the codes of the fonts in it, or nothing if
    /// it stays as it is.
    fn explained(&mut self, object: &Object) -> Option<Object> {
        match object {
            Object::Array(items) => {
                let new: Vec<_> = items.iter().map(|item| self.explained(item)).collect();
                let items = new.iter().zip(items);
                let items = items.map(|(new, old)| new.as_ref().unwrap_or(old).clone());
                let items = items.collect::<Vec<_>>();
                new.iter().any(Option::is_some).then(|| items.into())
            }
            Object::Dictionary(entries) => {
                let kind = self.file.entry(entries, "Subtype");
                match kind.and_then(Object::as_name) {
                    Some(b"Type1" | b"MMType1" | b"TrueType") => {
                        return self.simple(entries).map(Object::Dictionary);
                    }
                    Some(b"Type0") => return self.composite(entries).map(Object::Dictionary),
                    _ => {}
                }
                let mut new = None;
                for (key, value) in entries.iter() {
                    if let Some(value) = self.explained(value) {
                        new.get_or_insert_with(|| entries.clone()).set(key, value);
                    }
                }
                new.map(Object::Dictionary)
            }
            _ => None,
        }
    }

    /// A font for codes of one byte.
    fn simple(&mut self, font: &Dictionary) -> Option<Dictionary> {
        let file = self.file;
        let name = name_of_font(file, font);
        let codes = Codes::of(file, font, &name);
        if has_program(file, font) {
            // PDFium replaces it only if the program of the font is damaged.
            if !codes.is_usual {
                self.result.doubtful.insert(name);
            }
            return None;
        }
        let mut new = font.clone();
        let readable = readable_name(file, font);
        let has_new_name = readable.is_some();
        let name = readable.unwrap_or(name);
        new.set("BaseFont", Object::name(&name));
        let signs = codes.family.name_in_pdfium();
        if codes.is_doubtful {
            let name = signs.map_or(name.clone(), str::to_owned);
            self.result.doubtful.insert(name);
        }
        let table = table(&codes.texts, 2);
        new.set("ToUnicode", self.add_table(table));
        let meaning = Meaning {
            codes: pieces::Codes::Short(codes.letters.clone()),
            widths: simple_widths(file, font).unwrap_or_default(),
            default_width: 500.0,
        };
        self.meanings.insert(from_ref(font), meaning);
        self.result.is_needed |= has_new_name || !codes.is_usual;
        if codes.is_usual {
            return Some(new);
        }
        new.set("Subtype", Object::name("Type1"));
        let mut descriptor = file.dictionary(font, "FontDescriptor").cloned();
        if let Some(name) = signs {
            // PDFium takes its own font only for exactly these names.
            new.set("BaseFont", Object::name(name));
            if !codes.has_moved {
                new.remove("Encoding");
            }
        } else {
            let unknown = name_of(UNKNOWN);
            let mut names = vec![Object::Integer(0)];
            for letter in &codes.letters {
                // For the unknown one, this shows a box or nothing. Without a
                // name, PDFium would leave it out of the text.
                let name = letter.map_or_else(|| unknown.clone(), name_of);
                names.push(Object::Name(name.into_bytes()));
            }
            let encoding = Dictionary::new()
                .with("Type", Object::name("Encoding"))
                .with("Differences", names);
            new.set("Encoding", encoding);
        }
        if let Some(descriptor) = &mut descriptor {
            const SYMBOLIC: i64 = 4;
            const NONSYMBOLIC: i64 = 32;
            let flags = flags(file, descriptor) & !(SYMBOLIC | NONSYMBOLIC);
            let kind = if signs.is_some() {
                SYMBOLIC
            } else {
                NONSYMBOLIC
            };
            descriptor.set("Flags", flags | kind);
            new.set("FontDescriptor", descriptor.clone());
        }
        Some(new)
    }

    /// A font for codes of several bytes. PDFium draws the letters from the
    /// table for the text, or from the public lists for Chinese, Japanese and
    /// Korean.
    fn composite(&mut self, font: &Dictionary) -> Option<Dictionary> {
        const PUBLIC: [&[u8]; 5] = [b"Japan1", b"GB1", b"CNS1", b"Korea1", b"KR"];
        let file = self.file;
        let child = child(file, font)?;
        // This is the name that PDFium has for the font.
        let name = name_of_font(file, child);
        let system = file.dictionary(child, "CIDSystemInfo");
        let list = system.and_then(|system| file.entry(system, "Ordering")?.as_text());
        let is_public = list.is_some_and(|list| PUBLIC.contains(&list));
        let encoding = file.entry(font, "Encoding")?.as_name();
        let encoding = encoding.map(|name| String::from_utf8_lossy(name).into_owned());
        let has_glyphs = child
            .get("CIDToGIDMap")
            .is_some_and(|map| file.stream(map).is_some());
        let mut texts = all_texts(file, font);
        let family = Family::of(&name);
        let mut is_wrong = false;
        for text in texts.values_mut() {
            if let Some(better) = family.better(text) {
                *text = better.into();
                is_wrong = true;
            }
        }
        let is_known = encoding.is_some() && (is_public || !has_glyphs && !texts.is_empty());
        if has_program(file, child) {
            if !is_known || is_wrong {
                self.result.doubtful.insert(name);
            }
            return None;
        }
        let signs = match family {
            Family::Symbol => Some(SYMBOL_BY_LETTER),
            family => family.name_in_pdfium(),
        };
        let signs = signs.filter(|signs| *signs != name).map(str::to_owned);
        let new_name = signs.or_else(|| readable_name(file, child));
        let shown = new_name.clone().unwrap_or(name);
        let mut new = font.clone();
        if is_wrong {
            let texts = texts.iter().map(|(code, text)| (*code, text.clone()));
            let table = table(&texts.collect(), 4);
            new.set("ToUnicode", self.add_table(table));
        }
        let has_no_texts = texts.is_empty();
        let meaning = Meaning {
            codes: pieces::Codes::Long {
                texts,
                encoding: encoding.clone().unwrap_or_default(),
            },
            widths: composite_widths(file, child).unwrap_or_default(),
            default_width: file.number(child, "DW").unwrap_or(1000.0),
        };
        self.meanings.insert(from_ref(font), meaning);
        if is_known && !is_wrong && new_name.is_none() {
            return None;
        }
        self.result.is_needed = true;
        if encoding.is_none() {
            self.result.doubtful.insert(shown);
            if has_no_texts {
                // For own codes, PDFium takes the code as the number of a letter.
                new.set("Encoding", Object::name("Identity-H"));
            }
        }
        let mut child = child.clone();
        if !is_known {
            child.remove("CIDToGIDMap");
        }
        if let Some(name) = new_name {
            child.set("BaseFont", Object::name(&name));
            new.set("BaseFont", Object::name(&name));
        }
        new.set("DescendantFonts", vec![child.into()]);
        Some(new)
    }

    fn add_table(&mut self, table: String) -> Object {
        self.tables.push(table);
        Object::Reference(self.first + self.tables.len() as u32 - 1)
    }
}

/// The same text as the binding of PDFium returns. For a name that is not in
/// UTF-8, this is an empty one.
fn name_of_font(file: &PdfFile, font: &Dictionary) -> String {
    let name = file.entry(font, "BaseFont").and_then(Object::as_name);
    String::from_utf8(name.unwrap_or_default().to_vec()).unwrap_or_default()
}

/// A name in ASCII for one that is not in UTF-8. Old programs write names in the
/// encoding of their system, and the binding of PDFium does not ask for a
/// replacement of such a font.
fn readable_name(file: &PdfFile, font: &Dictionary) -> Option<String> {
    let name = file.entry(font, "BaseFont")?.as_name()?;
    if std::str::from_utf8(name).is_ok() {
        return None;
    }
    let letter = |byte: &u8| match byte {
        b'!'..=b'~' => char::from(*byte).to_string(),
        byte => format!("#{byte:02X}"),
    };
    Some(name.iter().map(letter).collect())
}

fn has_program(file: &PdfFile, font: &Dictionary) -> bool {
    let descriptor = file.dictionary(font, "FontDescriptor");
    descriptor.is_some_and(|descriptor| {
        let keys = ["FontFile", "FontFile2", "FontFile3"];
        let mut programs = keys.iter().filter_map(|key| descriptor.get(key));
        programs.any(|program| file.stream(program).is_some())
    })
}

fn flags(file: &PdfFile, descriptor: &Dictionary) -> i64 {
    let flags = file.entry(descriptor, "Flags");
    flags.and_then(Object::as_integer).unwrap_or(0)
}

/// What the name of a font says about its codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// One of the usual fonts for text.
    Text,
    /// Symbol, with its own codes. PDFium has this font.
    Symbol,
    /// ZapfDingbats, also with own codes, and also a part of PDFium.
    Dingbats,
    /// Another font with signs or bars in the places of the letters.
    Signs,
    Other,
}

impl Family {
    pub fn of(name: &str) -> Self {
        const SYMBOL: [&str; 3] = ["symbol", "standardsymbols", "standardsyml"];
        const DINGBATS: [&str; 3] = ["zapfdingbats", "dingbats", "itczapfdingbats"];
        const SIGNS: [&str; 14] = [
            "dings", "dingbat", "symbol", "marlett", "mtextra", "sorts", "ornament", "icon",
            "emoji", "awesome", "barcode", "code39", "code128", "3of9",
        ];
        const TEXT: [&str; 36] = [
            "arial",
            "helvetica",
            "times",
            "courier",
            "verdana",
            "tahoma",
            "georgia",
            "calibri",
            "cambria",
            "garamond",
            "palatino",
            "bookantiqua",
            "bookman",
            "century",
            "comicsans",
            "consolas",
            "monaco",
            "constantia",
            "corbel",
            "candara",
            "trebuchet",
            "segoeui",
            "lucida",
            "franklin",
            "gillsans",
            "impact",
            "univers",
            "frutiger",
            "futura",
            "myriad",
            "minion",
            "roboto",
            "opensans",
            "noto",
            "liberation",
            "dejavu",
        ];
        /// What programs add for the style or the maker.
        const ENDS: [&str; 11] = [
            "regular", "normal", "roman", "bold", "italic", "oblique", "medium", "itc", "mt", "ps",
            "std",
        ];
        let name = match name.split_once('+') {
            Some((mark, name)) if mark.len() == 6 => name,
            _ => name,
        };
        let letters = name.chars().filter(char::is_ascii_alphanumeric);
        let name = letters.collect::<String>().to_lowercase();
        let mut short = name.as_str();
        while let Some(rest) = ENDS.iter().find_map(|end| short.strip_suffix(end)) {
            short = rest;
        }
        if SYMBOL.contains(&short) {
            Self::Symbol
        } else if DINGBATS.contains(&short) {
            Self::Dingbats
        } else if name.starts_with("segoeuisymbol") {
            // It has signs in addition to all letters.
            Self::Text
        } else if SIGNS.iter().any(|part| name.contains(part)) {
            Self::Signs
        } else if TEXT.iter().any(|start| name.starts_with(start)) {
            Self::Text
        } else {
            Self::Other
        }
    }

    /// The name under which PDFium has the font inside.
    fn name_in_pdfium(self) -> Option<&'static str> {
        match self {
            Self::Symbol => Some("Symbol"),
            Self::Dingbats => Some("ZapfDingbats"),
            _ => None,
        }
    }

    /// What a font with codes of several bytes really shows, if the table for the
    /// text says something else, or a letter for the use of one program alone.
    fn better(self, text: &str) -> Option<char> {
        let codes: Option<fn(u8) -> Option<char>> = match self {
            Self::Symbol => Some(symbol),
            Self::Dingbats => Some(dingbat),
            _ => None,
        };
        let own = single(text).filter(|letter| ('\u{f000}'..='\u{f0ff}').contains(letter));
        // These are the codes of the font, after 0xf000.
        let known = own
            .zip(codes)
            .and_then(|(own, codes)| codes(own as u32 as u8));
        if known.is_some() {
            return known;
        }
        let is_blank = |letter: char| letter.is_whitespace() || letter.is_control();
        let has_meaning = text.chars().all(is_blank) || !is_private(text) && self.can_have(text);
        (!has_meaning).then_some(UNKNOWN)
    }

    /// Some programs write the letter of the key into the table for the text,
    /// for example "ü" for the check mark of Wingdings.
    fn can_have(self, text: &str) -> bool {
        let is_in = |codes: fn(u8) -> Option<char>| {
            let mut all = (0..=255).filter_map(codes);
            all.any(|letter| is_same(text, letter))
        };
        match self {
            Self::Text | Self::Other => true,
            Self::Symbol => is_in(symbol),
            Self::Dingbats => is_in(dingbat),
            Self::Signs => !text
                .chars()
                .any(|letter| letter.is_alphabetic() || ('!'..='\u{ff}').contains(&letter)),
        }
    }
}

/// The meaning of the codes of a font for single bytes.
struct Codes {
    family: Family,
    /// What a replacement has to draw.
    letters: Vec<Option<char>>,
    /// The table for the text.
    texts: BTreeMap<u32, String>,
    /// PDFium finds the same letters.
    is_usual: bool,
    /// The PDF says two different things about a code.
    is_doubtful: bool,
    /// Signs of Symbol or ZapfDingbats have other codes than usual.
    has_moved: bool,
}

impl Codes {
    fn of(file: &PdfFile, font: &Dictionary, name: &str) -> Self {
        let family = Family::of(name);
        let Own {
            letters: own,
            is_usual,
            is_unsure,
            has_moved,
        } = own_letters(file, font, family);
        let mut result = Self {
            family,
            letters: Vec::new(),
            texts: BTreeMap::new(),
            is_usual,
            is_doubtful: is_unsure,
            has_moved,
        };
        let mut told = texts(file, font);
        told.retain(|_, text| family.can_have(text));
        let has_own = own.iter().skip(1).any(Option::is_some);
        for (code, own) in (0..=255_u8).zip(own) {
            let told = told.remove(&u32::from(code));
            let letter = match (&told, own) {
                (None, own) => own,
                (Some(text), Some(own)) => {
                    result.is_doubtful |= !is_same(text, own);
                    Some(own)
                }
                (Some(text), None) => {
                    let letter = single(text);
                    // The letters stay in the text, but nothing can draw them.
                    result.is_doubtful |= letter.is_none();
                    result.is_usual = false;
                    letter
                }
            };
            let text = match (told, own) {
                (Some(text), _) => Some(text),
                (None, Some(own)) => (!result.is_usual).then(|| own.into()),
                (None, None) if code == b' ' => Some(' '.into()),
                // Signs such as the end of a line show nothing.
                (None, None) if has_own && code < b' ' => None,
                (None, None) => Some(UNKNOWN.into()),
            };
            result.letters.push(letter);
            result.texts.extend(text.map(|text| (code.into(), text)));
        }
        result
    }
}

/// What the PDF says without the table for the text.
#[derive(Default)]
struct Own {
    letters: Vec<Option<char>>,
    /// PDFium finds the same letters.
    is_usual: bool,
    /// It is not certain that the letters are the right ones.
    is_unsure: bool,
    has_moved: bool,
}

fn own_letters(file: &PdfFile, font: &Dictionary, family: Family) -> Own {
    let encoding = file.entry(font, "Encoding");
    let entries = encoding.and_then(Object::as_dictionary);
    let names = entries.and_then(|entries| differences(file, entries));
    let codes: fn(u8) -> Option<char> = match family {
        Family::Symbol => symbol,
        Family::Dingbats => dingbat,
        Family::Signs => {
            return Own {
                letters: vec![None; 256],
                ..Own::default()
            };
        }
        Family::Text | Family::Other => {
            return letters_of_text(file, font, family, names);
        }
    };
    let mut own = Own {
        letters: (0..=255).map(codes).collect(),
        ..Own::default()
    };
    for (code, name) in names.into_iter().flatten() {
        let place = &mut own.letters[usize::from(code)];
        let sign = named_letter(&name);
        let is_same = |other: &char| sign.map(usual_letter) == Some(usual_letter(*other));
        if name == ".notdef" || place.as_ref().is_some_and(is_same) {
            continue;
        }
        *place = (0..=255).filter_map(codes).find(is_same);
        own.has_moved = true;
        // The font does not have this sign.
        own.is_unsure |= place.is_none();
    }
    own
}

fn letters_of_text(
    file: &PdfFile,
    font: &Dictionary,
    family: Family,
    names: Option<BTreeMap<u8, String>>,
) -> Own {
    let is_type_1 = file.entry(font, "Subtype").and_then(Object::as_name) != Some(b"TrueType");
    let descriptor = file.dictionary(font, "FontDescriptor");
    let flags = descriptor.map(|descriptor| flags(file, descriptor) & (4 | 32));
    let has_latin = flags == Some(32);
    let has_signs = flags.is_some_and(|flags| flags & 4 != 0);
    let encoding = file.entry(font, "Encoding");
    let base = match encoding {
        Some(Object::Dictionary(entries)) => file.entry(entries, "BaseEncoding"),
        encoding => encoding,
    };
    let base = base.and_then(Object::as_name);
    let mut is_usual = true;
    let mut is_unsure = false;
    let list = match base.map(Named::of) {
        Some(Some(named)) => {
            // Here the PDF says that the font has the usual letters, and also
            // that it has other ones.
            is_unsure = family == Family::Other && has_signs;
            Some(named)
        }
        // An encoding that nobody else has.
        Some(None) => None,
        None if has_latin => Some(Named::Standard),
        None if family == Family::Text => {
            is_usual = is_type_1 && descriptor.is_none();
            let has_ascii = !is_type_1;
            Some(if has_ascii {
                Named::Windows
            } else {
                Named::Standard
            })
        }
        None => None,
    };
    // For a Type 1 font with own signs, PDFium does not go by the letters.
    is_usual &= list.is_some() && !(is_type_1 && has_signs);
    let is_guess = base.is_none() && !is_type_1 && !has_latin;
    let mut letters = Vec::new();
    for code in 0..=255_u8 {
        let letter = list.and_then(|list| list.letter(code));
        // The two systems have different letters above ASCII.
        let letter = letter.filter(|_| !is_guess || code < 0x80);
        letters.push(match letter {
            Some('\u{a0}') => Some(' '),
            Some('\u{ad}') => Some('-'),
            letter => letter.filter(|letter| !letter.is_control()),
        });
    }
    for (code, name) in names.into_iter().flatten() {
        // This name stands for no letter.
        let letter = (name == ".notdef").then_some(' ');
        let letter = letter.or_else(|| named_letter(&name));
        is_usual &= letter.is_some();
        letters[usize::from(code)] = letter;
    }
    Own {
        letters,
        is_usual,
        is_unsure,
        has_moved: false,
    }
}

/// The table for the text, without entries that say nothing.
fn texts(file: &PdfFile, font: &Dictionary) -> HashMap<u32, String> {
    let mut texts = all_texts(file, font);
    texts.retain(|_, text| {
        !text.is_empty() && !text.contains(char::is_control) && !is_private(text)
    });
    texts
}

fn all_texts(file: &PdfFile, font: &Dictionary) -> HashMap<u32, String> {
    let table = font
        .get("ToUnicode")
        .and_then(|table| file.stream(table)?.decoded(LARGEST_TABLE).ok());
    table.map_or_else(HashMap::new, |table| read_table(&table))
}

/// Whether nobody but the maker of the font knows what the text means.
fn is_private(text: &str) -> bool {
    text.contains(|letter| letter == UNKNOWN || ('\u{e000}'..='\u{f8ff}').contains(&letter))
}

/// Reads as much of a table for the text as follows the rules.
fn read_table(table: &[u8]) -> HashMap<u32, String> {
    const MOST: usize = 1 << 17;
    let number = |object: &Object| {
        let bytes = object.as_text().filter(|bytes| bytes.len() <= 4)?;
        let next = |number: u32, byte: &u8| number << 8 | u32::from(*byte);
        Some(bytes.iter().fold(0, next))
    };
    let units = |object: &Object| {
        let pairs = object.as_text()?.chunks(2);
        let units = pairs.map(|pair| {
            pair.iter()
                .fold(0, |unit, byte| unit << 8 | u16::from(*byte))
        });
        Some(units.collect::<Vec<u16>>())
    };
    let mut texts = HashMap::new();
    let mut parser = Parser::of_content(table);
    let mut waiting = Vec::new();
    while let Ok(Some(token)) = parser.next_token() {
        let word = match token {
            Token::Object(object) => {
                waiting.push(object);
                if waiting.len() > MOST {
                    break;
                }
                continue;
            }
            Token::Word(word) => word,
        };
        match word {
            b"endbfchar" => {
                for pair in waiting.as_chunks::<2>().0 {
                    if let (Some(code), Some(units)) = (number(&pair[0]), units(&pair[1])) {
                        texts.insert(code, String::from_utf16_lossy(&units));
                    }
                }
            }
            b"endbfrange" => {
                for range in waiting.as_chunks::<3>().0 {
                    let (Some(first), Some(last)) = (number(&range[0]), number(&range[1])) else {
                        continue;
                    };
                    let codes = first..=last.min(first.saturating_add(0xffff));
                    if let Some(list) = range[2].as_array() {
                        for (code, item) in codes.zip(list) {
                            let units = units(item).unwrap_or_default();
                            texts.insert(code, String::from_utf16_lossy(&units));
                        }
                        continue;
                    }
                    let Some(mut units) = units(&range[2]) else {
                        continue;
                    };
                    for code in codes {
                        texts.insert(code, String::from_utf16_lossy(&units));
                        if let Some(last) = units.last_mut() {
                            *last = last.wrapping_add(1);
                        }
                    }
                }
            }
            _ => {}
        }
        waiting.clear();
        if texts.len() > MOST {
            break;
        }
    }
    texts
}

/// A new table for the text. Each code has `digits`, two for each byte.
fn table(texts: &BTreeMap<u32, String>, digits: usize) -> String {
    let (first, last) = ("0".repeat(digits), "F".repeat(digits));
    let mut table = format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /DepaperMeaning def\n/CMapType 2 def\n\
         1 begincodespacerange\n<{first}> <{last}>\nendcodespacerange\n",
    );
    let texts: Vec<_> = texts.iter().collect();
    for block in texts.chunks(100) {
        table += &format!("{} beginbfchar\n", block.len());
        for (code, text) in block {
            let digits = if **code > 0xffff { 8 } else { digits };
            let units = text.encode_utf16().map(|unit| format!("{unit:04X}"));
            table += &format!("<{code:0digits$X}> <{}>\n", units.collect::<String>());
        }
        table += "endbfchar\n";
    }
    table + "endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n"
}

/// The one letter of a text. Two of the usual fonts join "fi" and "fl".
fn single(text: &str) -> Option<char> {
    let mut letters = text.chars();
    match (letters.next(), letters.next()) {
        (Some(letter), None) => Some(letter),
        _ => match text {
            "fi" => Some('ﬁ'),
            "fl" => Some('ﬂ'),
            _ => None,
        },
    }
}

/// Whether the table for the text and the name of a letter say the same.
fn is_same(text: &str, letter: char) -> bool {
    // Without a width of its own, or a space for a special use.
    let is_blank = |letter: char| {
        let has_no_width = matches!(letter, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}');
        letter.is_whitespace() || letter.is_control() || has_no_width
    };
    let joined = match letter {
        'ﬀ' => "ff",
        'ﬃ' => "ffi",
        'ﬄ' => "ffl",
        'Ĳ' => "IJ",
        'ĳ' => "ij",
        '…' => "...",
        _ => "",
    };
    let letter = usual_letter(letter);
    let same = |other| usual_letter(other) == letter;
    match text {
        "" => false,
        _ if letter == ' ' && text.chars().all(is_blank) => true,
        _ => text == joined || single(text).is_some_and(same),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_ways_to_write_a_letter_are_no_contradiction() {
        for (text, letter) in [
            ("a", 'a'),
            ("\u{b7}", '•'),
            ("\u{2003}", ' '),
            ("\u{200b}", ' '),
            ("\u{2028}", ' '),
            ("ffi", 'ﬃ'),
            ("fi", 'ﬁ'),
            ("ț", 'ţ'),
        ] {
            assert!(is_same(text, letter), "{text:?} {letter}");
        }
        for (text, letter) in [("m", 'µ'), ("£", '≤'), (" ", 'a'), ("ab", 'a'), ("", 'a')] {
            assert!(!is_same(text, letter), "{text:?} {letter}");
        }
    }

    #[test]
    fn the_name_says_what_the_codes_of_a_font_are() {
        for (family, names) in [
            (
                Family::Symbol,
                &["Symbol", "SymbolMT", "Symbol,Bold", "ABCDEF+Symbol-Regular"][..],
            ),
            (
                Family::Dingbats,
                &["ZapfDingbats", "ITCZapfDingbats-Medium"],
            ),
            (
                Family::Signs,
                &["Wingdings-Regular", "Webdings", "Symbol2", "SegoeUIEmoji"],
            ),
            // The last one has all letters, and signs in addition.
            (
                Family::Text,
                &["ArialMT", "Times New Roman", "SegoeUISymbol"],
            ),
            (Family::Other, &["Plates", "SimSun", ""]),
        ] {
            for name in names {
                assert_eq!(Family::of(name), family, "{name}");
            }
        }
    }
}
