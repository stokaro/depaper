//! A small, verified set of replacements for absent TrueType programs.
//! Use the font of the preview with the original codes and widths.

use std::collections::HashMap;
use std::rc::Rc;

use read_fonts::FontRef;
use read_fonts::collections::IntSet;
use sha2::{Digest, Sha256};
use skera::{Plan, SubsetFlags};

use super::free_fonts::FreeFonts;
use super::glyph_names::windows_1252;
use super::named_fonts;
use crate::pdf::{Dictionary, PdfFile};

pub struct Face {
    pub original: &'static str,
    pub subset: &'static str,
    pub file: &'static str,
    sha256: &'static str,
}

// Debian 13, fonts-liberation 1:2.1.5-3, SIL Open Font License 1.1.
// A local file with the same name might not be ours to distribute.
const FACES: &[Face] = &[
    Face {
        original: "ArialMT",
        subset: "DEPAPA+LiberationSans",
        file: "LiberationSans-Regular.ttf",
        sha256: "bade59d822652f76e6941aa87b40a87c13d1cc70db98ededb5011127efafd1d3",
    },
    Face {
        original: "Arial-BoldMT",
        subset: "DEPAPB+LiberationSans-Bold",
        file: "LiberationSans-Bold.ttf",
        sha256: "1b5f2da6f4cadce4c05b9ecebe3a6fcd374eb95ae443605e799f4c3287978939",
    },
    Face {
        original: "Arial-ItalicMT",
        subset: "DEPAPC+LiberationSans-Italic",
        file: "LiberationSans-Italic.ttf",
        sha256: "93ff5260834141b6f9d8f2b846d427f3a5dc492dbdce8ebdad406e38a38f34bb",
    },
    Face {
        original: "Arial-BoldItalicMT",
        subset: "DEPAPD+LiberationSans-BoldItalic",
        file: "LiberationSans-BoldItalic.ttf",
        sha256: "352e9dc2be89f210dbd3c0fd5dfaf97135de70e0beb5f22378601861462493a7",
    },
    Face {
        original: "TimesNewRomanPSMT",
        subset: "DEPAPE+LiberationSerif",
        file: "LiberationSerif-Regular.ttf",
        sha256: "9caef765d2e891c10dd73658894f01e660fe0c1c83e0bda7d6edf561d8f623d4",
    },
    Face {
        original: "TimesNewRomanPS-BoldMT",
        subset: "DEPAPF+LiberationSerif-Bold",
        file: "LiberationSerif-Bold.ttf",
        sha256: "443a4dbd694b6e4689925947b456e0532e10b19c90fa32eb39ea6c2cd9db9ebd",
    },
    Face {
        original: "TimesNewRomanPS-ItalicMT",
        subset: "DEPAPG+LiberationSerif-Italic",
        file: "LiberationSerif-Italic.ttf",
        sha256: "de18fe26337e03241952dca46398d5b66f3c5738d080bfd284f66e67b926f597",
    },
    Face {
        original: "TimesNewRomanPS-BoldItalicMT",
        subset: "DEPAPH+LiberationSerif-BoldItalic",
        file: "LiberationSerif-BoldItalic.ttf",
        sha256: "4b2635d2ec4d992373dcae577c742a98ecfd841ffc1b8a103b5f10db163dbc7a",
    },
    Face {
        original: "CourierNewPSMT",
        subset: "DEPAPI+LiberationMono",
        file: "LiberationMono-Regular.ttf",
        sha256: "5883330d94debd992952cd8f0571b225f478c2d797d3f36c7521b0a5c9bde0f2",
    },
    Face {
        original: "CourierNewPS-BoldMT",
        subset: "DEPAPJ+LiberationMono-Bold",
        file: "LiberationMono-Bold.ttf",
        sha256: "ddce09ee3483b2d5faf61f0baba8592e76e0ac6dd4ab36683e5334c288bf5eef",
    },
    Face {
        original: "CourierNewPS-ItalicMT",
        subset: "DEPAPK+LiberationMono-Italic",
        file: "LiberationMono-Italic.ttf",
        sha256: "016743fc425a1b61eb349c72c02f3da6a1349d1da7a5d9aded27321397eed955",
    },
    Face {
        original: "CourierNewPS-BoldItalicMT",
        subset: "DEPAPL+LiberationMono-BoldItalic",
        file: "LiberationMono-BoldItalic.ttf",
        sha256: "2ec6f3e5bd9b24c7fb04c229a1ee64f600e4072c03a041c96c2d62974c2ede2c",
    },
];

pub struct Substitute {
    pub face: &'static Face,
    pub data: Vec<u8>,
}

/// Prepare each face at most once in a document, including a failed lookup.
#[derive(Default)]
pub struct Substitutes<'a> {
    pub free: Option<&'a FreeFonts>,
    programs: HashMap<&'static str, Option<Rc<Substitute>>>,
}

impl Substitutes<'_> {
    pub fn prepared(&self) -> impl Iterator<Item = &Substitute> {
        FACES
            .iter()
            .filter_map(|face| self.programs.get(face.original)?.as_deref())
    }

    pub fn for_font(&mut self, file: &PdfFile, font: &Dictionary) -> Option<Rc<Substitute>> {
        let free = self.free?;
        let name = file.entry(font, "BaseFont")?.as_name()?;
        let face = FACES.iter().find(|face| face.original.as_bytes() == name)?;
        let descriptor = file.dictionary(font, "FontDescriptor")?;
        let flags = file.entry(descriptor, "Flags")?.as_integer()?;
        if file.entry(font, "Subtype")?.as_name()? != b"TrueType"
            || font.has("DescendantFonts")
            || file
                .entry(descriptor, "FontFamily")
                .is_some_and(|family| family.as_text().is_none())
            || file.entry(descriptor, "FontName")?.as_name()? != name
            || flags & (4 | 32) != 32
            || ["FontFile", "FontFile2", "FontFile3"]
                .iter()
                .any(|key| descriptor.has(key))
            || file.entry(font, "Encoding")?.as_name()? != b"WinAnsiEncoding"
            || !named_fonts::agrees(file, font, face.original)
        {
            return None;
        }
        let build = || {
            let bytes = free.original(face.file)?;
            let checksum: String = Sha256::digest(&bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            if checksum != face.sha256 {
                return None;
            }
            let data = subset(&bytes, 32..=255)?;
            Some(Rc::new(Substitute { face, data }))
        };
        self.programs
            .entry(face.original)
            .or_insert_with(build)
            .clone()
    }
}

/// First prepare the printable characters of the single-byte encoding.
/// Once all pages are known the same operation can trim it to the used
/// letters. Keep the names, the Unicode map and the license.
pub fn subset(data: &[u8], codes: impl Iterator<Item = u8>) -> Option<Vec<u8>> {
    let source = FontRef::new(data).ok()?;
    let letters = codes
        .map(windows_1252)
        // WinAnsi also names these glyphs as /space and /hyphen.
        .flat_map(|letter| {
            let alternate = match letter {
                '\u{a0}' => Some(' '),
                '\u{ad}' => Some('-'),
                _ => None,
            };
            std::iter::once(letter).chain(alternate)
        })
        .filter(|letter| !letter.is_control());
    let codes = letters.map(u32::from).collect();
    let drop = skera::DEFAULT_DROP_TABLES.iter().copied().collect();
    let plan = Plan::new(
        &IntSet::new(),
        &codes,
        &source,
        SubsetFlags::SUBSET_FLAGS_GLYPH_NAMES,
        &drop,
        &IntSet::new(),
        &IntSet::new(),
        &IntSet::all(),
        &IntSet::all(),
    );
    skera::subset_font(&source, &plan).ok()
}
