//! What Python says about a character.

use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory};

pub(super) fn is_alpha(character: char) -> bool {
    character.general_category_group() == GeneralCategoryGroup::Letter
}

pub(super) fn is_decimal(character: char) -> bool {
    character.general_category() == GeneralCategory::DecimalNumber
}

/// Decimal digits, and digits in a circle or above the line.
pub(super) fn is_digit(character: char) -> bool {
    is_decimal(character)
        || matches!(character,
            '\u{b2}' | '\u{b3}' | '\u{b9}' | '\u{1369}'..='\u{1371}' | '\u{19da}' | '\u{2070}'
            | '\u{2074}'..='\u{2079}' | '\u{2080}'..='\u{2089}' | '\u{2460}'..='\u{2468}'
            | '\u{2474}'..='\u{247c}' | '\u{2488}'..='\u{2490}' | '\u{24ea}'
            | '\u{24f5}'..='\u{24fd}' | '\u{24ff}' | '\u{2776}'..='\u{277e}'
            | '\u{2780}'..='\u{2788}' | '\u{278a}'..='\u{2792}' | '\u{10a40}'..='\u{10a43}'
            | '\u{10e60}'..='\u{10e68}' | '\u{11052}'..='\u{1105a}' | '\u{1f100}'..='\u{1f10a}')
}

/// Numbers of every kind, also fractions and the numbers of Chinese.
pub(super) fn is_numeric(character: char) -> bool {
    use GeneralCategory::{LetterNumber, OtherNumber};
    is_digit(character)
        || matches!(character.general_category(), LetterNumber | OtherNumber)
        || "〇一二三四五六七八九十百千万亿兆零壹貳贰參叁肆伍陸陆柒捌玖拾佰仟億萬"
            .contains(character)
}

pub(super) fn is_alphanumeric(character: char) -> bool {
    is_alpha(character) || is_numeric(character)
}

/// Python counts four control characters as spaces, and Rust does not.
pub(crate) fn is_space(character: char) -> bool {
    character.is_whitespace() || matches!(character, '\u{1c}'..='\u{1f}')
}

pub(super) fn is_line_end(character: char) -> bool {
    matches!(
        character,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

pub(super) fn is_title(character: char) -> bool {
    character.general_category() == GeneralCategory::TitlecaseLetter
}

/// Whether the character has a small and a large form.
pub(super) fn is_cased(character: char) -> bool {
    character.is_lowercase() || character.is_uppercase() || is_title(character)
}

/// The digit 0 to 9 of a decimal digit in any script.
pub(super) fn decimal(character: char) -> Option<char> {
    if character.is_ascii_digit() || !is_decimal(character) {
        return character.is_ascii_digit().then_some(character);
    }
    // The ten digits of a script stand side by side, and the block begins with
    // the zero. The mathematical digits are five such blocks without a space.
    let code = u32::from(character);
    let zero = match code {
        0x1d7ce..=0x1d7ff => 0x1d7ce + (code - 0x1d7ce) / 10 * 10,
        _ => {
            let is_same = |code: &u32| char::from_u32(*code).is_some_and(is_decimal);
            let first = (code.saturating_sub(9)..=code).rev().take_while(is_same);
            first.last().unwrap_or(code)
        }
    };
    char::from_digit(code - zero, 10)
}

/// The form at the start of a word. It differs from the large form only for a
/// few double letters.
pub(super) fn title(character: char, text: &mut String) {
    let special = match character {
        '\u{1c4}'..='\u{1c6}' => "\u{1c5}",
        '\u{1c7}'..='\u{1c9}' => "\u{1c8}",
        '\u{1ca}'..='\u{1cc}' => "\u{1cb}",
        '\u{1f1}'..='\u{1f3}' => "\u{1f2}",
        'ß' => "Ss",
        'ﬀ' => "Ff",
        'ﬁ' => "Fi",
        'ﬂ' => "Fl",
        'ﬃ' => "Ffi",
        'ﬄ' => "Ffl",
        'ﬅ' | 'ﬆ' => "St",
        'և' => "Եւ",
        'ﬓ' => "Մն",
        'ﬔ' => "Մե",
        'ﬕ' => "Մի",
        'ﬖ' => "Վն",
        'ﬗ' => "Մխ",
        // Georgian has no large letters at the start of a word.
        '\u{10d0}'..='\u{10fa}' | '\u{10fd}'..='\u{10ff}' => return text.push(character),
        _ => return text.extend(character.to_uppercase()),
    };
    text.push_str(special);
}
