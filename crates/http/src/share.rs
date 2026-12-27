//! The public addresses of shared files. Nobody needs an account here, and the
//! server does not look at a session, so everybody gets the same answer.
//!
//! No line of the log has the address, because it is all that a reader needs.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::http::header::{CACHE_CONTROL, RETRY_AFTER};
use axum::http::request::Parts;
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::get;
use depaper_config::Rate;
use depaper_core::{SharedFile, Visited};
use depaper_storage::Folder;

use crate::api::{Answer, Content, Failure, StoredFile, Use, disposition};
use crate::pages::server_problem;
use crate::resources::documents::files;
use crate::texts::{self, Text};
use crate::{State, limit, redirect};

const PATH: &str = "/share/";

/// How often a network may ask for addresses that do not work. Nobody can guess
/// one, so this only keeps the work of the server small. An address that works
/// has no limit: behind some proxies, all visitors have the same network.
pub(crate) const WRONG_ADDRESSES: Rate = Rate {
    count: 60,
    period: Duration::from_secs(60),
};

pub(crate) fn router(state: &Arc<State>) -> Router {
    let state = Arc::clone(state);
    let answer = move |request: Request| {
        let state = Arc::clone(&state);
        let (request, _) = request.into_parts();
        async move { answer(&state, &request).await }
    };
    Router::new()
        .route("/share/{slug}", get(answer.clone()))
        .route("/share/{slug}/", get(answer))
}

async fn answer(state: &State, request: &Parts) -> Response {
    let headers = &request.headers;
    let path = request.uri.path();
    let slug = path.strip_prefix(PATH).unwrap_or_default();
    let slug = slug.strip_suffix('/').unwrap_or(slug);
    let SharedFile {
        reader,
        mut version,
        folder,
    } = match state.archive.visit_share_link(slug).await {
        Ok(Visited::File(shared)) => *shared,
        Ok(Visited::Expired) => return to_sign_in(state, "sharelink_expired"),
        Ok(Visited::Nothing) => return nothing(state, request),
        Err(error) => return server_problem(state, headers, error.into()),
    };
    let opened = match files::open(state, &reader, &mut version, folder).await {
        Ok(opened) => opened,
        // The log has the document and the reason.
        Err(Failure::Refused(StatusCode::NOT_FOUND, _)) => return nothing(state, request),
        Err(failure) => return server_problem(state, headers, failure),
    };
    let media_type = match folder {
        Folder::ArchiveFiles => "application/pdf",
        _ => files::shown_as(&version.mime_type),
    };
    // A visitor gets the file and its name. The marks for a cache would tell when
    // somebody has changed the document.
    let file = StoredFile {
        media_type: media_type.to_owned(),
        disposition: disposition(Use::Show, &files::name_of(&version, &opened)),
        mark: None,
        validators: None,
        content: Content::Open(opened.file),
        metadata: opened.metadata,
    };
    let mut response = file.answer(&request.method, headers).into_response();
    for (name, value) in [
        (CACHE_CONTROL, "no-store"),
        // Search engines do not list the file.
        (HeaderName::from_static("x-robots-tag"), "noindex"),
    ] {
        let value = HeaderValue::from_static(value);
        response.headers_mut().insert(name, value);
    }
    response
}

/// The same for every address that does not work. A visitor does not learn
/// whether there was a document.
fn nothing(state: &State, request: &Parts) -> Response {
    let visit = state.visit(&request.headers, &request.extensions);
    let client = visit.client.to_count.map(limit::network);
    if let Err(wait) = state.share_limit.count(client) {
        let seconds = wait.as_secs() + 1;
        let text = Text::TooManyRequests { seconds };
        let mut response = texts::plain(StatusCode::TOO_MANY_REQUESTS, text);
        let headers = response.headers_mut();
        headers.insert(RETRY_AFTER, HeaderValue::from(seconds));
        return response;
    }
    to_sign_in(state, "sharelink_notfound")
}

/// The sign-in page tells the visitor what is wrong.
fn to_sign_in(state: &State, reason: &str) -> Response {
    redirect(&format!("{}/accounts/login/?{reason}=1", state.base()))
}
