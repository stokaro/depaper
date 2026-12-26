//! Which characters make up words, and which of them are the same in large and small.

use std::collections::HashMap;

use regex_syntax::hir::{ClassUnicode, ClassUnicodeRange};
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

/// Letters and digits of all languages, and `_`. A mark such as a combining accent ends
/// a word, although a person sees one letter. Existing rules depend on that.
pub(crate) fn is_word(character: char) -> bool {
    if character.is_ascii() {
        return character == '_' || character.is_ascii_alphanumeric();
    }
    let group = character.general_category_group();
    matches!(
        group,
        GeneralCategoryGroup::Letter | GeneralCategoryGroup::Number
    )
}

/// Also the four separators of ASCII, which Unicode does not call white space.
pub(crate) fn is_space(character: char) -> bool {
    character.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&character)
}

/// Gives all forms of a letter the same character. It never looks at more than one
/// letter: `ß` is the same as `ẞ`, and not as `ss`.
#[derive(Debug, Default)]
pub(crate) struct Folds(HashMap<char, char>);

impl Folds {
    pub fn of(&mut self, character: char) -> char {
        if character.is_ascii() {
            return character.to_ascii_uppercase();
        }
        *self.0.entry(character).or_insert_with(|| match character {
            // In Turkish, these are the small form of `I` and the large one of `i`. They
            // are the same as the others here, in all languages.
            '\u{130}' | '\u{131}' => 'I',
            _ => {
                let range = ClassUnicodeRange::new(character, character);
                let mut forms = ClassUnicode::new([range]);
                forms.case_fold_simple();
                // The first one is the large letter of ASCII, if there is one.
                forms
                    .ranges()
                    .first()
                    .map_or(character, |first| first.start())
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_consist_of_letters_and_digits_of_all_languages() {
        for character in "aZ5_äßжあ東²½Ⅷ٣ª".chars() {
            assert!(is_word(character), "{character}");
        }
        for character in "-.€'’‿\u{301}\u{940}\u{ad}\u{200b} \nⒶ".chars() {
            assert!(!is_word(character), "{character}");
        }
    }

    #[test]
    fn all_forms_of_a_letter_are_the_same() {
        let mut folds = Folds::default();
        for forms in [
            "kK\u{212a}",
            "sSſ",
            "iIİı",
            "ßẞ",
            "σςΣ",
            "åÅ\u{212b}",
            "ǆǅǄ",
            "µμΜ",
            "жЖ",
        ] {
            let mut forms = forms.chars().map(|form| folds.of(form));
            let first = forms.next().unwrap();
            assert!(forms.all(|form| form == first), "{first}");
        }
        assert_ne!(folds.of('u'), folds.of('ü'));
        assert_ne!(folds.of('s'), folds.of('ß'));
        assert_eq!(folds.of('-'), '-');
    }
}
