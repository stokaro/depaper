//! Compares what two servers find. Two search engines cannot give the same
//! scores, so only the documents and their order count.
//! `docs/decisions/search-engine.md` has the rules.

use std::collections::BTreeSet;

use crate::check::{Checked, Problem, Results, State};
use crate::compare::{DeliberateList, Difference};
use crate::corpus::{Answers, Clear, Corpus, Dates, PREFIX, Sorted, TEN, names, similar};
use crate::operations::Operation;
use crate::path::Path;
use crate::report::Use;
use crate::run::Variant;

/// The rules for the order. The numbers are parts of all queries.
const FIRST_TEN: (usize, f64) = (8, 0.95);
const FIRST_RESULT: f64 = 0.90;
const SIMILAR: usize = 5;

/// The groups of documents with the same score.
fn groups(answer: &str) -> Vec<BTreeSet<&str>> {
    answer
        .split_whitespace()
        .map(|group| group.split('=').collect())
        .collect()
}

/// How many of the first ten documents are the same. The order inside of a
/// group with one score has no meaning, so the best choice for the last places
/// counts.
fn same_of_first_ten(one: &str, other: &str) -> usize {
    /// The documents that are always among the first ten, and the group from
    /// which only some are, with the number of places that are left for it.
    fn split(answer: &str) -> (BTreeSet<&str>, BTreeSet<&str>, usize) {
        let mut first = BTreeSet::new();
        for group in groups(answer) {
            let places = TEN - first.len();
            if group.len() > places {
                return (first, group, places);
            }
            first.extend(group);
        }
        (first, BTreeSet::new(), 0)
    }
    let common = |a: &BTreeSet<&str>, b: &BTreeSet<&str>| a.intersection(b).count();
    let ((first_1, last_1, places_1), (first_2, last_2, places_2)) = (split(one), split(other));
    let only_1 = common(&last_1, &first_2).min(places_1);
    let only_2 = common(&last_2, &first_1).min(places_2);
    let both = common(&last_1, &last_2)
        .min(places_1 - only_1)
        .min(places_2 - only_2);
    common(&first_1, &first_2) + only_1 + only_2 + both
}

/// Adds a result for each query. `found` can be the reason why there are no
/// answers.
pub fn compare(
    corpus: &Corpus,
    reference: &Answers,
    found: &Result<Answers, String>,
    deliberate: &DeliberateList,
    results: &mut Results,
) {
    let mut comparison = Comparison {
        corpus,
        reference,
        found,
        deliberate,
        results,
    };
    comparison.run();
}

struct Comparison<'a> {
    corpus: &'a Corpus,
    reference: &'a Answers,
    found: &'a Result<Answers, String>,
    deliberate: &'a DeliberateList,
    results: &'a mut Results,
}

/// Part of the queries, rounded up.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "there are about a hundred queries"
)]
fn part(share: f64, all: usize) -> usize {
    (share * all as f64).ceil() as usize
}

impl Comparison<'_> {
    fn run(&mut self) {
        let corpus = self.corpus;
        let queries = corpus.queries();
        for ask in queries.order.iter().chain(&queries.set) {
            self.add("same documents", ask, |reference, found| {
                same_set(reference, found)
            });
        }
        for ask in &queries.near {
            self.add("same documents with typing errors", ask, same_set);
        }
        for Dates { ask, from, to } in &queries.dates {
            let expected = corpus.created_between(from, to).join(" ");
            self.add("right dates", ask, |_, found| same_set(&expected, found));
        }
        for Sorted { ask, by } in &queries.sorted {
            self.add("same order of a field", ask, |reference, found| {
                let values = |answer: &str| -> Vec<_> {
                    names(answer)
                        .iter()
                        .map(|name| corpus.value(name, *by))
                        .collect()
                };
                same_set(reference, found).or_else(|| {
                    let mut pairs = values(reference).into_iter().zip(values(found)).enumerate();
                    let (position, (one, other)) = pairs.find(|(_, (one, other))| one != other)?;
                    Some((Path::default().key("order").index(position), one, other))
                })
            });
        }
        for Clear { ask, first, second } in &queries.clear {
            self.add("clear order", ask, |_, found| {
                let groups = groups(found);
                let place = |name: &str| groups.iter().position(|group| group.contains(name));
                let is_right = matches!((place(first), place(second)), (Some(a), Some(b)) if a < b);
                (!is_right).then(|| {
                    (
                        Path::default().key("order"),
                        format!("{first} {second}"),
                        found.into(),
                    )
                })
            });
        }
        self.add_share(
            "the first ten",
            &queries.order,
            FIRST_TEN.1,
            |reference, found| same_of_first_ten(reference, found) >= FIRST_TEN.0,
        );
        self.add_share(
            "the first result",
            &queries.order,
            FIRST_RESULT,
            |reference, found| {
                let first = [reference, found].map(|answer| groups(answer).into_iter().next());
                matches!(first, [Some(one), Some(other)] if !one.is_disjoint(&other))
            },
        );
        let similar: Vec<_> = queries.similar.iter().map(|name| similar(name)).collect();
        self.add_share("similar documents", &similar, 1.0, |reference, found| {
            same_of_first_ten(reference, found) >= SIMILAR.min(names(reference).len())
        });
    }

    fn answers(&self, ask: &str) -> Result<(&str, &str), String> {
        let reference = self.reference.get(ask);
        let found = self.found.as_ref()?;
        let found = found.get(ask).ok_or("there is no answer")?;
        Ok((
            reference.ok_or("there is no recorded answer, record it")?,
            found,
        ))
    }

    /// `rule` returns the field and the two values that are not equal.
    fn add(
        &mut self,
        kind: &str,
        ask: &str,
        rule: impl Fn(&str, &str) -> Option<(Path, String, String)>,
    ) {
        let case = format!("{PREFIX}{kind}: {ask}");
        let outcome = match self.answers(ask) {
            Ok((reference, found)) => Ok(rule(reference, found)),
            Err(reason) => Err(reason),
        };
        let passed = self.insert(case, ask, outcome);
        let count = self.results.search.entry(kind.into()).or_default();
        count.0 += usize::from(passed);
        count.1 += 1;
    }

    /// A rule that most of the queries must follow, but not all.
    fn add_share(
        &mut self,
        kind: &str,
        asks: &[String],
        share: f64,
        rule: impl Fn(&str, &str) -> bool,
    ) {
        let wanted = part(share, asks.len());
        let mut outcome = Ok(None);
        let mut others = Vec::new();
        for ask in asks {
            match self.answers(ask) {
                Ok((reference, found)) if rule(reference, found) => {}
                Ok(_) => others.push(ask.as_str()),
                Err(reason) => outcome = Err(reason),
            }
        }
        let right = asks.len() - others.len();
        if outcome.is_ok() && right < wanted {
            let found = format!("{right}, not {}", others.join(", "));
            let wanted = format!("{wanted} of {} queries", asks.len());
            outcome = Ok(Some((Path::default().key("agreement"), wanted, found)));
        }
        let right = if outcome.is_err() { 0 } else { right };
        self.results.search.insert(kind.into(), (right, asks.len()));
        self.insert(format!("{PREFIX}{kind}"), "", outcome);
    }

    fn insert(
        &mut self,
        case: String,
        ask: &str,
        outcome: Result<Option<(Path, String, String)>, String>,
    ) -> bool {
        let variant = Variant {
            case,
            user: "admin".into(),
            version: 10,
        };
        let mut deliberate = BTreeSet::new();
        let state = match outcome {
            Ok(None) => State::Passed,
            Ok(Some((field, reference, found))) => {
                let difference = Difference {
                    step: ask.into(),
                    field,
                    reference: Some(reference.into()),
                    found: Some(found.into()),
                };
                deliberate.extend(self.deliberate.find(&variant, &difference));
                match deliberate.is_empty() {
                    true => State::Failed(vec![Problem::Different(difference)]),
                    false => State::Passed,
                }
            }
            Err(reason) => State::Failed(vec![Problem::NoAnswer {
                step: ask.into(),
                reason,
            }]),
        };
        let operation = Operation {
            method: "GET".into(),
            path: "/api/documents/".into(),
        };
        let checked = Checked {
            used: vec![Use::of(&format!("?{ask}"), operation)],
            deliberate,
            state,
        };
        let passed = checked.passed();
        self.results.checked.insert(variant, checked);
        passed
    }
}

/// Names the documents that only one side has.
fn same_set(reference: &str, found: &str) -> Option<(Path, String, String)> {
    let sets = [reference, found].map(|answer| names(answer).into_iter().collect::<BTreeSet<_>>());
    let only = |a: &BTreeSet<&str>, b: &BTreeSet<&str>| {
        a.difference(b).copied().collect::<Vec<_>>().join(" ")
    };
    let (missing, more) = (only(&sets[0], &sets[1]), only(&sets[1], &sets[0]));
    (missing != more).then(|| (Path::default().key("documents"), missing, more))
}
