//! The documents that a client names for one operation, and the counts for
//! them.

use std::borrow::Cow;
use std::collections::BTreeMap;

use axum::Json;
use depaper_core::{Action, Document, DocumentCounts, DocumentSelection, Kind, Right};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::filters;
use crate::api::{
    Body, Call, Endpoint, Failure, Fields, Filters, Input, PageOf, Parameter, Permission,
    list_parameters, page_of, read_strictly,
};

/// How many of the selected documents have an object.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "DocumentCount")]
struct CountJson {
    /// The ID of the object
    id: i64,
    document_count: i64,
}

/// How many documents have each object. All objects are here that the user can
/// see, also with the count 0. In a list, the counts are for all pages.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SelectionData")]
pub(super) struct CountsJson {
    selected_correspondents: Vec<CountJson>,
    selected_tags: Vec<CountJson>,
    selected_document_types: Vec<CountJson>,
    selected_storage_paths: Vec<CountJson>,
    selected_custom_fields: Vec<CountJson>,
}

impl From<DocumentCounts> for CountsJson {
    fn from(counts: DocumentCounts) -> Self {
        let list = |counts: BTreeMap<i64, i64>| {
            let counts = counts.into_iter();
            let counts = counts.map(|(id, document_count)| CountJson { id, document_count });
            counts.collect()
        };
        Self {
            selected_correspondents: list(counts.correspondents),
            selected_tags: list(counts.tags),
            selected_document_types: list(counts.document_types),
            selected_storage_paths: list(counts.storage_paths),
            selected_custom_fields: list(counts.custom_fields),
        }
    }
}

/// The fields with which a client names documents. All operations on several
/// documents have them.
pub(super) struct SelectionRequest {
    documents: Option<Vec<i64>>,
    is_all: bool,
    filters: Map<String, Value>,
    excluded: Vec<i64>,
}

impl Input for SelectionRequest {
    fn name() -> String {
        "DocumentSelection".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            documents: fields.field("documents").ids(),
            is_all: fields.field("all").boolean().unwrap_or(false),
            filters: fields.field("filters").any_object().unwrap_or_default(),
            excluded: fields.field("excluded_documents").ids().unwrap_or_default(),
        }
    }
}

impl SelectionRequest {
    pub fn selection(self, call: &Call) -> Result<DocumentSelection, Failure> {
        let wrong = |problem: &str| {
            let problems = json!({ "non_field_errors": [problem] });
            let problems = problems.as_object().cloned();
            Err(Failure::Invalid(problems.unwrap_or_default()))
        };
        if self.is_all {
            let zone = &call.request.state.settings.time_zone;
            return Ok(DocumentSelection::Matching {
                filters: read_strictly(&self.filters, zone, filters::read)?,
                excluded: self.excluded,
            });
        }
        if !self.excluded.is_empty() {
            return wrong("`excluded_documents` works only together with `all`.");
        }
        match self.documents {
            Some(ids) => Ok(DocumentSelection::Ids(ids)),
            None => wrong("Name the `documents`, or set `all` to true."),
        }
    }
}

pub(super) fn endpoint() -> Endpoint<Call> {
    // A user counts documents here and does not add one.
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    Endpoint::new("documents/selection_data/", permission).post("selection_data", count)
}

async fn count(call: Call, body: Body<SelectionRequest>) -> Result<Json<CountsJson>, Failure> {
    let selection = body.read(&call.request).await?.selection(&call)?;
    counts(&call, &selection).await.map(Json)
}

async fn counts(call: &Call, selection: &DocumentSelection) -> Result<CountsJson, Failure> {
    let archive = &call.request.state.archive;
    let counts = archive.count_selection(&call.actor, selection).await?;
    Ok(counts.into())
}

/// A page of documents, perhaps with the counts for all pages.
#[derive(Serialize)]
pub(super) struct DocumentPage {
    #[serde(flatten)]
    page: PageOf<Document>,
    #[serde(skip_serializing_if = "Option::is_none")]
    selection_data: Option<CountsJson>,
}

impl JsonSchema for DocumentPage {
    fn schema_name() -> Cow<'static, str> {
        PageOf::<Document>::schema_name()
    }

    fn json_schema(schemas: &mut SchemaGenerator) -> Schema {
        let mut schema = PageOf::<Document>::json_schema(schemas).to_value();
        schema["properties"]["selection_data"] = schemas.subschema_for::<CountsJson>().to_value();
        Schema::try_from(schema).unwrap_or_default()
    }
}

pub(super) async fn list(call: Call) -> Result<Json<DocumentPage>, Failure> {
    let page = page_of(&call).await?;
    // Any case, because clients in Python send `True`.
    let wants = call.request.query.get("include_selection_data");
    let wants = wants.is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"));
    let selection_data = match wants {
        true => {
            let selection = DocumentSelection::Matching {
                filters: Filters::read(&call.request, filters::read)?,
                excluded: Vec::new(),
            };
            Some(counts(&call, &selection).await?)
        }
        false => None,
    };
    Ok(Json(DocumentPage {
        page,
        selection_data,
    }))
}

pub(super) fn parameters() -> Vec<Parameter> {
    let mut parameters = list_parameters::<Document>();
    let text = "Adds `selection_data`: for each correspondent, tag, document type, storage path \
                and custom field the number of documents on all pages";
    parameters.push(Parameter::boolean("include_selection_data", text));
    parameters
}
