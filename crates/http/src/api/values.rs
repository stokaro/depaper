//! The content of a request: JSON, a form, or a form in several parts.

use std::collections::BTreeMap;
use std::time::Duration;

use axum::body::{Body, Bytes, HttpBody};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, StatusCode};
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use serde_json::{Map, Value};
use tokio::time::{Instant, timeout_at};

use super::Failure;
use super::file_name::file_name;
use crate::texts::Text;

/// The largest content that describes an object. Files do not come this way.
const LARGEST: usize = 16 * 1024 * 1024;

/// How long a client can send nothing, and how long it has for a small content.
const SILENCE: Duration = Duration::from_secs(30);

/// So many bytes give a client one more second. So a line with 33 kbit in a
/// second is enough for any size, and nobody holds a connection for long with a
/// few bytes.
const SLOWEST: usize = 4096;

pub(super) const FORM: &str = "application/x-www-form-urlencoded";
pub(super) const PARTS: &str = "multipart/form-data";
pub(super) const JSON: &str = "application/json";

/// The fields of a request, as a client sent them.
#[derive(Debug, Default)]
pub(crate) struct Values {
    fields: Map<String, Value>,
    /// A form repeats a field to send a list.
    repeated: Option<BTreeMap<String, Vec<Value>>>,
    /// The field with the file. The file itself is on the disk.
    file: Option<&'static str>,
    /// The files that a form had with it, by the names of their fields. It is
    /// nothing if nobody has chosen a file.
    small_files: BTreeMap<String, Option<SmallFile>>,
}

/// A file in the memory, for a field that takes only small ones.
#[derive(Debug)]
pub(crate) struct SmallFile {
    /// The name that the client gave it.
    pub name: String,
    pub content: Bytes,
}

fn content_type(headers: &HeaderMap) -> &str {
    let content_type = headers.get(CONTENT_TYPE);
    content_type.map_or("", |value| value.to_str().unwrap_or_default())
}

/// The media type without its parameters.
fn essence(content_type: &str) -> &str {
    content_type.split(';').next().unwrap_or_default().trim()
}

/// Refuses a form.
pub(super) fn require_json(headers: &HeaderMap, body: &Body) -> Result<(), Failure> {
    // Without any content, the type does not matter.
    if body.is_end_stream() || essence(content_type(headers)).eq_ignore_ascii_case(JSON) {
        return Ok(());
    }
    let detail = Text::ContentTypeOnly { expected: JSON };
    Err(Failure::Refused(StatusCode::UNSUPPORTED_MEDIA_TYPE, detail))
}

pub(super) fn is_form(headers: &HeaderMap) -> bool {
    essence(content_type(headers)).eq_ignore_ascii_case(FORM)
}

/// One field of a form, and the content for whoever reads all of it.
pub(super) async fn form_field(body: Body, name: &str) -> Result<(Option<String>, Body), Failure> {
    let bytes = collect(body, LARGEST).await?;
    let mut pairs = form_urlencoded::parse(&bytes);
    let value = pairs.find_map(|(found, value)| (found == name).then(|| value.into_owned()));
    Ok((value, bytes.into()))
}

/// The whole content, if it arrives in time.
async fn collect(body: Body, largest: usize) -> Result<Bytes, Failure> {
    let start = Instant::now();
    let mut body = Limited::new(body, largest);
    let mut bytes = Vec::new();
    loop {
        let more = Duration::from_secs((bytes.len() / SLOWEST) as u64);
        let end = (start + SILENCE + more).min(Instant::now() + SILENCE);
        match timeout_at(end, body.frame()).await {
            Ok(Some(Ok(frame))) => {
                if let Ok(data) = frame.into_data() {
                    bytes.extend_from_slice(&data);
                }
            }
            Ok(None) => return Ok(bytes.into()),
            Ok(Some(Err(error))) if error.is::<LengthLimitError>() => {
                let detail = Text::ContentTooLarge { bytes: largest };
                return Err(Failure::Refused(StatusCode::PAYLOAD_TOO_LARGE, detail));
            }
            Ok(Some(Err(_))) => return Err(Failure::bad_request(Text::ContentIncomplete)),
            Err(_) => {
                let detail = Text::ContentStopped;
                return Err(Failure::Refused(StatusCode::REQUEST_TIMEOUT, detail));
            }
        }
    }
}

impl Values {
    pub async fn read(headers: &HeaderMap, body: Body) -> Result<Self, Failure> {
        Self::read_up_to(LARGEST, headers, body).await
    }

    /// Refuses a content with more bytes than `largest`.
    pub async fn read_up_to(
        largest: usize,
        headers: &HeaderMap,
        body: Body,
    ) -> Result<Self, Failure> {
        // Without any content, the type does not matter.
        if body.is_end_stream() {
            return Ok(Self::default());
        }
        let content_type = content_type(headers);
        let essence = essence(content_type);
        let is = |other: &str| essence.eq_ignore_ascii_case(other);
        if !is(JSON) && !is(FORM) && !is(PARTS) {
            let detail = Text::ContentTypes {
                json: JSON,
                form: FORM,
                parts: PARTS,
            };
            return Err(Failure::Refused(StatusCode::UNSUPPORTED_MEDIA_TYPE, detail));
        }
        let bytes = collect(body, largest).await?;
        if is(JSON) {
            Self::from_json(&bytes)
        } else if is(FORM) {
            let pairs = form_urlencoded::parse(&bytes);
            Ok(Self::from_form(pairs.map(|(name, value)| {
                (name.into_owned(), value.into_owned())
            })))
        } else {
            let (pairs, small_files) = parts(content_type, bytes).await?;
            Ok(Self {
                small_files,
                ..Self::from_form(pairs)
            })
        }
    }

    fn from_json(bytes: &[u8]) -> Result<Self, Failure> {
        if bytes.is_empty() {
            return Ok(Self::default());
        }
        match serde_json::from_slice(bytes) {
            Ok(Value::Object(fields)) => Ok(Self::from(fields)),
            Ok(_) => Err(Failure::invalid("non_field_errors", Text::ContentNoObject)),
            Err(error) => Err(Failure::bad_request(Text::ContentNoJson {
                line: error.line(),
                column: error.column(),
            })),
        }
    }

    pub fn from_form(pairs: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut repeated: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for (name, value) in pairs {
            repeated.entry(name).or_default().push(value.into());
        }
        let last = |(name, values): (&String, &Vec<Value>)| {
            let value = values.last().cloned();
            (name.clone(), value.unwrap_or_default())
        };
        Self {
            fields: repeated.iter().map(last).collect(),
            repeated: Some(repeated),
            ..Self::default()
        }
    }

    pub fn add_file(&mut self, name: &'static str) {
        self.file = Some(name);
    }

    pub fn has_file(&self, name: &str) -> bool {
        self.file == Some(name)
    }

    pub fn take_small_file(&mut self, name: &str) -> Option<SmallFile> {
        self.small_files.remove(name).flatten()
    }

    /// The fields that came as a file, also without a chosen one.
    pub fn small_file_names(&self) -> impl Iterator<Item = &String> {
        self.small_files.keys()
    }

    pub fn is_form(&self) -> bool {
        self.repeated.is_some()
    }

    /// The fields of a JSON object. A form has only texts, so nobody can compare them.
    pub fn json_mut(&mut self) -> Option<&mut Map<String, Value>> {
        let is_json = !self.is_form();
        is_json.then_some(&mut self.fields)
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.fields.get(name)
    }

    /// The value of a field that has a list.
    pub fn list(&self, name: &str) -> Option<Value> {
        match &self.repeated {
            Some(repeated) => repeated.get(name).cloned().map(Value::Array),
            None => self.fields.get(name).cloned(),
        }
    }

    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.fields.keys()
    }
}

impl From<Map<String, Value>> for Values {
    fn from(fields: Map<String, Value>) -> Self {
        Self {
            fields,
            ..Self::default()
        }
    }
}

type Parts = (Vec<(String, String)>, BTreeMap<String, Option<SmallFile>>);

/// The parts that are texts, and the ones that are files.
async fn parts(content_type: &str, bytes: Bytes) -> Result<Parts, Failure> {
    let incorrect = |_| Failure::bad_request(Text::ContentNoForm);
    let boundary = multer::parse_boundary(content_type).map_err(incorrect)?;
    let content = Full::new(bytes).into_data_stream();
    let mut parts = multer::Multipart::new(content, boundary);
    let (mut pairs, mut files) = (Vec::new(), BTreeMap::new());
    while let Some(part) = parts.next_field().await.map_err(incorrect)? {
        // Without a name, it is a field that nobody knows.
        let field = part.name().unwrap_or_default().to_owned();
        match file_name(&part)? {
            None => pairs.push((field, part.text().await.map_err(incorrect)?)),
            Some(name) => {
                let content = part.bytes().await.map_err(incorrect)?;
                // A browser sends this if nobody has chosen a file.
                if name.is_empty() && content.is_empty() {
                    files.entry(field).or_default();
                } else {
                    files.insert(field, Some(SmallFile { name, content }));
                }
            }
        }
    }
    Ok((pairs, files))
}

#[cfg(test)]
mod tests {
    use axum::Error;
    use futures_util::stream::unfold;
    use tokio::time::sleep;

    use super::*;

    /// How many seconds the server reads a content of 100 pieces, and the size
    /// or the status of the refusal.
    async fn read(piece: usize, pause: u64) -> (u64, Result<usize, StatusCode>) {
        let pieces = unfold(0, move |number| async move {
            if number == 100 {
                return None;
            }
            sleep(Duration::from_secs(pause)).await;
            Some((Ok::<_, Error>(vec![b'a'; piece]), number + 1))
        });
        let start = Instant::now();
        let result = collect(Body::from_stream(pieces), LARGEST).await;
        let result = result.map(|bytes| bytes.len()).map_err(|failure| {
            let Failure::Refused(status, _) = failure else {
                panic!("the content is not refused");
            };
            status
        });
        (start.elapsed().as_secs(), result)
    }

    #[tokio::test(start_paused = true)]
    async fn a_large_content_has_more_time_than_a_few_bytes() {
        let late = Err(StatusCode::REQUEST_TIMEOUT);
        // The sign-in form with single bytes, and a client that is gone.
        assert_eq!(read(1, 5).await, (30, late));
        assert_eq!(read(10_000, 31).await, (30, late));
        // A megabyte over a slow line.
        assert_eq!(read(10_000, 2).await, (200, Ok(1_000_000)));
        // Half as fast as necessary.
        let (seconds, result) = read(10_000, 5).await;
        assert_eq!(result, late);
        assert!((50..70).contains(&seconds), "{seconds}");
    }
}
