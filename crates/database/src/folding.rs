//! The forms of a text that make lists and searches the same on all systems.
//! docs/decisions/database.md has the reasons.

use unicode_normalization::UnicodeNormalization;

/// The length of the columns with the ending `_sort`.
const SORT_LENGTH: usize = 255;

/// The text for a search without regard to case. The columns with the ending
/// `_fold` have it, and the text that a user looks for goes through the same
/// function.
///
/// - Each character becomes lowercase by the rules of Unicode, in the same way
///   for every language and at every place of a word. So `Σ`, `σ` and `ς` are one
///   letter, and `İ` becomes an `i` with a dot above.
/// - The result has the composed form NFC, so a text finds a name that a Mac
///   wrote with separate accents.
/// - Accents and `ß` stay: `e` does not find `é`, and `ss` does not find `ß`.
pub fn folded(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|character| if character == 'ς' { 'σ' } else { character })
        .nfc()
        .collect()
}

/// The text that gives a list its order: folded, without accents, and cut to
/// the length of the columns with the ending `_sort`.
pub fn sort_key(text: &str) -> String {
    let is_accent = |character: &char| ('\u{300}'..='\u{36f}').contains(character);
    folded(text)
        .nfd()
        .filter(|character| !is_accent(character))
        .nfc()
        .take(SORT_LENGTH)
        .collect()
}

/// The two forms for the value of a custom field, in the columns `text_fold` and
/// `text_sort`. Only fields with free text have them. An amount is found and
/// sorted by its number, and a choice by its ID.
pub fn folded_value(data_type: &str, text: &str) -> Option<(String, String)> {
    matches!(data_type, "string" | "longtext" | "url").then(|| (folded(text), sort_key(text)))
}

#[cfg(test)]
mod tests {
    use super::{folded, sort_key};

    #[test]
    fn the_order_ignores_case_and_accents() {
        assert_eq!(sort_key("Äcme ÉTÉ"), "acme ete");
        assert_eq!(sort_key("I\u{307}stanbul"), sort_key("İstanbul"));
        // The same name in the two forms that Unicode has for it.
        assert_eq!(sort_key("Mu\u{308}ller"), sort_key("Müller"));
    }

    #[test]
    fn marks_that_make_another_letter_stay() {
        assert_ne!(sort_key("が"), sort_key("か"));
    }

    #[test]
    fn a_long_name_is_cut_between_characters() {
        assert_eq!(sort_key(&"Ü".repeat(300)), "u".repeat(255));
    }

    #[test]
    fn a_search_finds_the_accents() {
        assert_eq!(folded("Größe ÉTÉ"), "größe été");
    }

    #[test]
    fn a_search_finds_both_unicode_forms() {
        assert_eq!(folded("MU\u{308}LLER"), folded("Müller"));
        assert_eq!(folded("I\u{307}stanbul"), folded("İstanbul"));
    }

    #[test]
    fn a_part_of_a_greek_word_is_found() {
        assert!(folded("ΟΔΟΣΗΜΑ").contains(&folded("ΟΔΟΣ")));
        assert_eq!(folded("οδός"), folded("ΟΔΌΣ"));
    }

    /// The columns are three times as long as the names.
    #[test]
    fn a_folded_text_is_at_most_three_times_as_long() {
        for character in '\0'..=char::MAX {
            let text = character.to_string().repeat(2);
            assert!(folded(&text).chars().count() <= 6, "{character:?}");
        }
    }
}
