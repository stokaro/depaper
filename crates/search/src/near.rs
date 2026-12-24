//! Words with a small typing error.
//!
//! A word is near to another one if that one begins with it after at most one
//! change: one letter less, more or different, or two neighbors swapped. Both
//! words are base forms.

use tantivy::Term;
use tantivy::query::{DfaWrapper, FuzzyTermQuery};
use tantivy::schema::Field;

use crate::Error;
use crate::text::is_asian;

/// Whether a word is near to others. After a change of one letter, any word
/// would be near to all others, and Asian letters have no typing errors of this
/// kind.
pub(crate) fn has_near_words(word: &str) -> bool {
    let mut letters = word.chars();
    letters.nth(1).is_some() && !word.chars().any(is_asian)
}

/// Whether `other` is near to the word.
pub(crate) fn is_near(word: &str, other: &str) -> bool {
    let common = word.chars().zip(other.chars());
    let common: usize = common
        .take_while(|(one, other)| one == other)
        .map(|(letter, _)| letter.len_utf8())
        .sum();
    // The change must be at the first letter that differs.
    let (word, other) = (&word[common..], &other[common..]);
    let (mut letters, mut others) = (word.chars(), other.chars());
    let Some(first) = letters.next() else {
        return true;
    };
    let after_first = letters.as_str();
    if other.starts_with(after_first) {
        return true;
    }
    let Some(other_first) = others.next() else {
        return false;
    };
    let after_other = others.as_str();
    if after_other.starts_with(after_first) || after_other.starts_with(word) {
        return true;
    }
    let is_swapped = letters.next() == Some(other_first) && others.next() == Some(first);
    is_swapped && others.as_str().starts_with(letters.as_str())
}

/// Finds the same words in a list of words of the index, without a look at all
/// of them.
pub(crate) fn finder(field: Field, word: &str) -> Result<DfaWrapper, Error> {
    let query = FuzzyTermQuery::new_prefix(Term::from_field_text(field, word), 1, true);
    Ok(query.automaton()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_one_letter_or_two_neighbors() {
        for (word, others) in [
            (
                "zebra",
                "zebra zebras zebr zebxa zebxra ezbra ebra xebra xzebra zebar",
            ),
            ("ab", "a b ab ba abc xab axb axx xbx bax"),
            ("aab", "ab aab aaab aba aaxb"),
            ("üß", "ü ß üß ßü üxß xüß"),
        ] {
            for other in others.split(' ') {
                assert!(is_near(word, other), "{word} {other}");
            }
        }
        for (word, others) in [
            ("zebra", "zeb zeabr zbeaa rzeba zxxra"),
            ("abc", "a c xx cab cba xaxbc"),
        ] {
            for other in others.split(' ') {
                assert!(!is_near(word, other), "{word} {other}");
            }
        }
    }
}
