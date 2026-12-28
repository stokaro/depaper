//! The fields that correspondents, document types, storage paths and tags
//! share.

use depaper_core::{Label, LabelInput, MatchAlgorithm};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::api::Fields;

/// The parameters to search in the name.
pub(super) const NAME_FILTERS: [&str; 4] = [
    "name__istartswith",
    "name__iendswith",
    "name__icontains",
    "name__iexact",
];

const ALGORITHMS: [(i64, &str, MatchAlgorithm); 7] = [
    (0, "None", MatchAlgorithm::None),
    (1, "Any word", MatchAlgorithm::AnyWord),
    (2, "All words", MatchAlgorithm::AllWords),
    (3, "Exact text", MatchAlgorithm::ExactText),
    (4, "Regular expression", MatchAlgorithm::RegularExpression),
    (5, "Fuzzy", MatchAlgorithm::SimilarText),
    (6, "Automatic", MatchAlgorithm::Automatic),
];

#[derive(Serialize, JsonSchema)]
pub(super) struct LabelJson {
    id: i64,
    slug: String,
    name: String,
    r#match: String,
    matching_algorithm: i32,
    is_insensitive: bool,
}

impl From<Label> for LabelJson {
    fn from(label: Label) -> Self {
        Self {
            id: label.id,
            slug: label.slug(),
            matching_algorithm: label.match_algorithm(),
            name: label.name,
            r#match: label.match_text,
            is_insensitive: label.match_ignores_case,
        }
    }
}

pub(super) fn input(fields: &mut Fields<'_>) -> LabelInput {
    with_algorithms(fields, &ALGORITHMS)
}

pub(super) fn input_without_automatic(fields: &mut Fields<'_>) -> LabelInput {
    with_algorithms(fields, &ALGORITHMS[..6])
}

fn with_algorithms(
    fields: &mut Fields<'_>,
    algorithms: &[(i64, &'static str, MatchAlgorithm)],
) -> LabelInput {
    LabelInput {
        name: fields.field("name").required().text(128),
        match_text: fields.field("match").text_or_empty(256),
        match_algorithm: fields.field("matching_algorithm").choice(algorithms),
        match_ignores_case: fields.field("is_insensitive").boolean(),
    }
}

pub(super) fn expected_fields(label: &Label) -> Map<String, Value> {
    Map::from_iter([
        ("name".into(), label.name.as_str().into()),
        ("match".into(), label.match_text.as_str().into()),
        ("matching_algorithm".into(), label.match_algorithm().into()),
        ("is_insensitive".into(), label.match_ignores_case.into()),
    ])
}
