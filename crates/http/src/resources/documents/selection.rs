//! The documents that a client names for one operation, and the counts for
//! them.

use std::borrow::Cow;
use std::collections::BTreeMap;

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use depaper_core::{Action, Document, DocumentCounts, DocumentSelection, Filter, Kind, Right};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::long::LongTexts;
use super::search::SearchJson;
use super::{filters, search};
use crate::api::{
    Answer, Body, Call, Endpoint, Failure, Fields, Input, PageOf, Parameter, Permission,
    filter_text, list_parameters, list_selection, read_strictly,
};
use crate::texts::{self, Language, Text};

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
    filters: Option<Map<String, Value>>,
    excluded: Vec<i64>,
}

impl Input for SelectionRequest {
    fn name() -> String {
        "DocumentSelection".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let of_all = "With `true`, all documents that pass the `filters` are selected, except the \
                      `excluded_documents`. Otherwise `documents` has the IDs.";
        let of_filters = "The parameters of the list of documents. `all` needs them, and an \
                          empty object finds all documents. With a search, send the \
                          `ordering` of the list too. Without it, or with an order by `score`, \
                          the weak documents that such a list leaves out are not selected. A list \
                          with another order shows them.";
        let filters = fields.field("filters").about(of_filters).any_object();
        Self {
            documents: fields.field("documents").ids(),
            is_all: fields.field("all").about(of_all).boolean().unwrap_or(false),
            filters,
            excluded: fields.field("excluded_documents").ids().unwrap_or_default(),
        }
    }
}

/// The filters for the documents of a list with these parameters.
pub(super) async fn matching(
    call: &Call,
    given: &Map<String, Value>,
) -> Result<Vec<Filter<Document>>, Failure> {
    let mut filters = read_strictly(given, &call.request, filters::read)?;
    // The document list returns a short text for an invalid source. Operations
    // that take a selection in JSON keep their ordinary JSON errors.
    let json_error = |error| match error {
        Failure::Plain(status, detail) => Failure::Refused(status, detail),
        other => other,
    };
    let search = search::read(|name| filter_text(given.get(name)?)).map_err(json_error)?;
    if let Some(text) = search {
        let result = search::search(call, &text).await.map_err(json_error)?;
        // The client cannot see here that documents are missing.
        if let Some(warning) = result.warning {
            return Err(Failure::Refused(StatusCode::SERVICE_UNAVAILABLE, warning));
        }
        // The operation is for the documents of the list that the user saw.
        let ordering = given.get("ordering").and_then(filter_text);
        filters.push(result.filter(search::order(&text, ordering.as_deref())));
    }
    Ok(filters)
}

impl SelectionRequest {
    pub async fn selection(self, call: &Call) -> Result<DocumentSelection, Failure> {
        let wrong = |problem| Err(Failure::invalid("non_field_errors", problem));
        if self.is_all {
            // Without this, `filter` in place of `filters` would mean the whole
            // archive.
            let Some(given) = self.filters else {
                return Err(Failure::invalid("filters", Text::FiltersNeeded));
            };
            return Ok(DocumentSelection::Matching {
                filters: matching(call, &given).await?,
                excluded: self.excluded,
                expected_count: None,
            });
        }
        if !self.excluded.is_empty() {
            return wrong(Text::ExcludedWithoutAll);
        }
        match self.documents {
            Some(ids) => Ok(DocumentSelection::Ids(ids)),
            None => wrong(Text::DocumentsOrAll),
        }
    }
}

/// The documents that an operation changes. With `all`, a client can say how many
/// of them the user has seen.
pub(super) struct TargetRequest {
    selection: SelectionRequest,
    expected_count: Option<i64>,
}

impl Input for TargetRequest {
    fn name() -> String {
        "DocumentTarget".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let about = "Only with `all`: the number of documents that the user has seen in the \
                     selection. If the selection has another number now, the answer is 409, and \
                     nothing changes. Only Depaper has it.";
        let expected = fields.field("expected_count").about(about);
        let expected = expected.number_or_null(0..=i64::MAX);
        Self {
            selection: SelectionRequest::read(fields),
            expected_count: expected.flatten(),
        }
    }
}

impl TargetRequest {
    pub fn is_all(&self) -> bool {
        self.selection.is_all
    }

    /// Refuses what no selection can have. This needs no look at the documents.
    pub fn check(&self) -> Result<(), Failure> {
        match self.expected_count.is_some() && !self.selection.is_all {
            true => Err(Failure::invalid(
                "non_field_errors",
                Text::ExpectedWithoutAll,
            )),
            false => Ok(()),
        }
    }

    pub async fn selection(self, call: &Call) -> Result<DocumentSelection, Failure> {
        self.check()?;
        let mut selection = self.selection.selection(call).await?;
        if let DocumentSelection::Matching { expected_count, .. } = &mut selection {
            *expected_count = self.expected_count;
        }
        Ok(selection)
    }
}

pub(super) fn endpoint() -> Endpoint<Call> {
    // A user counts documents here and does not add one.
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    Endpoint::new("documents/selection_data/", permission).post("selection_data", count)
}

async fn count(call: Call, body: Body<SelectionRequest>) -> Result<Json<CountsJson>, Failure> {
    let selection = body.read(&call.request).await?.selection(&call).await?;
    counts(&call, &selection).await.map(Json)
}

async fn counts(call: &Call, selection: &DocumentSelection) -> Result<CountsJson, Failure> {
    let archive = &call.request.state.archive;
    let counts = archive.count_selection(&call.actor, selection).await?;
    Ok(counts.into())
}

/// A page of documents, perhaps with the counts for all pages.
pub(super) struct DocumentPage {
    long: Option<LongTexts>,
    page: PageOf<Document>,
    search: Option<PageOfSearch>,
    selection_data: Option<CountsJson>,
}

/// The page is a part of the result of a search, which can miss documents.
struct PageOfSearch {
    warning: Option<Text>,
}

#[derive(Serialize)]
struct PageJson<'a> {
    #[serde(flatten)]
    page: &'a PageOf<Document>,
    #[serde(flatten)]
    search: Option<SearchJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    selection_data: Option<&'a CountsJson>,
}

impl DocumentPage {
    fn json(&self, language: &Language) -> PageJson<'_> {
        let search = self.search.as_ref();
        PageJson {
            page: &self.page,
            search: search.map(|search| SearchJson::new(search.warning.as_ref(), language)),
            selection_data: self.selection_data.as_ref(),
        }
    }
}

impl Answer for DocumentPage {
    const STATUS: StatusCode = StatusCode::OK;

    fn schema(schemas: &mut SchemaGenerator) -> Option<Value> {
        Some(schemas.subschema_for::<Self>().to_value())
    }

    fn into_response(mut self) -> Response {
        let search = self.search.as_ref();
        if let Some(long) = self.long.take() {
            let page = self.json(long.language);
            return long.answer(page, search.is_some_and(|search| search.warning.is_some()));
        }
        if search.is_none_or(|search| search.warning.is_none()) {
            return Json(self.json(Language::english())).into_response();
        }
        texts::answer(Self::STATUS, Self::MEDIA_TYPE, move |language| {
            // Numbers, texts and finished JSON always have this form.
            serde_json::to_vec(&self.json(language)).unwrap_or_default()
        })
    }
}

impl JsonSchema for DocumentPage {
    fn schema_name() -> Cow<'static, str> {
        PageOf::<Document>::schema_name()
    }

    fn json_schema(schemas: &mut SchemaGenerator) -> Schema {
        let mut schema = PageOf::<Document>::json_schema(schemas).to_value();
        let properties = &mut schema["properties"];
        properties["selection_data"] = schemas.subschema_for::<CountsJson>().to_value();
        properties["corrected_query"] = json!({
            "type": "string",
            "nullable": true,
            "description": "Always null. Only with a search.",
        });
        properties["search_warning"] = json!({
            "type": "string",
            "description": "What the search can miss, because the index is not complete yet. \
                            Usually missing.",
        });
        Schema::try_from(schema).unwrap_or_default()
    }
}

pub(super) async fn list(call: Call) -> Result<DocumentPage, Failure> {
    let archive = &call.request.state.archive;
    let query = &call.request.query;
    let selection = list_selection::<Document>(&call)?;
    let mut filters = selection.filters.clone();
    let text = search::read(|name| query.get(name).map(str::to_owned))?;
    let (list, search) = match text {
        None => (archive.list(&call.actor, selection).await?, None),
        Some(text) => {
            let result = search::search(&call, &text).await?;
            let order = search::order(&text, query.get("ordering"));
            filters.push(result.filter(order));
            let list = archive.list_found(&call.actor, &result, order, selection);
            let warning = result.warning.clone();
            (list.await?, Some(PageOfSearch { warning }))
        }
    };
    // Any case, because clients in Python send `True`.
    let wants = query.get("include_selection_data");
    let wants = wants.is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"));
    let selection_data = match wants {
        true => {
            let selection = DocumentSelection::Matching {
                filters,
                excluded: Vec::new(),
                expected_count: None,
            };
            Some(counts(&call, &selection).await?)
        }
        false => None,
    };
    Ok(DocumentPage {
        long: LongTexts::of(&call, &list),
        page: PageOf::new(list, &call)?,
        search,
        selection_data,
    })
}

pub(super) fn parameters() -> Vec<Parameter> {
    let mut parameters = list_parameters::<Document>();
    let text = "Adds `selection_data`: for each correspondent, tag, document type, storage path \
                and custom field the number of documents on all pages";
    parameters.push(Parameter::boolean("include_selection_data", text));
    parameters
}
