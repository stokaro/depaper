//! Which letter a code stands for, and what a font calls this letter.

use read_fonts::ps::PredefinedEncoding;
use read_fonts::ps::agl;

/// The encodings that a PDF can refer to by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    Windows,
    Macintosh,
    Standard,
}

impl Named {
    pub fn of(name: &[u8]) -> Option<Self> {
        match name {
            b"WinAnsiEncoding" => Some(Self::Windows),
            b"MacRomanEncoding" => Some(Self::Macintosh),
            b"StandardEncoding" => Some(Self::Standard),
            _ => None,
        }
    }

    pub fn letter(self, code: u8) -> Option<char> {
        match self {
            Self::Windows => Some(windows_1252(code)),
            Self::Macintosh => Some(mac_roman(code)),
            Self::Standard => agl::name_to_char(PredefinedEncoding::Standard.name(code)),
        }
    }

    /// All names that a font can use for this code.
    pub fn names(self, code: u8) -> Vec<String> {
        if self == Self::Standard {
            return vec![PredefinedEncoding::Standard.name(code).into()];
        }
        let Some(letter) = self.letter(code) else {
            return Vec::new();
        };
        let mut names = names_of(letter);
        // The PDF standard gives these two codes the look of another letter.
        match letter {
            '\u{a0}' => names.insert(0, "space".into()),
            '\u{ad}' => names.insert(0, "hyphen".into()),
            _ => {}
        }
        names
    }
}

fn names_of(letter: char) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut buffer = [0; agl::MAX_NAME_LEN];
    while let Some(name) = agl::char_to_nth_name(letter, names.len(), &mut buffer) {
        names.push(name.into());
    }
    names
}

/// The letter with this name in the Adobe Glyph List. Names that only describe
/// a number, such as `uni0041`, are not in the list, and neither are the names
/// `a1`, `a2` and so on of a font with drawings.
pub fn listed_letter(name: &str) -> Option<char> {
    let letter = agl::name_to_char(name)?;
    let number = name.strip_prefix('a').unwrap_or_default();
    let is_drawing = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
    (!is_drawing && names_of(letter).iter().any(|listed| listed == name)).then_some(letter)
}

pub fn windows_1252(code: u8) -> char {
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

pub fn mac_roman(code: u8) -> char {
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
    use super::*;

    #[test]
    fn the_table_of_the_old_macintosh_is_complete() {
        let letters: std::collections::HashSet<char> = (0..=255).map(mac_roman).collect();
        assert_eq!(letters.len(), 256);
        assert_eq!((mac_roman(0x8a), mac_roman(0xff)), ('ä', 'ˇ'));
    }

    #[test]
    fn only_names_of_the_public_list_count() {
        assert_eq!(listed_letter("udieresis"), Some('ü'));
        for name in [
            "uni0041", "u0041", "A.alt", "a161", "", ".notdef", "G01", "f_i",
        ] {
            assert_eq!(listed_letter(name), None, "{name}");
        }
    }

    #[test]
    fn a_letter_has_the_name_that_fonts_use() {
        let names = |encoding: Named, code| encoding.names(code);
        for (code, name) in [
            (b'A', "A"),
            (b' ', "space"),
            (0x27, "quotesingle"),
            (0x80, "Euro"),
            (0x93, "quotedblleft"),
            (0xa0, "space"),
            (0xad, "hyphen"),
            (0xb7, "periodcentered"),
            (0xfc, "udieresis"),
        ] {
            assert!(
                names(Named::Windows, code).contains(&name.to_owned()),
                "{name}"
            );
        }
        assert!(names(Named::Macintosh, 0xde).contains(&"fi".to_owned()));
        assert_eq!(names(Named::Standard, 0x27), ["quoteright"]);
        assert_eq!(Named::Standard.letter(0x27), Some('’'));
    }
}
