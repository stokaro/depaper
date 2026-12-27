use depaper_core::{Correspondent, LabelInput, Order};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use super::label::{self, LabelJson, NAME_FILTERS};
use crate::api::{Call, EditableResource, Failure, Fields, Filters, Parameter, Resource, Target};

const LAST_CORRESPONDENCE: &str = "last_correspondence";

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Correspondent")]
pub(crate) struct CorrespondentJson {
    #[serde(flatten)]
    label: LabelJson,
    /// Missing in the answer to a creation.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "i64")]
    document_count: Option<i64>,
    /// The newest date of the documents that the user can see. A list has it
    /// only on request, and the answer to a change never.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    last_correspondence: Option<Option<String>>,
}

impl Resource for Correspondent {
    const PATHS: [&'static str; 2] = ["correspondents/", "correspondents/{id}/"];
    type Json = CorrespondentJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[
        ("name", Self::BY_NAME),
        ("matching_algorithm", Self::BY_MATCH_ALGORITHM),
        ("match", Self::BY_MATCH_TEXT),
        ("document_count", Self::BY_DOCUMENT_COUNT),
        (LAST_CORRESPONDENCE, Self::BY_LAST_CORRESPONDENCE),
    ];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_NAME];

    fn json(self, call: &Call) -> Result<CorrespondentJson, Failure> {
        let has_last = match call.request.id() {
            Ok(_) => !call.is_change(),
            Err(_) => call.request.query.is_on(LAST_CORRESPONDENCE),
        };
        let last = self.last_correspondence.map(|date| date.to_string());
        Ok(CorrespondentJson {
            label: self.label.into(),
            document_count: (!call.is_creation()).then_some(self.document_count),
            last_correspondence: (has_last && !call.is_creation()).then_some(last),
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        filters.ids();
        filters.name(NAME_FILTERS, Self::with_name);
    }

    fn parameters(target: Target) -> Vec<Parameter> {
        let text = "Shows `last_correspondence` in the list";
        match target {
            Target::List => vec![Parameter::boolean(LAST_CORRESPONDENCE, text)],
            Target::One => Vec::new(),
        }
    }
}

impl EditableResource for Correspondent {
    const CHECKS_CHANGES: bool = true;

    fn expected_fields(&self) -> Map<String, Value> {
        label::expected_fields(&self.label)
    }

    fn input(fields: &mut Fields<'_>) -> LabelInput {
        label::input(fields)
    }
}
