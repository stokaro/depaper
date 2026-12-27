//! How a text becomes words. Documents and queries go through the same
//! functions, so that they meet in the index.

use std::iter::once;

use tantivy::tokenizer::{Token, TokenStream, Tokenizer};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::Language;

/// Longer words are left out, like in v3.6.3. They are mostly codes and errors
/// of text recognition.
const LONGEST_WORD: usize = 128;

/// The longest Asian word that the server completes, in characters.
const LONGEST_ASIAN_WORD: usize = 16;

/// The index has a text without spaces in pieces of this length. Each one
/// begins in the middle of the piece before it.
const LONGEST_CHUNK: usize = 100;

/// Each part of a text with this length is in one of the pieces as a whole.
pub(crate) const LONGEST_SAFE_PART: usize = LONGEST_CHUNK / 2;

/// The first character of a piece that does not begin where the text begins.
pub(crate) const CONTINUED: char = '\u{1}';

/// Writes the text as the index has it: lowercase, without accents, and in one
/// of the spellings that Unicode has for the same letters.
pub(crate) fn fold(text: &str, folded: &mut String) {
    if text.is_ascii() {
        folded.extend(text.chars().map(|character| character.to_ascii_lowercase()));
        return;
    }
    let mut last = '\0';
    let characters = text.nfkd().flat_map(char::to_lowercase);
    let characters = characters.filter(move |character| {
        let is_kept = !is_ignored(last, *character);
        if is_kept {
            last = *character;
        }
        is_kept
    });
    folded.extend(characters.flat_map(plain).nfc());
}

pub(crate) fn folded(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    fold(text, &mut folded);
    folded
}

/// Accents, vowel signs that Arabic and Hebrew texts mostly leave out, and
/// characters without a width, for example the place for a hyphen.
fn is_ignored(last: char, character: char) -> bool {
    match character {
        // These are other letters and not the same ones with an accent.
        '\u{306}' if matches!(last, 'и' | 'у') => false,
        '\u{308}' if last == 'і' => false,
        // A hamza with a carrier. Without it, the base form would be another one.
        '\u{654}' if matches!(last, 'و' | 'ي') => false,
        '\u{300}'..='\u{36f}'
        | '\u{591}'..='\u{5bd}'
        | '\u{5bf}'
        | '\u{5c1}'..='\u{5c2}'
        | '\u{5c4}'..='\u{5c5}'
        | '\u{5c7}'
        | '\u{640}'
        | '\u{64b}'..='\u{65f}'
        | '\u{670}' => true,
        _ => is_invisible(character),
    }
}

fn is_invisible(character: char) -> bool {
    matches!(
        character,
        '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}'
    )
}

/// Letters that Unicode does not see as an accent on another letter.
fn plain(character: char) -> impl Iterator<Item = char> {
    let (first, second) = match character {
        'ß' => ('s', Some('s')),
        'æ' => ('a', Some('e')),
        'œ' => ('o', Some('e')),
        'þ' => ('t', Some('h')),
        'ø' => ('o', None),
        'ł' => ('l', None),
        'đ' | 'ð' => ('d', None),
        'ħ' => ('h', None),
        'ı' => ('i', None),
        'ς' => ('σ', None),
        other => (other, None),
    };
    once(first).chain(second)
}

/// Chinese, Japanese, Korean, Thai, Lao, Burmese and Khmer. A text in these
/// scripts does not have a space between all words.
pub(crate) fn is_asian(character: char) -> bool {
    matches!(character,
        '\u{0e01}'..='\u{0e3a}'
        | '\u{0e40}'..='\u{0e4e}'
        | '\u{0e81}'..='\u{0ece}'
        | '\u{1000}'..='\u{103f}'
        | '\u{1100}'..='\u{11ff}'
        | '\u{1780}'..='\u{17d3}'
        | '\u{3005}'..='\u{3007}'
        | '\u{3041}'..='\u{309f}'
        | '\u{30a1}'..='\u{30fa}'
        | '\u{30fc}'..='\u{318f}'
        | '\u{31a0}'..='\u{31bf}'
        | '\u{31f0}'..='\u{31ff}'
        | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{a960}'..='\u{a97f}'
        | '\u{ac00}'..='\u{d7ff}'
        | '\u{f900}'..='\u{faff}'
        | '\u{ff66}'..='\u{ffdc}'
        | '\u{1aff0}'..='\u{1b16f}'
        | '\u{20000}'..='\u{3ffff}')
}

/// Whether a character belongs to a word. An accent alone does not begin one.
fn is_part_of_word(character: char) -> bool {
    character.is_alphanumeric() || is_combining_mark(character) || is_invisible(character)
}

/// Letters and digits that stand together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Word<'a> {
    pub text: &'a str,
    /// Where it begins in the text, in bytes.
    pub start: usize,
    /// Whether it consists of Asian characters. No word has them and others.
    pub is_asian: bool,
}

impl Word<'_> {
    pub fn end(&self) -> usize {
        self.start + self.text.len()
    }
}

/// The words of a text in their order.
pub(crate) fn words(text: &str) -> Words<'_> {
    Words { text, position: 0 }
}

#[derive(Clone)]
pub(crate) struct Words<'a> {
    text: &'a str,
    position: usize,
}

impl<'a> Iterator for Words<'a> {
    type Item = Word<'a>;

    fn next(&mut self) -> Option<Word<'a>> {
        let rest = &self.text[self.position..];
        let (skipped, first) = rest
            .char_indices()
            .find(|(_, character)| character.is_alphanumeric())?;
        let is_asian_word = is_asian(first);
        let rest = &rest[skipped..];
        let end = rest.find(|character: char| {
            !is_part_of_word(character)
                || character.is_alphanumeric() && is_asian(character) != is_asian_word
        });
        let word = Word {
            text: &rest[..end.unwrap_or(rest.len())],
            start: self.position + skipped,
            is_asian: is_asian_word,
        };
        self.position = word.end();
        Some(word)
    }
}

/// The letters of an Asian text one by one, with the place in the text where
/// each one ends.
pub(crate) fn letters(text: &str) -> Vec<(char, usize)> {
    let mut letters = Vec::new();
    let mut rest = text.char_indices().peekable();
    while let Some((start, _)) = rest.next() {
        // A mark for another sound belongs to the letter before it.
        let is_mark =
            |character: char| is_combining_mark(character) || matches!(character, 'ﾞ' | 'ﾟ');
        while rest.next_if(|(_, next)| is_mark(*next)).is_some() {}
        let end = rest.peek().map_or(text.len(), |(next, _)| *next);
        letters.extend(
            folded(&text[start..end])
                .chars()
                .map(|letter| (letter, end)),
        );
    }
    letters
}

/// Makes the tokens of the fields for the query language: the base form of each
/// word. An Asian word becomes pairs of neighbors, so that a part of it can be
/// found. The last letter stands alone, so each letter begins one token.
#[derive(Clone, Debug)]
pub(crate) struct WordTokenizer(pub Option<Language>);

impl Tokenizer for WordTokenizer {
    type TokenStream<'a> = WordTokens<'a>;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> WordTokens<'a> {
        WordTokens {
            language: self.0,
            words: words(text),
            letters: Vec::new(),
            token: Token {
                position: usize::MAX,
                ..Token::default()
            },
            folded: String::new(),
        }
    }
}

/// Gives the words of a text as the index has them: the base form of each one, and pairs of
/// neighbors for Asian words.
pub fn for_each_word(language: Option<Language>, text: &str, mut take: impl FnMut(&str)) {
    let mut tokenizer = WordTokenizer(language);
    let mut words = tokenizer.token_stream(text);
    while words.advance() {
        take(&words.token().text);
    }
}

pub(crate) struct WordTokens<'a> {
    language: Option<Language>,
    words: Words<'a>,
    /// What is left of an Asian word, the next letter at the end.
    letters: Vec<char>,
    token: Token,
    folded: String,
}

impl TokenStream for WordTokens<'_> {
    fn advance(&mut self) -> bool {
        while self.letters.is_empty() {
            let Some(word) = self.words.next() else {
                return false;
            };
            self.folded.clear();
            fold(word.text, &mut self.folded);
            if word.is_asian {
                self.letters.extend(self.folded.chars().rev());
            } else if let Some(base) = base_form(self.language, &self.folded) {
                self.token.text = base;
                self.token.position = self.token.position.wrapping_add(1);
                return true;
            }
        }
        self.token.text.clear();
        self.token.text.extend(self.letters.pop());
        self.token.text.extend(self.letters.last());
        self.token.position = self.token.position.wrapping_add(1);
        true
    }

    fn token(&self) -> &Token {
        &self.token
    }

    fn token_mut(&mut self) -> &mut Token {
        &mut self.token
    }
}

/// Makes the tokens to complete a word that somebody types: each word as it is, folded. A
/// long Asian word is a whole sentence without spaces, and nobody wants to complete that.
#[derive(Clone, Debug)]
pub(crate) struct WholeWordTokenizer;

impl Tokenizer for WholeWordTokenizer {
    type TokenStream<'a> = WholeWords<'a>;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> WholeWords<'a> {
        WholeWords {
            words: words(text),
            // The index does not keep the places of these.
            token: Token {
                position: 0,
                ..Token::default()
            },
        }
    }
}

pub(crate) struct WholeWords<'a> {
    words: Words<'a>,
    token: Token,
}

impl TokenStream for WholeWords<'_> {
    fn advance(&mut self) -> bool {
        for word in self.words.by_ref() {
            let text = &mut self.token.text;
            text.clear();
            fold(word.text, text);
            let is_sentence = word.is_asian && text.chars().count() > LONGEST_ASIAN_WORD;
            if !text.is_empty() && !is_too_long(text) && !is_sentence {
                return true;
            }
        }
        false
    }

    fn token(&self) -> &Token {
        &self.token
    }

    fn token_mut(&mut self) -> &mut Token {
        &mut self.token
    }
}

/// Whether the index leaves out this folded word.
pub(crate) fn is_too_long(folded: &str) -> bool {
    folded.len() > LONGEST_WORD && folded.chars().count() > LONGEST_WORD
}

/// The base form of a folded word, or nothing for one that the index leaves
/// out.
pub(crate) fn base_form(language: Option<Language>, folded: &str) -> Option<String> {
    let is_right = !folded.is_empty() && !is_too_long(folded);
    is_right.then(|| match language {
        Some(language) => language.base_form(folded),
        None => folded.into(),
    })
}

/// Makes the tokens of the fields for the simple search and for patterns: what
/// stands between two spaces, with all characters. Asian letters are left out,
/// because the other fields have them.
#[derive(Clone, Debug)]
pub(crate) struct ChunkTokenizer;

impl Tokenizer for ChunkTokenizer {
    type TokenStream<'a> = ChunkTokens<'a>;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> ChunkTokens<'a> {
        ChunkTokens {
            text,
            chunk: Vec::new(),
            next: None,
            // The index does not keep the places of chunks.
            token: Token {
                position: 0,
                ..Token::default()
            },
        }
    }
}

pub(crate) struct ChunkTokens<'a> {
    text: &'a str,
    /// The folded chunk, if it needs more than one piece.
    chunk: Vec<char>,
    /// Where the next piece begins.
    next: Option<usize>,
    token: Token,
}

impl TokenStream for ChunkTokens<'_> {
    fn advance(&mut self) -> bool {
        self.token.text.clear();
        if let Some(start) = self.next {
            let end = Ord::min(start + LONGEST_CHUNK, self.chunk.len());
            self.token.text.push(CONTINUED);
            self.token.text.extend(&self.chunk[start..end]);
            self.next = (end < self.chunk.len()).then_some(start + LONGEST_SAFE_PART);
            return true;
        }
        while self.token.text.is_empty() {
            let Some((chunk, rest)) = next_chunk(self.text) else {
                return false;
            };
            self.text = rest;
            fold(chunk, &mut self.token.text);
        }
        let text = &mut self.token.text;
        if text.len() > LONGEST_CHUNK && text.chars().count() > LONGEST_CHUNK {
            self.chunk.clear();
            self.chunk.extend(text.chars());
            text.clear();
            text.extend(&self.chunk[..LONGEST_CHUNK]);
            self.next = Some(LONGEST_SAFE_PART);
        }
        true
    }

    fn token(&self) -> &Token {
        &self.token
    }

    fn token_mut(&mut self) -> &mut Token {
        &mut self.token
    }
}

/// The first part without spaces and Asian letters, and the text behind it.
pub(crate) fn next_chunk(text: &str) -> Option<(&str, &str)> {
    let is_between = |character: char| character.is_whitespace() || is_asian(character);
    let text = text.trim_start_matches(is_between);
    let end = text.find(is_between).unwrap_or(text.len());
    (end > 0).then(|| text.split_at(end))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(mut tokenizer: impl Tokenizer, text: &str) -> Vec<(usize, String)> {
        let mut stream = tokenizer.token_stream(text);
        let mut tokens = Vec::new();
        while let Some(token) = stream.next() {
            tokens.push((token.position, token.text.clone()));
        }
        tokens
    }

    fn texts(tokenizer: impl Tokenizer, text: &str) -> Vec<String> {
        let tokens = tokens(tokenizer, text).into_iter();
        tokens.map(|(_, text)| text).collect()
    }

    #[test]
    fn different_spellings_become_the_same_text() {
        for (one, other) in [
            ("Café", "CAFE"),
            ("Cafe\u{301}", "cafe"),
            ("Straße", "STRASSE"),
            ("Müller", "muller"),
            ("Øre Æble Œuvre", "ore aeble oeuvre"),
            ("Łódź", "lodz"),
            ("Příliš žluťoučký", "prilis zlutoucky"),
            ("İstanbul ılık", "istanbul ilik"),
            ("Ελλάδος", "ΕΛΛΑΔΟΣ"),
            ("Ёлка", "елка"),
            ("مُحَمَّد", "محمد"),
            ("أحمد", "احمد"),
            ("ﬁnance", "finance"),
            ("ＡＢＣ１２３", "abc123"),
            ("ｶﾞｲﾄﾞ", "ガイド"),
            ("Rech\u{ad}nung", "rechnung"),
        ] {
            assert_eq!(folded(one), folded(other), "{one}");
        }
    }

    #[test]
    fn other_letters_stay_different() {
        for (one, other) in [
            ("мой", "мои"),
            ("їх", "іх"),
            ("が", "か"),
            ("தமிழ்", "தமிழ"),
            ("مئة", "مية"),
            ("مسؤول", "مسوول"),
        ] {
            assert_ne!(folded(one), folded(other), "{one}");
        }
    }

    #[test]
    fn words_end_at_every_other_character() {
        let found: Vec<_> = words("ORD-2003, (e\u{301}t\u{e9})! 第3回ABC")
            .map(|word| (word.text, word.is_asian))
            .collect();
        let expected = [
            ("ORD", false),
            ("2003", false),
            ("e\u{301}t\u{e9}", false),
            ("第", true),
            ("3", false),
            ("回", true),
            ("ABC", false),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn words_get_their_base_form_and_their_place() {
        let english = WordTokenizer(Some(Language::English));
        let expected = [(0, "the"), (1, "organiz"), (2, "run"), (3, "copi")];
        let found = tokens(english, "The organizations – running copies");
        let found: Vec<_> = found
            .iter()
            .map(|(place, text)| (*place, &**text))
            .collect();
        assert_eq!(found, expected);
        assert_eq!(texts(WordTokenizer(None), "Running"), ["running"]);
    }

    #[test]
    fn asian_words_become_pairs() {
        let tokenizer = WordTokenizer(Some(Language::English));
        let expected = ["2024", "東京", "京都", "都", "tokyo"];
        assert_eq!(texts(tokenizer, "2024東京都Tokyo"), expected);
    }

    #[test]
    fn very_long_words_are_left_out() {
        let text = format!("{} {} b", "ä".repeat(128), "a".repeat(129));
        assert_eq!(texts(WordTokenizer(None), &text).len(), 2);
    }

    #[test]
    fn whole_words_are_not_in_their_base_form() {
        assert_eq!(
            texts(
                WholeWordTokenizer,
                "Invoices for the Café, A-13 (naïve) 請求書2025"
            ),
            [
                "invoices",
                "for",
                "the",
                "cafe",
                "a",
                "13",
                "naive",
                "請求書",
                "2025"
            ]
        );
        let sentence = "東".repeat(LONGEST_ASIAN_WORD + 1);
        let long = "a".repeat(LONGEST_WORD + 1);
        assert_eq!(
            texts(WholeWordTokenizer, &format!("{sentence} {long} b")),
            ["b"]
        );
    }

    #[test]
    fn chunks_keep_all_characters() {
        let expected = ["(a-1312/99)", "naive,", "ord", "$"];
        assert_eq!(
            texts(ChunkTokenizer, " (A-1312/99)\n naïve, ORD東京 $"),
            expected
        );
    }

    #[test]
    fn each_part_of_a_long_chunk_is_in_one_piece() {
        let text: String = (0..60).map(|number| format!("{number:04}/")).collect();
        let pieces = texts(ChunkTokenizer, &text);
        assert!(pieces.len() > 4 && !pieces[0].starts_with(CONTINUED));
        assert!(
            pieces[1..]
                .iter()
                .all(|piece| piece.starts_with(CONTINUED) && piece.len() <= LONGEST_CHUNK + 1)
        );
        for start in 0..=text.len() - LONGEST_SAFE_PART {
            let part = &text[start..start + LONGEST_SAFE_PART];
            assert!(pieces.iter().any(|piece| piece.contains(part)), "{part}");
        }
    }

    #[test]
    fn letters_know_where_they_end() {
        assert_eq!(letters("ｶﾞイ"), [('ガ', 6), ('イ', 9)]);
    }
}
