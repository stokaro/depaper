//! Numbers with the rules of Python.

use minijinja::value::ValueKind;
use minijinja::{Error, Value};

use super::failed;

#[derive(Clone, Copy, Debug)]
pub(super) enum Number {
    Whole(i128),
    Float(f64),
}

impl Number {
    /// True and false are numbers too.
    pub fn of(value: &Value) -> Option<Self> {
        match value.kind() {
            ValueKind::Bool => Some(Self::Whole(value.is_true().into())),
            ValueKind::Number if value.is_integer() => {
                i128::try_from(value.clone()).ok().map(Self::Whole)
            }
            ValueKind::Number => f64::try_from(value.clone()).ok().map(Self::Float),
            _ => None,
        }
    }

    #[expect(clippy::cast_precision_loss, reason = "Python does the same")]
    pub fn float(self) -> f64 {
        match self {
            Self::Whole(number) => number as f64,
            Self::Float(number) => number,
        }
    }
}

impl From<Number> for Value {
    fn from(number: Number) -> Self {
        match number {
            Number::Whole(number) => match i64::try_from(number) {
                Ok(number) => number.into(),
                Err(_) => number.into(),
            },
            Number::Float(number) => number.into(),
        }
    }
}

pub(super) fn text(value: &Value) -> Result<String, Error> {
    if value.kind() == ValueKind::Bool {
        return Ok(if value.is_true() { "True" } else { "False" }.into());
    }
    match Number::of(value) {
        Some(Number::Whole(number)) => Ok(number.to_string()),
        Some(Number::Float(number)) => Ok(float(number)),
        None => Err(too_large()),
    }
}

/// Python has whole numbers of any size. Depaper has 128 bits.
pub(super) fn too_large() -> Error {
    failed("the number is too large")
}

/// The shortest text that gives the same number again.
pub(super) fn float(number: f64) -> String {
    if number.is_nan() {
        return "nan".into();
    }
    if number.is_infinite() {
        return if number > 0.0 { "inf" } else { "-inf" }.into();
    }
    let scientific = format!("{number:e}");
    let (digits, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or_default();
    if (-4..16).contains(&exponent) || number == 0.0 {
        let text = number.to_string();
        return match text.contains('.') {
            true => text,
            false => text + ".0",
        };
    }
    format!("{digits}e{}", with_sign(exponent))
}

/// Two digits at least, as in `1e+16`.
pub(super) fn with_sign(exponent: i32) -> String {
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{:02}", exponent.unsigned_abs())
}

/// `int(text, base)`
pub(super) fn parse_whole(text: &str, base: u32) -> Option<i128> {
    let text = text.trim();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let lower = digits.to_ascii_lowercase();
    let prefix = [("0x", 16), ("0o", 8), ("0b", 2)]
        .into_iter()
        .find(|(prefix, of)| lower.starts_with(prefix) && (base == 0 || base == *of));
    let (digits, base) = match prefix {
        Some((prefix, base)) => {
            let digits = &lower[prefix.len()..];
            (digits.strip_prefix('_').unwrap_or(digits), base)
        }
        None if base == 0 => {
            let is_zero = lower.trim_matches(['0', '_']).is_empty();
            if lower.starts_with('0') && !is_zero {
                return None;
            }
            (&*lower, 10)
        }
        None => (&*lower, base),
    };
    if !(2..=36).contains(&base) {
        return None;
    }
    let digits = without_underscores(digits)?;
    let digits: String = digits
        .chars()
        .map(|digit| super::characters::decimal(digit).unwrap_or(digit))
        .collect();
    if digits.starts_with(['+', '-']) {
        return None;
    }
    i128::from_str_radix(&digits, base)
        .ok()
        .map(|number| sign * number)
}

/// `float(text)`
pub(super) fn parse_float(text: &str) -> Option<f64> {
    let text = without_underscores(text.trim())?;
    let is_known = text
        .chars()
        .all(|c| c.is_ascii_digit() || "+-.eE".contains(c));
    let word = text.trim_start_matches(['+', '-']).to_ascii_lowercase();
    let is_word = matches!(&*word, "inf" | "infinity" | "nan");
    match is_known || is_word {
        true => text.parse().ok(),
        false => None,
    }
}

/// Python allows one `_` between two digits.
fn without_underscores(text: &str) -> Option<String> {
    if text.starts_with('_') || text.ends_with('_') || text.contains("__") {
        return None;
    }
    Some(text.replace('_', ""))
}

/// `round(number, places)`: the half goes to the even neighbor.
pub(super) fn rounded(number: f64, places: i64) -> f64 {
    if !number.is_finite() {
        return number;
    }
    match usize::try_from(places) {
        // No number has more digits than that.
        Ok(places) if places > 400 => number,
        Ok(places) => format!("{number:.places$}").parse().unwrap_or(number),
        Err(_) => {
            let power = 10_f64.powi(i32::try_from(-places).unwrap_or(i32::MAX));
            match power.is_finite() {
                true => (number / power).round_ties_even() * power,
                false => 0.0,
            }
        }
    }
}
