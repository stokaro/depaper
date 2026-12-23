//! Words with the wildcards `?`, `*` and `[...]`.

use crate::text::folded;

#[derive(Clone, Debug, PartialEq)]
enum Item {
    One(char),
    Any,
    Several,
    Set {
        ranges: Vec<(char, char)>,
        is_excluded: bool,
    },
}

/// A pattern for one complete word.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pattern {
    items: Vec<Item>,
    /// The longest part without wildcards. A word without it cannot match.
    fixed: String,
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

    pub fn read(text: &str) -> Self {
        let mut items = Vec::new();
        let mut fixed = String::new();
        let mut longest = String::new();
        let mut rest = text;
        while let Some(character) = rest.chars().next() {
            let (item, length) = match character {
                '*' => (Item::Several, 1),
                '?' => (Item::Any, 1),
                '[' if let Some((item, length)) = set(rest) => (item, length),
                _ => {
                    let end = rest[character.len_utf8()..].find(['*', '?', '[']);
                    let end = end.map_or(rest.len(), |end| end + character.len_utf8());
                    // A text without a wildcard as a whole, because an accent
                    // can be a character of its own.
                    let text = folded(&rest[..end]);
                    items.extend(text.chars().map(Item::One));
                    fixed.push_str(&text);
                    rest = &rest[end..];
                    continue;
                }
            };
            if fixed.len() > longest.len() {
                longest.clone_from(&fixed);
            }
            fixed.clear();
            if item != Item::Several || items.last() != Some(&Item::Several) {
                items.push(item);
            }
            rest = &rest[length..];
        }
        if fixed.len() > longest.len() {
            longest = fixed;
        }
        Self {
            items,
            fixed: longest,
        }
    }

    pub fn fixed_part(&self) -> &str {
        &self.fixed
    }

    /// Whether the folded word fits as a whole.
    pub fn matches(&self, word: &str) -> bool {
        let mut item = 0;
        let mut rest = word;
        // Where to go on after the last `*`, if the next items do not fit.
        let mut again: Option<(usize, &str)> = None;
        loop {
            let next = rest.chars().next();
            match (self.items.get(item), next) {
                (Some(Item::Several), _) => {
                    item += 1;
                    again = Some((item, rest));
                    continue;
                }
                (None, None) => return true,
                (Some(expected), Some(character)) if expected.fits(character) => {
                    item += 1;
                    rest = &rest[character.len_utf8()..];
                    continue;
                }
                _ => {}
            }
            let Some((after, from)) = again else {
                return false;
            };
            let Some(skipped) = from.chars().next() else {
                return false;
            };
            rest = &from[skipped.len_utf8()..];
            item = after;
            again = Some((after, rest));
        }
    }
}

impl Item {
    fn fits(&self, character: char) -> bool {
        match self {
            Self::One(expected) => *expected == character,
            Self::Any => true,
            Self::Several => false,
            Self::Set {
                ranges,
                is_excluded,
            } => {
                let mut ranges = ranges.iter();
                ranges.any(|(from, to)| (*from..=*to).contains(&character)) != *is_excluded
            }
        }
    }
}

/// A set of characters such as `[ab]`, `[a-f]` or `[!ab]` at the start of the
/// text, and its length.
fn set(text: &str) -> Option<(Item, usize)> {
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
    let item = Item::Set {
        ranges,
        is_excluded,
    };
    Some((item, length))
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
        ] {
            assert!(Pattern::has_wildcard(pattern), "{pattern}");
            let read = Pattern::read(pattern);
            assert!(right.iter().all(|word| read.matches(word)), "{pattern}");
            assert!(!wrong.iter().any(|word| read.matches(word)), "{pattern}");
            for word in right {
                assert!(word.contains(read.fixed_part()), "{pattern}");
            }
        }
    }

    #[test]
    fn some_brackets_are_no_set() {
        for text in ["a[b", "[]", "[a b]", "plain", "[!]"] {
            assert!(!Pattern::has_wildcard(text), "{text}");
        }
    }
}
