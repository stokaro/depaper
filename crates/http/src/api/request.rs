//! What a handler of the API gets.

use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::Arc;

use axum::body::Body as Content;
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method};
use depaper_core::Actor;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Map, Value};

use super::fields::{Description, Fields, time};
use super::file::{FileAnswer, StoredFile, Validators};
use super::values::{SmallFile, Values, require_json};
use super::{Failure, Version};
use crate::State;
use crate::address::Visit;
use crate::connections::Connection;
use crate::texts::{self, Language, Text};

/// A request to a path of the API.
pub struct ApiRequest {
    pub(crate) state: Arc<State>,
    pub version: Version,
    pub query: Query,
    pub(crate) visit: Visit,
    /// Whether the request has a right credential.
    pub(super) is_signed_in: bool,
    pub(super) parts: Parts,
    /// The texts in the place of `{name}` in the path.
    pub(super) path: HashMap<String, String>,
}

/// A request of a user. The actor already has the permission that the endpoint
/// asks for. The rules for single objects follow in `depaper-core`.
pub struct Call {
    pub actor: Actor,
    pub request: ApiRequest,
}

impl Call {
    /// Whether the answer shows a new object.
    pub fn is_creation(&self) -> bool {
        self.request.parts.method == Method::POST
    }

    /// Whether the client sends a change of an object.
    pub fn is_change(&self) -> bool {
        matches!(self.request.parts.method, Method::PUT | Method::PATCH)
    }

    pub(crate) fn headers(&self) -> &HeaderMap {
        &self.request.parts.headers
    }

    /// The language for texts inside of an answer that has other data.
    pub(crate) fn language(&self) -> &'static Language {
        texts::language(&self.request.state.cookies, self.headers())
    }

    /// A point in time, given in microseconds since 1970, with the offset of
    /// the time zone of the server.
    pub fn local_time(&self, time: i64) -> String {
        let zone = &self.request.state.settings.time_zone;
        local_time(time, zone)
    }

    /// The same point in time in UTC. A few fields have it.
    pub fn utc_time(&self, time: i64) -> String {
        local_time(time, &TimeZone::UTC)
    }
}

pub(crate) fn local_time(time: i64, zone: &TimeZone) -> String {
    // The library ends one day before the year 10000. An old database can have a
    // later time, for example for a token that never expires.
    let nearest = if time < 0 {
        Timestamp::MIN
    } else {
        Timestamp::MAX
    };
    let time = Timestamp::from_microsecond(time).unwrap_or(nearest);
    let offset = zone.to_offset(time);
    // Clients read six digits, or none for a full second.
    let digits = if time.subsec_nanosecond() == 0 { 0 } else { 6 };
    match offset.is_zero() {
        true => format!("{time:.digits$}"),
        false => format!("{:.digits$}", time.display_with_offset(offset)),
    }
}

impl ApiRequest {
    /// A point in time in a parameter, in microseconds since 1970.
    pub fn time(&self, name: &str) -> Result<Option<i64>, Failure> {
        let Some(text) = self.query.get(name).filter(|text| !text.is_empty()) else {
            return Ok(None);
        };
        match time(text.trim(), &self.state.settings.time_zone) {
            Some(time) => Ok(Some(time)),
            None => Err(Failure::invalid(name, Text::NoTime)),
        }
    }

    /// The number in the place of `{id}`.
    pub fn id(&self) -> Result<i64, Failure> {
        self.number("id")
    }

    /// The number in the place of a name in the path. A text there means a
    /// missing object.
    pub fn number(&self, name: &str) -> Result<i64, Failure> {
        let number = self.part(name).and_then(digits);
        number.ok_or_else(Failure::not_found)
    }

    /// The text in the place of a name in the path. It can have any characters.
    pub fn part(&self, name: &str) -> Option<&str> {
        self.path.get(name).map(String::as_str)
    }

    /// The connection of the client. Only a test has a request without one.
    pub(super) fn connection(&self) -> Option<Arc<Connection>> {
        self.parts.extensions.get().cloned()
    }

    /// Answers with a file, or with the part that the client asks for.
    pub fn send(&self, file: StoredFile) -> FileAnswer {
        file.answer(&self.parts.method, &self.parts.headers)
    }

    /// Whether the client has a copy that is still right.
    pub fn has_current(&self, validators: &Validators) -> bool {
        validators.are_current(&self.parts.headers)
    }

    /// The address of this server as the client sees it, with the base path. A
    /// path such as `/api/tags/` can follow.
    pub fn origin(&self) -> Result<String, Failure> {
        match self.visit.origin() {
            Some(origin) => Ok(origin + self.state.base()),
            None => Err(Failure::bad_request(Text::WrongHost)),
        }
    }
}

/// An ID without a sign or spaces.
pub(crate) fn digits(text: &str) -> Option<i64> {
    let is_number = text.bytes().all(|digit| digit.is_ascii_digit());
    is_number.then(|| text.parse().ok()).flatten()
}

/// The parameters behind the question mark, in their order.
#[derive(Clone, Debug, Default)]
pub struct Query(pub(super) Vec<(String, String)>);

impl Query {
    pub fn parse(query: &str) -> Self {
        let pairs = form_urlencoded::parse(query.as_bytes());
        Self(pairs.into_owned().collect())
    }

    /// The value of a parameter. If it is there more than once, the last one
    /// counts.
    pub fn get(&self, name: &str) -> Option<&str> {
        let mut pairs = self.0.iter().rev();
        let (_, value) = pairs.find(|(given, _)| given == name)?;
        Some(value)
    }

    /// All values of a parameter that can be there more than once.
    pub fn all(&self, name: &str) -> impl Iterator<Item = &str> {
        let pairs = self.0.iter().filter(move |(given, _)| given == name);
        pairs.map(|(_, value)| value.as_str())
    }

    /// Whether the client turned something on with `1` or `true`. Capital
    /// letters do not matter, because Python writes `True`.
    pub fn is_on(&self, name: &str) -> bool {
        let value = self.get(name);
        value.is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
    }
}

/// The fields that a client sends to change something.
pub trait Input: Sized + Send + 'static {
    /// The name in the description of the API, for example `DocumentType`.
    fn name() -> String;

    /// Whether a form is refused. A list of objects has no form.
    const IS_JSON_ONLY: bool = false;

    /// Reads the fields, and by that describes them too.
    fn read(fields: &mut Fields<'_>) -> Self;
}

/// The content of a request, not read yet. So a handler can refuse the request
/// before it looks at the content.
pub struct Body<I> {
    pub(super) content: Content,
    pub(super) is_partial: bool,
    input: PhantomData<fn() -> I>,
}

impl<I: Input> Body<I> {
    pub(super) fn new(content: Content, is_partial: bool) -> Self {
        Self {
            content,
            is_partial,
            input: PhantomData,
        }
    }

    pub(super) fn describe() -> Vec<Description> {
        Fields::describe(I::read)
    }

    pub async fn read(self, request: &ApiRequest) -> Result<I, Failure> {
        if I::IS_JSON_ONLY {
            require_json(&request.parts.headers, &self.content)?;
        }
        let values = Values::read(&request.parts.headers, self.content).await?;
        read(&values, self.is_partial, request)
    }

    /// The same, but `change` sees the object of the client first.
    pub async fn read_after(
        self,
        request: &ApiRequest,
        change: impl FnOnce(&mut Map<String, Value>),
    ) -> Result<I, Failure> {
        let mut values = Values::read(&request.parts.headers, self.content).await?;
        values.json_mut().map(change);
        read(&values, self.is_partial, request)
    }

    /// Reads the fields, and the file in the field `name` if a form has one. The
    /// file stays in the memory, so the limit for other contents counts here
    /// too.
    pub async fn read_with_small_file(
        self,
        request: &ApiRequest,
        name: &str,
    ) -> Result<(I, Option<SmallFile>), Failure> {
        let mut values = Values::read(&request.parts.headers, self.content).await?;
        let file = values.take_small_file(name);
        Ok((read(&values, self.is_partial, request)?, file))
    }
}

fn read<I: Input>(values: &Values, is_partial: bool, request: &ApiRequest) -> Result<I, Failure> {
    let zone = &request.state.settings.time_zone;
    let mut fields = Fields::new(values, is_partial, zone, Some(request.version));
    let input = I::read(&mut fields);
    fields.finish(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_has_the_offset_of_the_server() {
        let time = 1_766_444_663_696_896;
        assert_eq!(
            local_time(time, &TimeZone::UTC),
            "2025-12-22T23:04:23.696896Z"
        );
        let zone = TimeZone::fixed(jiff::tz::offset(1));
        assert_eq!(local_time(time, &zone), "2025-12-23T00:04:23.696896+01:00");
        assert_eq!(local_time(0, &zone), "1970-01-01T01:00:00+01:00");
        // 9999-12-31T23:59:59Z
        let late = local_time(253_402_300_799_000_000, &TimeZone::UTC);
        assert_eq!(late, "9999-12-30T22:00:00.999999Z");
        let early = local_time(i64::MIN, &TimeZone::UTC);
        assert!(early.starts_with("-009999-01-02T"), "{early}");
    }
}
