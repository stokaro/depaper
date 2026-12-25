//! `'{:03}'.format(7)`

use std::borrow::Cow;

use minijinja::{Error, Value};

use super::args::split;
use super::number::{self, Number};
use super::strftime::strftime;
use super::text;
use super::{budget, date, failed};

/// The part behind the colon.
#[derive(Clone, Default)]
pub(super) struct Spec {
    pub fill: Option<char>,
    /// `<`, `>`, `^` or `=`.
    pub align: Option<char>,
    /// `+`, `-` or a space.
    pub sign: Option<char>,
    pub is_alternate: bool,
    pub width: usize,
    pub group: Option<char>,
    pub precision: Option<usize>,
    pub kind: Option<char>,
}

impl Spec {
    fn parse(source: &str) -> Result<Self, Error> {
        let mut spec = Self::default();
        let mut rest = source;
        let is_align = |character: char| matches!(character, '<' | '>' | '^' | '=');
        let mut characters = rest.chars();
        match (characters.next(), characters.next()) {
            (Some(fill), Some(align)) if is_align(align) => {
                (spec.fill, spec.align) = (Some(fill), Some(align));
                rest = characters.as_str();
            }
            (Some(align), _) if is_align(align) => {
                spec.align = Some(align);
                rest = &rest[1..];
            }
            _ => {}
        }
        if let Some(sign @ ('+' | '-' | ' ')) = rest.chars().next() {
            spec.sign = Some(sign);
            rest = &rest[1..];
        }
        rest = rest.strip_prefix('z').unwrap_or(rest);
        if let Some(after) = rest.strip_prefix('#') {
            spec.is_alternate = true;
            rest = after;
        }
        if rest.starts_with('0') && spec.align.is_none() {
            (spec.fill, spec.align) = (spec.fill.or(Some('0')), Some('='));
        }
        spec.width = digits(&mut rest)?.unwrap_or(0);
        if let Some(group @ (',' | '_')) = rest.chars().next() {
            spec.group = Some(group);
            rest = &rest[1..];
        }
        if let Some(after) = rest.strip_prefix('.') {
            rest = after;
            let precision = digits(&mut rest)?;
            let missing = || failed("the format has a dot without a number");
            spec.precision = Some(precision.ok_or_else(missing)?);
        }
        spec.kind = rest.chars().next();
        match rest.chars().count() {
            0 | 1 => Ok(spec),
            _ => Err(failed(format!("the format `{source}` is unknown"))),
        }
    }
}

pub(super) fn digits(rest: &mut &str) -> Result<Option<usize>, Error> {
    let length = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if length == 0 {
        return Ok(None);
    }
    let number = rest[..length].parse();
    *rest = &rest[length..];
    let number = number.ok().filter(|number| *number <= 0x7fff_ffff);
    number
        .map(Some)
        .ok_or_else(|| failed("the format has a number that is too large"))
}

/// `format(value, spec)`
pub(super) fn formatted(value: &Value, spec: &str) -> Result<String, Error> {
    if let Some(date) = date::of(value)
        && !spec.is_empty()
    {
        return strftime(date, spec);
    }
    if spec.is_empty() {
        return text::of(value).map(Cow::into_owned);
    }
    let mut writer = String::new();
    match (text::plain(value), Number::of(value)) {
        (Some(text), _) => write_text(&mut writer, text, &Spec::parse(spec)?)?,
        (None, Some(number)) => write_number(&mut writer, number, &Spec::parse(spec)?)?,
        _ => {
            text::defined(value)?;
            let kind = super::kind(value);
            return Err(failed(format!("this has no such format: {kind}")));
        }
    }
    Ok(writer)
}

fn unknown(spec: &Spec) -> Error {
    let kind = spec.kind.unwrap_or(' ');
    failed(format!("the format `{kind}` does not fit to the value"))
}

fn write_text(writer: &mut String, text: &str, spec: &Spec) -> Result<(), Error> {
    let is_wrong = spec.sign.is_some() || spec.is_alternate || spec.group.is_some();
    if is_wrong || !matches!(spec.kind, None | Some('s')) {
        return Err(unknown(spec));
    }
    // `0` before the width fills on the right, `=` alone is a mistake.
    let align = match (spec.align, spec.fill) {
        (Some('='), Some('0')) => '<',
        (Some('='), _) => return Err(unknown(spec)),
        (align, _) => align.unwrap_or('<'),
    };
    let text: Cow<str> = match spec.precision {
        Some(precision) => text.chars().take(precision).collect::<String>().into(),
        None => text.into(),
    };
    aligned(writer, &text, align, spec.fill.unwrap_or(' '), spec.width)
}

pub(super) fn aligned(
    writer: &mut String,
    text: &str,
    align: char,
    fill: char,
    width: usize,
) -> Result<(), Error> {
    let empty = width.saturating_sub(text.chars().count());
    let before = match align {
        '>' => empty,
        '^' => empty / 2,
        _ => 0,
    };
    text::fill(writer, fill, before)?;
    writer.push_str(text);
    text::fill(writer, fill, empty - before)
}

pub(super) fn write_number(writer: &mut String, number: Number, spec: &Spec) -> Result<(), Error> {
    budget::check(spec.width)?;
    let kind = spec.kind.map(|kind| if kind == 'n' { 'd' } else { kind });
    let as_float = matches!(kind, Some('e' | 'E' | 'f' | 'F' | 'g' | 'G' | '%'));
    let (is_negative, prefix, digits) = match number {
        Number::Whole(number) if !as_float => {
            if spec.precision.is_some() {
                return Err(failed("a whole number has no digits behind the dot"));
            }
            let (prefix, digits) = match kind {
                None | Some('d') => ("", number.unsigned_abs().to_string()),
                Some('b') => ("0b", format!("{:b}", number.unsigned_abs())),
                Some('o') => ("0o", format!("{:o}", number.unsigned_abs())),
                Some('x') => ("0x", format!("{:x}", number.unsigned_abs())),
                Some('X') => ("0X", format!("{:X}", number.unsigned_abs())),
                Some('c') => {
                    let code = u32::try_from(number).ok().and_then(char::from_u32);
                    let code = code.ok_or_else(|| failed("this number is no character"))?;
                    let align = spec.align.unwrap_or('<');
                    let fill = spec.fill.unwrap_or(' ');
                    return aligned(writer, &code.to_string(), align, fill, spec.width);
                }
                _ => return Err(unknown(spec)),
            };
            (number < 0, prefix, digits)
        }
        _ => {
            let number = number.float();
            let kind = match kind {
                Some('d') if spec.kind == Some('n') => Some('g'),
                None | Some('e' | 'E' | 'f' | 'F' | 'g' | 'G' | '%') => kind,
                _ => return Err(unknown(spec)),
            };
            let digits = float_digits(number.abs(), kind, spec)?;
            let is_negative = number.is_sign_negative() && !number.is_nan();
            (is_negative, "", digits)
        }
    };
    let sign = match (is_negative, spec.sign) {
        (true, _) => "-",
        (false, Some('+')) => "+",
        (false, Some(' ')) => " ",
        _ => "",
    };
    let prefix = if spec.is_alternate { prefix } else { "" };
    let fill = spec.fill.unwrap_or(' ');
    let is_zero_filled = spec.align == Some('=') && fill == '0';
    let digits = match spec.group {
        Some(separator) => {
            let taken = sign.len() + prefix.len();
            let width = if is_zero_filled {
                spec.width.saturating_sub(taken)
            } else {
                0
            };
            grouped(&digits, separator, kind, width)
        }
        None => digits,
    };
    if spec.align == Some('=') {
        let taken = sign.len() + prefix.len() + digits.chars().count();
        writer.push_str(sign);
        writer.push_str(prefix);
        text::fill(writer, fill, spec.width.saturating_sub(taken))?;
        writer.push_str(&digits);
        return Ok(());
    }
    let text = [sign, prefix, &digits].concat();
    aligned(writer, &text, spec.align.unwrap_or('>'), fill, spec.width)
}

/// Writes separators between the digits. With a width, zeros fill it, and they
/// have separators too.
fn grouped(digits: &str, separator: char, kind: Option<char>, width: usize) -> String {
    let size = if matches!(kind, Some('b' | 'o' | 'x' | 'X')) {
        4
    } else {
        3
    };
    let is_digit = |c: char| c.is_ascii_hexdigit() && (size == 4 || c.is_ascii_digit());
    let whole = digits.len() - digits.trim_start_matches(is_digit).len();
    let (whole, rest) = digits.split_at(whole);
    if whole.is_empty() {
        return digits.into();
    }
    let width = width.saturating_sub(rest.len());
    let mut count = whole.len();
    while count + (count - 1) / size < width {
        count += 1;
    }
    let mut text = String::new();
    let zeros = count - whole.len();
    for (place, digit) in std::iter::repeat_n('0', zeros)
        .chain(whole.chars())
        .enumerate()
    {
        if place > 0 && (count - place).is_multiple_of(size) {
            text.push(separator);
        }
        text.push(digit);
    }
    text + rest
}

/// The digits of a number that is not negative.
fn float_digits(number: f64, kind: Option<char>, spec: &Spec) -> Result<String, Error> {
    if let (None, None) = (kind, spec.precision) {
        return Ok(number::float(number));
    }
    let is_large = kind.is_some_and(char::is_uppercase);
    if !number.is_finite() {
        let text = number::float(number);
        let text = if is_large { text.to_uppercase() } else { text };
        return Ok(if kind == Some('%') { text + "%" } else { text });
    }
    let precision = spec.precision.unwrap_or(6);
    budget::check(precision)?;
    let dot = if spec.is_alternate && precision == 0 {
        "."
    } else {
        ""
    };
    let text = match kind.map(|kind| kind.to_ascii_lowercase()) {
        Some('f') => fixed(number, precision) + dot,
        Some('%') => fixed(number * 100.0, precision) + dot + "%",
        Some('e') => {
            let (digits, exponent) = scientific(number, precision);
            format!("{digits}{dot}e{}", number::with_sign(exponent))
        }
        _ => general(number, precision.max(1), kind.is_none(), spec.is_alternate),
    };
    Ok(if is_large { text.to_uppercase() } else { text })
}

/// No number has more digits than that behind the dot. More are zeros, and the
/// standard library writes at most 65,535 of them.
const DIGITS: usize = 1100;

fn fixed(number: f64, precision: usize) -> String {
    let short = precision.min(DIGITS);
    let mut text = format!("{number:.short$}");
    text.extend(std::iter::repeat_n('0', precision - short));
    text
}

fn scientific(number: f64, precision: usize) -> (String, i32) {
    let short = precision.min(DIGITS);
    let text = format!("{number:.short$e}");
    let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let mut digits = digits.to_owned();
    digits.extend(std::iter::repeat_n('0', precision - short));
    (digits, exponent.parse().unwrap_or_default())
}

fn general(number: f64, precision: usize, is_plain: bool, is_alternate: bool) -> String {
    let (digits, exponent) = scientific(number, precision - 1);
    let limit = i64::try_from(precision).unwrap_or(i64::MAX) - i64::from(is_plain);
    let without_zeros = |text: String| match is_alternate || !text.contains('.') {
        true => text,
        false => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
    };
    if i64::from(exponent) >= limit || exponent < -4 {
        return format!("{}e{}", without_zeros(digits), number::with_sign(exponent));
    }
    let places = i64::try_from(precision).unwrap_or(i64::MAX) - 1 - i64::from(exponent);
    let text = without_zeros(fixed(number, usize::try_from(places).unwrap_or(0)));
    match is_plain && !text.contains('.') {
        true => text + ".0",
        false => text,
    }
}

/// Where the values of a format come from.
struct Fields<'a> {
    places: &'a [Value],
    names: Vec<(String, Value)>,
    /// The next value for `{}` without a number.
    next: Option<usize>,
}

/// `format.format(…)`
pub(super) fn format(source: &str, given: &[Value]) -> Result<String, Error> {
    let (places, names) = split(given);
    let mut fields = Fields {
        places,
        names,
        next: Some(0),
    };
    fields.write(source, 2)
}

/// `format.format_map(map)`
pub(super) fn format_map(source: &str, map: &Value) -> Result<String, Error> {
    let mut names = Vec::new();
    for key in super::operators::items(map)? {
        let value = map.get_item(&key)?;
        names.extend(key.as_str().map(|name| (name.to_owned(), value)));
    }
    let mut fields = Fields {
        places: &[],
        names,
        next: Some(0),
    };
    fields.write(source, 2)
}

impl Fields<'_> {
    fn write(&mut self, source: &str, depth: usize) -> Result<String, Error> {
        let Some(depth) = depth.checked_sub(1) else {
            return Err(failed("a format has too many braces inside each other"));
        };
        let mut writer = String::new();
        let mut rest = source;
        while let Some(place) = rest.find(['{', '}']) {
            writer.push_str(&rest[..place]);
            let brace = &rest[place..=place];
            rest = &rest[place + 1..];
            if let Some(after) = rest.strip_prefix(brace) {
                writer.push_str(brace);
                rest = after;
                continue;
            }
            if brace == "}" {
                return Err(failed("the format has a single `}`"));
            }
            let end = field_end(rest).ok_or_else(|| failed("the format has a single `{`"))?;
            let text = self.field(&rest[..end], depth)?;
            writer.push_str(&text);
            rest = &rest[end + 1..];
        }
        writer.push_str(rest);
        Ok(writer)
    }

    fn field(&mut self, field: &str, depth: usize) -> Result<String, Error> {
        // A key in brackets can have a colon.
        let mut is_open = false;
        let end = field.find(|character| {
            match character {
                '[' => is_open = true,
                ']' => is_open = false,
                _ => {}
            }
            !is_open && matches!(character, ':' | '!')
        });
        let (name, rest) = field.split_at(end.unwrap_or(field.len()));
        let value = self.value(name)?;
        let (conversion, spec) = match rest.strip_prefix('!') {
            Some(rest) => {
                let conversion = rest.chars().next();
                let rest = &rest[conversion.map_or(0, char::len_utf8)..];
                (conversion, rest)
            }
            None => (None, rest),
        };
        let spec = match spec.strip_prefix(':') {
            Some(spec) => spec,
            None if spec.is_empty() => "",
            None => return Err(failed("the format has a mistake behind `!`")),
        };
        let value = match (rest.starts_with('!'), conversion) {
            (false, _) => value,
            (true, Some('s')) => text::of(&value)?.into(),
            (true, Some('r')) => text::shown(&value)?.into(),
            (true, Some('a')) => ascii(&value)?.into(),
            _ => return Err(failed("the format has an unknown letter behind `!`")),
        };
        let spec: Cow<str> = match spec.contains(['{', '}']) {
            true => self.write(spec, depth)?.into(),
            false => spec.into(),
        };
        formatted(&value, &spec)
    }

    fn value(&mut self, name: &str) -> Result<Value, Error> {
        let end = name.find(['.', '[']).unwrap_or(name.len());
        let (first, mut rest) = name.split_at(end);
        let place = match (first.is_empty(), self.next) {
            (true, Some(next)) => {
                self.next = Some(next + 1);
                Some(next)
            }
            (true, None) => return Err(failed("a format has places with and without a number")),
            (false, next) => {
                let place = first.parse::<usize>().ok();
                match (place, next) {
                    (Some(_), Some(0) | None) => self.next = None,
                    (Some(_), _) => {
                        return Err(failed("a format has places with and without a number"));
                    }
                    (None, _) => {}
                }
                place
            }
        };
        let found = match place {
            Some(place) => self.places.get(place),
            None => {
                let mut names = self.names.iter();
                names
                    .find(|(name, _)| name == first)
                    .map(|(_, value)| value)
            }
        };
        let missing = || failed(format!("the format has no value for `{first}`"));
        let mut value = found.cloned().ok_or_else(missing)?;
        while !rest.is_empty() {
            let key: Value;
            if let Some(after) = rest.strip_prefix('.') {
                let end = after.find(['.', '[']).unwrap_or(after.len());
                key = after[..end].into();
                rest = &after[end..];
                value = super::filters::attribute(&value, &key);
            } else {
                let inside = rest[1..].split_once(']');
                let wrong = || failed("the format has an open bracket");
                let (inside, after) = inside.ok_or_else(wrong)?;
                key = match inside.parse::<usize>() {
                    Ok(number) => number.into(),
                    Err(_) => inside.into(),
                };
                rest = after;
                value = super::operators::item(&value, &key)?;
            }
            if value.is_undefined() {
                return Err(failed(format!("the format has no value for `{name}`")));
            }
        }
        Ok(value)
    }
}

/// The place of the brace that closes the field.
fn field_end(source: &str) -> Option<usize> {
    let mut depth = 0;
    source.find(|character| match character {
        '{' => {
            depth += 1;
            false
        }
        '}' if depth > 0 => {
            depth -= 1;
            false
        }
        '}' => true,
        _ => false,
    })
}

/// `ascii(value)`
pub(super) fn ascii(value: &Value) -> Result<String, Error> {
    let mut writer = String::new();
    let mut small = String::new();
    for character in text::shown(value)?.chars() {
        small.clear();
        match character.is_ascii() {
            true => small.push(character),
            false => text::escape(character, &mut small),
        }
        writer.push_str(&small);
    }
    Ok(writer)
}
