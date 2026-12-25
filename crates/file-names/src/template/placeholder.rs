//! The text for a correspondent, an owner or another value that a document does
//! not have. It is `-none-`, but false in a condition, and equal to `none`.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use minijinja::Value;
use minijinja::value::{Enumerator, Object, ObjectRepr};

pub(crate) const PLACEHOLDER: &str = "-none-";

/// Stands in a text of the user that has the placeholder inside, so that the
/// two are not the same. No text has this character, Unicode keeps it free for
/// the inside of programs. Such a title has one character more for a template,
/// which only matters if the template counts them.
pub(super) const MARK: char = '\u{fdd0}';

#[derive(Debug)]
pub(super) struct Missing;

impl Object for Missing {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::NonEnumerable
    }

    fn is_true(self: &Arc<Self>) -> bool {
        false
    }

    fn render(self: &Arc<Self>, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(PLACEHOLDER)
    }
}

/// The value of an `if` without `else` when the condition is false.
#[derive(Debug)]
pub(super) struct Nothing;

impl Object for Nothing {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::NonEnumerable
    }

    fn is_true(self: &Arc<Self>) -> bool {
        false
    }

    fn render(self: &Arc<Self>, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        Ok(())
    }
}

pub(super) fn is_nothing(value: &Value) -> bool {
    value.downcast_object_ref::<Nothing>().is_some()
}

pub(super) fn is_missing(value: &Value) -> bool {
    value.downcast_object_ref::<Missing>().is_some()
}

/// The result of something that leaves the text as it is. A missing value stays
/// missing then: it is still false in a condition.
pub(super) fn kept(value: &Value, result: Value) -> Value {
    match is_missing(value) && result.as_str() == Some(PLACEHOLDER) {
        true => value.clone(),
        false => result,
    }
}

/// A text of the user, which is never a placeholder.
pub(crate) fn of_user(text: &str) -> Cow<'_, str> {
    match text.contains(PLACEHOLDER) {
        true => Cow::Owned(text.replace(PLACEHOLDER, &format!("-{MARK}none-"))),
        false => Cow::Borrowed(text),
    }
}

/// Takes the marks out of a finished text.
pub(crate) fn without_marks(text: &str) -> Cow<'_, str> {
    match text.contains(MARK) {
        true => Cow::Owned(text.replace(MARK, "")),
        false => Cow::Borrowed(text),
    }
}
