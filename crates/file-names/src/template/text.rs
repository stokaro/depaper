//! Turns values into text, as Python does it.

use std::borrow::Cow;
use std::fmt::Write as _;

use minijinja::value::ValueKind;
use minijinja::{Error, ErrorKind, Output, State, Value};
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

use super::budget::{self, Walk};
use super::date;
use super::placeholder::{self, PLACEHOLDER};
use super::{failed, number};

/// Writes the value of `{{ }}` into the result.
pub(super) fn write(output: &mut Output, state: &mut State, value: &Value) -> Result<(), Error> {
    let text = of(value)?;
    budget::pay(state, text.len())?;
    output.write_str(&text)?;
    Ok(())
}

/// The text of a value that is one already.
pub(super) fn plain(value: &Value) -> Option<&str> {
    match value.as_str() {
        None if placeholder::is_missing(value) => Some(PLACEHOLDER),
        None if placeholder::is_nothing(value) => Some(""),
        // The library reads bytes as a text too, and Python does not.
        Some(_) if value.kind() == ValueKind::Bytes => None,
        text => text,
    }
}

/// `str(value)`
pub(super) fn of(value: &Value) -> Result<Cow<'_, str>, Error> {
    if let Some(text) = plain(value) {
        return Ok(Cow::Borrowed(text));
    }
    defined(value)?;
    if let Some(record) = super::record::of(value) {
        return Ok(Cow::Borrowed(&record.name));
    }
    match date::of(value) {
        Some(date) => Ok(Cow::Owned(date.to_string())),
        None => shown(value).map(Cow::Owned),
    }
}

/// `repr(value)`
pub(super) fn shown(value: &Value) -> Result<String, Error> {
    defined(value)?;
    let mut text = String::new();
    show(&mut text, &mut Walk::default(), value)?;
    Ok(text)
}

pub(super) fn defined(value: &Value) -> Result<(), Error> {
    if !value.is_undefined() {
        return Ok(());
    }
    // Only the library can say which variable it was, and it does so in the
    // errors of its own conversions.
    match i64::try_from(value.clone()) {
        Err(error) => Err(error),
        Ok(_) => Err(Error::from(ErrorKind::UndefinedError)),
    }
}

/// Repeats a character. A template can ask for any width, so the size is
/// checked first.
pub(super) fn fill(text: &mut String, character: char, count: usize) -> Result<(), Error> {
    budget::check(count.saturating_mul(character.len_utf8()))?;
    text.extend(std::iter::repeat_n(character, count));
    Ok(())
}

/// Writes `repr(value)`.
fn show(output: &mut String, walk: &mut Walk, value: &Value) -> Result<(), Error> {
    if value.is_undefined() {
        output.push_str("Undefined");
    } else if value.is_none() {
        output.push_str("None");
    } else if let Some(text) = plain(value) {
        show_text(output, text);
    } else if let Some(date) = date::of(value) {
        output.push_str(&date.shown());
    } else if let Some(record) = super::record::of(value) {
        output.push_str(&record.shown());
    } else if let Some(week) = date::week_text(value) {
        output.push_str(&week);
    } else {
        match value.kind() {
            ValueKind::Bool | ValueKind::Number => output.push_str(&number::text(value)?),
            ValueKind::Bytes => show_bytes(output, value.as_bytes().unwrap_or_default()),
            ValueKind::Map => return show_map(output, walk, value),
            ValueKind::Seq | ValueKind::Iterable => return show_list(output, walk, value),
            _ => return Err(failed("a function has no text")),
        }
    }
    Ok(())
}

fn show_list(output: &mut String, walk: &mut Walk, value: &Value) -> Result<(), Error> {
    walk.enter()?;
    let is_tuple = value.is_tuple() || super::groups::is_group(value);
    output.push(if is_tuple { '(' } else { '[' });
    let mut count = 0;
    for item in value.try_iter()? {
        if count > 0 {
            output.push_str(", ");
        }
        show(output, walk, &item)?;
        count += 1;
    }
    output.push_str(match (is_tuple, count) {
        (true, 1) => ",)",
        (true, _) => ")",
        _ => "]",
    });
    walk.leave();
    Ok(())
}

fn show_map(output: &mut String, walk: &mut Walk, value: &Value) -> Result<(), Error> {
    walk.enter()?;
    output.push('{');
    for (number, key) in value.try_iter()?.enumerate() {
        if number > 0 {
            output.push_str(", ");
        }
        show(output, walk, &key)?;
        output.push_str(": ");
        show(output, walk, &value.get_item(&key)?)?;
    }
    output.push('}');
    walk.leave();
    Ok(())
}

fn show_text(output: &mut String, text: &str) {
    let quote = match text.contains('\'') && !text.contains('"') {
        true => '"',
        false => '\'',
    };
    output.push(quote);
    for character in text.chars() {
        match character {
            placeholder::MARK => {}
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            _ if character == quote => output.extend(['\\', quote]),
            _ if is_printable(character) => output.push(character),
            _ => escape(character, output),
        }
    }
    output.push(quote);
}

fn show_bytes(output: &mut String, bytes: &[u8]) {
    output.push_str("b'");
    for byte in bytes {
        match byte {
            b'\'' | b'\\' => output.extend(['\\', char::from(*byte)]),
            b'\n' => output.push_str("\\n"),
            b'\r' => output.push_str("\\r"),
            b'\t' => output.push_str("\\t"),
            b' '..=b'~' => output.push(char::from(*byte)),
            _ => escape(char::from(*byte), output),
        }
    }
    output.push('\'');
}

/// The way in which Python writes a character that has no form of its own.
pub(super) fn escape(character: char, text: &mut String) {
    let code = u32::from(character);
    // Writing into a text cannot fail.
    let _ = match code {
        0..=0xff => write!(text, "\\x{code:02x}"),
        0x100..=0xffff => write!(text, "\\u{code:04x}"),
        _ => write!(text, "\\U{code:08x}"),
    };
}

pub(super) fn is_printable(character: char) -> bool {
    use GeneralCategory::*;
    character == ' '
        || !matches!(
            character.general_category(),
            Control
                | Format
                | Surrogate
                | PrivateUse
                | Unassigned
                | LineSeparator
                | ParagraphSeparator
                | SpaceSeparator
        )
}
