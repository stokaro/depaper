//! Rules with a regular expression.

mod runner;
mod translate;

use regex_automata::{Anchored, Input, meta};
use serde::{Deserialize, Serialize};

pub(crate) use runner::Finding;
pub use runner::{Limit, Runner, TASK, child_process};

/// One label could not be mapped within the worker limits.
#[derive(Debug, thiserror::Error, Serialize, Deserialize)]
#[error("could not apply the label mapping")]
pub struct MappingError;

/// How much memory a translated expression can take, in bytes.
const SIZE: usize = 10 << 20;

/// What searches for an expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Engine {
    /// The time grows only with the length of the text.
    Linear,
    /// It tries one way after the other, and that can take longer than anybody lives.
    Steps,
}

/// An expression for one of the engines.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Expression {
    source: String,
    /// The same without lookaround, borders of words and references. It finds at least as
    /// much, and always fast. So where it finds nothing, nobody has to look further. There
    /// is none if it would be the same.
    wide: Option<String>,
    engine: Engine,
}

/// Why Depaper cannot search for an expression.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
pub enum Mistake {
    /// Python has it perhaps, and the engines here do not.
    #[error("\"{part}\" is not supported")]
    Unknown { part: String },
    #[error("a \"{what}\" is not closed")]
    NotClosed { what: char },
    #[error("a \")\" has no \"(\" before it")]
    ClosedTooOften,
    #[error("there is nothing before \"{sign}\" that can be repeated")]
    NothingToRepeat { sign: String },
    #[error("at most {most} repetitions are possible")]
    TooManyRepetitions { most: u32 },
    #[error("\"{part}\" has the wrong order")]
    WrongOrder { part: String },
    #[error("there is no group \"{name}\" before this place")]
    NoGroup { name: String },
    #[error("the group \"{name}\" is still open at the place that refers to it")]
    OpenGroup { name: String },
    #[error("more than one group has the name \"{name}\"")]
    SeveralGroups { name: String },
    #[error("the last character is a single \"\\\"")]
    EndsWithBackslash,
    #[error("the groups are too deep inside each other")]
    TooDeep,
    #[error("it is too large")]
    TooLarge,
    /// The words of the engine.
    #[error("{reason}")]
    Refused { reason: String },
}

enum Search {
    Linear(meta::Regex),
    Steps(fancy_regex::Regex),
}

/// An expression whose search needs time only in proportion to the text.
fn linear(source: &str) -> Result<meta::Regex, Mistake> {
    let limit = meta::Config::new().nfa_size_limit(Some(SIZE));
    let built = meta::Builder::new().configure(limit).build(source);
    built.map_err(|error| match (error.syntax_error(), error.size_limit()) {
        (Some(error), _) => refused(error),
        (None, Some(_)) => Mistake::TooLarge,
        (None, None) => refused(&error),
    })
}

fn refused(error: &dyn std::fmt::Display) -> Mistake {
    // The engine shows the expression first, and marks the place below it.
    let error = error.to_string();
    let reason = error.lines().next_back().unwrap_or_default();
    Mistake::Refused {
        reason: reason.trim_start_matches("error: ").into(),
    }
}

impl Expression {
    fn prepare(&self) -> Result<Search, Mistake> {
        match self.engine {
            Engine::Linear => linear(&self.source).map(Search::Linear),
            // The process has a limit for its time, which means more than a number of steps.
            Engine::Steps => fancy_regex::RegexBuilder::new(&self.source)
                .delegate_size_limit(SIZE)
                .backtrack_limit(usize::MAX)
                .build()
                .map(Search::Steps)
                .map_err(|error| refused(&error)),
        }
    }
}

/// Looks for a mistake in an expression, before somebody saves it.
///
/// # Errors
///
/// If Depaper cannot search for it. An expression that takes too long is no mistake: that
/// also depends on the text.
pub fn check(pattern: &str) -> Result<(), Mistake> {
    translate::translate(pattern, true, true)?
        .prepare()
        .map(drop)
}

/// How many places the exact expression looks at one by one. With more of them, a search in
/// the whole text is faster.
const MOST_PLACES: usize = 200;

impl Expression {
    /// Builds the engines for a search in this text.
    fn ready(&self, text: &str) -> Result<Ready, NoAnswer> {
        let search = self.prepare().map_err(NoAnswer::Mistake)?;
        // The fast way of the engine knows the borders of words in ASCII.
        let needs_wide = self.engine == Engine::Steps || !text.is_ascii();
        // A wide expression can be too large where the exact one is not.
        let wide = self.wide.as_deref().filter(|_| needs_wide);
        let wide = wide.and_then(|wide| linear(wide).ok());
        // Attach the starting position without cutting off the text
        // before it. Lookbehind and the beginning of a line still need it.
        let at_place = if wide.is_some() && self.engine == Engine::Steps {
            fancy_regex::RegexBuilder::new(&format!(r"\G(?:{})", self.source))
                .delegate_size_limit(SIZE)
                .backtrack_limit(usize::MAX)
                .build()
                .ok()
        } else {
            None
        };
        Ok(Ready {
            search,
            wide,
            at_place,
        })
    }
}

/// The engines of an expression.
struct Ready {
    search: Search,
    wide: Option<meta::Regex>,
    at_place: Option<fancy_regex::Regex>,
}

impl Ready {
    /// Whether it finds something. The error is the reason of an engine that has given up.
    fn is_in(&self, text: &str) -> Result<bool, NoAnswer> {
        match (&self.search, &self.wide) {
            (_, Some(wide)) if !wide.is_match(text) => Ok(false),
            (Search::Steps(search), Some(wide)) if self.at_place.is_some() => {
                let exact = self.at_place.as_ref().expect("checked above");
                let mut from = 0;
                let stopped = |error: fancy_regex::Error| NoAnswer::Stopped(error.to_string());
                for _ in 0..MOST_PLACES {
                    let Some(place) = wide.find(Input::new(text).range(from..)) else {
                        return Ok(false);
                    };
                    if exact
                        .find_from_pos(text, place.start())
                        .map_err(stopped)?
                        .is_some()
                    {
                        return Ok(true);
                    }
                    let Some(next) = text[place.start()..].chars().next() else {
                        return Ok(false);
                    };
                    from = place.start() + next.len_utf8();
                }
                search
                    .find_from_pos(text, from)
                    .map(|found| found.is_some())
                    .map_err(stopped)
            }
            (Search::Linear(search), Some(wide)) => {
                // Each place where the exact one finds something is one of the wide one.
                let mut from = 0;
                for _ in 0..MOST_PLACES {
                    let Some(place) = wide.find(Input::new(text).range(from..)) else {
                        return Ok(false);
                    };
                    let here = Input::new(text).range(place.start()..);
                    if search.is_match(here.anchored(Anchored::Yes)) {
                        return Ok(true);
                    }
                    let Some(next) = text[place.start()..].chars().next() else {
                        return Ok(false);
                    };
                    from = place.start() + next.len_utf8();
                }
                Ok(search.is_match(Input::new(text).range(from..)))
            }
            (Search::Linear(search), None) => Ok(search.is_match(text)),
            (Search::Steps(search), _) => {
                let found = search.is_match(text);
                found.map_err(|error| NoAnswer::Stopped(error.to_string()))
            }
        }
    }
}

/// Why a search has no answer.
#[derive(Debug, Serialize, Deserialize)]
enum NoAnswer {
    Mistake(Mistake),
    /// The engine has given up in this text.
    Stopped(String),
}

/// The letters `İ` and `ı`, for which the engines need help.
fn has_turkish(text: &str) -> bool {
    text.contains(['\u{130}', '\u{131}'])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `None` if the expression has a mistake.
    fn search(pattern: &str, text: &str) -> Option<bool> {
        let expression = translate::translate(pattern, true, has_turkish(text)).ok()?;
        // A letter outside of ASCII takes the other way through the search.
        let [found, beside] = [text.to_owned(), format!("{text}\n\nя")].map(|text| {
            let found = expression.ready(&text).ok()?.is_in(&text).ok()?;
            let exact = match expression.prepare().ok()? {
                Search::Linear(search) => search.is_match(&text),
                Search::Steps(search) => search.is_match(&text).ok()?,
            };
            assert_eq!(found, exact, "{expression:?} in {text:?}");
            Some(found)
        });
        found.filter(|_| beside.is_some())
    }

    /// The answers are those of the module `regex` for Python, version 2.5.148, with its
    /// flag `IGNORECASE`.
    #[test]
    fn expressions_mean_the_same_as_in_python() {
        for (pattern, text, expected) in [
            (r"^alpha", "alpha beta", true),
            (r"beta$", "alpha beta\n", true),
            (r"beta$", "alpha beta\n\n", false),
            (r"beta\Z", "alpha beta\n", false),
            (r"beta\Z", "alpha beta", true),
            (r"(beta$|x)", "alpha beta\n", true),
            (r"(a$)\n", "a\n", true),
            (r"a$|b", "a\n", true),
            (r"^beta", "alpha\nbeta", false),
            (r"(?m)^beta$", "alpha\nbeta\nx", true),
            (r"(?m:^beta$)", "alpha\nbeta\nx", true),
            (r"a.b", "a\nb", false),
            (r"a.b", "a\rb", true),
            (r"(?s)a.b", "a\nb", true),
            (r"INV-\d{4}", "inv-2024", true),
            (r"\d+", "٣٤", true),
            (r"^\w+$", "Übung", true),
            (r"^\w+$", "x²", false),
            (r"\bbung", "u\u{308}bung", false),
            (r"\s", "\u{a0}", true),
            (r"\s", "\u{200b}", false),
            (r"übung", "ÜBUNG", true),
            (r"straße", "STRASSE", false),
            (r"straße", "STRAẞE", true),
            (r"istanbul", "İSTANBUL", true),
            (r"istanbul", "ıstanbul", false),
            (r"İ", "i", true),
            (r"ı", "I", true),
            (r"ı", "i", false),
            (r"[a-z]", "\u{212a}", true),
            (r"^[^ü]$", "Ü", false),
            (r"(?P<n>\w+) (?P=n)", "foo foo", true),
            (r"(?P<n>\w+) (?P=n)", "foo bar", false),
            (r"(\w+) \1", "Foo foo", true),
            (r"(\w)(\w)\g<2>", "abb", true),
            (r"(?<=no )x", "no x", true),
            (r"(?<!no )x", "no x", false),
            (r"(?<=a|bc)x", "bcx", true),
            (r"(?<=\d+)x", "12x", true),
            (r"(?<=^|\s)foo", "a foo", true),
            (r"foo(?!bar)", "foobar", false),
            (r"foo(?=bar)", "foobar", true),
            (r"a{,2}b", "aab", true),
            (r"^a{,2}$", "a{,2}", false),
            (r"a{2", "a{2", true),
            (r"x{a}", "x{a}", true),
            (r"{", "{", true),
            (r"}", "}", true),
            (r"]", "]", true),
            (r"[[]", "[", true),
            (r"[]a]", "]", true),
            (r"[^]a]", "b", true),
            (r"[a&&b]", "&", true),
            (r"[a||b]", "|", true),
            (r"[a~~b]", "~", true),
            (r"[\w-]+$", "a-b", true),
            (r"[a\-z]", "-", true),
            (r"[a\-z]", "b", false),
            (r"[[:alpha:]]", "ü", true),
            (r"[[a]]", "a]", true),
            (r"[\d-x]", "-", true),
            (r"[a-\d]", "-", true),
            (
                r"\-\/\:\_\ \#\%\&\,\;\<\=\>\@\`\~\!",
                "-/:_ #%&,;<=>@`~!",
                true,
            ),
            (r"\h", "\t", true),
            (r"\h", "a", false),
            (r"\R", "\r\n", true),
            (r"a\Kb", "ab", true),
            (r"\u00fc", "ü", true),
            (r"\xfc", "ü", true),
            (r"\U0001F600", "\u{1f600}", true),
            (r"\077", "?", true),
            (r"[\b]", "\u{8}", true),
            (r"\a\f\v", "\u{7}\u{c}\u{b}", true),
            (r"(?i:ABC)d", "abcd", true),
            (r"(?-i:ABC)", "abc", false),
            ("(?x) a b # c", "ab", true),
            ("(?x: a b ) c", "ab c", true),
            (r"(?#note)a", "a", true),
            (r"(?iu)ü", "Ü", true),
            (r"a*+a", "aaa", false),
            (r"a++b", "aab", true),
            (r"(?>a+)a", "aaa", false),
            (r"^(a)?(?(1)b|c)$", "ab", true),
            (r"^(a)?(?(1)b|c)$", "ac", false),
            (r"(?:(a)|\1)*b", "aab", true),
            (r"((a)\2)", "aa", true),
            (r"(a)(?=\1)", "aa", true),
            (r"\p{L}+", "ü", true),
            (r"^\P{L}+$", "ü", false),
            (r"\p{IsGreek}", "σ", true),
            (r"[\p{L}\d]", "5", true),
            (r"\mfoo\M", "a foo", true),
            (r"\mfoo\M", "afoo", false),
            ("", "a", true),
            ("|", "a", true),
            (r"a+?b", "aab", true),
            (r"\\", "\\", true),
            (r"\bC\+\+", "use C++ now", true),
            (r"\bfoo\b", "foo_bar", false),
            (r"\bfoo\b", "foo-bar", true),
            (r"[^\W\d_]", "ü", true),
            (r"(?<![\w.])\d+", "a12", false),
            (r"\d{2}\.\d{2}\.\d{4}", "12.04.2026", true),
            (r"(?!)", "a", false),
            (r"\Ab|c\Z", "xc", true),
        ] {
            assert_eq!(
                search(pattern, text),
                Some(expected),
                "{pattern} in {text:?}"
            );
        }
    }

    /// The way over the wide expression must find the same as the exact one alone.
    #[test]
    fn the_short_way_loses_nothing() {
        const PARTS: [&str; 26] = [
            "a",
            "b",
            "ü",
            " ",
            "-",
            ".",
            r"\w",
            r"\b",
            r"\b",
            r"\B",
            r"\m",
            r"\M",
            "^",
            "$",
            r"\Z",
            "(?=a)",
            "(?!b)",
            "(?<=a)",
            "(?<!ü)",
            "(?>a+)",
            "(a|b)",
            r"(?=\b(?:a|ü))",
            "(?!a(?=b))",
            "(b|ü$)",
            "[^a]",
            r"(?<=\b.)",
        ];
        const SIGNS: [&str; 8] = ["", "", "", "", "*", "+", "?", "{1,2}"];
        // The same numbers in each run.
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut below = |limit: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % limit as u64).unwrap()
        };
        let (mut compared, mut found) = (0, 0);
        for _ in 0..4000 {
            let mut pattern = String::new();
            for _ in 0..1 + below(5) {
                pattern.push_str(PARTS[below(PARTS.len())]);
                pattern.push_str(SIGNS[below(SIGNS.len())]);
                if below(12) == 0 {
                    pattern.push('|');
                }
            }
            if pattern.contains("(a|b)") && below(3) == 0 {
                pattern.push_str(r"\1");
            }
            let letters = ['a', 'b', 'ü', ' ', '-', '\n'];
            let text: String = (0..below(9))
                .map(|_| letters[below(letters.len())])
                .collect();
            // `search` compares both ways.
            if let Some(is_there) = search(&pattern, &text) {
                compared += 1;
                found += usize::from(is_there);
            }
        }
        assert!(found > 500 && compared - found > 500, "{compared} {found}");
    }

    #[test]
    fn a_mistake_has_a_reason() {
        for (pattern, reason) in [
            ("(", "a \"(\" is not closed"),
            ("a)", "a \")\" has no \"(\" before it"),
            ("[a", "a \"[\" is not closed"),
            ("*a", "there is nothing before \"*\" that can be repeated"),
            ("a**", "there is nothing before \"*\" that can be repeated"),
            (
                "a{2}{3}",
                "there is nothing before \"{3,3}\" that can be repeated",
            ),
            ("[z-a]", "\"z-a\" has the wrong order"),
            ("a{3,2}", "\"3,2\" has the wrong order"),
            ("a{5000}", "at most 1000 repetitions are possible"),
            (r"(a)\2", "there is no group \"2\" before this place"),
            (r"(?P=n)", "there is no group \"n\" before this place"),
            (
                r"(((\2)|)\p{L}){2}",
                "the group \"2\" is still open at the place that refers to it",
            ),
            (
                r"(a(?(1)b|c))",
                "the group \"1\" is still open at the place that refers to it",
            ),
            (
                r"(?P<n>a(?P=n))",
                "the group \"n\" is still open at the place that refers to it",
            ),
            (
                r"(?:(?P<n>a)|(?P<n>b))(?P=n)",
                "more than one group has the name \"n\"",
            ),
            ("a\\", "the last character is a single \"\\\""),
            (r"\y", "\"\\y\" is not supported"),
            (r"\N{EURO SIGN}", "\"\\N\" is not supported"),
            ("(foo){e<=1}", "\"{e<=1}\" is not supported"),
            (r"(?a)\w", "\"(?a\" is not supported"),
            ("(?P>n)", "\"(?P\" is not supported"),
            ("[[:foo:]]", "\"[:foo\" is not supported"),
            (r"\p{Nothing}", "Unicode property not found"),
        ] {
            let mistake = check(pattern).unwrap_err().to_string();
            assert_eq!(mistake, reason, "{pattern}");
        }
        let deep = "(".repeat(101) + &")".repeat(101);
        assert_eq!(check(&deep), Err(Mistake::TooDeep));
        assert!(check(r"(?:(?:\w{900}){900}){900}").is_err());
        assert_eq!(check(r"(?<=INV-)\d+"), Ok(()));
    }

    #[test]
    fn only_some_expressions_need_steps() {
        let engine = |pattern| translate::translate(pattern, true, false).unwrap().engine;
        for pattern in [
            r"\bInvoice\b.*\b(\d+) EUR$",
            "(a+)+$",
            "(foo|bar$)",
            r"\w+@\w+",
        ] {
            assert_eq!(engine(pattern), Engine::Linear, "{pattern}");
        }
        for pattern in ["a(?=b)", r"(a)\1", "a++", r"(a$)\s"] {
            assert_eq!(engine(pattern), Engine::Steps, "{pattern}");
        }
    }
}
