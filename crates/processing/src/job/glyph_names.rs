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

/// The letter that a name in a PDF stands for, also for names that only
/// describe a number.
pub fn named_letter(name: &str) -> Option<char> {
    listed_letter(name).or_else(|| {
        let digits = name.strip_prefix("uni").or(name.strip_prefix('u'))?;
        let is_number = (4..=6).contains(&digits.len());
        let number = is_number.then(|| u32::from_str_radix(digits, 16).ok());
        char::from_u32(number??)
    })
}

/// A name that a viewer understands. The most common one comes first, because
/// PDFium has fonts that know only this one.
pub fn name_of(letter: char) -> String {
    let common = [PredefinedEncoding::Standard, PredefinedEncoding::IsoLatin1];
    let mut common = common
        .iter()
        .flat_map(|list| (0x20..=0xff).map(|code| list.name(code)));
    let name = common.find(|name| agl::name_to_char(name) == Some(letter));
    let name = name.map(str::to_owned);
    // A name such as `a161` is only known in the font with drawings.
    let other = || {
        let mut names = names_of(letter).into_iter();
        names.find(|name| listed_letter(name).is_some())
    };
    name.or_else(other)
        .unwrap_or_else(|| match u32::from(letter) {
            number @ ..=0xffff => format!("uni{number:04X}"),
            number => format!("u{number:X}"),
        })
}

/// The own codes of the font Symbol. The names of the signs are in the PDF
/// standard, and this table has the letters of Unicode for them.
pub fn symbol(code: u8) -> Option<char> {
    const LOWER: &str = "\
        \u{20}!∀#∃%&∋()∗+,−./0123456789:;<=>?\
        ≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_\
        \u{203e}αβχδεφγηιϕκλµνοπθρστυϖωξψζ{|}∼";
    const UPPER: &str = "\
        €ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯↵\
        ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓\
        ◊〈®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪\u{0}〉∫⌠⎮⌡⎞⎟⎠⎤⎥⎦⎫⎬⎭";
    let (table, first) = if code < 0x80 {
        (LOWER, 0x20)
    } else {
        (UPPER, 0xa0)
    };
    let place = usize::from(code.checked_sub(first)?);
    table.chars().nth(place).filter(|letter| *letter != '\0')
}

/// The own codes of the font ZapfDingbats. Unicode took over its signs in the
/// same order, except for those that it already had.
pub fn dingbat(code: u8) -> Option<char> {
    let letter = match code {
        0x20 => ' ',
        0x25 => '☎',
        0x2a => '☛',
        0x2b => '☞',
        0x48 => '★',
        0x6c => '●',
        0x6e => '■',
        0x73 => '▲',
        0x74 => '▼',
        0x75 => '◆',
        0x77 => '◗',
        0xa8 => '♣',
        0xa9 => '♦',
        0xaa => '♥',
        0xab => '♠',
        0xd5 => '→',
        0xd6 => '↔',
        0xd7 => '↕',
        0xac..=0xb5 => return char::from_u32(0x2460 + u32::from(code - 0xac)),
        0x21..=0x7e => return char::from_u32(0x2701 + u32::from(code - 0x21)),
        0x80..=0x8d => return char::from_u32(0x2768 + u32::from(code - 0x80)),
        0xa1..=0xef | 0xf1..=0xfe => return char::from_u32(0x2761 + u32::from(code - 0xa1)),
        _ => return None,
    };
    Some(letter)
}

/// One letter for all that look the same, or nearly the same. Programs choose
/// between letters such as the Greek "μ" and the sign "µ" in different ways.
pub fn usual_letter(letter: char) -> char {
    match letter {
        '\u{a0}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{3000}' => ' ',
        '\u{ad}' | '\u{2010}' | '\u{2011}' | '−' => '-',
        'μ' => 'µ',
        '\u{2126}' => 'Ω',
        '∆' => 'Δ',
        'ϕ' => 'φ',
        'ϵ' => 'ε',
        '‘' | '’' | '′' | '`' => '\'',
        '“' | '”' | '″' => '"',
        '•' | '∙' | '⋅' => '·',
        '∗' => '*',
        // The names of the letters mean one, and most programs write the other.
        'Ş' => 'Ș',
        'ş' => 'ș',
        'Ţ' => 'Ț',
        'ţ' => 'ț',
        '∼' | '˜' => '~',
        '∣' => '|',
        '⁄' | '∕' => '/',
        '\u{2329}' | '\u{27e8}' => '\u{3008}',
        '\u{232a}' | '\u{27e9}' => '\u{3009}',
        letter => letter,
    }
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
    fn the_signs_have_their_places() {
        for (code, sign) in [
            (0x20, ' '),
            (0x44, 'Δ'),
            (0x57, 'Ω'),
            (0x60, '\u{203e}'),
            (0x6d, 'µ'),
            (0x7e, '∼'),
            (0xa0, '€'),
            (0xa3, '≤'),
            (0xb7, '•'),
            (0xc6, '∅'),
            (0xe5, '∑'),
            (0xf1, '〉'),
            (0xfe, '⎭'),
        ] {
            assert_eq!(symbol(code), Some(sign), "{code:x}");
        }
        for code in [0x1f, 0x7f, 0x9f, 0xf0, 0xff] {
            assert_eq!((symbol(code), dingbat(code)), (None, None), "{code:x}");
        }
        for (code, sign) in [(0x33, '✓'), (0x6e, '■'), (0xb6, '❶'), (0xfe, '➾')] {
            assert_eq!(dingbat(code), Some(sign), "{code:x}");
        }
    }

    #[test]
    fn each_letter_gets_a_name_that_leads_back_to_it() {
        for (letter, name) in [('A', "A"), ('µ', "mu"), ('é', "eacute"), ('ﬁ', "fi")] {
            assert_eq!(name_of(letter), name);
        }
        let signs = (0..=255).flat_map(|code| [symbol(code), dingbat(code)]);
        let letters = (0..=255).filter_map(|code| Named::Windows.letter(code));
        for letter in letters
            .chain(signs.flatten())
            .chain(['Ж', '中', '\u{1f4a7}'])
        {
            if !letter.is_control() {
                assert_eq!(named_letter(&name_of(letter)), Some(letter), "{letter:?}");
            }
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
