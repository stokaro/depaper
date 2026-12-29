//! The full-text search as a part of the document list. `docs/search.md` has the
//! query language.

use axum::http::StatusCode;
use depaper_core::{Document, Error, SearchHit, SearchOrder, SearchResult, SearchText, Within};
use schemars::JsonSchema;
use serde::Serialize;

use crate::api::{Call, Failure, Filters};
use crate::texts::{Language, Text};

/// Why a document is in the result of a search
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SearchHit")]
pub(super) struct HitJson {
    /// Between 0 and 1. The best word match has 1. Similar documents have 0.
    score: f64,
    /// A part of the text as HTML, with `<b>` around the words of the search.
    /// Empty if no complete word is in it.
    highlights: String,
    /// The same for the notes. Null if no word of the search is in them, without
    /// the parameter `query`, and without the permission to view notes.
    note_highlights: Option<String>,
    /// The position in the complete result, from 1
    rank: u64,
}

impl From<SearchHit> for HitJson {
    fn from(hit: SearchHit) -> Self {
        Self {
            score: hit.score,
            highlights: hit.content,
            note_highlights: hit.notes,
            rank: hit.rank,
        }
    }
}

/// What a page of a search has beyond a page of the list.
#[derive(Serialize)]
pub(super) struct SearchJson {
    /// Always null. Depaper does not guess what a user meant.
    corrected_query: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    search_warning: Option<String>,
}

impl SearchJson {
    pub fn new(warning: Option<&Text>, language: &Language) -> Self {
        Self {
            corrected_query: None,
            search_warning: warning.map(|text| language.plain_text(text)),
        }
    }
}

pub(super) fn describe(filters: &mut Filters<'_, Document>) {
    for (name, text) in [
        (
            "text",
            "The title or the text contains each of these words, also inside of other words. \
             Without `ordering`, the best document of a search is the first one. With \
             `ordering=score`, it is the last one. `score` does not work together with other \
             orders.",
        ),
        ("title_search", "The same as `text`, for the title only"),
        (
            "more_like_id",
            "Documents similar to this document or version, best first. Cannot be combined with text, title_search or query.",
        ),
        (
            "query",
            "A search in the query language, which has fields, phrases, dates and operators. It \
             can narrow the result of `text` or `title_search`.",
        ),
    ] {
        filters.elsewhere(name, text);
    }
}

pub(super) enum Request {
    Words(SearchText),
    Similar(i64),
}

fn invalid_source() -> Failure {
    Failure::Plain(StatusCode::FORBIDDEN, Text::InvalidSimilaritySource)
}

/// The search that a client asks for with these parameters.
pub(super) fn read(value: impl Fn(&str) -> Option<String>) -> Result<Option<Request>, Failure> {
    if let Some(raw) = value("more_like_id") {
        if ["text", "title_search", "query"]
            .iter()
            .any(|key| value(key).is_some())
        {
            return Err(Failure::bad_request(Text::MixedSimilaritySearch));
        }
        let id = raw.trim().parse().map_err(|_| invalid_source())?;
        return Ok(Some(Request::Similar(id)));
    }
    let words = match (value("text"), value("title_search")) {
        (Some(_), Some(_)) => {
            return Err(Failure::bad_request(Text::TwoSearches));
        }
        (Some(text), None) => Some((text, Within::TitleAndContent)),
        (None, title) => title.map(|title| (title, Within::Title)),
    };
    let query = value("query");
    let is_search = words.is_some() || query.is_some();
    Ok(is_search.then_some(Request::Words(SearchText { words, query })))
}

pub(super) async fn search(call: &Call, request: &Request) -> Result<SearchResult, Failure> {
    let archive = &call.request.state.archive;
    match request {
        Request::Words(text) => Ok(archive.search(&call.actor, text).await?),
        Request::Similar(id) => {
            archive
                .similar_documents(&call.actor, *id)
                .await
                .map_err(|error| match error {
                    Error::NotFound | Error::Forbidden(_) => invalid_source(),
                    other => other.into(),
                })
        }
    }
}

/// The meaning of `ordering`. `score` counts only alone. Beside other names it is
/// an unknown one, like in v3.6.3.
pub(super) fn order(request: &Request, ordering: Option<&str>) -> SearchOrder {
    if matches!(request, Request::Similar(_)) {
        return SearchOrder::BestFirst;
    }
    match ordering {
        None | Some("" | "-score") => SearchOrder::BestFirst,
        Some("score") => SearchOrder::WorstFirst,
        Some(_) => SearchOrder::Usual,
    }
}
