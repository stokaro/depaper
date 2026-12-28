//! Stored files as answers: a header with the name that every browser reads,
//! parts of a file, and the questions of a cache. The content of a file comes
//! from a stranger, so nothing here trusts it.

use std::fs::{File, Metadata};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::ops::Range;
use std::os::unix::fs::FileExt;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::body::{Body, Bytes};
use axum::http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE,
    CONTENT_SECURITY_POLICY, CONTENT_TYPE, ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, IF_RANGE,
    LAST_MODIFIED, RANGE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use form_urlencoded::byte_serialize;
use futures_util::stream;
use schemars::{JsonSchema, SchemaGenerator};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::task::spawn_blocking;
use unicode_normalization::UnicodeNormalization;

use super::Failure;
use super::endpoint::Answer;
use crate::texts::Text;

/// How much of a file is in the memory for one request.
const CHUNK: u64 = 128 * 1024;

/// A page or a picture with a script must not act as the user who opens it. In
/// a sandbox, the file belongs to no origin and runs no script. It may use only
/// the styles and pictures that it contains.
const SANDBOX: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox";

/// Has the mark of the content, see [`mark_of`].
const FILE_MARK: HeaderName = HeaderName::from_static("depaper-file-mark");

/// Where the bytes of an answer come from.
pub(crate) enum Content {
    /// The server reads the file while the client receives it.
    Open(File),
    Loaded(Bytes),
}

/// An open file and what a client learns about it.
pub(crate) struct StoredFile {
    pub content: Content,
    /// From the open file. So the answer fits to it, even if somebody replaces
    /// the file on the disk at the same time.
    pub metadata: Metadata,
    /// The type from the database.
    pub media_type: String,
    /// The value of `Content-Disposition`, see [`disposition`].
    pub disposition: HeaderValue,
    /// Of the content, see [`mark_of`].
    pub mark: Option<String>,
    pub validators: Option<Validators>,
}

/// 200 with a file, 206 with a part of it, or 304.
pub(crate) struct FileAnswer(Response);

impl FileAnswer {
    /// A page for the editor has no file name.
    pub fn unnamed(mut self) -> Self {
        self.0.headers_mut().remove(CONTENT_DISPOSITION);
        self
    }
}

impl Answer for FileAnswer {
    const STATUS: StatusCode = StatusCode::OK;
    const MEDIA_TYPE: &'static str = "*/*";
    const IS_CONDITIONAL: bool = true;

    fn schema(_: &mut SchemaGenerator) -> Option<Value> {
        Some(json!({ "type": "string", "format": "binary" }))
    }

    fn into_response(self) -> Response {
        self.0
    }
}

/// 200 with JSON that a client may keep and ask for again, or 304.
pub(crate) enum Conditional<T> {
    New(Json<T>, Validators),
    Current(Validators),
}

impl<T: Serialize + JsonSchema + Send> Answer for Conditional<T> {
    const STATUS: StatusCode = StatusCode::OK;
    const IS_CONDITIONAL: bool = true;

    fn schema(schemas: &mut SchemaGenerator) -> Option<Value> {
        Json::<T>::schema(schemas)
    }

    fn into_response(self) -> Response {
        let (mut response, validators) = match self {
            Self::New(json, validators) => (IntoResponse::into_response(json), validators),
            Self::Current(validators) => (StatusCode::NOT_MODIFIED.into_response(), validators),
        };
        validators.write(response.headers_mut());
        response
    }
}

impl StoredFile {
    pub fn answer(self, method: &Method, headers: &HeaderMap) -> FileAnswer {
        let size = self.metadata.len();
        let validators = self
            .validators
            .map(|validators| validators.named(&self.disposition));
        let mut answer = HeaderMap::new();
        if let Some(mark) = &self.mark {
            answer.insert(FILE_MARK, ascii(mark));
        }
        if let Some(validators) = &validators {
            validators.write(&mut answer);
            if validators.are_current(headers) {
                return FileAnswer((StatusCode::NOT_MODIFIED, answer).into_response());
            }
        }
        // The PDF viewers of the browsers do not work in a sandbox. They have
        // one of their own.
        if !self.media_type.eq_ignore_ascii_case("application/pdf") {
            let sandbox = HeaderValue::from_static(SANDBOX);
            answer.insert(CONTENT_SECURITY_POLICY, sandbox);
        }
        let nosniff = HeaderValue::from_static("nosniff");
        answer.insert(X_CONTENT_TYPE_OPTIONS, nosniff);
        answer.insert(CONTENT_TYPE, content_type(&self.media_type));
        answer.insert(CONTENT_DISPOSITION, self.disposition);
        answer.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));

        let range = text(headers, &RANGE)
            .filter(|_| method == Method::GET && may_continue(headers, validators.as_ref()))
            .and_then(|range| parse_range(range, size));
        let (status, range) = match range {
            None => (StatusCode::OK, 0..size),
            Some(Err(Outside)) => return FileAnswer(outside(size)),
            Some(Ok(range)) => {
                let text = format!("bytes {}-{}/{size}", range.start, range.end - 1);
                answer.insert(CONTENT_RANGE, ascii(&text));
                (StatusCode::PARTIAL_CONTENT, range)
            }
        };
        answer.insert(CONTENT_LENGTH, HeaderValue::from(range.end - range.start));
        let content = match *method == Method::HEAD {
            true => Body::empty(),
            false => match self.content {
                Content::Open(file) => read_file(file, range, ()),
                Content::Loaded(content) => part(&content, &range).into(),
            },
        };
        FileAnswer((status, answer, content).into_response())
    }
}

/// The range is inside the size of the file.
fn part(content: &Bytes, range: &Range<u64>) -> Bytes {
    let index = |place: u64| {
        usize::try_from(place)
            .unwrap_or(usize::MAX)
            .min(content.len())
    };
    content.slice(index(range.start)..index(range.end))
}

/// Reads the file while the client receives it. If the file gets shorter, the
/// connection breaks, so the client knows that something is missing.
/// The guard holds the download slot until the body ends or the client leaves.
pub(crate) fn read_file(file: File, range: Range<u64>, guard: impl Send + 'static) -> Body {
    let file = Arc::new(file);
    Body::from_stream(stream::try_unfold((range, guard), move |(range, guard)| {
        let file = Arc::clone(&file);
        async move {
            if range.is_empty() {
                return Ok::<_, io::Error>(None);
            }
            let end = range.end.min(range.start + CHUNK);
            let chunk = blocking(move || {
                let mut chunk = vec![0; usize::try_from(end - range.start).unwrap_or(0)];
                file.read_exact_at(&mut chunk, range.start)?;
                Ok::<_, io::Error>(Bytes::from(chunk))
            });
            let chunk = chunk.await.inspect_err(|error| {
                tracing::warn!("cannot send a file to its end: {error}");
            })?;
            Ok(Some((chunk, (end..range.end, guard))))
        }
    }))
}

/// Runs work with files where it does not stop other requests.
pub(crate) async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let result = spawn_blocking(work).await;
    result.unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
}

/// Two answers with the same mark have the same file, or parts of it. The mark
/// does not change with the name of the file. So a client that loads a file in
/// parts can go on after somebody has saved another title.
///
/// The checksum comes from the database, and the file from the disk. If one
/// changes just before the other, the size and the time tell the copies apart.
/// A thumbnail has no checksum of its own.
pub(crate) fn mark_of(checksum: &str, metadata: &Metadata) -> String {
    let checksum: String = checksum
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    let since = written(metadata).duration_since(UNIX_EPOCH);
    let since = since.unwrap_or_default().as_micros();
    format!("{checksum}-{:x}-{since:x}", metadata.len())
}

fn written(metadata: &Metadata) -> SystemTime {
    metadata.modified().unwrap_or(UNIX_EPOCH)
}

/// With these, a client can keep a file and ask whether it is still current.
pub(crate) struct Validators {
    tag: String,
    modified: SystemTime,
    /// Whether the time alone says that a copy is current.
    counts_by_time: bool,
}

impl Validators {
    /// `mark` comes from [`mark_of`], and `changed_at` is the last change of the
    /// document in microseconds since 1970.
    pub fn new(mark: &str, metadata: &Metadata, changed_at: i64) -> Self {
        let changed = Duration::from_micros(changed_at.max(0).cast_unsigned());
        let modified = written(metadata).max(UNIX_EPOCH + changed);
        Self {
            tag: format!("\"{mark}\""),
            // A clock can be wrong, and a time in the future is not allowed.
            modified: modified.min(SystemTime::now()).max(UNIX_EPOCH),
            counts_by_time: true,
        }
    }

    /// For an answer about files. `known` is the part of it that is there before
    /// somebody reads the files, and `written` has the times of the files that
    /// are at their place.
    pub fn of_answer(
        known: &impl Serialize,
        written: &[Option<SystemTime>],
        changed_at: i64,
    ) -> Self {
        let changed = Duration::from_micros(changed_at.max(0).cast_unsigned());
        let mut hasher = DefaultHasher::new();
        hasher.write(&serde_json::to_vec(known).unwrap_or_default());
        // Another version can find more in the same file.
        hasher.write(env!("CARGO_PKG_VERSION").as_bytes());
        (written, changed).hash(&mut hasher);
        let times = written.iter().copied().flatten();
        let modified = times.fold(UNIX_EPOCH + changed, SystemTime::max);
        Self {
            tag: format!("\"{:x}\"", hasher.finish()),
            modified: modified.min(SystemTime::now()).max(UNIX_EPOCH),
            counts_by_time: true,
        }
    }

    /// For an answer that can change when its document does not. Then only the tag says
    /// whether a copy is current.
    pub fn without_time(self) -> Self {
        Self {
            counts_by_time: false,
            ..self
        }
    }

    /// A new title gives the file another name, and a client that keeps the
    /// file has the old one.
    fn named(self, disposition: &HeaderValue) -> Self {
        let mut hasher = DefaultHasher::new();
        hasher.write(disposition.as_bytes());
        let tag = self.tag.trim_end_matches('"');
        Self {
            tag: format!("{tag}-{:x}\"", hasher.finish()),
            ..self
        }
    }

    fn write(&self, headers: &mut HeaderMap) {
        headers.insert(ETAG, ascii(&self.tag));
        let modified = httpdate::fmt_http_date(self.modified);
        headers.insert(LAST_MODIFIED, ascii(&modified));
        // The browser keeps the file and asks each time.
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    }

    pub(super) fn are_current(&self, headers: &HeaderMap) -> bool {
        let mut tags = headers.get_all(IF_NONE_MATCH).iter().peekable();
        if tags.peek().is_some() {
            return tags
                .filter_map(|tags| tags.to_str().ok())
                .flat_map(|tags| tags.split(','))
                .map(str::trim)
                .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == self.tag);
        }
        if !self.counts_by_time {
            return false;
        }
        let since = text(headers, &IF_MODIFIED_SINCE);
        let since = since.and_then(|since| httpdate::parse_http_date(since).ok());
        // The header has no parts of a second.
        since.is_some_and(|since| seconds(self.modified) <= seconds(since))
    }
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// A client continues a file only if it is still the same one. A time does not
/// prove that, so then the client gets the whole file.
fn may_continue(headers: &HeaderMap, validators: Option<&Validators>) -> bool {
    match headers.get(IF_RANGE) {
        None => true,
        Some(tag) => validators.is_some_and(|validators| tag == validators.tag.as_str()),
    }
}

/// The part begins behind the end of the file.
#[derive(Debug, PartialEq, Eq)]
struct Outside;

/// Reads a header such as `bytes=0-99`. A client that asks for several parts,
/// or in a way that nobody knows, gets the whole file.
fn parse_range(header: &str, size: u64) -> Option<Result<Range<u64>, Outside>> {
    let (unit, range) = header.split_once('=')?;
    let (start, end) = range.trim().split_once('-')?;
    let number = |text: &str| match text.bytes().all(|digit| digit.is_ascii_digit()) {
        // Too many digits are more than the size of any file.
        true if !text.is_empty() => Some(text.parse().unwrap_or(u64::MAX)),
        _ => None,
    };
    if !unit.trim().eq_ignore_ascii_case("bytes") {
        return None;
    }
    let range = match (start, end) {
        ("", last) => size.saturating_sub(number(last)?)..size,
        (start, "") => number(start)?..size,
        (start, end) => {
            let (start, end) = (number(start)?, number(end)?);
            if end < start {
                return None;
            }
            start..end.saturating_add(1).min(size)
        }
    };
    Some(match range.is_empty() {
        true => Err(Outside),
        false => Ok(range),
    })
}

fn outside(size: u64) -> Response {
    let range = [(CONTENT_RANGE, format!("bytes */{size}"))];
    let detail = Text::FilePartOutside { bytes: size };
    let answer = Failure::Refused(StatusCode::RANGE_NOT_SATISFIABLE, detail);
    (range, answer).into_response()
}

/// The type for the browser. A page of the interface could load a stored file
/// as its own script or style, so these files are only text.
fn content_type(media_type: &str) -> HeaderValue {
    let essence = media_type.split(';').next().unwrap_or_default();
    let essence = essence.trim().to_ascii_lowercase();
    let is_code = ["javascript", "ecmascript", "jscript", "livescript"];
    let is_code = is_code.iter().any(|name| essence.contains(name)) || essence == "text/css";
    let essence = if is_code { "text/plain" } else { &*essence };
    let is_token = |part: &str| {
        let is_allowed = |c: char| c.is_ascii_alphanumeric() || "!#$&^_.+-".contains(c);
        !part.is_empty() && part.chars().all(is_allowed)
    };
    let is_type = |(kind, name): (&str, &str)| is_token(kind) && is_token(name);
    if !essence.split_once('/').is_some_and(is_type) {
        return HeaderValue::from_static("application/octet-stream");
    }
    match essence.starts_with("text/") {
        true => ascii(&format!("{essence}; charset=utf-8")),
        false => ascii(essence),
    }
}

/// What a browser does with the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Use {
    Save,
    Show,
}

/// The header with the name of the file in two forms. An old client reads only
/// the first one, which is ASCII.
pub(crate) fn disposition(usage: Use, name: &str) -> HeaderValue {
    let usage = match usage {
        Use::Save => "attachment",
        Use::Show => "inline",
    };
    // `ü` becomes `u` and a mark, and the mark goes away.
    let simple: String = name
        .nfkd()
        .filter(|c| c.is_ascii() && !c.is_ascii_control())
        .map(|c| {
            if r#",\"#.contains(c) || c == '"' {
                '_'
            } else {
                c
            }
        })
        .collect();
    let exact = name.split('/').map(encoded).collect::<Vec<_>>().join("/");
    ascii(&format!(
        "{usage}; filename=\"{simple}\"; filename*=utf-8''{exact}"
    ))
}

/// The encoding of forms with the differences that addresses and RFC 8187 need.
pub(crate) fn encoded(text: &str) -> String {
    let form: String = byte_serialize(text.as_bytes()).collect();
    form.replace('+', "%20")
        .replace('*', "%2A")
        .replace("%7E", "~")
}

fn text<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

/// The callers build these texts from ASCII only.
fn ascii(text: &str) -> HeaderValue {
    HeaderValue::from_str(text).unwrap_or(HeaderValue::from_static(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_a_simple_and_an_exact_form() {
        for (name, simple, exact) in [
            ("a b.pdf", "a b.pdf", "a%20b.pdf"),
            (
                "Zähler & Co.pdf",
                "Zahler & Co.pdf",
                "Z%C3%A4hler%20%26%20Co.pdf",
            ),
            ("a,b\"c\\d;e.txt", "a_b_c_d;e.txt", "a%2Cb%22c%5Cd%3Be.txt"),
            (
                "ß 日本 €5 ~*'().pdf",
                "  5 ~*'().pdf",
                "%C3%9F%20%E6%97%A5%E6%9C%AC%20%E2%82%AC5%20~%2A%27%28%29.pdf",
            ),
            ("2018/Rent.pdf", "2018/Rent.pdf", "2018/Rent.pdf"),
            (
                "line\r\nX-A: b\u{1}",
                "lineX-A: b",
                "line%0D%0AX-A%3A%20b%01",
            ),
        ] {
            let expected = format!("inline; filename=\"{simple}\"; filename*=utf-8''{exact}");
            assert_eq!(disposition(Use::Show, name), expected);
        }
        let saved = disposition(Use::Save, "a");
        assert_eq!(saved, "attachment; filename=\"a\"; filename*=utf-8''a");
    }

    #[test]
    fn a_stored_script_or_style_is_only_text() {
        let text = "text/plain; charset=utf-8";
        for (stored, sent) in [
            ("application/pdf", "application/pdf"),
            ("Image/PNG", "image/png"),
            ("text/csv", "text/csv; charset=utf-8"),
            ("text/html; charset=latin1", "text/html; charset=utf-8"),
            ("image/svg+xml", "image/svg+xml"),
            ("text/javascript", text),
            ("application/x-JavaScript", text),
            ("application/ecmascript", text),
            ("text/css", text),
            ("", "application/octet-stream"),
            ("pdf", "application/octet-stream"),
            ("a/b\r\nx: y", "application/octet-stream"),
            ("a/b/c", "application/octet-stream"),
        ] {
            assert_eq!(content_type(stored), sent, "{stored}");
        }
    }

    #[test]
    fn a_client_asks_for_one_part() {
        for (header, expected) in [
            ("bytes=0-7", Some(Ok(0..8))),
            ("bytes=8-", Some(Ok(8..10))),
            ("bytes=9-9", Some(Ok(9..10))),
            ("bytes=5-99999999999999999999999", Some(Ok(5..10))),
            ("bytes=-3", Some(Ok(7..10))),
            ("bytes=-30", Some(Ok(0..10))),
            ("Bytes = 1-2", Some(Ok(1..3))),
            ("bytes=10-", Some(Err(Outside))),
            ("bytes=-0", Some(Err(Outside))),
            ("bytes=99999999999999999999999-", Some(Err(Outside))),
            ("bytes=0-1,3-4", None),
            ("bytes=5-2", None),
            ("bytes=-", None),
            ("bytes=a-b", None),
            ("bytes=+1-2", None),
            ("lines=1-2", None),
            ("bytes", None),
        ] {
            assert_eq!(parse_range(header, 10), expected, "{header}");
        }
        assert_eq!(parse_range("bytes=0-", 0), Some(Err(Outside)));
    }
}
