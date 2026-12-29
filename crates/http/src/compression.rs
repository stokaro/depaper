//! Compression of large JSON lists. Login pages, account data, keys, files
//! and streaming responses never pass through the compressor.

use std::io::Write;
use std::sync::Arc;

use axum::body::{Body, HttpBody, to_bytes};
use axum::http::header::{CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, VARY};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use flate2::Compression;
use flate2::write::GzEncoder;
use tokio::sync::Semaphore;

use crate::api::blocking;
use crate::web::accepts_gzip;

// The server already has these lists in memory. Put an upper bound on
// additional memory and let a busy server send the ordinary answer.
const MOST: usize = 16 * 1024 * 1024;

pub(super) fn request(method: &Method, path: &str, headers: &HeaderMap) -> Option<bool> {
    // Limit this to document lists and their labels. A cross-site request
    // using the browser's cookies must not learn about them from the size.
    let same_origin = headers
        .get("sec-fetch-site")
        .is_some_and(|v| v == "same-origin");
    if method != Method::GET
        || !matches!(
            path,
            "/api/documents/"
                | "/api/tags/"
                | "/api/correspondents/"
                | "/api/document_types/"
                | "/api/storage_paths/"
                | "/api/custom_fields/"
        )
        || !(same_origin || crate::authentication::explicit(headers))
    {
        return None;
    }
    Some(accepts_gzip(headers))
}

pub(super) async fn answer(
    places: &Arc<Semaphore>,
    accepts: bool,
    mut response: Response,
) -> Response {
    let Some(size) = response.body().size_hint().exact() else {
        return response;
    };
    let json = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.split(';').next() == Some("application/json"));
    if !json
        || response.status() != StatusCode::OK
        || !(1024..=MOST as u64).contains(&size)
        || response.headers().contains_key(CONTENT_ENCODING)
    {
        return response;
    }
    response
        .headers_mut()
        .append(VARY, HeaderValue::from_static("Accept-Encoding"));
    if !accepts {
        return response;
    }
    let Ok(place) = Arc::clone(places).try_acquire_owned() else {
        return response;
    };
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, MOST).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let plain = bytes.clone();
    let compressed = blocking(move || {
        let _place = place;
        let mut output = GzEncoder::new(Vec::new(), Compression::default());
        output.write_all(&plain)?;
        output.finish()
    })
    .await;
    let body = match compressed {
        Ok(content) if content.len() < bytes.len() => {
            parts.headers.remove(CONTENT_LENGTH);
            parts
                .headers
                .insert(CONTENT_ENCODING, HeaderValue::from_static("gzip"));
            Body::from(content)
        }
        _ => Body::from(bytes),
    };
    Response::from_parts(parts, body)
}
