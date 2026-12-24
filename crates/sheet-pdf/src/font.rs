//! The fonts of a sheet. GridCraft knows only the standard fonts of PDF, and
//! each of them stands here for an installed font with the same widths.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use wordcraft_fonts::{FontDb, FontFace};

use crate::line::{Line, TextDirection};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Font {
    #[default]
    Helvetica,
    HelveticaBold,
    HelveticaOblique,
    HelveticaBoldOblique,
    TimesRoman,
    TimesBold,
    TimesItalic,
    TimesBoldItalic,
    Courier,
    CourierBold,
    CourierOblique,
    CourierBoldOblique,
    /// Signs of mathematics.
    Symbol,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Family {
    #[default]
    Sans,
    Serif,
    Mono,
}

impl Font {
    pub fn styled(family: Family, bold: bool, italic: bool) -> Self {
        match (family, bold, italic) {
            (Family::Sans, false, false) => Self::Helvetica,
            (Family::Sans, true, false) => Self::HelveticaBold,
            (Family::Sans, false, true) => Self::HelveticaOblique,
            (Family::Sans, true, true) => Self::HelveticaBoldOblique,
            (Family::Serif, false, false) => Self::TimesRoman,
            (Family::Serif, true, false) => Self::TimesBold,
            (Family::Serif, false, true) => Self::TimesItalic,
            (Family::Serif, true, true) => Self::TimesBoldItalic,
            (Family::Mono, false, false) => Self::Courier,
            (Family::Mono, true, false) => Self::CourierBold,
            (Family::Mono, false, true) => Self::CourierOblique,
            (Family::Mono, true, true) => Self::CourierBoldOblique,
        }
    }

    /// The family that looks most like the font with this name.
    pub fn family_for(name: &str) -> Family {
        let name = name.to_lowercase();
        let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
        if has(&["courier", "mono", "consolas", "menlo", "typewriter"]) {
            Family::Mono
        } else if has(&["sans"]) {
            Family::Sans
        } else if has(&[
            "times", "serif", "roman", "cambria", "georgia", "garamond", "palatino", "bookman",
            "century", "caladea", "tinos",
        ]) {
            Family::Serif
        } else {
            Family::Sans
        }
    }

    /// The family, and whether it is bold and italic.
    pub(crate) fn style(self) -> (Family, bool, bool) {
        for family in [Family::Sans, Family::Serif, Family::Mono] {
            for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
                if Self::styled(family, bold, italic) == self {
                    return (family, bold, italic);
                }
            }
        }
        // The signs of mathematics.
        (Family::Serif, false, false)
    }

    /// Whether an installed font has this letter.
    pub fn can_encode(self, letter: char) -> bool {
        // Only formulas ask for it, and take the font of the text otherwise.
        self != Self::Symbol && self.face_with(letter).is_some()
    }

    /// In thousandths of the size of the font.
    pub fn char_width(self, letter: char) -> u16 {
        static KNOWN: LazyLock<Mutex<HashMap<(Font, char), u16>>> = LazyLock::new(Mutex::default);
        let key = (self, letter);
        let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(width) = known().get(&key) {
            return *width;
        }
        let mut text = [0; 4];
        let line = Line::new(self, letter.encode_utf8(&mut text), TextDirection::Auto);
        let width = (line.width() * 1000.0).round() as u16;
        known().insert(key, width);
        width
    }

    /// The font for most letters.
    pub(crate) fn face(self) -> Arc<FontFace> {
        static KNOWN: LazyLock<Mutex<HashMap<Font, Arc<FontFace>>>> = LazyLock::new(Mutex::default);
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        let face = known.entry(self).or_insert_with(|| {
            let (family, bold, italic) = self.style();
            let names = match family {
                Family::Sans => ["Liberation Sans", "Arimo", "Arial"],
                Family::Serif => ["Liberation Serif", "Tinos", "Times New Roman"],
                Family::Mono => ["Liberation Mono", "Cousine", "Courier New"],
            };
            let style = match (bold, italic) {
                (false, false) => "Regular",
                (true, false) => "Bold",
                (false, true) => "Italic",
                (true, true) => "Bold Italic",
            };
            let fonts = FontDb::global();
            let is_there = |name: &&str| fonts.has_family(name);
            fonts.face(names.into_iter().find(is_there).unwrap_or(names[0]), style)
        });
        face.clone()
    }

    /// Nothing if no installed font has the letter.
    pub(crate) fn face_with(self, letter: char) -> Option<Arc<FontFace>> {
        let face = self.face();
        if face.covers(letter) {
            return Some(face);
        }
        let (_, bold, italic) = self.style();
        FontDb::global().fallback_styled(letter, face.id(), bold, italic)
    }
}
