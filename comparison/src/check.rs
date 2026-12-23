//! Decides for each case whether the answers are the recorded ones, and keeps
//! the list of cases that Depaper passes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use anyhow::{Context, Result, ensure};

use crate::compare::{self, Difference};
use crate::corpus::Answers;
use crate::run::{Outcome, Server, Variant};
use crate::{Case, Recording, Suite, report, search};

/// The state of one variant of a case.
pub enum State {
    /// The answers are equal, apart from these deliberate differences.
    Passed(BTreeSet<usize>),
    Failed(Vec<Problem>),
}

pub enum Problem {
    Different(Difference),
    /// Why a step has no answer that can be compared.
    NoAnswer {
        step: String,
        reason: String,
    },
}

impl std::fmt::Display for Problem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Different(difference) => difference.fmt(formatter),
            Self::NoAnswer { step, reason } => write!(formatter, "{step}: {reason}"),
        }
    }
}

pub struct Checked {
    /// The operations and the query parameters that the case used.
    pub used: Vec<report::Use>,
    pub state: State,
}

impl Checked {
    pub fn passed(&self) -> bool {
        matches!(self.state, State::Passed(_))
    }
}

/// The results of all variants that ran.
#[derive(Default)]
pub struct Results {
    pub checked: BTreeMap<Variant, Checked>,
    /// For each rule of the search part: how many queries follow it, and how
    /// many there are.
    pub search: BTreeMap<String, (usize, usize)>,
}

impl Results {
    /// Runs the wanted cases on a server and compares them with the recordings.
    /// `fill` says whether the server still needs the synthetic data.
    pub fn add_cases(
        &mut self,
        suite: &Suite,
        server: &mut Server,
        fill: bool,
        wanted: impl Fn(&Case) -> bool,
    ) -> Result<()> {
        let recordings = suite.recordings()?;
        let data = suite.checksum()?;
        let mut add = |case: &Case, variant: Variant, outcomes: Vec<Outcome>| {
            let checksum = suite.checksum_of(case, &data)?;
            let checked = check(suite, &recordings, case, &checksum, &variant, outcomes)?;
            self.checked.insert(variant, checked);
            Ok(())
        };
        if fill {
            server.fill(suite, &mut add)?;
        }
        server.run(suite, wanted, &mut add)
    }

    /// Compares what the queries of the search part found. `found` can be the
    /// reason why there are no answers.
    pub fn add_search(&mut self, suite: &Suite, found: Result<Answers, String>) -> Result<()> {
        let reference = suite.corpus.recorded(&suite.corpus_file())?;
        search::compare(&suite.corpus, &reference, &found, &suite.deliberate, self);
        Ok(())
    }

    pub fn failures(&self) -> impl Iterator<Item = (&Variant, &[Problem])> {
        self.checked
            .iter()
            .filter_map(|(variant, checked)| match &checked.state {
                State::Failed(problems) => Some((variant, problems.as_slice())),
                State::Passed(_) => None,
            })
    }
}

fn check(
    suite: &Suite,
    recordings: &BTreeMap<String, Recording>,
    case: &Case,
    checksum: &str,
    variant: &Variant,
    outcomes: Vec<Outcome>,
) -> Result<Checked> {
    let file = case.id.split('/').next().unwrap_or_default();
    let recorded = recordings
        .get(file)
        .context("each file has a recording")?
        .answers(case, checksum, variant);
    let mut problems = Vec::new();
    let mut deliberate = BTreeSet::new();
    let mut used = Vec::new();
    for (index, (step, outcome)) in case.steps.iter().zip(outcomes).enumerate() {
        used.push(report::Use::new(step, outcome.operation));
        let step = step.title();
        let reference = recorded.map(|answers| answers.get(index));
        match (outcome.answer, reference) {
            (Ok(answer), Ok(Some(reference))) => {
                for difference in compare::differences(&step, reference, &answer)? {
                    match suite.deliberate.find(&variant.case, &difference) {
                        Some(position) => {
                            deliberate.insert(position);
                        }
                        None => problems.push(Problem::Different(difference)),
                    }
                }
            }
            (Err(reason), _) => problems.push(Problem::NoAnswer { step, reason }),
            (Ok(_), Ok(None)) => {
                problems.push(Problem::NoAnswer {
                    step,
                    reason: "there is no recorded answer".into(),
                });
            }
            (Ok(_), Err(reason)) => problems.push(Problem::NoAnswer {
                step,
                reason: reason.into(),
            }),
        }
    }
    let state = if problems.is_empty() {
        State::Passed(deliberate)
    } else {
        State::Failed(problems)
    };
    Ok(Checked { used, state })
}

/// The cases that Depaper passed before. The file has one line for each, so
/// that two branches can both add lines.
pub struct PassedBefore(BTreeSet<String>);

/// What changed since the list was written.
pub struct Changes {
    /// These cases passed before and fail now.
    pub lost: Vec<String>,
    /// These cases pass now and are not in the list.
    pub won: Vec<String>,
}

const HEAD: &str = "\
# The cases that Depaper passes. A case in this list that fails is an error.
# `cargo xtask compare check --accept` adds the ones that pass now.
";

impl PassedBefore {
    pub fn read(suite: &Suite) -> Result<Self> {
        let file = Self::file(suite);
        let text = std::fs::read_to_string(&file).with_context(|| file.display().to_string())?;
        Ok(Self::parse(&text))
    }

    pub fn parse(text: &str) -> Self {
        let lines = text.lines();
        let cases = lines.filter(|line| !line.starts_with('#') && !line.is_empty());
        Self(cases.map(String::from).collect())
    }

    fn file(suite: &Suite) -> PathBuf {
        suite.directory.join("passing.txt")
    }

    /// `wanted` tells whether the case of a line had to run.
    pub fn compare(&self, results: &Results, wanted: impl Fn(&str) -> bool) -> Changes {
        let passed: BTreeSet<_> = results
            .checked
            .iter()
            .filter(|(_, checked)| checked.passed())
            .map(|(variant, _)| variant.to_string())
            .collect();
        let lost = self
            .0
            .iter()
            .filter(|line| wanted(line) && !passed.contains(*line));
        Changes {
            lost: lost.cloned().collect(),
            won: passed.difference(&self.0).cloned().collect(),
        }
    }

    /// Adds the cases that pass now. The ones that fail stay in the list, so
    /// that nobody accepts a mistake by accident.
    pub fn accept(&mut self, changes: &Changes) {
        self.0.extend(changes.won.iter().cloned());
    }

    /// Removes a case, or one line of it. Its name must be complete.
    pub fn remove(&mut self, name: &str) -> Result<()> {
        let before = self.0.len();
        self.0.retain(|line| {
            let case = line
                .rsplit_once(" (")
                .map_or(line.as_str(), |(case, _)| case);
            line != name && case != name
        });
        ensure!(
            self.0.len() < before,
            "passing.txt has no case with the name \"{name}\""
        );
        Ok(())
    }

    /// The content of the file.
    pub fn text(&self) -> String {
        let lines = self.0.iter().flat_map(|line| [line.as_str(), "\n"]);
        HEAD.to_owned() + &lines.collect::<String>()
    }

    pub fn write(&self, suite: &Suite) -> Result<()> {
        let file = Self::file(suite);
        std::fs::write(&file, self.text()).with_context(|| file.display().to_string())
    }
}
