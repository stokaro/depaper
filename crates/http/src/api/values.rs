//! The content of a request: JSON, a form, or a form in several parts.

use std::collections::BTreeMap;

use axum::body::{Body, Bytes, HttpBody};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, StatusCode};
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use serde_json::{Map, Value, json};

use super::Failure;

/// The largest content that describes an object. Files do not come this way.
const LARGEST: usize = 16 * 1024 * 1024;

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
        let content_type = headers.get(CONTENT_TYPE);
        let content_type = content_type.map_or("", |value| value.to_str().unwrap_or_default());
        let essence = content_type.split(';').next().unwrap_or_default().trim();
        let is = |other: &str| essence.eq_ignore_ascii_case(other);
        if !is(JSON) && !is(FORM) && !is(PARTS) {
            let detail = format!("The content type must be {JSON}, {FORM} or {PARTS}.");
            return Err(Failure::Refused(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                detail.into(),
            ));
        }
        let bytes = match Limited::new(body, largest).collect().await {
            Ok(bytes) => bytes.to_bytes(),
            Err(error) if error.is::<LengthLimitError>() => {
                let detail = format!("The content is larger than {largest} bytes.");
                return Err(Failure::Refused(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    detail.into(),
                ));
            }
            Err(_) => return Err(Failure::bad_request("The content is not complete.")),
        };
        if is(JSON) {
            Self::from_json(&bytes)
        } else if is(FORM) {
            let pairs = form_urlencoded::parse(&bytes);
            Ok(Self::from_form(pairs.map(|(name, value)| {
                (name.into_owned(), value.into_owned())
            })))
        } else {
            let pairs = parts(content_type, bytes).await;
            pairs.map(Self::from_form).map_err(|_| {
                Failure::bad_request("The content is not a correct form in several parts.")
            })
        }
    }

    fn from_json(bytes: &[u8]) -> Result<Self, Failure> {
        if bytes.is_empty() {
            return Ok(Self::default());
        }
        match serde_json::from_slice(bytes) {
            Ok(Value::Object(fields)) => Ok(Self::from(fields)),
            Ok(_) => Err(Failure::Invalid(Map::from_iter([(
                "non_field_errors".into(),
                json!(["The content must be an object with fields."]),
            )]))),
            Err(error) => Err(Failure::bad_request(format!(
                "The content is not correct JSON: line {}, column {}.",
                error.line(),
                error.column()
            ))),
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
            file: None,
        }
    }

    pub fn add_file(&mut self, name: &'static str) {
        self.file = Some(name);
    }

    pub fn has_file(&self, name: &str) -> bool {
        self.file == Some(name)
    }

    pub fn is_form(&self) -> bool {
        self.repeated.is_some()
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
            repeated: None,
            file: None,
        }
    }
}

/// The parts that are texts. A part with a file name is ignored.
async fn parts(content_type: &str, bytes: Bytes) -> Result<Vec<(String, String)>, multer::Error> {
    let boundary = multer::parse_boundary(content_type)?;
    let content = Full::new(bytes).into_data_stream();
    let mut parts = multer::Multipart::new(content, boundary);
    let mut pairs = Vec::new();
    while let Some(part) = parts.next_field().await? {
        if let (Some(name), None) = (part.name().map(str::to_owned), part.file_name()) {
            pairs.push((name, part.text().await?));
        }
    }
    Ok(pairs)
}
