//! The methods of texts, lists, maps, dates and numbers. Those that change
//! a list or a map are in [`super::lists`].

use std::borrow::Cow;
use std::collections::HashSet;

use minijinja::value::ValueKind;
use minijinja::{Error, ErrorKind, State, Value};

use super::args::{Args, text as needed_text};
use super::characters::*;
use super::date::{self, tuple};
use super::lists::{change_list, change_map};
use super::number::Number;
use super::operators::{are_same, entry, is_tuple, items, key, list, map_of};
use super::text;
use super::{failed, format, placeholder, record};

/// `value.name(…)`
pub(super) fn call(state: &mut State, given: &[Value]) -> Result<Value, Error> {
    let [value, name, given @ ..] = given else {
        return Err(failed("a method needs a value and a name"));
    };
    text::defined(value)?;
    let name = needed_text(name)?;
    if name.starts_with('_') {
        return Err(failed(format!("the method `{name}` is not allowed")));
    }
    if let Some(text) = text::plain(value) {
        let result = of_text(text, name, given)?;
        return Ok(match name {
            "format" => placeholder::kept(value, result),
            _ => result,
        });
    }
    if let Some(date) = date::of(value) {
        return date.method(name, given);
    }
    if let Some(bytes) = value.as_bytes() {
        return of_bytes(bytes, name, given);
    }
    if let Some(number) = Number::of(value) {
        return of_number(number, name, given);
    }
    let own = match value.kind() {
        ValueKind::Seq => of_list(value, name, given)?,
        ValueKind::Map if value.as_object().is_some_and(is_map) => of_map(value, name, given)?,
        _ => None,
    };
    match own {
        Some(result) => Ok(result),
        None if record::of(value).is_some() || value.is_none() => Err(unknown(value, name)),
        None => of_library(state, value, name, given),
    }
}

fn unknown(value: &Value, name: &str) -> Error {
    let kind = super::kind(value);
    failed(format!("this has no method `{name}`: {kind}"))
}

/// A loop and a namespace look like maps, but have no methods of a map.
fn is_map(object: &minijinja::value::DynObject) -> bool {
    !object.type_name().contains("::vm::")
}

/// The methods of a loop, and functions that lie in a map.
fn of_library(
    state: &mut State,
    value: &Value,
    name: &str,
    given: &[Value],
) -> Result<Value, Error> {
    if name == "changed" {
        // The library compares the values without counting.
        let shown = given.iter().map(text::shown);
        let shown = shown.collect::<Result<Vec<_>, _>>()?.join(",");
        return value.call_method(state, name, &[shown.into()]);
    }
    if name == "cycle" && given.is_empty() {
        return Err(failed("`cycle` needs a value"));
    }
    let result = value.call_method(state, name, given);
    result.map_err(|error| match error.kind() {
        ErrorKind::UnknownMethod => unknown(value, name),
        _ => error,
    })
}

fn of_number(number: Number, name: &str, given: &[Value]) -> Result<Value, Error> {
    Args::bind(given, &[])?;
    match (name, number) {
        ("is_integer", Number::Whole(_)) => Ok(true.into()),
        ("is_integer", Number::Float(number)) => Ok((number.fract() == 0.0).into()),
        ("bit_length", Number::Whole(number)) => {
            Ok((u128::BITS - number.unsigned_abs().leading_zeros()).into())
        }
        ("conjugate", number) => Ok(number.into()),
        _ => Err(failed(format!("a number has no method `{name}`"))),
    }
}

fn of_bytes(bytes: &[u8], name: &str, given: &[Value]) -> Result<Value, Error> {
    if name != "decode" {
        return Err(failed(format!("bytes have no method `{name}`")));
    }
    let args = Args::bind(given, &["encoding", "errors"])?;
    let name = args.text("encoding")?;
    let errors = args.text("errors")?;
    let wrong = || failed("the bytes are no text in this encoding");
    let text = match Encoding::named(name)? {
        Encoding::Latin => bytes.iter().copied().map(char::from).collect(),
        Encoding::Ascii if !bytes.is_ascii() => match errors {
            Some("ignore") => {
                let bytes = bytes.iter().filter(|byte| byte.is_ascii());
                bytes.copied().map(char::from).collect()
            }
            Some("replace") => {
                let character = |byte: &u8| match byte.is_ascii() {
                    true => char::from(*byte),
                    false => char::REPLACEMENT_CHARACTER,
                };
                bytes.iter().map(character).collect()
            }
            _ => return Err(wrong()),
        },
        _ => match (std::str::from_utf8(bytes), errors) {
            (Ok(text), _) => text.to_owned(),
            (Err(_), Some("ignore")) => {
                let parts = bytes.utf8_chunks().map(|chunk| chunk.valid());
                parts.collect()
            }
            (Err(_), Some("replace")) => String::from_utf8_lossy(bytes).into_owned(),
            (Err(_), _) => return Err(wrong()),
        },
    };
    Ok(text.into())
}

#[derive(Clone, Copy)]
enum Encoding {
    Utf8,
    Ascii,
    Latin,
}

impl Encoding {
    fn named(name: Option<&str>) -> Result<Self, Error> {
        let name = name
            .unwrap_or("utf-8")
            .to_ascii_lowercase()
            .replace('_', "-");
        Ok(match &*name {
            "utf-8" | "utf8" => Self::Utf8,
            "ascii" | "us-ascii" => Self::Ascii,
            "latin-1" | "latin1" | "iso-8859-1" | "iso8859-1" => Self::Latin,
            _ => return Err(failed(format!("the encoding `{name}` is unknown"))),
        })
    }
}

fn encode(text: &str, args: &Args) -> Result<Value, Error> {
    let encoding = Encoding::named(args.text("encoding")?)?;
    let errors = args.text("errors")?;
    let mut bytes = Vec::new();
    for character in text.chars() {
        let code = u32::from(character);
        let small = u8::try_from(code).ok();
        let byte = match encoding {
            Encoding::Utf8 => {
                bytes.extend(character.encode_utf8(&mut [0; 4]).as_bytes());
                continue;
            }
            Encoding::Ascii => small.filter(u8::is_ascii),
            Encoding::Latin => small,
        };
        match (byte, errors) {
            (Some(byte), _) => bytes.push(byte),
            (None, Some("ignore")) => {}
            (None, Some("replace")) => bytes.push(b'?'),
            (None, Some("xmlcharrefreplace")) => {
                bytes.extend(format!("&#{code};").into_bytes());
            }
            (None, Some("backslashreplace")) => {
                let mut small = String::new();
                text::escape(character, &mut small);
                bytes.extend(small.into_bytes());
            }
            (None, _) => return Err(failed("the text has characters that do not fit")),
        }
    }
    Ok(Value::from_bytes(bytes))
}

fn of_list(value: &Value, name: &str, given: &[Value]) -> Result<Option<Value>, Error> {
    Ok(Some(match name {
        "count" => {
            let args = Args::bind(given, &["value"])?;
            let wanted = args.need("value")?;
            let mut count = 0;
            for item in items(value)? {
                count += usize::from(are_same(&item, wanted)?);
            }
            count.into()
        }
        "index" => {
            let args = Args::bind(given, &["value", "start", "stop"])?;
            let wanted = args.need("value")?;
            let items = items(value)?;
            let (start, stop) = inside(items.len(), &args, "start", "stop")?;
            for (place, item) in items.iter().enumerate().take(stop).skip(start) {
                if are_same(item, wanted)? {
                    return Ok(Some(place.into()));
                }
            }
            return Err(failed("the list does not have this value"));
        }
        "copy" if !is_tuple(value) => {
            Args::bind(given, &[])?;
            list(items(value)?)?
        }
        _ => return change_list(value, name, given),
    }))
}

/// The places that `start` and `stop` mean in a list or text of this length.
fn inside(length: usize, args: &Args, start: &str, stop: &str) -> Result<(usize, usize), Error> {
    let place = |name: &str, other: usize| -> Result<usize, Error> {
        let Some(place) = args.whole(name)? else {
            return Ok(other);
        };
        let count = i64::try_from(length).unwrap_or(i64::MAX);
        let place = if place < 0 {
            place.saturating_add(count)
        } else {
            place
        };
        Ok(usize::try_from(place.max(0)).unwrap_or(usize::MAX))
    };
    Ok((place(start, 0)?, place(stop, length)?.min(length)))
}

pub(super) fn pairs(map: &Value) -> Result<Vec<(Value, Value)>, Error> {
    if map.kind() != ValueKind::Map {
        text::defined(map)?;
        return Err(failed("a map is needed here"));
    }
    let keys = items(map)?;
    let pair = |key: Value| map.get_item(&key).map(|value| (key, value));
    keys.into_iter().map(pair).collect()
}

fn of_map(value: &Value, name: &str, given: &[Value]) -> Result<Option<Value>, Error> {
    if name == "get" {
        let args = Args::bind(given, &["key", "default"])?;
        let other = || args.get("default").cloned().unwrap_or_else(|| ().into());
        let found = entry(value, &key(args.need("key")?)?);
        return Ok(Some(found.unwrap_or_else(other)));
    }
    if !matches!(name, "items" | "keys" | "values" | "copy") {
        return change_map(value, name, given);
    }
    Args::bind(given, &[])?;
    if name == "copy" {
        return map_of(pairs(value)?).map(Some);
    }
    let mut all = Vec::new();
    for (key, value) in pairs(value)? {
        all.push(match name {
            "keys" => key,
            "values" => value,
            _ => tuple(vec![key, value])?,
        });
    }
    list(all).map(Some)
}

fn length(text: &str) -> usize {
    text.chars().count()
}

/// The byte where the character with this number begins.
fn byte(text: &str, place: usize) -> usize {
    let mut places = text.char_indices();
    places.nth(place).map_or(text.len(), |(byte, _)| byte)
}

/// The part of the text that `start` and `end` choose, and the number of its
/// first character. Nothing if the start is behind the end of the text.
fn part<'a>(text: &'a str, args: &Args) -> Result<Option<(&'a str, usize)>, Error> {
    let length = length(text);
    let (start, stop) = inside(length, args, "start", "end")?;
    if start > length || start > stop {
        return Ok(None);
    }
    Ok(Some((&text[byte(text, start)..byte(text, stop)], start)))
}

/// Makes a list from parts of a text and pays for each one on the way.
fn parts<'a>(all: impl Iterator<Item = &'a str>) -> Result<Vec<Value>, Error> {
    let mut parts = Vec::new();
    for part in all {
        parts.push(part.into());
    }
    Ok(parts)
}

fn count(args: &Args, name: &str) -> Result<Option<usize>, Error> {
    // A negative number means all.
    Ok(args
        .whole(name)?
        .and_then(|count| usize::try_from(count).ok()))
}

fn split(text: &str, args: &Args, from_end: bool) -> Result<Value, Error> {
    let most = count(args, "maxsplit")?;
    let found = match args.text("sep")? {
        Some("") => {
            return Err(failed("an empty text cannot separate the parts"));
        }
        Some(separator) => match (most, from_end) {
            (None, _) => parts(text.split(separator))?,
            (Some(most), false) => parts(text.splitn(most.saturating_add(1), separator))?,
            (Some(most), true) => {
                let mut found = parts(text.rsplitn(most.saturating_add(1), separator))?;
                found.reverse();
                found
            }
        },
        None if from_end => {
            let mut rest = text.trim_end_matches(is_space);
            let mut found = Vec::new();
            while !rest.is_empty() {
                let start = match most == Some(found.len()) {
                    true => 0,
                    false => rest
                        .rfind(is_space)
                        .map_or(0, |place| byte_after(rest, place)),
                };
                found.push(&rest[start..]);
                rest = rest[..start].trim_end_matches(is_space);
            }
            found.reverse();
            parts(found.into_iter())?
        }
        None => {
            let mut rest = text.trim_start_matches(is_space);
            let mut found = Vec::new();
            while !rest.is_empty() {
                let end = match most == Some(found.len()) {
                    true => rest.len(),
                    false => rest.find(is_space).unwrap_or(rest.len()),
                };
                found.push(&rest[..end]);
                rest = rest[end..].trim_start_matches(is_space);
            }
            parts(found.into_iter())?
        }
    };
    list(found)
}

fn byte_after(text: &str, place: usize) -> usize {
    place + text[place..].chars().next().map_or(0, char::len_utf8)
}

/// The lines of a text, with their ends if `keep` is set.
pub(super) fn lines(text: &str, keep: bool) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest.find(is_line_end).unwrap_or(rest.len());
        let next = match rest[end..].starts_with("\r\n") {
            true => end + 2,
            false if end == rest.len() => end,
            false => byte_after(rest, end),
        };
        let line = &rest[..if keep { next } else { end }];
        rest = &rest[next..];
        Some(line)
    })
}

pub(super) fn lower(text: &str) -> String {
    text.to_lowercase()
}

pub(super) fn capitalized(text: &str) -> String {
    let Some(first) = text.chars().next() else {
        return String::new();
    };
    // The small form of a sigma depends on the letters before it.
    let small = lower(text);
    let skipped: usize = first.to_lowercase().map(char::len_utf8).sum();
    let mut result = String::new();
    title(first, &mut result);
    result + &small[skipped..]
}

/// The small sigma has another form at the end of a word.
fn is_last_sigma(text: &str, place: usize) -> bool {
    let is_cased = |character: Option<char>| character.is_some_and(is_cased);
    let after = text[place..].strip_prefix('Σ');
    after.is_some_and(|after| {
        is_cased(text[..place].chars().next_back()) && !is_cased(after.chars().next())
    })
}

fn titled(text: &str) -> String {
    let mut result = String::new();
    let mut is_inside = false;
    for (place, character) in text.char_indices() {
        match is_inside {
            true if is_last_sigma(text, place) => result.push('ς'),
            true => result.extend(character.to_lowercase()),
            false => title(character, &mut result),
        }
        is_inside = is_cased(character);
    }
    result
}

fn is_titled(text: &str) -> bool {
    let (mut is_inside, mut has_letter) = (false, false);
    for character in text.chars() {
        if character.is_uppercase() || is_title(character) {
            if is_inside {
                return false;
            }
            (is_inside, has_letter) = (true, true);
        } else if character.is_lowercase() {
            if !is_inside {
                return false;
            }
            has_letter = true;
        } else {
            is_inside = false;
        }
    }
    has_letter
}

pub(super) fn is_lower(text: &str) -> bool {
    let has_other = text.chars().any(|c| c.is_uppercase() || is_title(c));
    !has_other && text.chars().any(char::is_lowercase)
}

pub(super) fn is_upper(text: &str) -> bool {
    let has_other = text.chars().any(|c| c.is_lowercase() || is_title(c));
    !has_other && text.chars().any(char::is_uppercase)
}

/// The fill character of `center`, `ljust` and `rjust`.
fn fill(args: &Args) -> Result<char, Error> {
    let Some(fill) = args.text("fillchar")? else {
        return Ok(' ');
    };
    let mut characters = fill.chars();
    match (characters.next(), characters.next()) {
        (Some(fill), None) => Ok(fill),
        _ => Err(failed("the text to fill with must be one character")),
    }
}

/// Python puts the odd space on the left or right, as both widths say it.
pub(super) fn centered(
    writer: &mut String,
    text: &str,
    width: usize,
    fill: char,
) -> Result<(), Error> {
    let empty = width.saturating_sub(length(text));
    let before = empty / 2 + (empty & width & 1);
    text::fill(writer, fill, before)?;
    writer.push_str(text);
    text::fill(writer, fill, empty - before)
}

/// Whether `is_right` holds for the one text, or for any text of the tuple. A
/// tuple can have the same long text many times, so nothing here copies it.
fn any_choice(value: &Value, is_right: impl Fn(&str) -> bool) -> Result<bool, Error> {
    if !value.is_tuple() {
        return needed_text(value).map(is_right);
    }
    let mut found = false;
    for choice in value.try_iter()? {
        found = found || is_right(needed_text(&choice)?);
    }
    Ok(found)
}

pub(super) fn replaced(text: &str, old: &str, new: &str, most: Option<usize>) -> String {
    match most {
        Some(most) => text.replacen(old, new, most),
        None => text.replace(old, new),
    }
}

/// Whether `strip` takes a character away: one of these, or a space.
pub(super) fn is_waste(characters: Option<&str>) -> impl Fn(char) -> bool {
    let characters = characters.map(|characters| characters.chars().collect::<HashSet<_>>());
    move |character| match &characters {
        Some(characters) => characters.contains(&character),
        None => is_space(character),
    }
}

/// The three parts of `partition`.
fn divided(text: &str, args: &Args, from_end: bool) -> Result<Value, Error> {
    let separator = needed_text(args.need("sep")?)?;
    if separator.is_empty() {
        return Err(failed("an empty text cannot separate the parts"));
    }
    let parts = match from_end {
        true => text.rsplit_once(separator),
        false => text.split_once(separator),
    };
    let parts = match (parts, from_end) {
        (Some((before, after)), _) => [before, separator, after],
        (None, true) => ["", "", text],
        (None, false) => [text, "", ""],
    };
    tuple(parts.map(Value::from).to_vec())
}

/// The map for `translate`: the code of a character, and what comes in its
/// place.
fn table(args: &Args) -> Result<Value, Error> {
    let code = |character: char| Value::from(u32::from(character));
    let first = args.need("x")?;
    let Some(new) = args.get("y") else {
        let mut all = Vec::new();
        for (key, value) in pairs(first)? {
            let mut characters = text::plain(&key).unwrap_or_default().chars();
            all.push(match (characters.next(), characters.next()) {
                (Some(character), None) => (code(character), value),
                (None, None) if key.is_integer() => (key, value),
                _ => return Err(failed("`maketrans` needs characters or their codes")),
            });
        }
        return map_of(all);
    };
    let (old, new) = (needed_text(first)?, needed_text(new)?);
    if length(old) != length(new) {
        return Err(failed("`maketrans` needs two texts of the same length"));
    }
    let gone = args.text("z")?.unwrap_or_default();
    let new = old.chars().zip(new.chars());
    let new = new.map(|(old, new)| (code(old), code(new)));
    let gone = gone.chars().map(|character| (code(character), ().into()));
    map_of(new.chain(gone).collect())
}

fn translated(text: &str, table: &Value) -> Result<String, Error> {
    if !matches!(table.kind(), ValueKind::Map | ValueKind::Seq) {
        text::defined(table)?;
        return Err(failed("`translate` needs a map"));
    }
    let mut writer = String::new();
    for character in text.chars() {
        let new = table.get_item(&u32::from(character).into())?;
        if new.is_undefined() {
            writer.push_str(character.encode_utf8(&mut [0; 4]));
        } else if let Some(new) = text::plain(&new) {
            writer.push_str(new);
        } else if !new.is_none() {
            let code = u32::try_from(super::args::whole(&new)?).ok();
            let new = code.and_then(char::from_u32);
            let new = new.ok_or_else(|| failed("`translate` gave no character"))?;
            writer.push_str(new.encode_utf8(&mut [0; 4]));
        }
    }
    Ok(writer)
}

fn of_text(text: &str, name: &str, given: &[Value]) -> Result<Value, Error> {
    let bind = |names: &'static [&'static str]| Args::bind(given, names);
    if matches!(name, "format" | "format_map") {
        return Ok(match (name, given) {
            ("format", _) => format::format(text, given)?,
            (_, [map]) => format::format_map(text, map)?,
            _ => return Err(failed("`format_map` needs a map")),
        }
        .into());
    }
    let simple = |change: fn(&str) -> Value| bind(&[]).map(|_| change(text));
    let all = |is_right: fn(char) -> bool| {
        bind(&[]).map(|_| (!text.is_empty() && text.chars().all(is_right)).into())
    };
    match name {
        "upper" => simple(|text| text.to_uppercase().into()),
        "lower" => simple(|text| lower(text).into()),
        "title" => simple(|text| titled(text).into()),
        "capitalize" => simple(|text| capitalized(text).into()),
        "casefold" => simple(|text| caseless::default_case_fold_str(text).into()),
        "swapcase" => simple(|text| {
            let mut result = String::new();
            for (place, character) in text.char_indices() {
                match character.is_uppercase() {
                    true if is_last_sigma(text, place) => result.push('ς'),
                    true => result.extend(character.to_lowercase()),
                    false => result.extend(character.to_uppercase()),
                }
            }
            result.into()
        }),
        "isalnum" => all(is_alphanumeric),
        "isalpha" => all(is_alpha),
        "isdecimal" => all(is_decimal),
        "isdigit" => all(is_digit),
        "isnumeric" => all(is_numeric),
        "isspace" => all(is_space),
        "isascii" => simple(|text| text.is_ascii().into()),
        "isprintable" => simple(|text| text.chars().all(text::is_printable).into()),
        "islower" => simple(|text| is_lower(text).into()),
        "isupper" => simple(|text| is_upper(text).into()),
        "istitle" => simple(|text| is_titled(text).into()),
        "isidentifier" => simple(|text| {
            let is_start = |c: char| c == '_' || is_alpha(c);
            let is_right =
                text.starts_with(is_start) && text.chars().all(|c| is_start(c) || is_decimal(c));
            is_right.into()
        }),
        "strip" | "lstrip" | "rstrip" => {
            let args = bind(&["chars"])?;
            let is_waste = is_waste(args.text("chars")?);
            Ok(match name {
                "strip" => text.trim_matches(is_waste),
                "lstrip" => text.trim_start_matches(is_waste),
                _ => text.trim_end_matches(is_waste),
            }
            .into())
        }
        "removeprefix" => {
            let args = bind(&["prefix"])?;
            let prefix = needed_text(args.need("prefix")?)?;
            Ok(text.strip_prefix(prefix).unwrap_or(text).into())
        }
        "removesuffix" => {
            let args = bind(&["suffix"])?;
            let suffix = needed_text(args.need("suffix")?)?;
            Ok(text.strip_suffix(suffix).unwrap_or(text).into())
        }
        "split" => split(text, &bind(&["sep", "maxsplit"])?, false),
        "rsplit" => split(text, &bind(&["sep", "maxsplit"])?, true),
        "splitlines" => {
            let keep = bind(&["keepends"])?.flag("keepends");
            list(parts(lines(text, keep))?)
        }
        "partition" => divided(text, &bind(&["sep"])?, false),
        "rpartition" => divided(text, &bind(&["sep"])?, true),
        "replace" => {
            let args = bind(&["old", "new", "count"])?;
            let (old, new) = (
                needed_text(args.need("old")?)?,
                needed_text(args.need("new")?)?,
            );
            let most = count(&args, "count")?;
            Ok(replaced(text, old, new, most).into())
        }
        "maketrans" => table(&bind(&["x", "y", "z"])?),
        "translate" => translated(text, bind(&["table"])?.need("table")?).map(Value::from),
        "join" => {
            let args = bind(&["iterable"])?;
            let mut writer = String::new();
            for (number, item) in items(args.need("iterable")?)?.iter().enumerate() {
                if number > 0 {
                    writer.push_str(text);
                }
                let item = text::plain(item);
                writer.push_str(item.ok_or_else(|| failed("`join` needs a list of texts"))?);
            }
            Ok(writer.into())
        }
        "center" | "ljust" | "rjust" => {
            let args = bind(&["width", "fillchar"])?;
            args.need("width")?;
            let width = count(&args, "width")?.unwrap_or(0);
            let fill = fill(&args)?;
            let mut writer = String::new();
            match name {
                "center" => centered(&mut writer, text, width, fill)?,
                "ljust" => format::aligned(&mut writer, text, '<', fill, width)?,
                _ => format::aligned(&mut writer, text, '>', fill, width)?,
            }
            Ok(writer.into())
        }
        "zfill" => {
            let args = bind(&["width"])?;
            args.need("width")?;
            let empty = count(&args, "width")?
                .unwrap_or(0)
                .saturating_sub(length(text));
            let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
            let mut writer = String::new();
            writer.push_str(&text[..text.len() - digits.len()]);
            text::fill(&mut writer, '0', empty)?;
            writer.push_str(digits);
            Ok(writer.into())
        }
        "expandtabs" => {
            let size = bind(&["tabsize"])?.whole("tabsize")?.unwrap_or(8);
            let size = usize::try_from(size).unwrap_or(0);
            let mut writer = String::new();
            let mut column = 0_usize;
            for character in text.chars() {
                match character {
                    '\t' if size > 0 => {
                        let empty = size - column % size;
                        text::fill(&mut writer, ' ', empty)?;
                        column = column.saturating_add(empty);
                    }
                    '\t' => {}
                    _ => {
                        writer.push(character);
                        column = if matches!(character, '\n' | '\r') {
                            0
                        } else {
                            column + 1
                        };
                    }
                }
            }
            Ok(writer.into())
        }
        "startswith" | "endswith" => {
            let names = match name {
                "startswith" => &["prefix", "start", "end"],
                _ => &["suffix", "start", "end"],
            };
            let args = bind(names)?;
            let part = part(text, &args)?;
            let found = any_choice(args.need(names[0])?, |choice| {
                part.is_some_and(|(part, _)| match name {
                    "startswith" => part.starts_with(choice),
                    _ => part.ends_with(choice),
                })
            });
            Ok(found?.into())
        }
        "count" => {
            let args = bind(&["sub", "start", "end"])?;
            let wanted = needed_text(args.need("sub")?)?;
            let count = part(text, &args)?.map_or(0, |(part, _)| match wanted.is_empty() {
                true => length(part) + 1,
                false => part.matches(&*wanted).count(),
            });
            Ok(count.into())
        }
        "find" | "rfind" | "index" | "rindex" => {
            let args = bind(&["sub", "start", "end"])?;
            let wanted = needed_text(args.need("sub")?)?;
            let found = part(text, &args)?.and_then(|(part, start)| {
                let found = match name.starts_with('r') {
                    true => part.rfind(&*wanted),
                    false => part.find(&*wanted),
                };
                found.map(|place| start + length(&part[..place]))
            });
            match found {
                Some(place) => Ok(place.into()),
                None if name.ends_with("find") => Ok((-1).into()),
                None => Err(failed("the text does not have this part")),
            }
        }
        "encode" => encode(text, &bind(&["encoding", "errors"])?),
        _ => Err(failed(format!("a text has no method `{name}`"))),
    }
}

/// The text of a value of a user or of the template, for the filters.
pub(super) fn wanted<'v>(value: &'v Value) -> Result<Cow<'v, str>, Error> {
    let text = text::of(value)?;
    debug_assert!(!placeholder::is_missing(value) || text == placeholder::PLACEHOLDER);
    Ok(text)
}
