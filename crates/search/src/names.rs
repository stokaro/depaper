//! The names of correspondents, tags and so on during one search.

use std::collections::HashMap;

use tantivy::tokenizer::{TokenStream, Tokenizer};

use crate::Language;
use crate::matching::reachable;
use crate::near::{has_near_words, is_near};
use crate::pattern::Pattern;
use crate::query::{Named, Phrase};
use crate::text::{WordTokenizer, folded, words};

/// The names that the user of a search may know, by the ID of the object.
#[derive(Clone, Debug, Default)]
pub struct Names(HashMap<Named, Vec<(i64, String)>>);

impl Names {
    pub fn add(&mut self, named: Named, names: impl IntoIterator<Item = (i64, String)>) {
        self.0.entry(named).or_default().extend(names);
    }

    pub(crate) fn raw(&self, named: Named) -> impl Iterator<Item = &(i64, String)> {
        self.0.get(&named).into_iter().flatten()
    }

    pub(crate) fn read(&self, named: Named, language: Option<Language>) -> HashMap<i64, Name> {
        self.raw(named)
            .map(|(id, name)| (*id, Name::read(name, language)))
            .collect()
    }
}

/// A name in the same form as a text of the index.
pub(crate) struct Name {
    /// The place and the base form of each word.
    tokens: Vec<(u32, String)>,
    /// The words as they are.
    words: Vec<String>,
}

impl Name {
    fn read(name: &str, language: Option<Language>) -> Self {
        let mut tokenizer = WordTokenizer(language);
        let mut stream = tokenizer.token_stream(name);
        let mut tokens = Vec::new();
        while stream.advance() {
            let position = u32::try_from(stream.token().position).unwrap_or(u32::MAX);
            tokens.push((position, stream.token().text.clone()));
        }
        let words = words(name).filter(|word| !word.is_asian);
        Self {
            tokens,
            words: words.map(|word| folded(word.text)).collect(),
        }
    }

    pub fn length(&self) -> u32 {
        u32::try_from(self.tokens.len()).unwrap_or(u32::MAX)
    }

    pub fn count_word(&self, word: &str) -> u32 {
        count(&self.places(word))
    }

    pub fn has_near(&self, word: &str) -> bool {
        self.tokens.iter().any(|(_, token)| is_near(word, token))
    }

    /// How many tokens begin with this letter.
    pub fn count_letter(&self, letter: &str) -> u32 {
        count(&self.places_of_letter(letter))
    }

    pub fn count_phrase(&self, phrase: &Phrase) -> u32 {
        self.count_places(phrase, |word| self.places(word))
    }

    /// Whether the phrase is there with small typing errors.
    pub fn has_near_phrase(&self, phrase: &Phrase) -> bool {
        let places = |word: &str| match has_near_words(word) {
            true => self.places_of(|token| is_near(word, token)),
            false => self.places(word),
        };
        self.count_places(phrase, places) > 0
    }

    fn count_places(&self, phrase: &Phrase, places: impl Fn(&str) -> Vec<u32>) -> u32 {
        let Some(((_, first), others)) = phrase.tokens.split_first() else {
            return 0;
        };
        let (mut last, mut ends, mut next) = (0, places(first), Vec::new());
        let words = others.iter().map(|(at, word)| (at, places(word)));
        let letter = phrase.letter.iter();
        let letter = letter.map(|(at, letter)| (at, self.places_of_letter(letter)));
        for (distance, places) in words.chain(letter) {
            let nearest = *distance - last;
            let farthest = nearest + phrase.reach - 1;
            reachable(&ends, &places, nearest, farthest, &mut next);
            std::mem::swap(&mut ends, &mut next);
            last = *distance;
        }
        count(&ends)
    }

    pub fn fits(&self, pattern: &Pattern) -> bool {
        let mut tokens = self.tokens.iter();
        tokens.any(|(_, base)| pattern.matches_base(base))
            || self.words.iter().any(|word| pattern.matches(word))
    }

    fn places(&self, word: &str) -> Vec<u32> {
        self.places_of(|token| token == word)
    }

    fn places_of_letter(&self, letter: &str) -> Vec<u32> {
        self.places_of(|token| token.starts_with(letter))
    }

    fn places_of(&self, is_right: impl Fn(&str) -> bool) -> Vec<u32> {
        let tokens = self.tokens.iter().filter(|(_, token)| is_right(token));
        tokens.map(|(place, _)| *place).collect()
    }
}

fn count(places: &[u32]) -> u32 {
    u32::try_from(places.len()).unwrap_or(u32::MAX)
}
