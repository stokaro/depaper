//! The letters of the public codes for Chinese, Japanese and Korean.
//!
//! A PDF can name one of these lists, and then it needs no table for its text.
//! PDFium has the lists inside, but no function that tells them. So Depaper
//! writes a page with all codes, and reads what PDFium understands.

use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;
use std::path::Path;

use pdfium_render::prelude::*;

use super::viewer::has_meaning;
use crate::error::Result;
use crate::pdf::{Dictionary, Object, Writer, compressed};

/// The letters by the number of their code.
pub type Letters = HashMap<u32, char>;

/// Codes of one byte are in lines of their own, after those of two bytes.
const SHORT: [RangeInclusive<u8>; 2] = [0x20..=0x7e, 0xa1..=0xdf];
/// From one line to the next, for letters with a size of 1.
const LINE: f32 = 4.0;

/// Writes a PDF with a page for [`letters`]. Each code has the width 1.
pub fn write(file: &Path, encoding: &str, list: &str) -> Result<()> {
    let mut content = String::from("BT /F 1 Tf\n");
    let long = (0..=255).map(|first: u8| {
        let codes = (0..=255).map(|second: u8| format!("{first:02X}{second:02X}"));
        codes.collect()
    });
    let short = SHORT.map(|codes| codes.map(|code| format!("{code:02X}")).collect());
    for (line, codes) in long.chain(short).enumerate() {
        let codes: String = codes;
        content += &format!("1 0 0 1 0 {} Tm <{codes}> Tj\n", line as f32 * LINE);
    }
    content += "ET";
    let named = |kind: &str| Dictionary::new().with("Type", Object::name(kind));
    let numbers = |numbers: [i64; 4]| Object::from(numbers.map(Object::from).to_vec());
    let mut target = Writer::create(file, "1.7")?;
    let content = target.add_stream(&compressed(Dictionary::new(), content.as_bytes())?)?;
    let descriptor = named("FontDescriptor")
        .with("FontName", Object::name("Codes"))
        .with("Flags", 4)
        .with("FontBBox", numbers([0, -200, 1000, 900]))
        .with("ItalicAngle", 0)
        .with("Ascent", 900)
        .with("Descent", -200)
        .with("CapHeight", 700)
        .with("StemV", 80);
    let system = Dictionary::new()
        .with("Registry", Object::Text(b"Adobe".to_vec()))
        .with("Ordering", Object::Text(list.as_bytes().to_vec()))
        .with("Supplement", 0);
    let child = named("Font")
        .with("Subtype", Object::name("CIDFontType2"))
        .with("BaseFont", Object::name("Codes"))
        .with("CIDSystemInfo", system)
        .with("DW", 1000)
        .with("FontDescriptor", descriptor);
    let font = named("Font")
        .with("Subtype", Object::name("Type0"))
        .with("BaseFont", Object::name("Codes"))
        .with("Encoding", Object::name(encoding))
        .with("DescendantFonts", vec![child.into()]);
    let mut resources = Dictionary::new();
    resources.inner("Font").set("F", font);
    let tree = target.reserve();
    let page = named("Page")
        .with("Parent", Object::Reference(tree))
        .with("MediaBox", numbers([0, 0, 600, 1100]))
        .with("Resources", resources)
        .with("Contents", Object::Reference(content));
    let page = target.add(page)?;
    let pages = named("Pages")
        .with("Kids", vec![Object::Reference(page)])
        .with("Count", 1);
    target.write(tree, &pages.into())?;
    let catalog = named("Catalog").with("Pages", Object::Reference(tree));
    let catalog = target.add(catalog)?;
    target.finish(Dictionary::new().with("Root", Object::Reference(catalog)))?;
    Ok(())
}

/// Reads the page of [`write`].
pub fn letters(text: &PdfPageText<'_>) -> Letters {
    let mut lines = vec![BTreeMap::new(); 256 + SHORT.len()];
    for letter in text.chars().iter() {
        let Some(unicode) = letter.unicode_char() else {
            continue;
        };
        if letter.is_generated().unwrap_or(true) || unicode.is_control() {
            continue;
        }
        if let Ok((x, y)) = letter.origin()
            && let Some(line) = lines.get_mut((y.value / LINE).round() as usize)
        {
            let known = has_meaning(&letter).then_some(unicode);
            line.entry(x.value.round() as usize).or_insert(known);
        }
    }
    // A byte that starts no pair is a code of its own, and so this line has more
    // codes than the other ones.
    let has_pairs = |line: &BTreeMap<_, _>| line.keys().next_back().is_none_or(|last| *last < 256);
    // Otherwise all codes have two bytes.
    let has_short = !has_pairs(&lines[usize::from(b' ')]);
    let mut letters = Letters::new();
    let short = lines.split_off(256);
    for (first, line) in (0..).zip(lines) {
        if has_pairs(&line) {
            let codes = line.into_iter();
            let codes =
                codes.filter_map(|(second, known)| Some((first << 8 | second as u32, known?)));
            letters.extend(codes);
        }
    }
    for (codes, line) in SHORT.into_iter().zip(short) {
        let first = u32::from(*codes.start());
        if has_short && line.len() == codes.count() {
            let codes = line.into_iter();
            letters.extend(codes.filter_map(|(place, known)| Some((first + place as u32, known?))));
        }
    }
    letters
}
