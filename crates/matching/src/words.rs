//! Rules that look for words, or for a text as it is written.
//!
//! All terms of all rules are found in one pass over the text. So the number of rules
//! hardly matters.

use std::collections::HashMap;

use aho_corasick::{AhoCorasick, AhoCorasickKind, MatchKind};

use crate::letters::{Folds, is_space, is_word};

/// How the text has to look like for a term.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Form {
    /// Large and small letters are the same.
    pub ignores_case: bool,
    /// Any amount of white space is one space.
    pub joins_spaces: bool,
}

impl Form {
    fn of(self, text: &str) -> String {
        let mut folds = Folds::default();
        let mut result = String::with_capacity(text.len());
        let mut was_space = false;
        for character in text.chars() {
            let is_space = self.joins_spaces && is_space(character);
            match is_space {
                true if was_space => {}
                true => result.push(' '),
                false if self.ignores_case => result.push(folds.of(character)),
                false => result.push(character),
            }
            was_space = is_space;
        }
        result
    }
}

/// The terms of the algorithms for words. Spaces separate them, and quotes hold several
/// words together. A quote without another one behind it is part of its word.
pub(crate) fn terms(pattern: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut rest = pattern.trim_start_matches(is_space);
    while let Some(first) = rest.chars().next() {
        let quoted = rest.strip_prefix('"').and_then(|rest| rest.split_once('"'));
        let (term, after) = match quoted {
            Some((term, after)) if first == '"' && !term.is_empty() => (term, after),
            _ => rest.split_at(rest.find(is_space).unwrap_or(rest.len())),
        };
        let words: Vec<_> = term
            .split(is_space)
            .filter(|word| !word.is_empty())
            .collect();
        // `" "` has no word in it, so it finds nothing.
        if !words.is_empty() {
            terms.push(words.join(" "));
        }
        rest = after.trim_start_matches(is_space);
    }
    terms
}

/// The terms with one form.
#[derive(Debug, Default)]
struct Group {
    /// Each term once, in its form.
    terms: Vec<String>,
    numbers: HashMap<String, usize>,
    search: Option<AhoCorasick>,
}

/// A term that was added before.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Term {
    form: Form,
    number: usize,
}

/// All terms of all rules.
#[derive(Debug, Default)]
pub(crate) struct Terms(HashMap<Form, Group>);

/// The terms that are in a text.
#[derive(Debug)]
pub(crate) struct Present(HashMap<Form, Vec<bool>>);

impl Present {
    pub fn has(&self, term: Term) -> bool {
        self.0
            .get(&term.form)
            .is_some_and(|found| found[term.number])
    }
}

impl Terms {
    pub fn add(&mut self, form: Form, term: &str) -> Term {
        let group = self.0.entry(form).or_default();
        let term = form.of(term);
        let next = group.terms.len();
        let number = *group.numbers.entry(term.clone()).or_insert(next);
        if number == next {
            group.terms.push(term);
        }
        Term { form, number }
    }

    /// Call it after the last term.
    pub fn prepare(&mut self) {
        for group in self.0.values_mut() {
            // The other kinds are faster, and need much more time and memory before.
            let search = AhoCorasick::builder()
                .kind(Some(AhoCorasickKind::ContiguousNFA))
                .match_kind(MatchKind::Standard)
                .build(&group.terms);
            // It only fails with gigabytes of terms.
            group.search = search.ok();
        }
    }

    pub fn find(&self, text: &str) -> Present {
        let groups = self.0.iter();
        Present(
            groups
                .map(|(form, group)| (*form, group.find(&form.of(text))))
                .collect(),
        )
    }
}

impl Group {
    fn find(&self, text: &str) -> Vec<bool> {
        let mut found = vec![false; self.terms.len()];
        let mut missing = found.len();
        let Some(search) = &self.search else {
            return found;
        };
        for place in search.find_overlapping_iter(text) {
            let number = place.pattern().as_usize();
            if found[number] {
                continue;
            }
            let term = &self.terms[number];
            let (before, after) = (&text[..place.start()], &text[place.end()..]);
            let begins = is_apart(before.chars().next_back(), term.chars().next());
            if begins && is_apart(after.chars().next(), term.chars().next_back()) {
                found[number] = true;
                missing -= 1;
                if missing == 0 {
                    break;
                }
            }
        }
        found
    }
}

/// Whether a term can end between these characters. A letter must not have another
/// letter beside it. Punctuation has no word of its own, so `C++` and `Inc.` can stand
/// before a space.
fn is_apart(outside: Option<char>, inside: Option<char>) -> bool {
    !(inside.is_some_and(is_word) && outside.is_some_and(is_word))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(text: &str, term: &str, form: Form) -> bool {
        let mut terms = Terms::default();
        let term = terms.add(form, term);
        terms.prepare();
        terms.find(text).has(term)
    }

    #[test]
    fn quotes_hold_words_together() {
        for (pattern, expected) in [
            ("alpha beta", &["alpha", "beta"][..]),
            (" alpha\t beta\n", &["alpha", "beta"]),
            (r#""delta   gamma" zulu"#, &["delta gamma", "zulu"]),
            (r#"" delta ""#, &["delta"]),
            (r#""delta"gamma"#, &["delta", "gamma"]),
            // The quote is part of the word.
            (r#""delta gamma"#, &["\"delta", "gamma"]),
            (r#"a"delta gamma""#, &["a\"delta", "gamma\""]),
            (r#""" alpha"#, &["\"\"", "alpha"]),
            (r#"" ""#, &[]),
            ("", &[]),
        ] {
            assert_eq!(terms(pattern), expected, "{pattern:?}");
        }
    }

    #[test]
    fn a_term_has_no_other_letter_beside_it() {
        let words = Form {
            ignores_case: true,
            joins_spaces: true,
        };
        for (text, term, expected) in [
            ("alpha-1", "alpha", true),
            ("alphas", "alpha", false),
            ("alpha_1", "alpha", false),
            ("½kg", "kg", false),
            ("delta\u{a0}\n gamma", "delta gamma", true),
            ("deltagamma", "delta gamma", false),
            ("Grüße aus İstanbul", "istanbul", true),
            ("STRASSE", "straße", false),
            ("STRAẞE", "straße", true),
            // The first place is wrong, and the second one is right.
            ("alphas alpha", "alpha", true),
            ("We use C++ now", "c++", true),
            ("Example Inc. in Texas", "inc.", true),
            ("cinc. ", "inc.", false),
            ("C++14", "C++", true),
        ] {
            assert_eq!(has(text, term, words), expected, "{text:?} {term:?}");
        }
        let exact = Form {
            ignores_case: false,
            joins_spaces: false,
        };
        assert!(has("delta gamma", "delta gamma", exact));
        assert!(!has("delta\ngamma", "delta gamma", exact));
        assert!(!has("Delta gamma", "delta gamma", exact));
    }

    #[test]
    fn many_terms_are_found_at_once() {
        let mut terms = Terms::default();
        let forms = [true, false].map(|ignores_case| Form {
            ignores_case,
            joins_spaces: true,
        });
        let all: Vec<_> = (0..2000)
            .map(|number| terms.add(forms[number % 2], &format!("Word{number}")))
            .collect();
        terms.prepare();
        let found = terms.find("word4 word5 Word7 word1999 WORD1998 word19");
        let found: Vec<_> = (0..2000).filter(|number| found.has(all[*number])).collect();
        assert_eq!(found, [4, 7, 1998]);
    }
}
