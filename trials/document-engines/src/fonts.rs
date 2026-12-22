//! Checks that a font is embedded, and that it has each shown letter with the
//! width that the PDF says.

use std::collections::HashMap;
use std::collections::HashSet;

use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use ttf_parser::{Face, GlyphId, PlatformId};

type Checked<T> = std::result::Result<T, String>;

/// The answer for one font. A font that cannot be used keeps its reason.
pub struct FontCheck(Checked<Font>);

struct Font {
    two_bytes: bool,
    widths: HashMap<u16, f64>,
    default_width: f64,
    /// The glyph and its real width for each code that the font can show.
    glyphs: Box<dyn Fn(u16) -> Option<(u16, f64)>>,
    seen: HashSet<u16>,
}

impl FontCheck {
    pub fn new(document: &Document, id: ObjectId) -> Self {
        Self(Font::new(document, id))
    }

    pub fn shows(&mut self, text: &[u8]) -> Checked<()> {
        let font = self.0.as_mut().map_err(|reason| reason.clone())?;
        let codes: Vec<u16> = if font.two_bytes {
            let (pairs, []) = text.as_chunks::<2>() else {
                return Err("its text is damaged".into());
            };
            let codes = pairs.iter().copied();
            codes.map(u16::from_be_bytes).collect()
        } else {
            text.iter().map(|byte| u16::from(*byte)).collect()
        };
        for code in codes {
            if !font.seen.insert(code) {
                continue;
            }
            let (glyph, real) = (font.glyphs)(code).ok_or("a letter is missing in its font")?;
            if glyph == 0 {
                return Err("a letter is missing in its font".into());
            }
            let said = font
                .widths
                .get(&code)
                .copied()
                .unwrap_or(font.default_width);
            if (said - real).abs() > 1.0 {
                return Err("the widths of its font are wrong".into());
            }
        }
        Ok(())
    }
}

impl Font {
    fn new(document: &Document, id: ObjectId) -> Checked<Self> {
        let font = document
            .get_dictionary(id)
            .map_err(|_| "a font is missing")?;
        let name = font
            .get(b"BaseFont")
            .and_then(Object::as_name)
            .unwrap_or(b"without a name");
        let name = String::from_utf8_lossy(name).into_owned();
        match font
            .get(b"Subtype")
            .and_then(Object::as_name)
            .unwrap_or_default()
        {
            b"Type3" => Err("it has a font of the kind Type 3".into()),
            b"Type0" => Self::composite(document, font, &name),
            b"TrueType" => Self::true_type(document, font, &name),
            _ if descriptor_has_file(document, font) => Err(format!(
                "the trial cannot check the kind of its font {name}"
            )),
            _ => Err(format!("its font {name} is not embedded")),
        }
    }

    fn composite(document: &Document, font: &Dictionary, name: &str) -> Checked<Self> {
        let damaged = || format!("its font {name} is damaged");
        let encoding = font.get(b"Encoding").and_then(Object::as_name);
        if !encoding.is_ok_and(|name| name == b"Identity-H") {
            return Err(format!(
                "the trial does not know the encoding of its font {name}"
            ));
        }
        let child = font
            .get_deref(b"DescendantFonts", document)
            .and_then(Object::as_array);
        let child = child
            .ok()
            .and_then(|fonts| fonts.first())
            .ok_or_else(damaged)?;
        let child = document
            .dereference(child)
            .and_then(|(_, child)| child.as_dict().cloned());
        let child = child.map_err(|_| damaged())?;
        let data = font_file(document, &child, b"FontFile2").ok_or_else(|| {
            format!("its font {name} is not embedded, or of a kind that the trial does not know")
        })?;
        let glyphs = glyph_widths(&data).ok_or_else(damaged)?;
        let map = match child.get_deref(b"CIDToGIDMap", document) {
            Ok(Object::Name(kind)) if kind == b"Identity" => None,
            Ok(Object::Stream(map)) => Some(map.get_plain_content().map_err(|_| damaged())?),
            _ => return Err(damaged()),
        };
        let glyph_of = move |code: u16| {
            let glyph = match &map {
                None => code,
                Some(map) => {
                    let at = usize::from(code) * 2;
                    u16::from_be_bytes([*map.get(at)?, *map.get(at + 1)?])
                }
            };
            Some((glyph, *glyphs.get(usize::from(glyph))?))
        };
        let default = child
            .get(b"DW")
            .and_then(Object::as_float_f64)
            .unwrap_or(1000.0);
        Ok(Self {
            two_bytes: true,
            widths: composite_widths(document, &child).ok_or_else(damaged)?,
            default_width: default,
            glyphs: Box::new(glyph_of),
            seen: HashSet::new(),
        })
    }

    fn true_type(document: &Document, font: &Dictionary, name: &str) -> Checked<Self> {
        let damaged = || format!("its font {name} is damaged");
        let data = font_file(document, font, b"FontFile2")
            .ok_or_else(|| format!("its font {name} is not embedded"))?;
        let descriptor = font
            .get_deref(b"FontDescriptor", document)
            .and_then(Object::as_dict);
        let flags = descriptor
            .and_then(|d| d.get(b"Flags"))
            .and_then(Object::as_i64)
            .unwrap_or(0);
        let symbolic = flags & 4 != 0;
        let encoding = font.get_deref(b"Encoding", document).ok();
        let face = Face::parse(&data, 0).map_err(|_| damaged())?;
        let widths = glyph_widths(&data).ok_or_else(damaged)?;
        let mut glyphs: HashMap<u16, u16> = HashMap::new();
        let tables = face.tables().cmap.ok_or_else(damaged)?.subtables;
        let table = |platform: PlatformId, encoding: u16| {
            tables
                .into_iter()
                .find(|t| t.platform_id == platform && t.encoding_id == encoding)
        };
        match (symbolic, encoding) {
            (false, Some(Object::Name(encoding)))
                if encoding == b"WinAnsiEncoding" || encoding == b"MacRomanEncoding" =>
            {
                let letter = if encoding == b"WinAnsiEncoding" {
                    windows_1252
                } else {
                    mac_roman
                };
                let unicode = table(PlatformId::Windows, 1);
                let mac = table(PlatformId::Macintosh, 0);
                for code in 0..=255_u8 {
                    let letter = letter(code);
                    let glyph = match (&unicode, &mac) {
                        (Some(table), _) => table.glyph_index(u32::from(letter)),
                        (None, Some(table)) => (0..=255_u8)
                            .find(|code| mac_roman(*code) == letter)
                            .and_then(|code| table.glyph_index(u32::from(code))),
                        (None, None) => return Err(damaged()),
                    };
                    glyphs.extend(glyph.map(|glyph| (u16::from(code), glyph.0)));
                }
            }
            (true, None) => {
                let symbol = table(PlatformId::Windows, 0);
                let only = (tables.len() == 1).then(|| tables.get(0)).flatten();
                let table = symbol.or(only).ok_or_else(damaged)?;
                for code in 0..=255_u32 {
                    let places = [0xf000 + code, code];
                    let glyph = places.iter().find_map(|place| table.glyph_index(*place));
                    glyphs.extend(glyph.map(|glyph| (code as u16, glyph.0)));
                }
            }
            _ => {
                return Err(format!(
                    "the trial does not know the encoding of its font {name}"
                ));
            }
        }
        let first = font.get(b"FirstChar").and_then(Object::as_i64).unwrap_or(0) as u16;
        let said = font
            .get_deref(b"Widths", document)
            .and_then(Object::as_array);
        let said = said.map_err(|_| damaged())?;
        let said = (first..).zip(said).filter_map(|(code, width)| {
            let (_, width) = document.dereference(width).ok()?;
            Some((code, width.as_float_f64().ok()?))
        });
        Ok(Self {
            two_bytes: false,
            widths: said.collect(),
            default_width: 0.0,
            glyphs: Box::new(move |code| {
                let glyph = *glyphs.get(&code)?;
                Some((glyph, *widths.get(usize::from(glyph))?))
            }),
            seen: HashSet::new(),
        })
    }
}

/// Adds the list of the characters that a font has. PDF/A-1 asks for it when
/// a font is reduced to the letters of the document. Simple fonts need none.
pub fn list_characters(document: &mut Document, font: &Object) -> Option<()> {
    let (_, font) = document.dereference(font).ok()?;
    let font = font.as_dict().ok()?;
    let Ok(children) = font.get_deref(b"DescendantFonts", document) else {
        return Some(());
    };
    let (_, child) = document
        .dereference(children.as_array().ok()?.first()?)
        .ok()?;
    let child = child.as_dict().ok()?;
    let glyphs = Face::parse(&font_file(document, child, b"FontFile2")?, 0)
        .ok()?
        .number_of_glyphs();
    let present: Vec<bool> = match child.get_deref(b"CIDToGIDMap", document) {
        Ok(Object::Stream(map)) => {
            let map = map.get_plain_content().ok()?;
            let (glyphs, _) = map.as_chunks::<2>();
            glyphs.iter().map(|glyph| *glyph != [0, 0]).collect()
        }
        _ => vec![true; glyphs.into()],
    };
    let mut bits = vec![0_u8; present.len().div_ceil(8)];
    for code in (0..present.len()).filter(|code| *code == 0 || present[*code]) {
        *bits.get_mut(code / 8)? |= 0x80 >> (code % 8);
    }
    let descriptor = child
        .get(b"FontDescriptor")
        .and_then(Object::as_reference)
        .ok()?;
    let list = document.add_object(Stream::new(Dictionary::new(), bits));
    document
        .get_object_mut(descriptor)
        .and_then(Object::as_dict_mut)
        .ok()?
        .set("CIDSet", list);
    Some(())
}

fn descriptor_has_file(document: &Document, font: &Dictionary) -> bool {
    [b"FontFile".as_slice(), b"FontFile2", b"FontFile3"]
        .iter()
        .any(|key| font_file(document, font, key).is_some())
}

fn font_file(document: &Document, font: &Dictionary, key: &[u8]) -> Option<Vec<u8>> {
    let descriptor = font
        .get_deref(b"FontDescriptor", document)
        .ok()?
        .as_dict()
        .ok()?;
    let file = descriptor.get_deref(key, document).ok()?.as_stream().ok()?;
    file.get_plain_content().ok()
}

/// The width of each glyph, in thousandths of the font size.
fn glyph_widths(data: &[u8]) -> Option<Vec<f64>> {
    let face = Face::parse(data, 0).ok()?;
    let em = f64::from(face.units_per_em());
    let widths = (0..face.number_of_glyphs())
        .map(|glyph| f64::from(face.glyph_hor_advance(GlyphId(glyph)).unwrap_or(0)) * 1000.0 / em);
    Some(widths.collect())
}

/// The `W` entry: groups of `first [w w w]` and `first last w`.
fn composite_widths(document: &Document, font: &Dictionary) -> Option<HashMap<u16, f64>> {
    let mut widths = HashMap::new();
    let Ok(entries) = font.get_deref(b"W", document) else {
        return Some(widths);
    };
    let mut entries = entries.as_array().ok()?.iter();
    while let Some(first) = entries.next() {
        let first = u16::try_from(first.as_i64().ok()?).ok()?;
        let (_, next) = document.dereference(entries.next()?).ok()?;
        if let Ok(list) = next.as_array() {
            for (code, width) in (first..).zip(list) {
                widths.insert(code, width.as_float_f64().ok()?);
            }
        } else {
            let last = u16::try_from(next.as_i64().ok()?).ok()?;
            let width = entries.next()?.as_float_f64().ok()?;
            widths.extend((first..=last).map(|code| (code, width)));
        }
    }
    Some(widths)
}

fn windows_1252(code: u8) -> char {
    const UPPER: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match code {
        0x80..=0x9f => UPPER[usize::from(code - 0x80)],
        _ => char::from(code),
    }
}

fn mac_roman(code: u8) -> char {
    const UPPER: &str = "\
        ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü\
        †°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø\
        ¿¡¬√ƒ≈∆«»…\u{a0}ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ\
        ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\u{f8ff}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";
    let upper = usize::from(code).checked_sub(0x80);
    upper
        .and_then(|index| UPPER.chars().nth(index))
        .unwrap_or(char::from(code))
}

#[cfg(test)]
mod tests {
    use super::mac_roman;

    #[test]
    fn the_table_of_the_old_macintosh_is_complete() {
        let letters: std::collections::HashSet<char> = (0..=255).map(mac_roman).collect();
        assert_eq!(letters.len(), 256);
        assert_eq!((mac_roman(0x8a), mac_roman(0xff)), ('ä', 'ˇ'));
    }
}
