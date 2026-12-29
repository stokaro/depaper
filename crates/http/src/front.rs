//! What happens to every request, before and after the rest of the server: the
//! host name, the base path, the pages of other origins, and the headers for
//! the browser.

use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State as Shared};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_CREDENTIALS, ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS,
    ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_EXPOSE_HEADERS, ACCESS_CONTROL_MAX_AGE,
    ACCESS_CONTROL_REQUEST_METHOD, CACHE_CONTROL, CONTENT_TYPE, ORIGIN, VARY,
    X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};
use axum::http::uri::{PathAndQuery, Uri};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use tower::Layer;

use crate::api::Failure;
use crate::connections::Connection;
use crate::texts::{self, Text};
use crate::{State, redirect};

/// Puts the server behind these steps. A layer of a router runs after the
/// router has read the path, which would be too late here.
pub(crate) fn around(server: Router, state: Arc<State>) -> Router {
    let front = middleware::from_fn_with_state(state, answer);
    Router::new().fallback_service(front.layer(server))
}

async fn answer(Shared(state): Shared<Arc<State>>, mut request: Request, next: Next) -> Response {
    let base = state.settings.proxy.base_path.as_str();
    let path = Path::read(base, request.uri());
    let is_api = matches!(&path, Path::Of(uri) if uri.path().starts_with("/api/"));
    let origin = request.headers().get(ORIGIN).cloned();
    let language = texts::language(&state.cookies, request.headers());
    let is_head = request.method() == Method::HEAD;
    let gzip = match &path {
        Path::Of(uri) if state.settings.compression => {
            crate::compression::request(request.method(), uri.path(), request.headers())
        }
        _ => None,
    };
    let visit = state
        .addresses
        .visit(request.headers(), request.extensions());
    if let Some(connection) = request.extensions().get::<Arc<Connection>>() {
        connection.is_for(visit.client.to_count);
    }

    // A browser asks first whether a page of another origin may send a request.
    let is_options = request.method() == Method::OPTIONS;
    let is_question = is_options
        && origin.is_some()
        && request
            .headers()
            .contains_key(ACCESS_CONTROL_REQUEST_METHOD);
    let mut response = if !state.addresses.knows_host(&visit) {
        state.addresses.log_refused_host(request.headers());
        unknown_host(is_api)
    } else if is_question {
        [(CONTENT_TYPE, "text/html; charset=utf-8")].into_response()
    } else {
        match path {
            Path::Base => redirect(&with_query(&format!("{base}/"), request.uri())),
            Path::Of(uri) => {
                *request.uri_mut() = uri;
                request.extensions_mut().insert(visit);
                next.run(request).await
            }
        }
    };
    texts::translate(&mut response, language, is_head);
    if let Some(accepts) = gzip {
        response = crate::compression::answer(&state.compression_places, accepts, response).await;
    }
    let headers = response.headers_mut();
    if let Some(origin) = origin.filter(|origin| state.addresses.is_reader(origin)) {
        open_to(origin, is_options, headers);
    }
    headers.append(VARY, HeaderValue::from_static("Origin"));
    if !headers.contains_key(CACHE_CONTROL) {
        // Many answers have private data, and a shared computer has a cache.
        // Some proxies also store the answer to a wrong request, and would give
        // it to the next visitor.
        let nowhere = HeaderValue::from_static("private, no-store");
        headers.insert(CACHE_CONTROL, nowhere);
    }
    for (name, value) in [
        (X_FRAME_OPTIONS, "SAMEORIGIN"),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (HeaderName::from_static("referrer-policy"), "same-origin"),
        (
            HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        ),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

/// The path of a request without the base path.
enum Path {
    /// The base path itself, without the slash at its end. Relative addresses
    /// in a page would lead to the wrong place there.
    Base,
    Of(Uri),
}

impl Path {
    /// Some proxies remove the base path and some keep it, so both forms work.
    fn read(base: &str, uri: &Uri) -> Self {
        let whole = uri.path_and_query().map_or("/", PathAndQuery::as_str);
        let rest = match uri.path().strip_prefix(base) {
            Some("") if !base.is_empty() => return Self::Base,
            Some(rest) if rest.starts_with('/') => &whole[base.len()..],
            _ => whole,
        };
        Self::Of(rest.parse().unwrap_or_else(|_| uri.clone()))
    }
}

pub(crate) fn with_query(path: &str, uri: &Uri) -> String {
    match uri.query() {
        Some(query) => format!("{path}?{query}"),
        None => path.into(),
    }
}

fn unknown_host(is_api: bool) -> Response {
    match is_api {
        true => Failure::bad_request(Text::UnknownHost).into_response(),
        false => texts::plain(StatusCode::BAD_REQUEST, Text::UnknownHost),
    }
}

/// Lets scripts of an origin read the answer, with the session of the user.
fn open_to(origin: HeaderValue, is_options: bool, headers: &mut HeaderMap) {
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    let always = [
        (ACCESS_CONTROL_ALLOW_CREDENTIALS, "true"),
        (ACCESS_CONTROL_EXPOSE_HEADERS, "Content-Disposition"),
    ];
    let options = [
        (
            ACCESS_CONTROL_ALLOW_HEADERS,
            "accept, authorization, content-type, idempotency-key, user-agent, x-csrftoken, \
             x-requested-with",
        ),
        (
            ACCESS_CONTROL_ALLOW_METHODS,
            "DELETE, GET, OPTIONS, PATCH, POST, PUT",
        ),
        (ACCESS_CONTROL_MAX_AGE, "86400"),
    ];
    let options = options.into_iter().filter(|_| is_options);
    for (name, value) in always.into_iter().chain(options) {
        headers.insert(name, HeaderValue::from_static(value));
    }
}
