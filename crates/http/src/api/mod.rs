//! The REST API: what all of its paths have in common.
//!
//! An [`Endpoint`] is one path with its methods, and a [`Resource`] is a kind
//! of objects with the usual two paths. `docs/api-resources.md` explains how
//! to add one, and which rules it gets by that.

mod accept;
mod days;
mod endpoint;
mod failure;
mod fields;
mod file;
mod file_name;
mod filters;
mod options;
mod request;
mod resource;
mod rest;
mod schema;
mod upload;
mod values;

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use axum::Router;
use axum::extract::{RawPathParams, Request};
use axum::http::header::{ALLOW, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderName, HeaderValue};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::any;
use serde_json::Value;

pub(crate) use accept::{ANY, Version};
pub(crate) use days::year;
pub(crate) use endpoint::{
    Answer, Caller, Created, Deleted, Endpoint, Other, Permission, WithCookie,
};
pub(crate) use failure::Failure;
pub(crate) use fields::{Fields, Kind as FieldKind, is_mail_address};
pub(crate) use file::{
    Conditional, Content, FileAnswer, StoredFile, Use, Validators, blocking, disposition, encoded,
    mark_of, read_file,
};
pub(crate) use filters::{
    Filters, MomentNames, Parameter, filter_text, moment_names, names, read_strictly,
};
pub(crate) use request::{ApiRequest, Body, Call, Input, Query, digits, local_time};
pub(crate) use resource::{
    Changed, EditableResource, PageOf, Resource, Shown, Target, changed_schema, common_parameters,
    grants, is_wanted, list_parameters, list_selection, page, page_of, page_size, readable,
    sharing, sharing_details, whole_list,
};
pub(crate) use schema::kind as field_schema;
pub(crate) use upload::{File, IDEMPOTENCY_KEY};
pub(crate) use values::Values;

use crate::{State, redirect};
use endpoint::EndpointDescription;

/// The version of the reference whose contract the API follows.
/// `docs/decisions/reported-version.md` says when it changes.
pub(crate) const REFERENCE_VERSION: &str = "3.6.3";

const YAML: &str = "application/vnd.oai.openapi";
const PLAIN_YAML: &str = "application/yaml";
const YAML_AS_JSON: &str = "application/vnd.oai.openapi+json";
/// The formats of the description. The first one is for a client without a
/// wish.
const DESCRIPTIONS: [&str; 4] = [YAML, PLAIN_YAML, YAML_AS_JSON, values::JSON];

/// Tells a user who is signed in what the server is. A stranger does not learn
/// the versions.
pub(crate) fn add_versions(headers: &mut HeaderMap) {
    for (name, value) in [
        ("x-api-version", Version::NEWEST.number()),
        ("x-version", REFERENCE_VERSION),
        ("x-depaper-version", env!("CARGO_PKG_VERSION")),
    ] {
        let name = HeaderName::from_static(name);
        headers.insert(name, HeaderValue::from_static(value));
    }
}

/// Collects the paths of the API.
pub(crate) struct Api {
    state: Arc<State>,
    router: Router,
    descriptions: Vec<EndpointDescription>,
}

impl Api {
    pub fn new(state: Arc<State>) -> Self {
        Self {
            state,
            router: Router::new(),
            descriptions: Vec::new(),
        }
    }

    pub fn resource<T: EditableResource>(self) -> Self {
        let [list, one] = resource::endpoints::<T>();
        self.endpoint(list).endpoint(one)
    }

    pub fn endpoint<C: Caller>(mut self, endpoint: Endpoint<C>) -> Self {
        self.descriptions.push(endpoint.describe());
        self.route(endpoint)
    }

    fn route<C: Caller>(mut self, endpoint: Endpoint<C>) -> Self {
        let path = format!("/api/{}", endpoint.path());
        let (state, endpoint) = (Arc::clone(&self.state), Arc::new(endpoint));
        let answer = move |path: RawPathParams, request: Request| {
            let (state, endpoint) = (Arc::clone(&state), Arc::clone(&endpoint));
            async move {
                let (parts, content) = request.into_parts();
                let path = path.iter();
                let path: HashMap<_, _> = path
                    .map(|(name, value)| (name.to_owned(), value.to_owned()))
                    .collect();
                let request = ApiRequest {
                    version: Version::NEWEST,
                    query: Query::parse(parts.uri.query().unwrap_or_default()),
                    visit: state.visit(&parts.headers, &parts.extensions),
                    is_signed_in: false,
                    state,
                    parts,
                    path,
                };
                endpoint.answer(request, content).await
            }
        };
        self.router = self.router.route(&path, any(answer));
        self
    }

    /// Adds the description of all paths, and the answer for the others.
    pub fn router(mut self) -> Router {
        // Imports and the web interface do not need the expanded schema.
        // Build it on the first schema request and share it from then on.
        let endpoints = std::mem::take(&mut self.descriptions);
        let document = Arc::new(LazyLock::new(move || schema::document(&endpoints)));
        let schema = Endpoint::open("schema/")
            .formats(&DESCRIPTIONS)
            .get("retrieve", move |request| {
                let document = Arc::clone(&document);
                async move { description(&request, &document).map(Other) }
            })
            .parameters(vec![Parameter::text("format", "`json` or `yaml`")]);
        let page = Endpoint::open("schema/view/")
            .formats(&["text/html"])
            .get("view", |_| async {
                Ok(Other(Html(include_str!("page.html")).into_response()))
            });
        let api = self.route(schema).route(page);
        let to_page = || async { redirect("schema/view/") };
        api.router
            .route("/api/", any(to_page))
            .route("/api/{*path}", any(unknown))
    }
}

async fn unknown() -> Response {
    ([(ALLOW, "OPTIONS")], Failure::not_found()).into_response()
}

/// The description in the format that the client wants.
fn description(request: &ApiRequest, document: &Value) -> Result<Response, Failure> {
    let formats = match request.query.get("format") {
        None | Some("") => &DESCRIPTIONS[..],
        Some("json") => &[YAML_AS_JSON, values::JSON],
        Some("yaml") => &[YAML, PLAIN_YAML],
        Some(_) => return Err(Failure::not_found()),
    };
    let (format, _) = accept::choose(&request.parts.headers, formats)?;
    let (content_type, text) = match format {
        YAML | PLAIN_YAML => {
            let text = serde_saphyr::to_string(document).map_err(|error| {
                tracing::error!(%error, "the description of the API cannot be written as YAML");
                Failure::not_found()
            })?;
            (format!("{format}; charset=utf-8"), text)
        }
        format => (format.to_owned(), document.to_string()),
    };
    Ok(([(CONTENT_TYPE, content_type)], text).into_response())
}
