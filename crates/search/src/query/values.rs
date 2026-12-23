//! Names of fields, and the values of the ones that are not text.

use jiff::ZonedDateTime;

use super::{Named, Node, NumberField, TextField, dates};
use dates::Period;

/// A field that a query can name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Text(TextField),
    Checksum,
    Number(NumberField),
    /// A date or a time.
    Date(NumberField),
}

const NAMES: [(&str, Field); 24] = [
    ("title", Field::Text(TextField::Title)),
    ("content", Field::Text(TextField::Content)),
    (
        "correspondent",
        Field::Text(TextField::NameOf(Named::Correspondent)),
    ),
    (
        "document_type",
        Field::Text(TextField::NameOf(Named::DocumentType)),
    ),
    ("type", Field::Text(TextField::NameOf(Named::DocumentType))),
    (
        "storage_path",
        Field::Text(TextField::NameOf(Named::StoragePath)),
    ),
    ("path", Field::Text(TextField::NameOf(Named::StoragePath))),
    ("tag", Field::Text(TextField::NameOf(Named::Tag))),
    ("original_filename", Field::Text(TextField::OriginalName)),
    ("notes.note", Field::Text(TextField::Note)),
    ("notes", Field::Text(TextField::Note)),
    (
        "notes.user",
        Field::Text(TextField::NameOf(Named::NoteAuthor)),
    ),
    ("custom_fields.value", Field::Text(TextField::CustomValue)),
    ("custom_fields", Field::Text(TextField::CustomValue)),
    (
        "custom_fields.name",
        Field::Text(TextField::NameOf(Named::CustomField)),
    ),
    ("barcodes.value", Field::Text(TextField::BarcodeValue)),
    ("barcodes", Field::Text(TextField::BarcodeValue)),
    ("barcodes.format", Field::Text(TextField::BarcodeFormat)),
    ("checksum", Field::Checksum),
    ("asn", Field::Number(NumberField::SerialNumber)),
    ("page_count", Field::Number(NumberField::PageCount)),
    ("num_notes", Field::Number(NumberField::NoteCount)),
    ("created", Field::Date(NumberField::Created)),
    ("added", Field::Date(NumberField::Added)),
];

const MODIFIED: (&str, Field) = ("modified", Field::Date(NumberField::Modified));

/// A field at the start of the text with something behind the colon, and the
/// length of the name with the colon.
pub(super) fn field(text: &str) -> Option<(&'static str, Field, usize)> {
    let end = text.find(|character: char| !matches!(character, 'a'..='z' | '_' | '.'))?;
    let value = text[end..].strip_prefix(':')?;
    if value.is_empty() || value.starts_with(char::is_whitespace) {
        return None;
    }
    let mut names = NAMES.iter().chain([&MODIFIED]);
    let (name, field) = names.find(|(name, _)| *name == &text[..end])?;
    Some((name, *field, end + 1))
}

impl TextField {
    /// Whether a pattern can search it, and `*` alone.
    pub fn allows_patterns(self) -> bool {
        !matches!(
            self,
            Self::Note
                | Self::CustomValue
                | Self::BarcodeValue
                | Self::BarcodeFormat
                | Self::NameOf(Named::NoteAuthor | Named::CustomField)
        )
    }
}

pub(super) fn number(name: &str, field: NumberField, text: &str) -> Result<Node, String> {
    match text {
        "*" => Ok(Node::Has(field)),
        _ => whole_number(name, text).map(|number| Node::Range(field, number, number)),
    }
}

fn whole_number(name: &str, text: &str) -> Result<i64, String> {
    let is_number = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let wrong = |problem: &str| format!("{name}: \"{text}\" is {problem}");
    match text.parse() {
        Ok(number) if is_number => Ok(number),
        Err(_) if is_number => Err(wrong("too large.")),
        _ => Err(wrong(
            "not a whole number. Write for example 100, [100 to 200] or *.",
        )),
    }
}

/// The two ends of a range as the user wrote them, and whether each one
/// belongs to it.
pub(super) struct Range<'a> {
    pub start: &'a str,
    pub end: &'a str,
    pub includes: [bool; 2],
}

pub(super) fn number_range(
    name: &str,
    field: NumberField,
    range: &Range<'_>,
) -> Result<Node, String> {
    let read = |text: &str| match text {
        "" => Ok(None),
        text => whole_number(name, text).map(Some),
    };
    let (start, end) = (read(range.start)?, read(range.end)?);
    let first = start.map(|start| start.saturating_add(i64::from(!range.includes[0])));
    let last = end.map(|end| end.saturating_sub(i64::from(!range.includes[1])));
    let (first, last) = (first.unwrap_or(0), last.unwrap_or(i64::MAX));
    Ok(match first <= last {
        true => Node::Range(field, first, last),
        false => Node::Nothing,
    })
}

pub(super) fn date(
    name: &str,
    field: NumberField,
    text: &str,
    now: &ZonedDateTime,
    is_quoted: bool,
) -> Result<Node, String> {
    let period = dates::read(text, now, is_quoted).ok_or_else(|| wrong_date(name, text))?;
    Ok(within(field, Some(&period), Some(&period)))
}

/// Both brackets include the whole periods at the ends.
pub(super) fn date_range(
    name: &str,
    field: NumberField,
    range: &Range<'_>,
    now: &ZonedDateTime,
) -> Result<Node, String> {
    let read = |text: &str| {
        let value = text
            .strip_prefix('\'')
            .and_then(|text| text.strip_suffix('\''));
        match value.unwrap_or(text) {
            "" => Ok(None),
            value => match dates::read(value, now, true) {
                Some(period) => Ok(Some(period)),
                None => Err(wrong_date(name, text)),
            },
        }
    };
    let (start, end) = (read(range.start)?, read(range.end)?);
    Ok(match (&start, &end) {
        (Some(first), Some(last)) if first.start > last.start => {
            within(field, Some(last), Some(first))
        }
        _ => within(field, start.as_ref(), end.as_ref()),
    })
}

fn wrong_date(name: &str, text: &str) -> String {
    format!(
        "{name}: \"{text}\" is not a date. Write for example 2005, 2005-03, 2005-03-04, today, \
         \"last monday\" or [2005 to 2009]."
    )
}

/// From the start of the first period to the end of the last one.
fn within(field: NumberField, first: Option<&Period>, last: Option<&Period>) -> Node {
    let start = first.map(|period| &period.start);
    // The last moment of the period.
    let end = last.map(|period| period.end.timestamp().as_microsecond() - 1);
    let (start, end) = match field {
        NumberField::Created => {
            let zone = last.map(|period| period.end.time_zone().clone());
            let end = end.zip(zone).and_then(|(end, zone)| {
                let end = jiff::Timestamp::from_microsecond(end).ok()?;
                Some(days(&end.to_zoned_datetime(zone)))
            });
            (start.map(days), end)
        }
        _ => (start.map(|start| start.timestamp().as_microsecond()), end),
    };
    Node::Range(field, start.unwrap_or(i64::MIN), end.unwrap_or(i64::MAX))
}

/// The days between 1970 and the date.
fn days(time: &ZonedDateTime) -> i64 {
    let first = jiff::civil::Date::constant(1970, 1, 1);
    let span = first.until(time.date());
    span.map_or(0, |span| i64::from(span.get_days()))
}
