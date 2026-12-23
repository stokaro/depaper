//! The invisible text over a page.

use std::collections::BTreeMap;
use std::io;

use super::geometry::Word;
use super::order::{as_drawn, runs_from_right};
use crate::pdf::{Dictionary, Object, Writer, compressed, write_object};

/// Width of each letter and the part below the line, in font sizes.
const LETTER_WIDTH: f32 = 0.5;
const BELOW_THE_LINE: f32 = 0.2;
/// Codes have two bytes, and 0 stands for a missing letter.
const MOST_SIGNS: usize = 60_000;

/// The font of the invisible text. It has one glyph for all letters, and a
/// table that says which letter, with its marks, each code stands for. The
/// glyph is a line without a width: it paints nothing, but it has a size.
/// PDFium, and so Chrome, does not find words that have no size.
pub struct LayerFont {
    codes: BTreeMap<String, u16>,
}

impl LayerFont {
    pub fn new() -> Self {
        Self {
            codes: BTreeMap::new(),
        }
    }

    pub fn is_used(&self) -> bool {
        !self.codes.is_empty()
    }

    /// The content of the layer. Each word is stretched to the width that it
    /// has in the picture. `matrix` and `height` belong to the upright page.
    pub fn text(&mut self, words: &[Word], matrix: [f32; 6], height: f32, name: &str) -> Vec<u8> {
        let mut content = Vec::new();
        if words.is_empty() {
            return content;
        }
        put(&mut content, &matrix.map(number), "cm", b"q\n");
        content.extend(b"BT\n3 Tr\n");
        let words = in_drawing_order(words);
        for (index, (word, signs)) in words.iter().enumerate() {
            let size = (word.bottom - word.top).max(1.0);
            let count = signs.len() as f32;
            let stretch = 100.0 * (word.right - word.left) / (count * size * LETTER_WIDTH);
            let baseline = height - word.bottom + size * BELOW_THE_LINE;
            put(&mut content, &[Object::name(name), number(size)], "Tf", b"");
            put(&mut content, &[number(stretch)], "Tz", b"");
            let place = [1.0, 0.0, 0.0, 1.0, word.left, baseline];
            put(&mut content, &place.map(number), "Tm", b"");
            self.show(&mut content, signs);
            // The space reaches to the next word, so that a selection has no gaps.
            let next = words.get(index + 1);
            let gap = next.map_or(0.0, |(next, _)| next.left - word.right);
            if next.is_some_and(|(next, _)| share_line(word, next)) && gap > 0.0 {
                let stretch = 100.0 * gap / (size * LETTER_WIDTH);
                put(&mut content, &[number(stretch)], "Tz", b"");
                self.show(&mut content, &[" ".into()]);
            }
        }
        content.extend(b"ET\nQ\n");
        content
    }

    /// PDF/A limits the length of a string, so a text without spaces can need
    /// several.
    fn show(&mut self, content: &mut Vec<u8>, signs: &[String]) {
        const LONGEST: usize = 10_000;
        let mut bytes = Vec::with_capacity(signs.len() * 2);
        for sign in signs {
            let code = self.code(sign);
            bytes.extend(code.to_be_bytes());
        }
        for part in bytes.chunks(LONGEST) {
            put(content, &[Object::Text(part.to_vec())], "Tj", b"");
        }
    }

    fn code(&mut self, sign: &str) -> u16 {
        if let Some(code) = self.codes.get(sign) {
            return *code;
        }
        // No document has so many. Without the limit, the codes would begin
        // again and stand for wrong letters.
        let sign = if self.codes.len() < MOST_SIGNS {
            sign
        } else {
            "\u{fffd}"
        };
        let next = self.codes.len() as u16 + 1;
        *self.codes.entry(sign.to_owned()).or_insert(next)
    }

    /// Writes the font with this number.
    pub fn write(&self, target: &mut Writer, id: u32) -> io::Result<()> {
        const NAME: &str = "DepaperLayer";
        let program = font_program();
        let entries = Dictionary::new().with("Length1", program.len() as i64);
        let program = target.add_stream(&compressed(entries, &program)?)?;
        let bounds: Vec<Object> = [0_i64, -200, 500, 800].map(Object::from).to_vec();
        let descriptor = Dictionary::new()
            .with("Type", Object::name("FontDescriptor"))
            .with("FontName", Object::name(NAME))
            .with("Flags", 4)
            .with("FontBBox", bounds)
            .with("ItalicAngle", 0)
            .with("Ascent", 800)
            .with("Descent", -200)
            .with("CapHeight", 800)
            .with("StemV", 80)
            .with("FontFile2", Object::Reference(program));
        let descriptor = target.add(descriptor)?;
        // Every code shows the glyph with the number 1.
        let glyphs = (0..=self.codes.len()).flat_map(|code| [0, u8::from(code > 0)]);
        let glyphs: Vec<u8> = glyphs.collect();
        let glyphs = target.add_stream(&compressed(Dictionary::new(), &glyphs)?)?;
        let system = Dictionary::new()
            .with("Registry", Object::Text(b"Adobe".to_vec()))
            .with("Ordering", Object::Text(b"Identity".to_vec()))
            .with("Supplement", 0);
        let child = Dictionary::new()
            .with("Type", Object::name("Font"))
            .with("Subtype", Object::name("CIDFontType2"))
            .with("BaseFont", Object::name(NAME))
            .with("CIDSystemInfo", system)
            .with("FontDescriptor", Object::Reference(descriptor))
            .with("DW", 500)
            .with("CIDToGIDMap", Object::Reference(glyphs));
        let child = target.add(child)?;
        let letters = compressed(Dictionary::new(), self.letters().as_bytes())?;
        let letters = target.add_stream(&letters)?;
        let font = Dictionary::new()
            .with("Type", Object::name("Font"))
            .with("Subtype", Object::name("Type0"))
            .with("BaseFont", Object::name(NAME))
            .with("Encoding", Object::name("Identity-H"))
            .with("DescendantFonts", vec![Object::Reference(child)])
            .with("ToUnicode", Object::Reference(letters));
        target.write(id, &font.into())
    }

    /// The table from codes to letters.
    fn letters(&self) -> String {
        let pairs = self.codes.iter();
        let mut pairs: Vec<_> = pairs.map(|(sign, code)| (*code, sign.as_str())).collect();
        pairs.sort_unstable();
        let mut map = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
             /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
             /CMapName /DepaperLetters def\n/CMapType 2 def\n\
             1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        for block in pairs.chunks(100) {
            map += &format!("{} beginbfchar\n", block.len());
            for (code, sign) in block {
                let units = sign.encode_utf16().map(|unit| format!("{unit:04X}"));
                let units: String = units.collect();
                map += &format!("<{code:04X}> <{units}>\n");
            }
            map += "endbfchar\n";
        }
        map + "endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n"
    }
}

/// A free name for the font in the resources of a page.
pub fn free_name(resources: &Dictionary) -> String {
    let fonts = resources.get("Font").and_then(Object::as_dictionary);
    let is_free = |name: &String| fonts.is_none_or(|fonts| !fonts.has(name));
    let mut names = (0..).map(|number| format!("DepaperLayer{number}"));
    names.find(is_free).unwrap_or_default()
}

fn number(value: f32) -> Object {
    Object::Real((f64::from(value) * 1000.0).round() / 1000.0)
}

fn put(content: &mut Vec<u8>, operands: &[Object], operator: &str, before: &[u8]) {
    content.extend(before);
    for operand in operands {
        write_object(content, operand);
        content.push(b' ');
    }
    content.extend(operator.as_bytes());
    content.push(b'\n');
}

/// The words with their letters, each line from left to right if it has
/// letters from right to left. Other lines keep their order.
fn in_drawing_order(words: &[Word]) -> Vec<(&Word, Vec<String>)> {
    let mut result = Vec::with_capacity(words.len());
    for line in words.chunk_by(share_line) {
        let from_right = runs_from_right(line.iter().flat_map(|word| word.text.chars()));
        let start = result.len();
        for word in line {
            result.push((word, as_drawn(&word.text, from_right)));
        }
        if from_right {
            result[start..].sort_by(|(a, _), (b, _)| a.left.total_cmp(&b.left));
        }
    }
    result
}

fn share_line(a: &Word, b: &Word) -> bool {
    b.top < a.bottom && b.bottom > a.top
}

/// A TrueType font with the missing glyph and the glyph for the letters, each
/// half a font size wide.
fn font_program() -> Vec<u8> {
    const EM: u16 = 1000;
    const BELOW: u16 = 200_u16.wrapping_neg();
    let words = |values: &[u16]| {
        let bytes = values.iter().flat_map(|value| value.to_be_bytes());
        bytes.collect::<Vec<u8>>()
    };
    let head = words(&[
        1, 0, 1, 0, // version, revision
        0, 0, 0x5f0f, 0x3cf5, // check sum of the file (set below), magic number
        0, EM, // flags, size
        0, 0, 0, 0, 0, 0, 0, 0, // created, changed
        0, BELOW, 500, 800, // the box around all glyphs
        0, 8, 2, 0, 0, // style, smallest size, direction, short offsets, format
    ]);
    let hhea = words(&[1, 0, 800, BELOW, 0, 500, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2]);
    let maxp = words(&[1, 0, 2, 2, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    let hmtx = words(&[500, 0, 500, 0]);
    let glyf = words(&[
        1, 0, BELOW, 500, 800, // one contour and its box
        1, 0, 0x0101, // the last point, no instructions, both points are on the line
        0, 500, BELOW, EM, // the way to each point, first across, then up
    ]);
    let loca = words(&[0, 0, glyf.len() as u16 / 2]);
    let tables = [
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
    let sum = |data: &[u8]| {
        data.chunks(4).fold(0_u32, |sum, part| {
            let mut word = [0; 4];
            word[..part.len()].copy_from_slice(part);
            sum.wrapping_add(u32::from_be_bytes(word))
        })
    };
    let count = tables.len() as u16;
    let mut font = words(&[1, 0, count, 64, 2, count * 16 - 64]);
    let mut offset = 12 + 16 * tables.len();
    let mut head_at = 0;
    for (name, data) in &tables {
        if *name == b"head" {
            head_at = offset;
        }
        font.extend(*name);
        font.extend(sum(data).to_be_bytes());
        font.extend((offset as u32).to_be_bytes());
        font.extend((data.len() as u32).to_be_bytes());
        offset += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        font.extend(data);
        font.resize(font.len().next_multiple_of(4), 0);
    }
    let adjustment = 0xb1b0_afba_u32.wrapping_sub(sum(&font));
    font[head_at + 8..head_at + 12].copy_from_slice(&adjustment.to_be_bytes());
    font
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, left: f32) -> Word {
        Word {
            text: text.into(),
            left,
            top: 10.0,
            right: left + 20.0,
            bottom: 20.0,
        }
    }

    #[test]
    fn the_same_letter_has_one_code_and_marks_stay_with_their_letter() {
        let mut font = LayerFont::new();
        let matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let words = [word("abba", 0.0), word("e\u{301}a", 30.0)];
        let content = font.text(&words, matrix, 100.0, "F");
        let content = String::from_utf8(content).unwrap();
        assert!(content.contains("<0001000200020001> Tj"), "{content}");
        // The letter with its mark is one sign, and the space is another one.
        assert_eq!(font.codes.len(), 4);
        assert!(font.letters().contains("<00650301>"));
        assert!(font.text(&[], matrix, 100.0, "F").is_empty());
    }

    #[test]
    fn a_word_from_right_to_left_is_drawn_from_its_end() {
        let mut font = LayerFont::new();
        font.text(&[word("שלום", 0.0)], [1.0; 6], 100.0, "F");
        // The last letter of the word stands at the left.
        assert_eq!(font.codes.get("ם"), Some(&1));
        assert_eq!(font.codes.get("ש"), Some(&4));
    }

    #[test]
    fn the_name_of_the_font_is_free() {
        let mut resources = Dictionary::new();
        assert_eq!(free_name(&resources), "DepaperLayer0");
        resources.inner("Font").set("DepaperLayer0", 1);
        assert_eq!(free_name(&resources), "DepaperLayer1");
    }
}
