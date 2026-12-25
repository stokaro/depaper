//! `'%05d' % 7`

use minijinja::value::ValueKind;
use minijinja::{Error, Value};

use super::format::{Spec, aligned, ascii, digits, write_number};
use super::number::Number;
use super::operators::items;
use super::text;
use super::{args::whole, failed};

struct Values {
    /// The values in their order, and whether they came as a tuple.
    all: Vec<Value>,
    next: usize,
    map: Option<Value>,
}

impl Values {
    fn next(&mut self) -> Result<Value, Error> {
        let missing = || failed("the format has more places than values");
        let value = self.all.get(self.next).cloned().ok_or_else(missing)?;
        self.next += 1;
        text::defined(&value)?;
        Ok(value)
    }

    /// `*` takes a number from the values.
    fn count(&mut self, rest: &mut &str) -> Result<Option<i64>, Error> {
        match rest.strip_prefix('*') {
            Some(after) => {
                *rest = after;
                whole(&self.next()?).map(Some)
            }
            None => Ok(digits(rest)?.map(|number| i64::try_from(number).unwrap_or(i64::MAX))),
        }
    }
}

pub(super) fn format(source: &str, given: &Value) -> Result<String, Error> {
    text::defined(given)?;
    let is_tuple = given.is_tuple();
    let mut values = Values {
        all: if is_tuple {
            items(given)?
        } else {
            vec![given.clone()]
        },
        next: 0,
        map: (given.kind() == ValueKind::Map).then(|| given.clone()),
    };
    let mut writer = String::new();
    let mut rest = source;
    while let Some(place) = rest.find('%') {
        writer.push_str(&rest[..place]);
        rest = &rest[place + 1..];
        write(&mut writer, &mut values, &mut rest)?;
    }
    writer.push_str(rest);
    let has_rest = values.next < values.all.len() && values.map.is_none();
    match has_rest && (is_tuple || given.kind() != ValueKind::Seq) {
        true => Err(failed("the format has fewer places than values")),
        false => Ok(writer),
    }
}

fn write(writer: &mut String, values: &mut Values, rest: &mut &str) -> Result<(), Error> {
    let open = || failed("the format ends too early");
    let mut named = None;
    if let Some(after) = rest.strip_prefix('(') {
        let (name, after) = after.split_once(')').ok_or_else(open)?;
        let map = values.map.clone();
        let map = map.ok_or_else(|| failed("a format with names needs a map"))?;
        let value = map.get_item(&name.into())?;
        if value.is_undefined() {
            return Err(failed(format!("the format has no value for `{name}`")));
        }
        named = Some(value);
        *rest = after;
    }
    let mut spec = Spec::default();
    let mut is_left = false;
    while let Some(flag @ ('-' | '+' | ' ' | '#' | '0')) = rest.chars().next() {
        match flag {
            '-' => is_left = true,
            '+' => spec.sign = Some('+'),
            ' ' => spec.sign = spec.sign.or(Some(' ')),
            '#' => spec.is_alternate = true,
            _ => spec.fill = Some('0'),
        }
        *rest = &rest[1..];
    }
    let width = values.count(rest)?.unwrap_or(0);
    is_left |= width < 0;
    spec.width = usize::try_from(width.unsigned_abs()).unwrap_or(usize::MAX);
    if let Some(after) = rest.strip_prefix('.') {
        *rest = after;
        let precision = values.count(rest)?.unwrap_or(0);
        spec.precision = Some(usize::try_from(precision).unwrap_or(0));
    }
    // Python reads and ignores the sizes of C.
    *rest = rest.trim_start_matches(['h', 'l', 'L']);
    let kind = rest.chars().next().ok_or_else(open)?;
    *rest = &rest[kind.len_utf8()..];
    if kind == '%' {
        writer.push('%');
        return Ok(());
    }
    let value = match named {
        Some(value) => value,
        None => values.next()?,
    };
    let align = if is_left { '<' } else { '>' };
    let text = match kind {
        's' => text::of(&value)?,
        'r' => text::shown(&value)?.into(),
        'a' => ascii(&value)?.into(),
        'c' => match (text::plain(&value), Number::of(&value)) {
            (Some(text), _) if text.chars().count() == 1 => text.to_owned().into(),
            (None, Some(Number::Whole(code))) => {
                let code = u32::try_from(code).ok().and_then(char::from_u32);
                let code = code.ok_or_else(|| failed("this number is no character"))?;
                code.to_string().into()
            }
            _ => return Err(failed("`%c` needs one character")),
        },
        _ => {
            let number = Number::of(&value);
            let number = number.ok_or_else(|| failed(format!("`%{kind}` needs a number")))?;
            return write_percent_number(writer, number, spec, kind, is_left);
        }
    };
    let length = spec.precision.unwrap_or(usize::MAX);
    let text: String = text.chars().take(length).collect();
    aligned(writer, &text, align, ' ', spec.width)
}

fn write_percent_number(
    writer: &mut String,
    number: Number,
    mut spec: Spec,
    kind: char,
    is_left: bool,
) -> Result<(), Error> {
    spec.align = Some(match (is_left, spec.fill) {
        (true, _) => '<',
        (false, Some('0')) => '=',
        (false, _) => '>',
    });
    if is_left {
        spec.fill = None;
    }
    let number = match (kind, number) {
        ('d' | 'i' | 'u', Number::Float(float)) => {
            if !float.is_finite() || float.abs() >= 1e38 {
                return Err(super::number::too_large());
            }
            #[expect(clippy::cast_possible_truncation, reason = "the size is checked above")]
            Number::Whole(float.trunc() as i128)
        }
        ('x' | 'X' | 'o', Number::Float(_)) => {
            return Err(failed(format!("`%{kind}` needs a whole number")));
        }
        _ => number,
    };
    spec.kind = Some(match kind {
        'd' | 'i' | 'u' => 'd',
        'o' | 'x' | 'X' | 'e' | 'E' | 'f' | 'F' | 'g' | 'G' => kind,
        _ => return Err(failed(format!("the format `%{kind}` is unknown"))),
    });
    // For whole numbers, the precision is the smallest count of digits.
    if let (Number::Whole(whole), Some(least), Some('d' | 'o' | 'x' | 'X')) =
        (number, spec.precision, spec.kind)
    {
        let digits = match spec.kind {
            Some('o') => format!("{:o}", whole.unsigned_abs()),
            Some('x') => format!("{:x}", whole.unsigned_abs()),
            Some('X') => format!("{:X}", whole.unsigned_abs()),
            _ => whole.unsigned_abs().to_string(),
        };
        let mut inner = String::new();
        inner.push_str(match (whole < 0, spec.sign) {
            (true, _) => "-",
            (false, Some('+')) => "+",
            (false, Some(_)) => " ",
            _ => "",
        });
        if spec.is_alternate {
            inner.push_str(match spec.kind {
                Some('o') => "0o",
                Some('x') => "0x",
                Some('X') => "0X",
                _ => "",
            });
        }
        let digits_missing = least.saturating_sub(digits.len());
        text::fill(&mut inner, '0', digits_missing)?;
        inner.push_str(&digits);
        if spec.align == Some('=') {
            let taken = inner.len();
            let start = inner.len() - digits.len() - digits_missing;
            writer.push_str(&inner[..start]);
            text::fill(writer, '0', spec.width.saturating_sub(taken))?;
            writer.push_str(&inner[start..]);
            return Ok(());
        }
        return aligned(writer, &inner, spec.align.unwrap_or('>'), ' ', spec.width);
    }
    write_number(writer, number, &spec)
}
