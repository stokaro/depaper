//! The search for parts of words, without any operators.

use crate::query::{TextField, Within};
use crate::text::{LONGEST_SAFE_PART, folded, is_asian, next_chunk, words};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Simple {
    pub words: Vec<SimpleWord>,
    pub within: Within,
    /// Texts that are part of a chunk, each one once. The words refer to them.
    pub parts: Vec<Part>,
}

/// What stands between two spaces. All of it must be in the same field.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SimpleWord {
    /// Positions in `Simple::parts`.
    pub parts: Vec<usize>,
    /// Asian letters that stand together.
    pub letters: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Part {
    pub text: String,
    /// Whether it must stand at the start of a number or word.
    pub is_start: bool,
}

impl Simple {
    pub fn read(text: &str, within: Within) -> Self {
        let mut simple = Self {
            words: Vec::new(),
            within,
            parts: Vec::new(),
        };
        let words: Vec<_> = text.split_whitespace().collect();
        for word in &words {
            let word = simple.word(word, words.len() > 1);
            let is_new = !simple.words.contains(&word);
            if is_new && !(word.parts.is_empty() && word.letters.is_empty()) {
                simple.words.push(word);
            }
        }
        simple
    }

    fn word(&mut self, text: &str, has_others: bool) -> SimpleWord {
        let mut word = SimpleWord::default();
        for letters in text.split(|character| !is_asian(character)) {
            let letters = folded(letters);
            if !letters.is_empty() {
                word.letters.push(letters);
            }
        }
        let is_number = text.chars().all(|character| character.is_ascii_digit());
        let mut rest = text;
        while let Some((chunk, others)) = next_chunk(rest) {
            rest = others;
            let chunk: Vec<_> = folded(chunk).chars().collect();
            // The index has no piece that is sure to contain a longer part.
            let last = chunk.len().saturating_sub(LONGEST_SAFE_PART);
            let starts = (0..last).step_by(LONGEST_SAFE_PART).chain([last]);
            for start in starts {
                let end = Ord::min(start + LONGEST_SAFE_PART, chunk.len());
                if start < end {
                    let part = Part {
                        text: chunk[start..end].iter().collect(),
                        is_start: is_number && has_others && start == 0,
                    };
                    word.parts.push(self.part(part));
                }
            }
        }
        word
    }

    fn part(&mut self, part: Part) -> usize {
        let known = self.parts.iter().position(|known| *known == part);
        known.unwrap_or_else(|| {
            self.parts.push(part);
            self.parts.len() - 1
        })
    }

    /// The fields with the score for a word in them. A match in the title
    /// weighs twice as much.
    pub fn fields(&self) -> &'static [(TextField, f32)] {
        const FIELDS: [(TextField, f32); 2] = [(TextField::Title, 2.0), (TextField::Content, 1.0)];
        match self.within {
            Within::TitleAndContent => &FIELDS,
            Within::Title => &FIELDS[..1],
        }
    }

    /// The complete words in a text that a passage marks.
    pub fn marked_words(&self) -> Vec<String> {
        let mut marked = Vec::new();
        for part in &self.parts {
            marked.extend(words(&part.text).map(|word| word.text.to_owned()));
        }
        marked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(text: &str) -> Vec<(String, bool)> {
        let simple = Simple::read(text, Within::TitleAndContent);
        let parts = simple.parts.into_iter();
        parts.map(|part| (part.text, part.is_start)).collect()
    }

    #[test]
    fn spaces_separate_words_and_nothing_else_does() {
        let expected = [("a-1312/b".into(), false), ("not".into(), false)];
        assert_eq!(parts("A-1312/B NOT  not"), expected);
        assert!(parts(" \t").is_empty());
    }

    #[test]
    fn a_number_beside_another_word_must_begin_there() {
        assert_eq!(parts("67"), [("67".into(), false)]);
        let expected = [("number".into(), false), ("67".into(), true)];
        assert_eq!(parts("number 67"), expected);
    }

    #[test]
    fn a_long_word_becomes_parts_that_the_index_has() {
        let text: String = (100..137).map(|number| number.to_string()).collect();
        let parts: Vec<_> = parts(&text).into_iter().map(|(text, _)| text).collect();
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|part| text.contains(part)));
        assert!(parts.iter().all(|part| part.len() == LONGEST_SAFE_PART));
    }

    #[test]
    fn asian_letters_are_apart_from_the_others() {
        let simple = Simple::read("第3回", Within::Title);
        assert_eq!(simple.words[0].letters, ["第", "回"]);
        assert_eq!(parts("第3回"), [("3".into(), false)]);
    }
}
