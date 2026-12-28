//! Decides for each case whether the answers are the recorded ones, and keeps
//! the list of cases that Depaper passes.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};

use crate::compare::{self, Deliberate, Difference};
use crate::corpus::Answers;
use crate::run::{Outcome, Server, Variant};
use crate::{Case, Recording, Suite, report, search};

/// The state of one variant of a case.
pub enum State {
    /// The answers are equal, apart from the deliberate differences.
    Passed,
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
    /// The entries of `differences.yaml` that it needs, also if it fails.
    pub deliberate: BTreeSet<usize>,
    pub state: State,
}

impl Checked {
    pub fn passed(&self) -> bool {
        matches!(self.state, State::Passed)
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

    /// The entries of `differences.yaml` that no case needs. Such an entry says
    /// something wrong about the two programs, or its field has a mistake.
    /// `ran` says whether all cases ran that an entry can describe.
    pub fn unused<'a>(
        &self,
        suite: &'a Suite,
        ran: impl Fn(&Deliberate) -> bool,
    ) -> Vec<&'a Deliberate> {
        let checked = self.checked.values();
        let used: BTreeSet<_> = checked.flat_map(|checked| &checked.deliberate).collect();
        let entries = suite.deliberate.entries().enumerate();
        entries
            .filter(|(position, entry)| !used.contains(position) && ran(entry))
            .map(|(_, entry)| entry)
            .collect()
    }

    pub fn failures(&self) -> impl Iterator<Item = (&Variant, &[Problem])> {
        self.checked
            .iter()
            .filter_map(|(variant, checked)| match &checked.state {
                State::Failed(problems) => Some((variant, problems.as_slice())),
                State::Passed => None,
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
        State::Passed
    } else {
        State::Failed(problems)
    };
    Ok(Checked {
        used,
        deliberate,
        state,
    })
}

/// The lists of cases that Depaper passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    /// With an installation that began empty.
    New,
    /// With one that Depaper took over, apart from the cases of the other list.
    TakenOver,
    /// After importing an export of the reference.
    Imported,
}

impl List {
    pub fn file(self) -> &'static str {
        match self {
            Self::New => "passing.txt",
            Self::TakenOver => "passing-takeover.txt",
            Self::Imported => "passing-import.txt",
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            Self::New => "cargo xtask compare check",
            Self::TakenOver => "cargo xtask compare check-takeover",
            Self::Imported => "cargo xtask compare check-takeover --from-export",
        }
    }

    fn head(self) -> String {
        let cases = match self {
            Self::Imported => {
                "# Cases that pass after importing the reference export. A lost case is an error."
            }
            Self::New => {
                "# The cases that Depaper passes. A case in this list that fails is an error."
            }
            Self::TakenOver => {
                "# The cases that Depaper passes after a takeover, without those in passing.txt\n\
                 # that only read: they must pass too. A case that fails is an error."
            }
        };
        let command = self.command();
        format!("{cases}\n# `{command} --accept` adds the ones that pass now.\n")
    }
}

/// The cases that Depaper passed before. The file has one line for each, so
/// that two branches can both add lines.
#[derive(Clone)]
pub struct PassedBefore {
    list: List,
    lines: BTreeSet<String>,
}

/// What changed since the list was written.
pub struct Changes {
    /// These cases passed before and fail now.
    pub lost: Vec<String>,
    /// These cases pass now and are not in the list.
    pub won: Vec<String>,
}

impl PassedBefore {
    pub fn read(suite: &Suite, list: List) -> Result<Self> {
        let file = suite.directory.join(list.file());
        let text = std::fs::read_to_string(&file).with_context(|| file.display().to_string())?;
        Ok(Self::parse(list, &text))
    }

    pub fn parse(list: List, text: &str) -> Self {
        let lines = text.lines();
        let cases = lines.filter(|line| !line.starts_with('#') && !line.is_empty());
        Self {
            list,
            lines: cases.map(String::from).collect(),
        }
    }

    /// The cases of both lists.
    pub fn and(&self, other: &Self) -> Self {
        let mut both = self.clone();
        both.lines.extend(other.lines.iter().cloned());
        both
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
            .lines
            .iter()
            .filter(|line| wanted(line) && !passed.contains(*line));
        Changes {
            lost: lost.cloned().collect(),
            won: passed.difference(&self.lines).cloned().collect(),
        }
    }

    /// Adds the cases that pass now. The ones that fail stay in the list, so
    /// that nobody accepts a mistake by accident.
    pub fn accept(&mut self, changes: &Changes) {
        self.lines.extend(changes.won.iter().cloned());
    }

    /// Removes a case, or one line of it. Its name must be complete.
    pub fn remove(&mut self, name: &str) -> Result<()> {
        let before = self.lines.len();
        self.lines.retain(|line| {
            let case = line
                .rsplit_once(" (")
                .map_or(line.as_str(), |(case, _)| case);
            line != name && case != name
        });
        ensure!(
            self.lines.len() < before,
            "{} has no case with the name \"{name}\"",
            self.list.file()
        );
        Ok(())
    }

    /// The content of the file.
    pub fn text(&self) -> String {
        let lines = self.lines.iter().flat_map(|line| [line.as_str(), "\n"]);
        self.list.head() + &lines.collect::<String>()
    }

    pub fn write(&self, suite: &Suite) -> Result<()> {
        let file = suite.directory.join(self.list.file());
        std::fs::write(&file, self.text()).with_context(|| file.display().to_string())
    }
}
