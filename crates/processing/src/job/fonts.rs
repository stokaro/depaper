//! Checks that a font is embedded, and that it has each shown letter with the
//! width that the PDF says.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use read_fonts::ps::cff::CffFontRef;
use read_fonts::ps::type1::Type1Font;
use read_fonts::tables::cmap::{CmapSubtable, PlatformId};
use read_fonts::types::{Fixed, GlyphId, Tag};
use read_fonts::{FontRef, TableProvider};

use super::glyph_names::{Named, listed_letter};
use crate::pdf::{Checked, Dictionary, Object, PdfFile};
use crate::settings::Output;

/// The largest font file that is read. Fonts for Chinese and Japanese have
/// about 20 MB.
pub const LARGEST_FONT: usize = 64 << 20;

/// A font whose letters come from a font file.
pub struct Font {
    has_two_bytes: bool,
    widths: HashMap<u16, f64>,
    default_width: f64,
    glyphs: Glyphs,
    program: Program,
    seen: HashSet<u16>,
}

/// The way from a code to a glyph.
enum Glyphs {
    Table(HashMap<u16, u32>),
    /// The code is the number of the glyph.
    Same,
    /// Two bytes for each code.
    Map(Vec<u8>),
}

enum Program {
    /// The width of each glyph.
    TrueType(Vec<f64>),
    Type1(Box<Type1Font>),
    Cff(Vec<u8>),
}

/// A library for fonts reads what a stranger wrote.
fn guarded<T>(work: impl FnOnce() -> Option<T>) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok().flatten()
}

impl Font {
    /// `font` is a font of any kind but Type 3.
    pub fn new(
        file: &PdfFile,
        font: &Dictionary,
        output: Output,
        replacement: Option<&[u8]>,
    ) -> Checked<Self> {
        let name = file.entry(font, "BaseFont").and_then(Object::as_name);
        let name = name.ok_or("a font has no name")?;
        let name = crate::child::plain(&String::from_utf8_lossy(name));
        let kind = file.entry(font, "Subtype").and_then(Object::as_name);
        let made = match kind.unwrap_or_default() {
            b"Type0" => Self::composite(file, font, output),
            b"TrueType" => Self::true_type(file, font, output, replacement),
            b"Type1" | b"MMType1" => Self::type_1(file, font, output),
            _ => Err("has an unknown kind".into()),
        };
        made.map_err(|reason| format!("its font {name} {reason}"))
    }

    /// Codes already checked in a single-byte font.
    pub fn used(&self) -> impl Iterator<Item = u8> + '_ {
        self.seen.iter().filter_map(|&code| u8::try_from(code).ok())
    }

    /// Record just the first occurrence of a letter. If its page or
    /// form cannot be kept, it need not go into the subset.
    pub fn uses(&mut self, text: &[u8], mut first: impl FnMut(u8)) -> Checked<()> {
        for &byte in text {
            let code = u16::from(byte);
            if !self.seen.contains(&code) {
                self.shows_code(code)?;
                first(byte);
            }
        }
        Ok(())
    }

    pub fn forget(&mut self, code: u8) {
        self.seen.remove(&u16::from(code));
    }

    /// Checks the letters of a text.
    pub fn shows(&mut self, text: &[u8]) -> Checked<()> {
        if !self.has_two_bytes {
            return text
                .iter()
                .try_for_each(|code| self.shows_code(u16::from(*code)));
        }
        let (codes, []) = text.as_chunks::<2>() else {
            return Err("its text is damaged".into());
        };
        let mut codes = codes.iter();
        codes.try_for_each(|code| self.shows_code(u16::from_be_bytes(*code)))
    }

    fn shows_code(&mut self, code: u16) -> Checked<()> {
        if self.seen.contains(&code) {
            return Ok(());
        }
        let glyph = self.glyphs.of(code).filter(|glyph| *glyph != 0);
        let glyph = glyph.ok_or("a letter is missing in its font")?;
        let real = guarded(|| self.program.width(glyph));
        let real = real.ok_or("a letter is damaged in its font")?;
        let said = self
            .widths
            .get(&code)
            .copied()
            .unwrap_or(self.default_width);
        if (said - real).abs() > 1.0 {
            return Err("the widths of its font are wrong".into());
        }
        self.seen.insert(code);
        Ok(())
    }

    fn composite(file: &PdfFile, font: &Dictionary, output: Output) -> Checked<Self> {
        let damaged = || String::from("is damaged");
        let encoding = file.entry(font, "Encoding").and_then(Object::as_name);
        if encoding != Some(b"Identity-H") {
            return Err("has an encoding that Depaper does not know".into());
        }
        let child = child(file, font).ok_or_else(damaged)?;
        let kind = file.entry(child, "Subtype").and_then(Object::as_name);
        let (program, glyphs) = if kind == Some(b"CIDFontType2") {
            let data = font_file(file, child, "FontFile2")?.ok_or("is not embedded")?;
            let program = Program::true_type(&data).ok_or_else(damaged)?;
            let glyphs = match child.get("CIDToGIDMap") {
                Some(map) => match file.stream(map) {
                    Some(map) => Glyphs::Map(map.decoded(1 << 17)?),
                    None if file.resolve(map).as_name() == Some(b"Identity") => Glyphs::Same,
                    None => return Err(damaged()),
                },
                None => return Err(damaged()),
            };
            (program, glyphs)
        } else {
            let data = compact_file(file, child, &[b"CIDFontType0C"], output)?;
            let glyphs = guarded(|| glyphs_by_cid(&data)).ok_or_else(damaged)?;
            (Program::Cff(data), glyphs)
        };
        Ok(Self {
            has_two_bytes: true,
            widths: composite_widths(file, child).ok_or_else(damaged)?,
            default_width: file.number(child, "DW").unwrap_or(1000.0),
            glyphs,
            program,
            seen: HashSet::new(),
        })
    }

    fn true_type(
        file: &PdfFile,
        font: &Dictionary,
        output: Output,
        replacement: Option<&[u8]>,
    ) -> Checked<Self> {
        let damaged = || String::from("is damaged");
        let embedded = font_file(file, font, "FontFile2")?;
        let data = embedded
            .as_deref()
            .or(replacement)
            .ok_or("is not embedded")?;
        let descriptor = file
            .dictionary(font, "FontDescriptor")
            .ok_or_else(damaged)?;
        let flags = file.entry(descriptor, "Flags").and_then(Object::as_integer);
        let is_symbolic = flags.unwrap_or(0) & 4 != 0;
        let encoding = Encoding::of(file, font)?;
        let maps = guarded(|| Maps::new(data)).ok_or_else(damaged)?;
        let glyphs = match (is_symbolic, encoding) {
            (true, None) => {
                if output == Output::PdfA1 && maps.count != 1 {
                    return Err("has several tables of letters, which PDF/A-1 forbids".into());
                }
                let table = maps.symbols.as_ref();
                let table = table.or(maps.only.as_ref()).ok_or_else(damaged)?;
                let of = |code: u16| {
                    let places = [0xf000 + u32::from(code), u32::from(code)];
                    let glyph = places.iter().find_map(|place| table.get(place));
                    Some((code, *glyph?))
                };
                (0..=255).filter_map(of).collect()
            }
            (false, Some(encoding)) => {
                let named = encoding.base.filter(|base| *base != Named::Standard);
                let named = named.ok_or("has an encoding that PDF/A does not allow")?;
                let entries = file.dictionary(font, "Encoding");
                let has_list = entries.is_some_and(|entries| entries.has("Differences"));
                if output == Output::PdfA1 && has_list {
                    return Err("has a list of own letters, which PDF/A-1 forbids".into());
                }
                let differs = !encoding.differences.is_empty();
                if differs && maps.unicode.is_none() {
                    return Err("has own letters and no table for them".into());
                }
                encoding.true_type_glyphs(named, &maps)?
            }
            _ => return Err("does not say clearly which letters it has".into()),
        };
        Ok(Self {
            has_two_bytes: false,
            widths: simple_widths(file, font).ok_or_else(damaged)?,
            default_width: 0.0,
            glyphs: Glyphs::Table(glyphs),
            program: Program::true_type(data).ok_or_else(damaged)?,
            seen: HashSet::new(),
        })
    }

    fn type_1(file: &PdfFile, font: &Dictionary, output: Output) -> Checked<Self> {
        let damaged = || String::from("is damaged");
        let (program, letters) = type_1_program(file, font, output)?;
        let encoding = Encoding::of(file, font)?.unwrap_or_default();
        let glyph = |code: u8| {
            let own = || letters.own.get(&code).copied();
            let by_name = |name: &String| letters.by_name.get(name).copied();
            let glyph = match (encoding.differences.get(&code), encoding.base) {
                (Some(name), _) => by_name(name),
                (None, Some(base)) => base.names(code).iter().find_map(by_name),
                (None, None) => own(),
            };
            Some((u16::from(code), glyph?))
        };
        Ok(Self {
            has_two_bytes: false,
            widths: simple_widths(file, font).ok_or_else(damaged)?,
            default_width: 0.0,
            glyphs: Glyphs::Table((0..=255).filter_map(glyph).collect()),
            program,
            seen: HashSet::new(),
        })
    }
}

impl Glyphs {
    fn of(&self, code: u16) -> Option<u32> {
        match self {
            Self::Table(glyphs) => glyphs.get(&code).copied(),
            Self::Same => Some(code.into()),
            Self::Map(map) => {
                let at = usize::from(code) * 2;
                let glyph = [*map.get(at)?, *map.get(at + 1)?];
                Some(u16::from_be_bytes(glyph).into())
            }
        }
    }
}

fn thousandths(width: Fixed, units: i32) -> Option<f64> {
    (units > 0).then(|| width.to_f64() * 1000.0 / f64::from(units))
}

impl Program {
    fn true_type(data: &[u8]) -> Option<Self> {
        guarded(|| {
            let font = FontRef::new(data).ok()?;
            let units = f64::from(font.head().ok()?.units_per_em());
            let count = font.maxp().ok()?.num_glyphs();
            let widths = font.hmtx().ok()?;
            // A font without outlines shows nothing.
            font.data_for_tag(Tag::new(b"glyf"))?;
            let width = |glyph: u16| {
                let width = widths.advance(GlyphId::new(glyph.into()))?;
                Some(f64::from(width) * 1000.0 / units)
            };
            let widths = (0..count).map(width).collect::<Option<Vec<_>>>()?;
            (units > 0.0).then_some(Self::TrueType(widths))
        })
    }

    /// In thousandths of the font size.
    fn width(&self, glyph: u32) -> Option<f64> {
        let id = GlyphId::new(glyph);
        match self {
            Self::TrueType(widths) => widths.get(glyph as usize).copied(),
            Self::Type1(font) => thousandths(font.evaluate_width(id).ok()??, font.upem()),
            Self::Cff(data) => {
                let font = CffFontRef::new_cff(data, 0, None).ok()?;
                if glyph >= font.num_glyphs() {
                    return None;
                }
                let part = font.subfont(font.subfont_index(id)?, &[]).ok()?;
                thousandths(font.evaluate_width(&part, id, &[]).ok()??, font.upem())
            }
        }
    }
}

/// The entry `Encoding` of a font for single bytes.
#[derive(Default)]
struct Encoding {
    base: Option<Named>,
    differences: BTreeMap<u8, String>,
}

impl Encoding {
    fn of(file: &PdfFile, font: &Dictionary) -> Checked<Option<Self>> {
        let unknown = || String::from("has an encoding that Depaper does not know");
        let named = |name: &[u8]| Named::of(name).ok_or_else(unknown);
        match file.entry(font, "Encoding") {
            None => Ok(None),
            Some(Object::Name(name)) => Ok(Some(Self {
                base: Some(named(name)?),
                ..Self::default()
            })),
            Some(Object::Dictionary(entries)) => {
                let base = match file.entry(entries, "BaseEncoding") {
                    Some(base) => Some(named(base.as_name().ok_or_else(unknown)?)?),
                    None => None,
                };
                let differences = differences(file, entries).ok_or_else(unknown)?;
                Ok(Some(Self { base, differences }))
            }
            Some(_) => Err(unknown()),
        }
    }

    fn true_type_glyphs(&self, base: Named, maps: &Maps) -> Checked<HashMap<u16, u32>> {
        let mut glyphs = HashMap::new();
        for code in 0..=255_u8 {
            let letter = match self.differences.get(&code) {
                Some(name) => {
                    // PDF/A accepts only names from the public list.
                    let letter = listed_letter(name);
                    Some(letter.ok_or("has letters with own names")?)
                }
                None => base.letter(code),
            };
            let Some(letter) = letter else { continue };
            let glyph = match (&maps.unicode, &maps.macintosh) {
                (Some(table), _) => table.get(&u32::from(letter)),
                (None, Some(table)) => (0..=255_u8)
                    .find(|code| Named::Macintosh.letter(*code) == Some(letter))
                    .and_then(|code| table.get(&u32::from(code))),
                (None, None) => return Err("has no table of letters".into()),
            };
            glyphs.extend(glyph.map(|glyph| (u16::from(code), *glyph)));
        }
        Ok(glyphs)
    }
}

/// Groups of a code and the names for it and the next codes.
pub fn differences(file: &PdfFile, encoding: &Dictionary) -> Option<BTreeMap<u8, String>> {
    let mut result = BTreeMap::new();
    let mut code = 0;
    for item in file.array(encoding, "Differences").unwrap_or_default() {
        match file.resolve(item) {
            Object::Integer(start) => code = *start,
            Object::Name(name) => {
                let name = String::from_utf8(name.clone()).ok()?;
                result.insert(u8::try_from(code).ok()?, name);
                code += 1;
            }
            _ => return None,
        }
    }
    Some(result)
}

/// Return the byte codes that have actual glyphs in the Windows symbol
/// subtable. Normal Unicode tables also use the private area for other
/// purposes, so they cannot identify a symbol encoding.
pub(super) fn symbol_bytes(data: &[u8]) -> Option<Vec<u8>> {
    guarded(|| {
        let face = FontRef::new(data).ok()?;
        let count = u32::from(face.maxp().ok()?.num_glyphs());
        let cmap = face.cmap().ok()?;
        let mut records = cmap.encoding_records().iter();
        let symbol =
            records.find(|r| r.platform_id() == PlatformId::Windows && r.encoding_id() == 0)?;
        let table = symbol.subtable(cmap.offset_data()).ok()?;
        let mut codes = Vec::new();
        for byte in 0..=u8::MAX {
            let point = 0xf000 + u32::from(byte);
            if let Some(id) = table.map_codepoint(point)
                && (1..count).contains(&id.to_u32())
            {
                codes.push(byte);
            }
        }
        (!codes.is_empty()).then_some(codes)
    })
}

#[test]
fn a_symbol_table_is_distinct_from_an_ordinary_character_map() {
    let data = include_bytes!("../../../test-documents/fonts/LiberationSans-Regular.ttf");
    assert_eq!(symbol_bytes(data), None);
    assert_eq!(symbol_bytes(&data[..80]), None);
    let mut font = data.to_vec();
    let mut records = font[12..].as_chunks::<16>().0.iter();
    let cmap = records.find(|row| row.starts_with(b"cmap")).unwrap();
    let at = u32::from_be_bytes(cmap[8..12].try_into().unwrap()) as usize;
    // A format 6 subtable at U+F06C. Glyph zero and a glyph beyond
    // the end of the font are absent.
    let words = [0_u16, 1, 3, 0, 0, 12, 6, 16, 0, 0xf06c, 3, 0, 119, 65535];
    let bytes: Vec<_> = words.into_iter().flat_map(u16::to_be_bytes).collect();
    font[at..at + bytes.len()].copy_from_slice(&bytes);
    assert_eq!(symbol_bytes(&font), Some(vec![b'm']));
    font[at + 7] = 1;
    assert_eq!(symbol_bytes(&font), None);
}

/// The tables of a TrueType font from letters to glyphs.
struct Maps {
    count: usize,
    unicode: Option<HashMap<u32, u32>>,
    symbols: Option<HashMap<u32, u32>>,
    macintosh: Option<HashMap<u32, u32>>,
    /// The only table of the font.
    only: Option<HashMap<u32, u32>>,
}

impl Maps {
    fn new(data: &[u8]) -> Option<Self> {
        let font = FontRef::new(data).ok()?;
        let cmap = font.cmap().ok()?;
        let records = cmap.encoding_records();
        let table = |platform: PlatformId, encoding: u16| {
            let mut records = records.iter();
            let record = records.find(|record| {
                record.platform_id() == platform && record.encoding_id() == encoding
            })?;
            let table = record.subtable(cmap.offset_data()).ok()?;
            Some(letters(&table))
        };
        let only = match records {
            [record] => record.subtable(cmap.offset_data()).ok(),
            _ => None,
        };
        Some(Self {
            count: records.len(),
            unicode: table(PlatformId::Windows, 1),
            symbols: table(PlatformId::Windows, 0),
            macintosh: table(PlatformId::Macintosh, 0),
            only: only.map(|table| letters(&table)),
        })
    }
}

/// All letters that a code of one byte can stand for are in the first plane.
fn letters(table: &CmapSubtable<'_>) -> HashMap<u32, u32> {
    let glyph = |letter: u32| Some((letter, table.map_codepoint(letter)?.to_u32()));
    (0..=0xffff).filter_map(glyph).collect()
}

/// The glyphs of a Type 1 font by the names of the letters, and by the codes
/// of the font itself.
struct Letters {
    by_name: HashMap<String, u32>,
    own: HashMap<u8, u32>,
}

fn type_1_program(
    file: &PdfFile,
    font: &Dictionary,
    output: Output,
) -> Checked<(Program, Letters)> {
    let damaged = || String::from("is damaged");
    if let Some(data) = font_file(file, font, "FontFile")? {
        let read = guarded(|| {
            let font = Type1Font::new(&data).ok()?;
            let names = font.glyph_names();
            let by_name = names
                .map(|(glyph, name)| (name.to_owned(), glyph.to_u32()))
                .collect();
            let encoding = font.encoding();
            let own = |code: u8| Some((code, encoding.as_ref()?.map(code)?.to_u32()));
            let own = (0..=255).filter_map(own).collect();
            let is_simple = !font.is_cid_keyed();
            is_simple.then_some((Program::Type1(Box::new(font)), Letters { by_name, own }))
        });
        return read.ok_or_else(damaged);
    }
    let data = compact_file(file, font, &[b"Type1C"], output)?;
    let letters = guarded(|| {
        let font = CffFontRef::new_cff(&data, 0, None).ok()?;
        if font.is_cid() {
            return None;
        }
        let name = |(glyph, id): (GlyphId, _)| {
            let name = std::str::from_utf8(font.string(id)?).ok()?;
            Some((name.to_owned(), glyph.to_u32()))
        };
        let by_name = font.charset()?.iter().filter_map(name).collect();
        let encoding = font.encoding();
        let own = |code: u8| Some((code, encoding.as_ref()?.map(code)?.to_u32()));
        let own = (0..=255).filter_map(own).collect();
        Some(Letters { by_name, own })
    });
    Ok((Program::Cff(data), letters.ok_or_else(damaged)?))
}

/// The font in the entry `FontFile3`, without a frame of the kind OpenType.
fn compact_file(
    file: &PdfFile,
    font: &Dictionary,
    kinds: &[&[u8]],
    output: Output,
) -> Checked<Vec<u8>> {
    let data = font_file(file, font, "FontFile3")?.ok_or("is not embedded")?;
    let descriptor = file.dictionary(font, "FontDescriptor");
    let stream = descriptor.and_then(|entries| file.stream(entries.get("FontFile3")?));
    let kind = stream.and_then(|stream| file.entry(stream.dictionary, "Subtype"));
    match kind.and_then(Object::as_name).unwrap_or_default() {
        kind if kinds.contains(&kind) => Ok(data),
        b"OpenType" if output != Output::PdfA1 => {
            let table = guarded(|| {
                let font = FontRef::new(&data).ok()?;
                let table = font.data_for_tag(Tag::new(b"CFF "))?;
                Some(table.as_bytes().to_vec())
            });
            table.ok_or_else(|| "is of a kind that Depaper does not know".into())
        }
        _ => Err("is of a kind that Depaper does not know".into()),
    }
}

/// The letters of a CFF font for two bytes. If it has no numbers for its
/// letters, the code is the number of the glyph.
fn glyphs_by_cid(data: &[u8]) -> Option<Glyphs> {
    let font = CffFontRef::new_cff(data, 0, None).ok()?;
    if !font.is_cid() {
        return Some(Glyphs::Same);
    }
    let letters = font.charset()?;
    let glyph = |(glyph, id): (GlyphId, read_fonts::ps::Sid)| (id.to_u16(), glyph.to_u32());
    Some(Glyphs::Table(letters.iter().map(glyph).collect()))
}

/// The font below a font for two bytes.
pub fn child<'a>(file: &'a PdfFile, font: &'a Dictionary) -> Option<&'a Dictionary> {
    let children = file.array(font, "DescendantFonts")?;
    file.resolve(children.first()?).as_dictionary()
}

fn font_file(file: &PdfFile, font: &Dictionary, key: &str) -> Checked<Option<Vec<u8>>> {
    let Some(descriptor) = file.dictionary(font, "FontDescriptor") else {
        return Ok(None);
    };
    let stream = descriptor.get(key).and_then(|object| file.stream(object));
    let data = stream.map(|stream| stream.decoded(LARGEST_FONT));
    data.transpose().map_err(|_| "is damaged".into())
}

/// The entries `FirstChar` and `Widths`.
pub fn simple_widths(file: &PdfFile, font: &Dictionary) -> Option<HashMap<u16, f64>> {
    let code = |key| u8::try_from(file.entry(font, key)?.as_integer()?).ok();
    let (first, last) = (code("FirstChar")?, code("LastChar")?);
    let widths = file.array(font, "Widths")?;
    let is_complete = widths.len() == usize::from(last.checked_sub(first)?) + 1;
    let width = |(code, width)| Some((code, file.resolve(width).as_number()?));
    let widths = (u16::from(first)..).zip(widths).map(width);
    if is_complete { widths.collect() } else { None }
}

/// The `W` entry: groups of `first [w w w]` and `first last w`.
pub fn composite_widths(file: &PdfFile, font: &Dictionary) -> Option<HashMap<u16, f64>> {
    let mut widths = HashMap::new();
    let mut entries = file.array(font, "W").unwrap_or_default().iter();
    let code = |object: &Object| u16::try_from(file.resolve(object).as_integer()?).ok();
    while let Some(first) = entries.next() {
        let first = code(first)?;
        let next = entries.next()?;
        if let Some(list) = file.resolve(next).as_array() {
            for (code, width) in (first..).zip(list) {
                widths.insert(code, file.resolve(width).as_number()?);
            }
        } else {
            let width = file.resolve(entries.next()?).as_number()?;
            widths.extend((first..=code(next)?).map(|code| (code, width)));
        }
    }
    Some(widths)
}

/// What PDF/A-1 wants to know about the letters of an embedded font. The other
/// parts allow a font without it.
pub enum Contents {
    /// The names of all letters, for the entry `CharSet`.
    Names(Vec<u8>),
    /// One bit for each code, for the entry `CIDSet`.
    Codes(Vec<u8>),
}

pub fn contents(file: &PdfFile, font: &Dictionary) -> Checked<Option<Contents>> {
    let damaged = || String::from("a font is damaged");
    let kind = file.entry(font, "Subtype").and_then(Object::as_name);
    match kind.unwrap_or_default() {
        b"Type1" | b"MMType1" => {
            let (_, letters) = type_1_program(file, font, Output::PdfA1)?;
            let mut names: Vec<_> = letters.by_name.into_keys().collect();
            names.retain(|name| name != ".notdef");
            names.sort_unstable();
            let names = names
                .into_iter()
                .flat_map(|name| format!("/{name}").into_bytes());
            Ok(Some(Contents::Names(names.collect())))
        }
        b"Type0" => {
            let child = child(file, font).ok_or_else(damaged)?;
            let present = codes(file, child).ok_or_else(damaged)?;
            let size = present
                .iter()
                .max()
                .map_or(0, |most| usize::from(*most) + 1);
            let mut bits = vec![0_u8; size.div_ceil(8).max(1)];
            for code in present.into_iter().chain([0]) {
                bits[usize::from(code / 8)] |= 0x80 >> (code % 8);
            }
            Ok(Some(Contents::Codes(bits)))
        }
        _ => Ok(None),
    }
}

/// All codes that a font for two bytes has.
fn codes(file: &PdfFile, font: &Dictionary) -> Option<Vec<u16>> {
    if let Some(data) = font_file(file, font, "FontFile2").ok()? {
        let map = font.get("CIDToGIDMap").and_then(|map| file.stream(map));
        if let Some(map) = map {
            let map = map.decoded(1 << 17).ok()?;
            let glyphs = (0..=u16::MAX).zip(map.as_chunks::<2>().0);
            let present = glyphs.filter(|(_, glyph)| **glyph != [0, 0]);
            return Some(present.map(|(code, _)| code).collect());
        }
        let count = guarded(|| Some(FontRef::new(&data).ok()?.maxp().ok()?.num_glyphs()))?;
        return Some((0..count).collect());
    }
    let data = compact_file(file, font, &[b"CIDFontType0C"], Output::PdfA1).ok()?;
    guarded(|| match glyphs_by_cid(&data)? {
        Glyphs::Table(glyphs) => Some(glyphs.into_keys().collect()),
        _ => {
            let count = CffFontRef::new_cff(&data, 0, None).ok()?.num_glyphs();
            Some((0..u16::try_from(count).ok()?).collect())
        }
    })
}
