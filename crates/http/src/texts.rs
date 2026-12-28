//! Texts in the language of the person who reads them.
//!
//! The code that finds a problem does not know who asks, for example when it
//! reads one field. So an answer with texts of the catalog also carries a
//! function that writes its content in any language. [`translate`] calls it for
//! every answer at the end of the request, when the language is known.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::body::Body;
use axum::http::header::{ACCEPT_LANGUAGE, CONTENT_LANGUAGE, CONTENT_LENGTH, CONTENT_TYPE, VARY};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use depaper_core::QueryProblem;
pub(crate) use depaper_texts::{Language, Text};
use serde_json::{Map, Value};

use crate::cookies::Cookies;

/// The texts of an error, in the places that they have in its JSON.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Texts {
    One(Text),
    List(Vec<Text>),
    Of(BTreeMap<String, Texts>),
    /// Only the failed inputs have messages. The others keep their places.
    Rows(usize, BTreeMap<usize, Texts>),
    /// The same in every language.
    Fixed(Value),
}

impl Default for Texts {
    fn default() -> Self {
        Self::List(Vec::new())
    }
}

impl Texts {
    /// Adds a text to a list. Anything else gets no second text.
    pub fn push(&mut self, text: Text) {
        if let Self::List(texts) = self {
            texts.push(text);
        }
    }

    /// The texts of a part. A list becomes an object for it.
    pub fn part(&mut self, name: String) -> &mut Self {
        if !matches!(self, Self::Of(_)) {
            *self = Self::Of(BTreeMap::new());
        }
        match self {
            Self::Of(parts) => parts.entry(name).or_default(),
            other => other,
        }
    }

    /// The problem at its place in the query, with the positions as names.
    pub fn of_query(problem: QueryProblem) -> Self {
        let last = Self::List(vec![problem.message]);
        let path = problem.path.iter().rev();
        path.fold(last, |inner, position| {
            Self::Of(BTreeMap::from([(position.to_string(), inner)]))
        })
    }

    pub fn json(&self, language: &Language) -> Value {
        match self {
            Self::One(text) => language.plain_text(text).into(),
            Self::List(texts) => {
                let texts = texts.iter().map(|text| language.plain_text(text));
                texts.collect()
            }
            Self::Of(parts) => {
                let parts = parts.iter();
                let parts = parts.map(|(name, texts)| (name.clone(), texts.json(language)));
                Value::Object(parts.collect::<Map<_, _>>())
            }
            Self::Rows(count, errors) => {
                let mut rows = vec![Value::Object(Map::new()); *count];
                for (index, error) in errors {
                    rows[*index] = error.json(language);
                }
                Value::Array(rows)
            }
            Self::Fixed(value) => value.clone(),
        }
    }
}

/// Writes the content of an answer in a language.
type Write = Arc<dyn Fn(&Language) -> Vec<u8> + Send + Sync>;

#[derive(Clone)]
struct Translation(Write);

/// An answer with texts of the catalog. It is English until [`translate`] gets
/// it.
pub(crate) fn answer(
    status: StatusCode,
    content_type: &'static str,
    write: impl Fn(&Language) -> Vec<u8> + Send + Sync + 'static,
) -> Response {
    let mut response = Response::new(Body::from(write(Language::english())));
    *response.status_mut() = status;
    let content_type = HeaderValue::from_static(content_type);
    response.headers_mut().insert(CONTENT_TYPE, content_type);
    response
        .extensions_mut()
        .insert(Translation(Arc::new(write)));
    response
}

/// An error for a browser that did not ask for JSON.
pub(crate) fn plain(status: StatusCode, text: Text) -> Response {
    answer(status, "text/plain; charset=utf-8", move |language| {
        language.plain_text(&text).into_bytes()
    })
}

/// Drops the other languages of an answer that gets a new content.
pub(crate) fn forget(extensions: &mut axum::http::Extensions) {
    extensions.remove::<Translation>();
}

/// Writes the content again if it has texts of the catalog. The answer to
/// `HEAD` has only the length of the content.
pub(crate) fn translate(response: &mut Response, language: &'static Language, is_head: bool) {
    let Some(Translation(write)) = response.extensions_mut().remove() else {
        return;
    };
    let content = write(language);
    let headers = response.headers_mut();
    headers.insert(CONTENT_LENGTH, content.len().into());
    headers.insert(CONTENT_LANGUAGE, HeaderValue::from_static(language.code));
    headers.append(VARY, HeaderValue::from_static("Accept-Language, Cookie"));
    if !is_head {
        *response.body_mut() = content.into();
    }
}

/// The language that the user has chosen, or the best one of the browser.
pub(crate) fn language(cookies: &Cookies, headers: &HeaderMap) -> &'static Language {
    let accepted = headers.get_all(ACCEPT_LANGUAGE).iter();
    let accepted = accepted.map(|value| value.to_str().unwrap_or_default());
    Language::choose(cookies.language(headers), accepted)
}
