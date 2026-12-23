//! Words with the wildcards `?`, `*` and `[...]`.

use crate::Language;
use crate::text::{base_form, folded};

#[derive(Clone, Debug, PartialEq)]
enum Piece {
    /// Letters and digits, and their base form if it is a different one.
    Fixed(String, Option<String>),
    One,
    Several,
    Set {
        ranges: Vec<(char, char)>,
        is_excluded: bool,
    },
}

/// A pattern for one complete word.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pattern {
    pieces: Vec<Piece>,
    /// The longest part without wildcards. A word without it cannot match.
    fixed: String,
    /// The same part for a base form.
    fixed_base: Option<String>,
}

impl Pattern {
    pub fn has_wildcard(text: &str) -> bool {
        let mut rest = text;
        while let Some(start) = rest.find(['*', '?', '[']) {
            if !rest[start..].starts_with('[') || set(&rest[start..]).is_some() {
                return true;
            }
            rest = &rest[start + 1..];
        }
        false
    }

    /// `*` alone, which every word matches.
    pub fn is_everything(text: &str) -> bool {
        !text.is_empty() && text.chars().all(|character| character == '*')
    }

    /// The language is for `matches_base`.
    pub fn read(text: &str, language: Option<Language>) -> Self {
        let mut pieces = Vec::new();
        let mut rest = text;
        while let Some(character) = rest.chars().next() {
            let (piece, length) = match character {
                '*' => (Piece::Several, 1),
                '?' => (Piece::One, 1),
                '[' if let Some((piece, length)) = set(rest) => (piece, length),
                _ => {
                    let end = rest[character.len_utf8()..].find(['*', '?', '[']);
                    let end = end.map_or(rest.len(), |end| end + character.len_utf8());
                    // A text without a wildcard as a whole, because an accent
                    // can be a character of its own.
                    let text = folded(&rest[..end]);
                    let base = base_form(language, &text).filter(|base| *base != text);
                    (Piece::Fixed(text, base), end)
                }
            };
            if piece != Piece::Several || pieces.last() != Some(&Piece::Several) {
                pieces.push(piece);
            }
            rest = &rest[length..];
        }
        let fixed = pieces.iter().filter_map(|piece| match piece {
            Piece::Fixed(text, base) => Some((text.clone(), base.clone())),
            _ => None,
        });
        let longest = fixed.max_by_key(|(text, _)| text.len());
        let (fixed, fixed_base) = longest.unwrap_or_default();
        Self {
            pieces,
            fixed,
            fixed_base,
        }
    }

    pub fn fixed_part(&self) -> &str {
        &self.fixed
    }

    /// Whether the folded word fits as a whole.
    pub fn matches(&self, word: &str) -> bool {
        word.contains(&self.fixed) && self.fits(word, false)
    }

    /// Whether the base form of a word fits. Each part without wildcards
    /// matches as it is or in its own base form, so `invoices*` finds "invoice"
    /// too. v3.6.3 compares patterns in this way.
    pub fn matches_base(&self, word: &str) -> bool {
        let has_base = |base: &String| word.contains(base);
        (word.contains(&self.fixed) || self.fixed_base.as_ref().is_some_and(has_base))
            && self.fits(word, true)
    }

    fn fits(&self, word: &str, has_bases: bool) -> bool {
        // All places in the word that the pieces up to now can end at. So the
        // time is limited, whatever the number of wildcards is.
        let mut ends = vec![0];
        let mut next = Vec::new();
        for piece in &self.pieces {
            next.clear();
            match piece {
                Piece::Several => {
                    let first = ends[0];
                    next.extend((first..=word.len()).filter(|end| word.is_char_boundary(*end)));
                }
                Piece::Fixed(text, base) => {
                    let base = base.as_ref().filter(|_| has_bases);
                    for text in [Some(text), base].into_iter().flatten() {
                        let ends = ends.iter().filter(|end| word[**end..].starts_with(&**text));
                        next.extend(ends.map(|end| end + text.len()));
                    }
                    if base.is_some() {
                        next.sort_unstable();
                        next.dedup();
                    }
                }
                Piece::One | Piece::Set { .. } => {
                    let characters = ends.iter().filter_map(|end| {
                        let character = word[*end..].chars().next()?;
                        piece.fits(character).then(|| end + character.len_utf8())
                    });
                    next.extend(characters);
                }
            }
            if next.is_empty() {
                return false;
            }
            std::mem::swap(&mut ends, &mut next);
        }
        ends.last() == Some(&word.len())
    }
}

impl Piece {
    /// Whether a piece for one character fits.
    fn fits(&self, character: char) -> bool {
        match self {
            Self::Set {
                ranges,
                is_excluded,
            } => {
                let mut ranges = ranges.iter();
                ranges.any(|(from, to)| (*from..=*to).contains(&character)) != *is_excluded
            }
            _ => true,
        }
    }
}

/// A set of characters such as `[ab]`, `[a-f]` or `[!ab]` at the start of the
/// text, and its length.
fn set(text: &str) -> Option<(Piece, usize)> {
    let inside = text.strip_prefix('[')?;
    let (inside, _) = inside.split_once(']')?;
    let length = inside.len() + 2;
    let (is_excluded, inside) = match inside.strip_prefix('!') {
        Some(inside) => (true, inside),
        None => (false, inside),
    };
    let is_right = |character: char| character.is_alphanumeric() || character == '-';
    if inside.is_empty() || !inside.chars().all(is_right) {
        return None;
    }
    let characters: Vec<_> = folded(inside).chars().collect();
    let mut ranges = Vec::new();
    let mut rest = &*characters;
    while let [from, others @ ..] = rest {
        let (to, others) = match others {
            ['-', to, others @ ..] => (to, others),
            _ => (from, others),
        };
        ranges.push((*from, *to));
        rest = others;
    }
    let piece = Piece::Set {
        ranges,
        is_excluded,
    };
    Some((piece, length))
}

/// The end of a word with wildcards at the start of the text.
pub(crate) fn end_of_word(text: &str) -> usize {
    let mut position = 0;
    while let Some(character) = text[position..].chars().next() {
        position += match character {
            '*' | '?' => 1,
            '[' => match set(&text[position..]) {
                Some((_, length)) => length,
                None => break,
            },
            _ if character.is_alphanumeric()
                || unicode_normalization::char::is_combining_mark(character) =>
            {
                character.len_utf8()
            }
            _ => break,
        };
    }
    position
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_fit_complete_words() {
        for (pattern, right, wrong) in [
            ("light*", ["light", "lighthouse"], ["alight", "ligh"]),
            ("*house", ["house", "lighthouse"], ["houses", "hous"]),
            ("c?pper", ["copper", "cupper"], ["cpper", "coopper"]),
            ("[fd]ox*", ["fox", "doxy"], ["box", "fo"]),
            ("201[2-4]", ["2012", "2014"], ["2015", "20123"]),
            ("[!kl]arden", ["garden", "harden"], ["karden", "arden"]),
            ("*a*b*c", ["abc", "xaxbbxcc"], ["acb", "abcd"]),
            ("Caf\u{e9}*", ["cafe", "cafes"], ["caf", "acafe"]),
            ("*ab?b*", ["ababab", "xabcb"], ["abba", "abb"]),
            ("?", ["a", "語"], ["", "ab"]),
        ] {
            assert!(Pattern::has_wildcard(pattern), "{pattern}");
            let read = Pattern::read(pattern, None);
            assert!(right.iter().all(|word| read.matches(word)), "{pattern}");
            assert!(!wrong.iter().any(|word| read.matches(word)), "{pattern}");
            for word in right {
                assert!(word.contains(read.fixed_part()), "{pattern}");
            }
        }
    }

    /// Taken from answers of v3.6.3.
    #[test]
    fn each_part_can_be_a_base_form() {
        for (language, pattern, right, wrong) in [
            (Language::English, "invoices*", "invoic", "invo"),
            (Language::English, "*ganize", "organiz", "organ"),
            (Language::English, "unive?sities", "universiti", "univers"),
            (Language::English, "gas*", "gas", "ga"),
            (Language::German, "Rechnungen*", "rechnung", "rechn"),
            // One part is a base form, and the other one is not.
            (
                Language::German,
                "Frühlings?itter*",
                "fruhlingsritt",
                "fruhling",
            ),
            (
                Language::German,
                "aufge?chaltet",
                "aufgeschaltet",
                "aufgabe",
            ),
        ] {
            let read = Pattern::read(pattern, Some(language));
            assert!(read.matches_base(right), "{pattern}");
            assert!(!read.matches_base(wrong), "{pattern}");
        }
        let read = Pattern::read("invoices*", Some(Language::English));
        assert!(read.matches("invoices") && !read.matches("invoice"));
    }

    #[test]
    fn many_wildcards_are_no_problem() {
        let start = std::time::Instant::now();
        let pattern = Pattern::read(&"*a?".repeat(1300), Some(Language::English));
        assert!(!pattern.matches_base(&"a".repeat(128)));
        let pattern = Pattern::read(&"*runs".repeat(800), Some(Language::English));
        assert!(!pattern.matches_base(&"run".repeat(42)));
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn some_brackets_are_no_set() {
        for text in ["a[b", "[]", "[a b]", "plain", "[!]"] {
            assert!(!Pattern::has_wildcard(text), "{text}");
        }
    }
}
