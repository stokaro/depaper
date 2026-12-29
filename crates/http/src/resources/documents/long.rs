//! A list normally fits in one answer. A few long documents can instead
//! account for hundreds of megabytes. Keep only short texts with the other
//! columns, and read each longer one only when sending it.

use std::io;

use axum::body::{Body, Bytes};
use axum::http::header::{CONTENT_LANGUAGE, CONTENT_TYPE, VARY};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use depaper_core::{Actor, Archive, Document, List};
use futures_util::stream;
use serde::Serialize;
use serde_json::Value;

use crate::api::Call;
use crate::texts::Language;

pub(crate) struct LongTexts {
    archive: Archive,
    actor: Actor,
    files: Vec<Option<i64>>,
    pub(super) language: &'static Language,
}

impl LongTexts {
    pub(crate) fn of(call: &Call, list: &List<Document>) -> Option<Self> {
        if !list
            .objects
            .iter()
            .any(|found| found.object.deferred_text.is_some())
        {
            return None;
        }
        Some(Self {
            archive: call.request.state.archive.clone(),
            actor: call.actor.clone(),
            files: list
                .objects
                .iter()
                .map(|found| found.object.deferred_text)
                .collect(),
            language: call.language(),
        })
    }

    pub(crate) fn answer(self, page: impl Serialize, translated: bool) -> Response {
        // Use the ordinary serializers for the envelope and for each row.
        // This keeps fields, versions, search hits and selection counts intact.
        let Ok(Value::Object(mut envelope)) = serde_json::to_value(page) else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let Some(Value::Array(rows)) = envelope.remove("results") else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let Ok(mut prefix) = serde_json::to_vec(&envelope) else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        prefix.pop();
        prefix.extend_from_slice(b",\"results\":[");
        let language = self.language;
        let state = Sending {
            texts: self,
            rows: rows.into_iter().enumerate(),
            prefix,
            remaining: None,
        };
        let body = Body::from_stream(stream::try_unfold(state, Sending::next));
        let mut response = Response::new(body);
        let headers = response.headers_mut();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        if translated {
            headers.insert(CONTENT_LANGUAGE, HeaderValue::from_static(language.code));
            headers.append(VARY, HeaderValue::from_static("Accept-Language, Cookie"));
        }
        response
    }
}

/// The next row of a page or the unsent part of one long string. Escape a
/// piece at a time so even a text full of control characters needs only a
/// small output buffer. The client can pause without holding a connection.
struct Sending {
    texts: LongTexts,
    rows: std::iter::Enumerate<std::vec::IntoIter<Value>>,
    prefix: Vec<u8>,
    remaining: Option<(String, usize)>,
}

impl Sending {
    async fn next(mut self) -> io::Result<Option<(Bytes, Self)>> {
        let mut bytes = std::mem::take(&mut self.prefix);
        if self.remaining.is_none() {
            let Some((index, row)) = self.rows.next() else {
                return Ok(None);
            };
            let Value::Object(mut fields) = row else {
                return Err(io::Error::other("expected a document object"));
            };
            if let Some(Some(file)) = self.texts.files.get(index) {
                let content = self
                    .texts
                    .archive
                    .page_text(&self.texts.actor, *file)
                    .await
                    .map_err(io::Error::other)?;
                fields.remove("content");
                serde_json::to_writer(&mut bytes, &fields)?;
                bytes.pop();
                if !fields.is_empty() {
                    bytes.push(b',');
                }
                bytes.extend_from_slice(b"\"content\":");
                self.remaining = Some((content, 0));
            } else {
                serde_json::to_writer(&mut bytes, &fields)?;
            }
        }

        let mut skip = 0;
        if let Some((text, start)) = self.remaining.take() {
            let end = text.floor_char_boundary(start + 64 * 1024);
            serde_json::to_writer(&mut bytes, &text[start..end])?;
            // Only the first piece opens the string and only the last closes it.
            skip = usize::from(start != 0);
            if end < text.len() {
                bytes.pop();
                self.remaining = Some((text, end));
                return Ok(Some((Bytes::from(bytes).slice(skip..), self)));
            }
            bytes.push(b'}');
        }
        if self.rows.len() == 0 {
            bytes.extend_from_slice(b"]}");
        } else {
            bytes.push(b',');
        }
        Ok(Some((Bytes::from(bytes).slice(skip..), self)))
    }
}
