//! Finds the words of one text that another one does not have.
//!
//! A program that draws pages divides words at the end of a line, joins letters
//! and writes capitals, and the same word is still there. So a word counts as
//! lost only if its letters are nowhere in the other text.

use std::collections::{HashMap, HashSet};

use aho_corasick::AhoCorasick;
use depaper_office::Names;
use unicode_normalization::UnicodeNormalization;

/// How many lost words get a second look, which finds divided words. If there
/// are more, the others count as lost.
const MOST_DOUBTS: usize = 10_000;
/// How many lost words have a name.
const MOST_NAMES: usize = 50;

/// A text in a form for comparisons: composed letters and no invisible signs.
pub struct Text {
    letters: String,
}

impl Text {
    pub fn new(text: &str) -> Self {
        let letters = text.nfkc().filter(|letter| !is_invisible(*letter));
        Self {
            letters: letters.collect(),
        }
    }

    /// How many different words there are.
    pub fn count(&self) -> usize {
        let words: HashSet<_> = self.words().collect();
        words.len()
    }

    /// Says for a word of a page whether it is only the number of something: of
    /// a page, of an entry in a list, or of a footnote. The number of a
    /// footnote stands right behind a word of this text, and at the end of the
    /// page right before one.
    pub fn numbers(&self) -> impl Fn(&str) -> bool + use<> {
        const LONGEST_NUMBER: usize = 3;
        let is_digit = |letter: char| letter.is_ascii_digit();
        let known: HashSet<_> = self.words().map(small).collect();
        move |word| {
            let word = small(word);
            let forms = [
                word.trim_end_matches(is_digit),
                word.trim_end_matches(['i', 'v', 'x']),
                word.trim_start_matches(is_digit),
            ];
            forms.into_iter().any(|rest| match rest {
                "" => word.len() <= LONGEST_NUMBER,
                rest => rest.len() < word.len() && known.contains(rest),
            })
        }
    }

    /// The words of this text that no other one has, in the order of this text.
    /// `matters` says which words count.
    pub fn lost_in(&self, others: &[&Self], matters: impl Fn(&str) -> bool) -> Names {
        let small: Vec<_> = others.iter().map(|other| small(&other.letters)).collect();
        let known: HashSet<_> = small.iter().flat_map(|text| words(text)).collect();
        let mut seen = HashSet::new();
        let mut doubts = Vec::new();
        for word in self.words().filter(|word| matters(word)) {
            let form = self::small(word);
            if !known.contains(form.as_str()) && !seen.contains(&form) {
                doubts.push(word);
                seen.insert(form);
            }
        }
        drop(known);
        drop(seen);
        let found = divided(&doubts, &small);
        let lost = doubts.iter().enumerate();
        let lost = lost.filter(|(number, _)| !found.contains(number));
        let lost: Vec<_> = lost.map(|(_, word)| *word).collect();
        Names {
            count: lost.len() as u64,
            names: lost
                .into_iter()
                .take(MOST_NAMES)
                .map(str::to_owned)
                .collect(),
        }
    }

    fn words(&self) -> impl Iterator<Item = &str> {
        words(&self.letters)
    }
}

/// The numbers of the first words whose letters stand one after another in a
/// text, with other signs or the end of a line between them. PDFium also reads a
/// column of a table with one letter in each cell as one word, so the letters
/// that stand alone are a text too.
fn divided(doubts: &[&str], texts: &[String]) -> HashSet<usize> {
    let mut places: HashMap<String, usize> = HashMap::new();
    for (number, word) in doubts.iter().take(MOST_DOUBTS).enumerate() {
        places.insert(small(word), number);
    }
    let patterns: Vec<_> = places.iter().collect();
    // Without an answer every doubt is a lost word.
    let Ok(search) = AhoCorasick::new(patterns.iter().map(|(word, _)| word)) else {
        return HashSet::new();
    };
    let mut found = HashSet::new();
    for text in texts {
        let all: String = words(text).collect();
        let is_alone = |word: &&str| word.chars().nth(1).is_none();
        let alone: String = words(text).filter(is_alone).collect();
        for text in [all, alone] {
            for hit in search.find_overlapping_iter(&text) {
                found.insert(*patterns[hit.pattern().as_usize()].1);
            }
        }
    }
    found
}

/// The Turkish `İ` becomes an `i` and a point of its own, which would divide its word.
fn small(text: &str) -> String {
    text.to_lowercase().replace('\u{307}', "")
}

/// Letters and digits that stand together. Some scripts have no spaces, so each
/// of their letters is a word.
fn words(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let start = rest.find(is_letter)?;
        rest = &rest[start..];
        let first = rest.chars().next()?;
        let end = if stands_alone(first) {
            first.len_utf8()
        } else {
            let end = rest.find(|letter| !is_letter(letter) || stands_alone(letter));
            end.unwrap_or(rest.len())
        };
        let (word, after) = rest.split_at(end);
        rest = after;
        Some(word)
    })
}

fn is_letter(letter: char) -> bool {
    letter.is_alphanumeric()
}

fn is_invisible(letter: char) -> bool {
    matches!(letter,
        '\u{ad}'
        | '\u{200b}'..='\u{200f}'
        | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}'
        | '\u{fe00}'..='\u{fe0f}'
        | '\u{feff}')
}

/// Thai, Lao, Burmese, Khmer, Chinese, Japanese and Korean.
fn stands_alone(letter: char) -> bool {
    matches!(letter,
        '\u{0e00}'..='\u{0eff}'
        | '\u{1000}'..='\u{109f}'
        | '\u{1100}'..='\u{11ff}'
        | '\u{1780}'..='\u{17ff}'
        | '\u{3040}'..='\u{30ff}'
        | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{ac00}'..='\u{d7af}'
        | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{3ffff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lost(text: &str, other: &str) -> Vec<String> {
        let lost = Text::new(text).lost_in(&[&Text::new(other)], |_| true);
        assert_eq!(lost.count, lost.names.len() as u64);
        lost.names
    }

    #[test]
    fn a_word_is_lost_only_if_its_letters_are_nowhere() {
        let page = "THE CONTRACT with the Donau-\ndampf\u{ad}schiff com\u{fb01}rms 47 11.";
        assert_eq!(
            lost("The contract with the Donaudampfschiff comfirms 4711", page),
            [""; 0]
        );
        assert_eq!(
            lost("The Contract from Hamburg, from Hamburg!", page),
            ["from", "Hamburg"]
        );
    }

    #[test]
    fn a_turkish_letter_does_not_divide_its_word() {
        let page = "\u{130}zmir ve \u{130}STANBUL";
        assert_eq!(
            lost("\u{130}zmir \u{130}stanbul izmir \u{130}znik", page),
            ["\u{130}znik"]
        );
    }

    #[test]
    fn the_number_of_a_page_or_a_footnote_is_no_word() {
        let is_number = Text::new("The contract of 2013").numbers();
        for word in [
            "1",
            "17",
            "204",
            "iv",
            "XII",
            "contract3",
            "Contractiv",
            "1Contract",
        ] {
            assert!(is_number(word), "{word}");
        }
        for word in ["contract", "2014", "4711", "a", "letter3", "taxi"] {
            assert!(!is_number(word), "{word}");
        }
    }

    #[test]
    fn a_text_without_spaces_has_a_word_for_each_letter() {
        assert_eq!(lost("合同金額", "合同\n額"), ["金"]);
    }

    #[test]
    fn a_column_with_single_letters_is_one_word_on_the_page() {
        let table = "0 Anna\n1 Bert\n2 Carl";
        assert_eq!(lost("012\nAnna Bert", table), [""; 0]);
        assert_eq!(lost("021 12Anna", table), ["021", "12Anna"]);
    }

    #[test]
    fn composed_and_other_letters_are_the_same() {
        assert_eq!(lost("Mu\u{308}ller", "M\u{fc}ller"), [""; 0]);
    }

    #[test]
    fn only_the_first_lost_words_have_a_name() {
        let text: Vec<_> = (0..20_000).map(|number| format!("w{number}")).collect();
        let lost = Text::new(&text.join(" ")).lost_in(&[&Text::new("else")], |_| true);
        assert_eq!((lost.count, lost.names.len()), (20_000, MOST_NAMES));
        assert_eq!(lost.names[0], "w0");
    }
}
