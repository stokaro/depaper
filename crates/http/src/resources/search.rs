//! Suggestions for the document search and short lists of matches for the top bar.

use axum::{Json, http::StatusCode};
use depaper_core::{
    Action, Correspondent, CustomField, Document, DocumentType, Group, Kind, MailAccount, MailRule,
    Page, Right, SavedView, Selection, StoragePath, Tag, TextMatch, User, Workflow,
    name_for_search,
};
use schemars::JsonSchema;
use serde::Serialize;

use crate::api::{Call, Endpoint, Failure, Parameter, Permission, Resource, Shown};
use crate::texts::Text;

const MOST_RESULTS: u64 = 3;
const LONGEST_QUERY: usize = 4096;

#[derive(Serialize, JsonSchema)]
struct SearchDocument {
    id: i64,
    title: String,
    created: String,
}

#[derive(Default, Serialize, JsonSchema)]
struct GlobalSearch {
    total: usize,
    documents: Vec<SearchDocument>,
    saved_views: Vec<Shown<SavedView>>,
    tags: Vec<Shown<Tag>>,
    correspondents: Vec<Shown<Correspondent>>,
    document_types: Vec<Shown<DocumentType>>,
    storage_paths: Vec<Shown<StoragePath>>,
    users: Vec<Shown<User>>,
    groups: Vec<Shown<Group>>,
    custom_fields: Vec<Shown<CustomField>>,
    mail_accounts: Vec<Shown<MailAccount>>,
    mail_rules: Vec<Shown<MailRule>>,
    workflows: Vec<Shown<Workflow>>,
}

pub(super) fn endpoints() -> [Endpoint<Call>; 2] {
    [
        Endpoint::new("search/", Permission::SignedIn)
            .get("search", search)
            .plain_failures()
            .parameters(vec![
                Parameter::text("query", "Three to 4,096 characters to find"),
                Parameter::boolean("db_only", "Search only document titles and object names"),
            ]),
        Endpoint::new(
            "search/autocomplete/",
            Permission::Always(view(Kind::Document)),
        )
        .get("autocomplete", autocomplete)
        .plain_failures()
        .parameters(vec![
            Parameter::text("term", "The start of a word"),
            Parameter::number("limit", "How many words, 10 by default and at most 1,000"),
        ]),
    ]
}

fn view(kind: Kind) -> Right {
    Right::To(Action::View, kind)
}

fn invalid(text: Text) -> Failure {
    Failure::Plain(StatusCode::BAD_REQUEST, text)
}

async fn autocomplete(call: Call) -> Result<Json<Vec<String>>, Failure> {
    let query = &call.request.query;
    let term = query
        .get("term")
        .ok_or_else(|| invalid(Text::SearchTermMissing))?;
    let limit = match query.get("limit") {
        None => 10,
        Some(value) => {
            let digits = value.trim_start_matches('0');
            if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
                return Err(invalid(Text::NumberTooSmall { first: 1 }));
            }
            digits.parse::<usize>().unwrap_or(1000).min(1000)
        }
    };
    let archive = &call.request.state.archive;
    Ok(Json(
        archive.complete_words(&call.actor, term, limit).await?,
    ))
}

async fn search(call: Call) -> Result<Json<GlobalSearch>, Failure> {
    let query = &call.request.query;
    let raw = query.get("query").unwrap_or_default();
    if raw.chars().count() > LONGEST_QUERY {
        return Err(invalid(Text::SearchTooLong {
            characters: LONGEST_QUERY,
        }));
    }
    let text = raw.trim();
    if text.chars().count() < 3 {
        return Err(invalid(Text::SearchQueryShort));
    }
    let objects = GlobalSearch {
        documents: documents(&call, text, query.is_on("db_only")).await?,
        saved_views: named(&call, text).await?,
        tags: named(&call, text).await?,
        correspondents: named(&call, text).await?,
        document_types: named(&call, text).await?,
        storage_paths: named(&call, text).await?,
        users: named(&call, text).await?,
        groups: named(&call, text).await?,
        custom_fields: named(&call, text).await?,
        mail_accounts: named(&call, text).await?,
        mail_rules: named(&call, text).await?,
        workflows: named(&call, text).await?,
        ..GlobalSearch::default()
    };
    let total = [
        objects.documents.len(),
        objects.saved_views.len(),
        objects.tags.len(),
        objects.correspondents.len(),
        objects.document_types.len(),
        objects.storage_paths.len(),
        objects.users.len(),
        objects.groups.len(),
        objects.custom_fields.len(),
        objects.mail_accounts.len(),
        objects.mail_rules.len(),
        objects.workflows.len(),
    ]
    .into_iter()
    .sum();
    Ok(Json(GlobalSearch { total, ..objects }))
}

fn selection<T: Resource>() -> Selection<T> {
    Selection {
        filters: Vec::new(),
        order: T::DEFAULT_ORDER.to_vec(),
        page: Page::Number(1),
        page_size: MOST_RESULTS,
        with_all_ids: false,
        is_top: false,
        sharing: Default::default(),
        details: Default::default(),
    }
}

async fn documents(call: &Call, text: &str, db_only: bool) -> Result<Vec<SearchDocument>, Failure> {
    if !call.actor.may(view(Kind::Document)) {
        return Ok(Vec::new());
    }
    let archive = &call.request.state.archive;
    let mut selection = selection::<Document>();
    let found = if db_only {
        selection
            .filters
            .push(Document::with_title(TextMatch::Contains(text.into())));
        archive.list(&call.actor, selection).await?.objects
    } else {
        archive
            .quick_documents(&call.actor, text, selection)
            .await?
    };
    Ok(found
        .into_iter()
        .map(|one| SearchDocument {
            id: one.object.id,
            title: one.object.title,
            created: one.object.created.to_string(),
        })
        .collect())
}

async fn named<T: Resource>(call: &Call, text: &str) -> Result<Vec<Shown<T>>, Failure> {
    if !call.actor.may(view(T::KIND)) {
        return Ok(Vec::new());
    }
    let archive = &call.request.state.archive;
    let mut selection = selection::<T>();
    selection.filters.push(name_for_search(text));
    let list = archive.list(&call.actor, selection).await?;
    list.objects
        .into_iter()
        .map(|one| Shown::new(one, call))
        .collect()
}
