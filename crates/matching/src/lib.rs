//! Rules that find documents by their text.
//!
//! A tag, a correspondent, a document type and a storage path can each have a rule. This
//! crate knows the rules and a text, and says which rules fit. It reads no database, and
//! does not know what the rules belong to.
//!
//! An import, a suggestion and a look at old documents ask the same question. So all of
//! them use [`Rules`]. Prepare the rules once, and use them for many texts.

mod expression;
mod letters;
mod similar;
mod words;

use std::fmt;
use std::time::Instant;

pub use depaper_child::{Error, Stop};
pub use expression::{Limit, MappingError, Mistake, Runner, TASK, check, child_process};

use expression::Finding;
use letters::is_space;
use similar::{Index, Patience, Similar};
use words::{Form, Term, Terms, terms};

/// How a rule looks at the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    /// One of the words is there.
    AnyWord,
    /// All of the words are there, in any order.
    AllWords,
    /// The text is there as it is written.
    ExactText,
    /// A regular expression in the syntax of Python.
    Expression,
    /// A text is there that is similar by 90 percent.
    SimilarText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub algorithm: Algorithm,
    pub pattern: String,
    pub ignores_case: bool,
}

/// Why a rule fits. It is for the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Word(String),
    AllWords(String),
    ExactText(String),
    Expression(String),
    SimilarText(String),
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Word(word) => write!(f, "the text has {word:?}"),
            Self::AllWords(words) => write!(f, "the text has all words of {words:?}"),
            Self::ExactText(text) => write!(f, "the text has {text:?} as it is written"),
            Self::Expression(pattern) => write!(f, "the expression {pattern:?} finds something"),
            Self::SimilarText(text) => write!(f, "a part of the text is similar to {text:?}"),
        }
    }
}

/// What a rule says about a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    No,
    Yes(Reason),
    /// Nobody can search for the expression, in no text.
    Mistake(Mistake),
    /// The search for the expression took too long.
    TooLong,
    /// The search for the expression needed too much of something else.
    Stopped(String),
    /// The rules took too long together, or somebody wants the work to end. So there is no
    /// answer for this one.
    NotTried,
}

/// A rule in the form for the search.
#[derive(Debug)]
enum Prepared {
    /// It has nothing to look for.
    Empty,
    AnyWord(Vec<(Term, String)>),
    AllWords(Vec<Term>, String),
    ExactText(Term, String),
    /// Its place among the expressions.
    Expression(usize),
    SimilarText(Similar, String),
}

/// Rules that are ready for many texts.
#[derive(Debug, Default)]
pub struct Rules {
    rules: Vec<Prepared>,
    terms: Terms,
    expressions: Vec<(String, bool)>,
}

impl Rules {
    #[must_use]
    pub fn new(rules: impl IntoIterator<Item = Rule>) -> Self {
        let mut prepared = Self::default();
        for rule in rules {
            let rule = prepared.prepare(rule);
            prepared.rules.push(rule);
        }
        prepared.terms.prepare();
        prepared
    }

    fn prepare(&mut self, rule: Rule) -> Prepared {
        let Rule {
            algorithm,
            pattern,
            ignores_case,
        } = rule;
        let of_words = Form {
            ignores_case,
            joins_spaces: true,
        };
        match algorithm {
            // An expression can end with a space that matters.
            Algorithm::Expression if pattern.is_empty() => Prepared::Empty,
            Algorithm::Expression => {
                self.expressions.push((pattern, ignores_case));
                Prepared::Expression(self.expressions.len() - 1)
            }
            _ if pattern.chars().all(is_space) => Prepared::Empty,
            Algorithm::AnyWord | Algorithm::AllWords => {
                let terms = terms(&pattern);
                let terms: Vec<_> = terms
                    .into_iter()
                    .map(|term| (self.terms.add(of_words, &term), term))
                    .collect();
                match algorithm {
                    _ if terms.is_empty() => Prepared::Empty,
                    Algorithm::AnyWord => Prepared::AnyWord(terms),
                    _ => Prepared::AllWords(
                        terms.into_iter().map(|(term, _)| term).collect(),
                        pattern,
                    ),
                }
            }
            Algorithm::ExactText => {
                let form = Form {
                    ignores_case,
                    joins_spaces: false,
                };
                let term = self.terms.add(form, pattern.trim_matches(is_space));
                Prepared::ExactText(term, pattern)
            }
            Algorithm::SimilarText => {
                Prepared::SimilarText(Similar::new(&pattern, ignores_case), pattern)
            }
        }
    }

    /// What each rule says about this text, in the order of the rules. A long text with many
    /// rules needs seconds, and blocks the thread.
    ///
    /// The process for the expressions can fail. Then the error is there too, and the other
    /// rules still have their answers.
    #[must_use]
    pub fn search(&self, text: &str, runner: &Runner) -> (Vec<Answer>, Option<Error>) {
        let end = runner.limit.in_all.map(|time| Instant::now() + time);
        let present = self.terms.find(text);
        let expressions = self.expressions.iter();
        let expressions = expressions.map(|(pattern, ignores)| (&**pattern, *ignores));
        let (findings, error) = runner.search(text, expressions, end);
        let mut indexes = [None, None];
        let mut patience = Patience::new(runner.limit.for_similar, end, &runner.stop);
        let count = self
            .rules
            .iter()
            .filter(|rule| matches!(rule, Prepared::SimilarText(..)))
            .count();
        let share = runner.limit.for_similar / u32::try_from(count).unwrap_or(u32::MAX).max(1) / 2;
        let answers = self.rules.iter().map(|rule| {
            let reason = match rule {
                Prepared::Empty => None,
                Prepared::AnyWord(terms) => {
                    let found = terms.iter().find(|(term, _)| present.has(*term));
                    found.map(|(_, word)| Reason::Word(word.clone()))
                }
                Prepared::AllWords(terms, pattern) => {
                    let has_all = terms.iter().all(|term| present.has(*term));
                    has_all.then(|| Reason::AllWords(pattern.clone()))
                }
                Prepared::ExactText(term, pattern) => {
                    let is_there = present.has(*term);
                    is_there.then(|| Reason::ExactText(pattern.clone()))
                }
                Prepared::SimilarText(rule, pattern) => {
                    if patience.is_over() {
                        return Answer::NotTried;
                    }
                    let index = &mut indexes[usize::from(rule.ignores_case)];
                    let index = index.get_or_insert_with(|| Index::new(text, rule.ignores_case));
                    let Some(is_there) = index.has(rule, &mut patience.share(share)) else {
                        return Answer::NotTried;
                    };
                    is_there.then(|| Reason::SimilarText(pattern.clone()))
                }
                Prepared::Expression(place) => match &findings[*place] {
                    Finding::Is(false) => None,
                    Finding::Is(true) => {
                        Some(Reason::Expression(self.expressions[*place].0.clone()))
                    }
                    Finding::Mistake(mistake) => return Answer::Mistake(mistake.clone()),
                    Finding::TooLong => return Answer::TooLong,
                    Finding::Stopped(reason) => return Answer::Stopped(reason.clone()),
                    Finding::NotTried => return Answer::NotTried,
                },
            };
            reason.map_or(Answer::No, Answer::Yes)
        });
        let mut answers: Vec<_> = answers.collect();
        for (rule, answer) in self.rules.iter().zip(&mut answers) {
            if let (Prepared::SimilarText(rule, pattern), Answer::NotTried) = (rule, &*answer) {
                if patience.is_over() {
                    break;
                }
                if let Some(index) = &mut indexes[usize::from(rule.ignores_case)]
                    && let Some(found) = index.has(rule, &mut patience)
                {
                    *answer = if found {
                        Answer::Yes(Reason::SimilarText(pattern.clone()))
                    } else {
                        Answer::No
                    };
                }
            }
        }
        (answers, error)
    }
}
