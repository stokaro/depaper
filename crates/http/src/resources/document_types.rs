use depaper_core::{DocumentType, LabelInput, Order};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use super::label::{self, LabelJson, NAME_FILTERS};
use crate::api::{Call, EditableResource, Failure, Fields, Filters, Resource};

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "DocumentType")]
pub(crate) struct DocumentTypeJson {
    #[serde(flatten)]
    label: LabelJson,
    /// Missing in the answer to a creation.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "i64")]
    document_count: Option<i64>,
}

impl Resource for DocumentType {
    const PATHS: [&'static str; 2] = ["document_types/", "document_types/{id}/"];
    type Json = DocumentTypeJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[
        ("name", Self::BY_NAME),
        ("matching_algorithm", Self::BY_MATCH_ALGORITHM),
        ("match", Self::BY_MATCH_TEXT),
        ("document_count", Self::BY_DOCUMENT_COUNT),
    ];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_NAME];

    fn json(self, call: &Call) -> Result<DocumentTypeJson, Failure> {
        Ok(DocumentTypeJson {
            label: self.label.into(),
            document_count: (!call.is_creation()).then_some(self.document_count),
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        filters.ids();
        filters.name(NAME_FILTERS, Self::with_name);
    }
}

impl EditableResource for DocumentType {
    const CHECKS_CHANGES: bool = true;

    fn expected_fields(&self) -> Map<String, Value> {
        label::expected_fields(&self.label)
    }

    fn input(fields: &mut Fields<'_>) -> LabelInput {
        label::input(fields)
    }
}
