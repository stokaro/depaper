//! Which tags, correspondents, document types and storage paths fit a document by their
//! rules.
//!
//! `depaper-matching` knows how the rules look at a text. This module knows whose rules
//! count: only those of the objects that a user may see.

use std::path::Path;
use std::time::Duration;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, ExprTrait, Order, Query};
use depaper_matching::{Algorithm, Answer, Limit, Rule, Rules, Runner, Stop};

use crate::label::{Label, MatchAlgorithm};
use crate::{Access, Actor, Error, Kind, escaped, reasons};

/// All kinds with rules, in the order in which a document gets them.
const KINDS: [Kind; 4] = [
    Kind::Correspondent,
    Kind::DocumentType,
    Kind::Tag,
    Kind::StoragePath,
];

/// What each rule says about this text, see [`LabelRules::search`].
pub(crate) fn search(
    rules: &Rules,
    text: &str,
    own: &Path,
    limit: Limit,
    stop: &Stop,
) -> (Vec<Answer>, Option<depaper_matching::Error>) {
    let runner = Runner::new(own.into(), limit, stop.clone());
    rules.search(text, &runner)
}

/// The objects that fit a text: first those with a rule, each kind in the order of the
/// names, and then those of the automatic matching, the most probable one first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Fitting {
    pub correspondents: Vec<i64>,
    pub document_types: Vec<i64>,
    pub tags: Vec<i64>,
    pub storage_paths: Vec<i64>,
}

impl Fitting {
    /// The place for the objects of a kind.
    pub fn of(&mut self, kind: Kind) -> &mut Vec<i64> {
        match kind {
            Kind::Correspondent => &mut self.correspondents,
            Kind::DocumentType => &mut self.document_types,
            Kind::StoragePath => &mut self.storage_paths,
            _ => &mut self.tags,
        }
    }
}

/// The rules of the objects that one user may see. They are good for many texts.
pub(crate) struct LabelRules {
    labels: Vec<(Kind, Label)>,
    rules: Rules,
}

/// What the rules say about one text, in their order.
pub(crate) struct Answers {
    answers: Vec<Answer>,
    error: Option<depaper_matching::Error>,
    /// The limit for an expression.
    time: Duration,
}

/// A rule in the form that the database has for it, for labels and for everything else with
/// such a rule. There is none for the algorithms without a pattern.
pub(crate) fn rule(algorithm: i32, pattern: &str, ignores_case: bool) -> Option<Rule> {
    const NUMBERS: [(MatchAlgorithm, Algorithm); 5] = [
        (MatchAlgorithm::AnyWord, Algorithm::AnyWord),
        (MatchAlgorithm::AllWords, Algorithm::AllWords),
        (MatchAlgorithm::ExactText, Algorithm::ExactText),
        (MatchAlgorithm::RegularExpression, Algorithm::Expression),
        (MatchAlgorithm::SimilarText, Algorithm::SimilarText),
    ];
    let mut numbers = NUMBERS.into_iter();
    let (_, algorithm) = numbers.find(|(known, _)| *known as i32 == algorithm)?;
    Some(Rule {
        algorithm,
        pattern: pattern.into(),
        ignores_case,
    })
}

impl LabelRules {
    /// Reads the rules of all objects that this user may see. Only the rights for the single
    /// objects count here, as for the inbox tags.
    pub async fn read(connection: &mut Connection, viewer: &Actor) -> Result<Self, Error> {
        Self::selected(connection, viewer, &KINDS).await
    }

    pub fn results<'a>(
        &'a self,
        found: &'a Answers,
    ) -> impl Iterator<Item = (Kind, &'a Label, &'a Answer)> {
        self.labels
            .iter()
            .zip(&found.answers)
            .map(|((kind, label), answer)| (*kind, label, answer))
    }

    pub async fn selected(
        connection: &mut Connection,
        viewer: &Actor,
        kinds: &[Kind],
    ) -> Result<Self, Error> {
        let mut labels = Vec::new();
        for kind in KINDS.into_iter().filter(|kind| kinds.contains(kind)) {
            let with_rules = Query::select()
                .exprs(Label::COLUMNS.map(|name| kind.column(name)))
                .from(Alias::new(kind.place().table))
                .cond_where(kind.exists())
                .cond_where(viewer.condition(Access::See, kind))
                .and_where(kind.column("match_text").ne(""))
                .and_where(kind.column("match_algorithm").between(
                    MatchAlgorithm::AnyWord as i32,
                    MatchAlgorithm::SimilarText as i32,
                ))
                .order_by_expr(kind.column("name_sort"), Order::Asc)
                .order_by_expr(kind.column("id"), Order::Asc)
                .take();
            let found: Vec<Label> = connection.fetch_all(&with_rules).await?;
            labels.extend(found.into_iter().map(|label| (kind, label)));
        }
        let rules = labels.iter().filter_map(|(_, label)| {
            rule(
                label.match_algorithm(),
                &label.match_text,
                label.match_ignores_case,
            )
        });
        let rules = Rules::new(rules);
        Ok(Self { labels, rules })
    }

    pub fn is_empty(&self) -> bool {
        self.labels.is_empty()
    }

    /// What each rule says about this text. `own` is the program that starts itself for the
    /// expressions. This blocks the thread, and can take seconds. After a stop, the answers
    /// are not complete.
    pub fn search(&self, text: &str, own: &Path, limit: Limit, stop: &Stop) -> Answers {
        let time = limit.for_each;
        let (answers, error) = search(&self.rules, text, own, limit, stop);
        Answers {
            answers,
            error,
            time,
        }
    }

    /// The objects that fit. The log says why, and what is wrong with the other rules. So
    /// call it where the log knows for which work this is.
    pub fn fitting(&self, found: Answers) -> Fitting {
        let Answers {
            answers,
            error,
            time,
        } = found;
        let mut fitting = Fitting::default();
        let mut not_tried = Vec::new();
        for ((kind, label), answer) in self.labels.iter().zip(answers) {
            let what = || format!("the {} {}", kind.in_words(), escaped(&label.name));
            let pattern = escaped(&label.match_text);
            match answer {
                Answer::No => {}
                Answer::Yes(reason) => {
                    // A name or a word must not look like a failed sign-in, see `escaped`.
                    let reason = reason.to_string().replace('`', "_");
                    tracing::debug!("{} fits: {reason}", what());
                    fitting.of(*kind).push(label.id);
                }
                Answer::Mistake(mistake) => tracing::error!(
                    "the rule of {} finds nothing, because its expression {pattern} has a \
                     mistake: {mistake}",
                    what()
                ),
                Answer::TooLong => tracing::warn!(
                    "the rule of {} finds nothing in this document, because its expression \
                     {pattern} needs more than {time:?} of processor time; \
                     PAPERLESS_MATCH_REGEX_TIMEOUT_SECONDS is the limit",
                    what()
                ),
                Answer::Stopped(reason) => tracing::warn!(
                    "the rule of {} finds nothing in this document, because the search for its \
                     expression {pattern} was stopped: {reason}",
                    what()
                ),
                Answer::NotTried => not_tried.push(what()),
            }
        }
        let count = not_tried.len();
        let not_tried = not_tried.join(", ");
        match error {
            Some(error) => tracing::error!(
                "the process for regular expressions does not work: {}; these rules were not \
                 tried: {not_tried}",
                reasons(&error)
            ),
            None if !not_tried.is_empty() => tracing::warn!(
                "the rules of this document took too long together, so {count} of them have no \
                 answer: {not_tried}"
            ),
            None => {}
        }
        fitting
    }
}
