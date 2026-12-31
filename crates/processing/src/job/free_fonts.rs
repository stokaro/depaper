//! Free fonts in place of the fonts that a PDF names and does not contain.
//!
//! PDFium has fonts of its own for this case, but they have only the letters
//! of Western Europe. It also looks for installed fonts, and takes one of them
//! only when it has the name that the PDF says, or when the PDF has one of the
//! public encodings for Chinese, Japanese or Korean. So `Arial` with Cyrillic
//! letters gets no font with Cyrillic, no matter what is installed.
//! Here Depaper answers the question of PDFium for a font instead.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use pdfium_render::prelude::*;
use read_fonts::{FontRef, TableProvider};

use super::glyph_names::{dingbat, symbol, usual_letter, windows_1252};
use super::named_fonts::SYMBOL_BY_LETTER;

/// It has the widths of Arial and Helvetica. PDFium also takes it for single
/// letters that another font does not have.
const SANS: [&str; 4] = [
    "LiberationSans-Regular.ttf",
    "LiberationSans-Bold.ttf",
    "LiberationSans-Italic.ttf",
    "LiberationSans-BoldItalic.ttf",
];
/// The widths of Times New Roman.
const SERIF: [&str; 4] = [
    "LiberationSerif-Regular.ttf",
    "LiberationSerif-Bold.ttf",
    "LiberationSerif-Italic.ttf",
    "LiberationSerif-BoldItalic.ttf",
];
/// The widths of Courier New.
const MONO: [&str; 4] = [
    "LiberationMono-Regular.ttf",
    "LiberationMono-Bold.ttf",
    "LiberationMono-Italic.ttf",
    "LiberationMono-BoldItalic.ttf",
];
/// Chinese and Japanese, also with rare signs that names have, and no other
/// letters.
const CHINESE: &str = "DroidSansFallbackFull.ttf";
/// Korean, and the usual Chinese and Japanese signs.
const KOREAN: &str = "DroidSansFallback.ttf";

fn all() -> impl Iterator<Item = &'static str> {
    let western = SANS.into_iter().chain(SERIF).chain(MONO);
    western.chain([CHINESE, KOREAN])
}

/// The installed files with the names above.
#[derive(Clone, Default)]
pub struct FreeFonts(HashMap<&'static str, PathBuf>);

impl FreeFonts {
    pub fn find(folders: &[PathBuf]) -> Self {
        let mut files = HashMap::new();
        for folder in folders {
            collect(folder, 4, &mut files);
        }
        Self(files)
    }

    pub fn original(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.get(name)?).ok()
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        let mut data = self.original(name)?;
        hide_macintosh_table(&mut data);
        Some(data)
    }

    /// The fonts for Chinese, Japanese and Korean that are there.
    pub fn asian(&self) -> impl Iterator<Item = Vec<u8>> {
        [CHINESE, KOREAN]
            .into_iter()
            .filter_map(|name| self.read(name))
    }

    /// Whether PDFium finds the letter when the replaced font does not have it.
    fn has_in_reserve(&self, letter: char) -> bool {
        self.read(SANS[0])
            .is_some_and(|data| has_letter(&data, letter) == Some(true))
    }
}

fn collect(folder: &Path, depth: usize, files: &mut HashMap<&'static str, PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() && depth > 0 {
            collect(&path, depth - 1, files);
        } else if let Some(name) = all().find(|name| path.ends_with(name)) {
            files.entry(name).or_insert(path);
        }
    }
}

impl PdfiumCustomFontProvider for FreeFonts {
    fn provide(
        &mut self,
        request: PdfiumCustomFontProviderRequest,
    ) -> Option<PdfiumCustomFontProviderResponse> {
        let name = similar(&request)?;
        let data = self.read(name)?;
        let place = all().position(|other| other == name)?;
        Some(PdfiumCustomFontProviderResponse {
            // Zero means that there is no font.
            id: place as u64 + 1,
            font_face: name.into(),
            character_set: request.character_set,
            data,
        })
    }
}

/// The font that looks most like the wanted one.
fn similar(request: &PdfiumCustomFontProviderRequest) -> Option<&'static str> {
    use PdfFontCharacterSet as Set;
    match request.character_set {
        Set::JapaneseShiftJis | Set::ChineseGb2312 | Set::ChineseBig5 => return Some(CHINESE),
        Set::KoreanHangul => return Some(KOREAN),
        // PDFium asks a second time, without this mark.
        Set::Symbol => return None,
        _ => {}
    }
    let name = request.font_face.to_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    let is_bold = has(&["bold", "black", "heavy"])
        || matches!(
            request.weight,
            PdfFontWeight::Weight600
                | PdfFontWeight::Weight700Bold
                | PdfFontWeight::Weight800
                | PdfFontWeight::Weight900
        );
    let is_italic = request.is_italic || has(&["italic", "oblique"]);
    let family = if request.is_fixed_pitch || has(&["courier", "mono", "consol", "typewriter"]) {
        MONO
    // The library always says that the font has no serifs.
    } else if has(&["sans"]) {
        SANS
    } else if has(&[
        "times",
        "serif",
        "roman",
        "georgia",
        "garamond",
        "cambria",
        "palatino",
        "bookman",
        "antiqua",
        "century",
        "minion",
        "caslon",
        "baskerville",
        "bodoni",
        "didot",
    ]) {
        SERIF
    } else {
        SANS
    };
    Some(family[usize::from(is_bold) + 2 * usize::from(is_italic)])
}

/// For a font with the mark for symbols, PDFium takes the letters of the old
/// Macintosh from this table, although the PDF names its letters. Without the
/// table it goes by the names.
fn hide_macintosh_table(data: &mut [u8]) -> Option<()> {
    let number = |data: &[u8], at: usize, size: usize| {
        let bytes = data.get(at..at + size)?.iter();
        Some(bytes.fold(0, |number, byte| number << 8 | usize::from(*byte)))
    };
    let count = number(data, 4, 2)?;
    let entry = (0..count).map(|index| 12 + 16 * index);
    let entry = entry
        .into_iter()
        .find(|entry| data.get(*entry..entry + 4) == Some(b"cmap"))?;
    let table = number(data, entry + 8, 4)?;
    for index in 0..number(data, table + 2, 2)? {
        let platform = table + 4 + 8 * index;
        if number(data, platform, 2)? == 1 {
            // No system has this number.
            data.get_mut(platform..platform + 2)?.fill(0xff);
        }
    }
    Some(())
}

/// Nothing if the data is not a font that Depaper can read.
fn has_letter(data: &[u8], letter: char) -> Option<bool> {
    let table = FontRef::new(data).ok()?.cmap().ok()?;
    Some(
        table
            .map_codepoint(letter)
            .is_some_and(|glyph| glyph.to_u32() != 0),
    )
}

/// A font that PDFium draws in place of a missing one.
pub struct Replacement<'a> {
    name: String,
    data: Vec<u8>,
    free: &'a FreeFonts,
}

impl<'a> Replacement<'a> {
    /// `name` is the one in the PDF, and `data` the font that PDFium took.
    pub fn new(name: String, data: Vec<u8>, free: &'a FreeFonts) -> Self {
        Self { name, data, free }
    }

    /// Whether PDFium shows this letter, and not an empty place or a box.
    pub fn has(&self, letter: char) -> bool {
        // Here the code chooses the sign, and `letter` can be a similar one.
        let is_in = |codes: fn(u8) -> Option<char>| {
            let mut all = (0..=255).filter_map(codes);
            all.any(|sign| usual_letter(sign) == usual_letter(letter))
        };
        match has_letter(&self.data, letter) {
            Some(true) => true,
            Some(false) => {
                has_letter(&self.data, 'A') == Some(false) && self.free.has_in_reserve(letter)
            }
            // A font that PDFium has inside. It has these two complete.
            None if self.name == "Symbol" => is_in(symbol),
            None if self.name == "ZapfDingbats" => is_in(dingbat),
            None if self.name == SYMBOL_BY_LETTER => {
                let has_no_name = matches!(letter, '〈' | '〉' | '\u{239b}'..='\u{23d0}');
                let is_similar = matches!(
                    letter,
                    'μ' | '\u{2126}' | '∆' | '∕' | '\u{2329}' | '\u{232a}'
                );
                let mut signs = (0..=255).filter_map(symbol);
                let is_there = !has_no_name && signs.any(|sign| sign == letter);
                is_there || is_similar || self.free.has_in_reserve(letter)
            }
            None => (0x20..=0xff).any(|code| windows_1252(code) == letter),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(face: &str, character_set: PdfFontCharacterSet) -> PdfiumCustomFontProviderRequest {
        PdfiumCustomFontProviderRequest {
            font_face: face.into(),
            character_set,
            weight: PdfFontWeight::Weight400Normal,
            is_italic: false,
            is_fixed_pitch: false,
            is_serif: false,
            is_cursive: false,
        }
    }

    #[test]
    fn a_usual_font_gets_the_free_one_with_its_widths() {
        for (face, file) in [
            ("ArialMT", "LiberationSans-Regular.ttf"),
            ("Helvetica-Bold", "LiberationSans-Bold.ttf"),
            (
                "TimesNewRomanPS-BoldItalicMT",
                "LiberationSerif-BoldItalic.ttf",
            ),
            ("Courier New", "LiberationMono-Regular.ttf"),
            ("MS Sans Serif", "LiberationSans-Regular.ttf"),
            ("Frutiger", "LiberationSans-Regular.ttf"),
        ] {
            let request = wanted(face, PdfFontCharacterSet::Ansi);
            assert_eq!(similar(&request), Some(file), "{face}");
        }
        let asian = wanted("Batang", PdfFontCharacterSet::KoreanHangul);
        assert_eq!(similar(&asian), Some(KOREAN));
        let asian = wanted("SimSun", PdfFontCharacterSet::ChineseGb2312);
        assert_eq!(similar(&asian), Some(CHINESE));
        let signs = wanted("Wingdings", PdfFontCharacterSet::Symbol);
        assert_eq!(similar(&signs), None);
    }

    #[test]
    fn the_own_fonts_of_pdfium_have_only_western_letters() {
        let free = FreeFonts::default();
        let font = |name: &str| Replacement::new(name.into(), Vec::new(), &free);
        let has = |letter| font("ArialMT").has(letter);
        assert!(['A', 'ü', '€', 'š'].into_iter().all(has));
        assert!(!['ł', 'Ж', 'α', '中'].into_iter().any(has));
        assert!(font("Symbol").has('α') && !font("Symbol").has('ü'));
        assert!(font("ZapfDingbats").has('✓') && !font("ZapfDingbats").has('α'));
    }

    #[test]
    fn a_damaged_font_is_no_reason_to_stop() {
        for data in [&b""[..], b"\0\x01\0\0\xff\xff", &[0xff; 64]] {
            let mut data = data.to_vec();
            hide_macintosh_table(&mut data);
            assert_eq!(has_letter(&data, 'A'), None);
        }
    }
}
