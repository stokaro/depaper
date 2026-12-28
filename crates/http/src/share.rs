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
use depaper_core::{PackedFile, SharedFile, Visited};
use depaper_storage::{Error as StorageError, Folder};

use crate::api::{Answer, Content, Failure, StoredFile, Use, blocking, disposition};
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

/// When a program asks again for a file that is not ready.
const NOT_READY: Duration = Duration::from_secs(30);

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
        Ok(Visited::Packed(file)) => return packed(state, request, slug, file).await,
        Ok(Visited::NotReady) => return not_ready(),
        Ok(Visited::Failed) => return no_file(),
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
        disposition: disposition(Use::Show, &version.name_of(opened.folder)),
        mark: None,
        validators: None,
        content: Content::Open(opened.file),
        metadata: opened.metadata,
    };
    private(file.answer(&request.method, headers).into_response())
}

/// The ZIP file of a bundle. The log has only the ID of the bundle, because the name
/// of the file has the address in it.
async fn packed(state: &State, request: &Parts, slug: &str, file: PackedFile) -> Response {
    let (media, path) = (state.media.clone(), file.path.clone());
    let checksum = file.checksum.clone();
    let opened = blocking(move || {
        let folder = Folder::ShareLinkBundles;
        let file = media.open_verified(folder, &path, &checksum)?;
        let metadata = file.metadata();
        Ok::<_, StorageError>((file, metadata))
    });
    let bundle = file.bundle;
    let (content, metadata) = match opened.await {
        Ok((content, Ok(metadata))) => (content, metadata),
        Ok((_, Err(error))) => {
            tracing::error!("cannot read the ZIP file of the bundle {bundle}: {error}");
            return no_file();
        }
        Err(error) => {
            let reason = error.without_path();
            tracing::error!("cannot send the ZIP file of the bundle {bundle}: {reason}");
            return no_file();
        }
    };
    if file.size.is_some_and(|size| size != metadata.len()) {
        tracing::error!(
            "the ZIP file of the bundle {bundle} has {} bytes and not those that Depaper knows, so \
             nobody gets it; pack the bundle again",
            metadata.len()
        );
        return no_file();
    }
    // Opening and checking a large ZIP can take time. A visit made now must
    // authorize exactly the ZIP that we opened, including its packing number.
    match state.archive.visit_share_link(slug).await {
        Ok(current) if file.is_current(&current) => {}
        Ok(Visited::NotReady) => return not_ready(),
        Ok(Visited::Failed) => return no_file(),
        Ok(Visited::Expired) => return to_sign_in(state, "sharelink_expired"),
        Ok(_) => return nothing(state, request),
        Err(error) => return server_problem(state, &request.headers, error.into()),
    }
    let file = StoredFile {
        media_type: "application/zip".into(),
        disposition: disposition(Use::Save, &file.name),
        mark: None,
        validators: None,
        content: Content::Open(content),
        metadata,
    };
    private(
        file.answer(&request.method, &request.headers)
            .into_response(),
    )
}

fn not_ready() -> Response {
    let mut response = texts::plain(StatusCode::ACCEPTED, Text::SharedFileNotReady);
    let seconds = HeaderValue::from(NOT_READY.as_secs());
    response.headers_mut().insert(RETRY_AFTER, seconds);
    private(response)
}

fn no_file() -> Response {
    let text = Text::NoSharedFile;
    private(texts::plain(StatusCode::SERVICE_UNAVAILABLE, text))
}

/// No cache keeps the answer, and no search engine lists it.
fn private(mut response: Response) -> Response {
    for (name, value) in [
        (CACHE_CONTROL, "no-store"),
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
