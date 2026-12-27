//! The language of the templates: Jinja2 with the values and methods of Python.
//!
//! A template comes from a user, and one user must not stop the server for the
//! others. So a template runs in a process of its own, see
//! [`Runner`](crate::Runner), and it has a number of steps, see [`budget`].
//! Nothing here reads a file, a setting or a record: a template sees only the
//! values that it gets.

mod args;
mod budget;
pub(crate) mod characters;
mod date;
mod engine;
mod filters;
mod format;
mod globals;
mod groups;
mod iso;
mod lists;
mod localize;
mod methods;
mod names;
mod number;
mod operators;
mod percent;
pub(crate) mod placeholder;
mod record;
mod strftime;
mod tests;
mod text;

use std::fmt;

use minijinja::value::{Rest, ValueKind, ValueOrKwargs};
use minijinja::{Error, ErrorKind, State, Value};
use serde::{Deserialize, Serialize};

pub use localize::{DateWords, date_words};

pub(crate) use date::{Date, month_name};
pub(crate) use lists::{List, Map};
pub(crate) use record::Record;

/// The longest template, in bytes.
pub(crate) const SOURCE: usize = 16 * 1024;

/// Why a template gave no text.
#[derive(Debug, thiserror::Error, Serialize, Deserialize)]
#[error("{reason}")]
pub struct Failure {
    reason: String,
    is_too_much: bool,
}

impl Failure {
    pub(crate) fn new(reason: impl fmt::Display) -> Self {
        Self {
            // The log writes another sign for a backtick.
            reason: reason.to_string().replace('`', "'"),
            is_too_much: false,
        }
    }

    /// The template has used up its steps, or its process a limit of the system.
    pub(crate) fn too_much(reason: impl fmt::Display) -> Self {
        let reason = format!("the template needs too much time or memory{reason}");
        Self {
            is_too_much: true,
            ..Self::new(reason)
        }
    }

    /// Whether the template is perhaps without a mistake, but too expensive.
    #[must_use]
    pub fn is_too_much(&self) -> bool {
        self.is_too_much
    }

    pub(crate) fn too_long() -> Self {
        Self::new("the template is too long")
    }
}

/// The text that the template gives.
pub(crate) fn evaluate(source: &str, values: Value) -> Result<String, Failure> {
    explained(source, || engine::run(source, values))
}

/// Checks the syntax of a template.
pub(crate) fn check(source: &str) -> Result<(), Failure> {
    explained(source, || engine::parse(source))
}

/// Checks the syntax, and whether each variable, filter and test has a name that somebody
/// knows. A template can still fail for one document, for example if it asks for a custom
/// field that this document does not have.
pub(crate) fn check_names(source: &str, variables: &[&str]) -> Result<(), Failure> {
    let is_variable = |name: &str| variables.contains(&name);
    let unknown = explained(source, || engine::unknown_name(source, is_variable))?;
    match unknown {
        Some(name) => Err(Failure::new(format_args!("`{name}` is unknown"))),
        None => Ok(()),
    }
}

/// The length is checked here, because the engine has a part that calls itself
/// for each part of the source.
fn explained<T>(source: &str, work: impl FnOnce() -> Result<T, Error>) -> Result<T, Failure> {
    if source.len() > SOURCE {
        return Err(Failure::too_long());
    }
    work().map_err(|error| reason(source, &error))
}

fn reason(source: &str, error: &Error) -> Failure {
    let place = error.line().map(|line| match error.range() {
        // Templates have one line in most cases, and then its number says
        // nothing.
        _ if line > 1 => format!(" in line {line}"),
        Some(range) => format!(" at character {}", range.start + 1),
        None => String::new(),
    });
    let place = place.unwrap_or_default();
    if error.kind() == ErrorKind::OutOfFuel {
        return Failure::too_much(place);
    }
    let unknown = error.detail().and_then(|detail| {
        let (before, _) = detail.split_once("` is undefined")?;
        let (_, name) = before.rsplit_once('`')?;
        Some(format!("`{name}` is unknown"))
    });
    let reason = match (error.kind(), error.detail()) {
        (_, Some(_)) if unknown.is_some() => unknown.unwrap_or_default(),
        (ErrorKind::UndefinedError, _) => {
            let part = error.range().and_then(|range| source.get(range));
            format!("`{}` is unknown", part.unwrap_or(source))
        }
        (_, Some(detail)) => detail.to_owned(),
        (kind, None) => kind.to_string(),
    };
    Failure::new(reason + &place)
}

/// An error with this text for the user.
fn failed(reason: impl Into<std::borrow::Cow<'static, str>>) -> Error {
    Error::new(ErrorKind::InvalidOperation, reason)
}

/// A text that a user wrote, for the use in a template.
pub(crate) fn text_of_user(text: &str) -> Value {
    placeholder::of_user(text).into()
}

/// The value for something that a document does not have.
pub(crate) fn missing() -> Value {
    Value::from_object(placeholder::Missing)
}

/// What a value is, for the reason of a failure.
fn kind(value: &Value) -> &'static str {
    match value.kind() {
        _ if text::plain(value).is_some() => "text",
        _ if date::of(value).is_some() => "date",
        _ if record::of(value).is_some() => "record",
        ValueKind::Undefined => "unknown value",
        ValueKind::None => "none",
        ValueKind::Bool => "true or false",
        ValueKind::Number => "number",
        ValueKind::Bytes => "bytes",
        ValueKind::Seq | ValueKind::Iterable => "list",
        ValueKind::Map => "map",
        _ => "function",
    }
}

/// A filter, a test, an operator or a global function.
type Function = fn(&mut State, &[Value]) -> Result<Value, Error>;

/// Gives the library a function that gets all arguments as they are. The
/// template pays here for each call.
fn plain(
    function: Function,
) -> impl Fn(&mut State, Rest<ValueOrKwargs>) -> Result<Value, Error> + Send + Sync + 'static {
    move |state, given| {
        let given = given.into_values();
        budget::pay(state, given.iter().map(budget::size).sum())?;
        let result = function(state, &given)?;
        budget::pay(state, budget::size(&result))?;
        Ok(result)
    }
}
