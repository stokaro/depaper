//! Names of fields, and the values of the ones that are not text.

use depaper_texts::Text;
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
                | Self::ChoiceLabel
                | Self::BarcodeValue
                | Self::BarcodeFormat
                | Self::NameOf(Named::NoteAuthor | Named::CustomField)
        )
    }
}

pub(super) fn number(name: &str, field: NumberField, text: &str) -> Result<Node, Text> {
    match text {
        "*" => Ok(Node::Has(field)),
        _ => whole_number(name, text).map(|number| Node::Range(field, number, number)),
    }
}

fn whole_number(name: &str, text: &str) -> Result<i64, Text> {
    let is_number = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let (field, written) = (name.to_owned(), text.to_owned());
    match text.parse() {
        Ok(number) if is_number => Ok(number),
        Err(_) if is_number => Err(Text::QueryNumberTooLarge {
            field,
            text: written,
        }),
        _ => Err(Text::QueryNoNumber {
            field,
            text: written,
        }),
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
) -> Result<Node, Text> {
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
) -> Result<Node, Text> {
    let period = dates::read(text, now, is_quoted).ok_or_else(|| wrong_date(name, text))?;
    Ok(within(field, Some(&period), Some(&period)))
}

/// Both brackets include the whole periods at the ends.
pub(super) fn date_range(
    name: &str,
    field: NumberField,
    range: &Range<'_>,
    now: &ZonedDateTime,
) -> Result<Node, Text> {
    let plain = |text| {
        let inside = str::strip_prefix(text, '\'').and_then(|text| text.strip_suffix('\''));
        inside.unwrap_or(text)
    };
    let (start, end) = (plain(range.start), plain(range.end));
    let ends = dates::read_range(start, end, now);
    let [first, last] = ends.map_err(|text| wrong_date(name, text))?;
    // v3.6.3 takes the one or the other year here, depending on the day of the
    // search.
    if let (Some(first), Some(last)) = (&first, &last)
        && first.lacks_year
        && last.is_year()
    {
        return Err(Text::QueryYearMissing {
            field: name.into(),
            text: start.into(),
            year: last.last_year().to_string(),
            end: end.into(),
        });
    }
    Ok(within(field, first.as_ref(), last.as_ref()))
}

fn wrong_date(name: &str, text: &str) -> Text {
    let (field, text) = (name.into(), text.into());
    Text::QueryNoDate { field, text }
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

#[cfg(test)]
mod tests {
    use jiff::ToSpan;
    use jiff::civil::Date;

    use super::*;

    /// The first and the last day of a range.
    fn days_of(range: &str, today: &str) -> String {
        let now = format!("{today}T10:20:30[Europe/Berlin]").parse().unwrap();
        let (start, end) = range.split_once(" to ").unwrap();
        let includes = [true, true];
        let range = Range {
            start,
            end,
            includes,
        };
        match date_range("created", NumberField::Created, &range, &now) {
            Ok(Node::Range(_, first, last)) => {
                let day = |days: i64| Date::constant(1970, 1, 1) + days.days();
                format!("{} {}", day(first), day(last))
            }
            Ok(other) => format!("{other:?}"),
            Err(problem) => problem.to_string(),
        }
    }

    #[test]
    fn only_a_start_behind_the_end_changes_its_place() {
        for (range, expected) in [
            ("2024-05 to 2024", "2024-05-01 2024-12-31"),
            ("2024-05-31 to 2024", "2024-05-31 2024-12-31"),
            ("2024 to 2024-05", "2024-01-01 2024-05-31"),
            ("2024 to 2024", "2024-01-01 2024-12-31"),
            ("today to this month", "2026-05-06 2026-05-31"),
            ("yesterday to this month", "2026-05-05 2026-05-31"),
            ("this month to today", "2026-05-01 2026-05-06"),
            ("now to december", "2026-05-06 2026-12-31"),
            ("now to may", "2026-05-06 2026-05-31"),
            ("today to 2026-12", "2026-05-06 2026-12-31"),
            ("today to 2026-05", "2026-05-06 2026-05-31"),
            ("today to 2026-04", "2026-04-01 2026-05-06"),
            ("today to yesterday", "2026-05-05 2026-05-06"),
            ("2025 to 2024", "2024-01-01 2025-12-31"),
            ("2024-05 to 2023", "2023-01-01 2024-05-31"),
        ] {
            assert_eq!(days_of(range, "2026-05-06"), expected, "{range}");
        }
    }

    #[test]
    fn february_29_uses_the_year_of_the_start() {
        for today in ["2026-05-20", "2028-05-20", "2029-01-01"] {
            assert_eq!(days_of("2028-02 to feb 29", today), "2028-02-01 2028-02-29");
            let wrong = days_of("2027-02 to feb 29", today);
            assert!(wrong.contains("not a date"), "{wrong}");
        }
    }

    /// The rule fits about 4,900 answers of v3.6.3, with its clock on five days of
    /// 2026.
    #[test]
    fn a_month_without_a_year_follows_the_other_end() {
        for (today, range, expected) in [
            // This year, and a start that is later goes back.
            ("2026-05-20", "february to june", "2026-02-01 2026-06-30"),
            ("2026-05-20", "october to march", "2025-10-01 2026-03-31"),
            ("2026-12-24", "october to march", "2025-10-01 2026-03-31"),
            ("2026-02-10", "december to january", "2025-12-01 2026-01-31"),
            ("2026-05-20", "may to may", "2026-05-01 2026-05-31"),
            // The start gets the year of the end.
            ("2026-05-20", "may to june 2024", "2024-05-01 2024-06-30"),
            (
                "2026-05-20",
                "december to january 2024",
                "2023-12-01 2024-01-31",
            ),
            ("2026-05-20", "october to 2026-03", "2025-10-01 2026-03-31"),
            ("2026-05-20", "october to today", "2025-10-01 2026-05-20"),
            ("2026-05-20", "march 2024 to 2024", "2024-03-01 2024-12-31"),
            ("2026-05-20", "2025 to march", "2025-01-01 2026-03-31"),
            // The end gets this year, and goes on if it is too early.
            ("2026-05-20", "june 2024 to may", "2024-06-01 2026-05-31"),
            ("2026-05-20", "2026-10 to march", "2026-10-01 2027-03-31"),
            (
                "2026-05-20",
                "october 2027 to march",
                "2027-10-01 2028-03-31",
            ),
            (
                "2026-05-20",
                "march 2028 to october",
                "2028-03-01 2028-10-31",
            ),
            ("2026-12-24", "today to january", "2026-12-24 2027-01-31"),
            // The same for days.
            ("2026-12-24", "dec 24 to dec 25", "2026-12-24 2026-12-25"),
            ("2026-12-24", "'1 jan' to '31 dec'", "2026-01-01 2026-12-31"),
            ("2026-12-24", "dec 24 to jan 5", "2025-12-24 2026-01-05"),
            (
                "2026-12-24",
                "dec 24 to jan 5 2025",
                "2024-12-24 2025-01-05",
            ),
            ("2026-12-24", "2025-12-24 to jan 5", "2025-12-24 2026-01-05"),
            ("2026-05-20", "may 15 to may", "2026-05-15 2026-05-31"),
            ("2026-05-20", "feb 29 to 2024-05", "2024-02-29 2024-05-31"),
        ] {
            assert_eq!(days_of(range, today), expected, "{range} on {today}");
        }
        let wrong = days_of("feb 29 to may", "2026-05-20");
        assert!(wrong.contains("\"feb 29\" is not a date."), "{wrong}");
        for (range, right) in [
            ("november to 2026", "[november 2026 to 2026]"),
            ("mar 5 to last year", "[mar 5 2025 to last year]"),
            ("'24 dec' to 'this year'", "[24 dec 2026 to this year]"),
        ] {
            let wrong = days_of(range, "2026-05-20");
            assert!(wrong.contains(right), "{range}: {wrong}");
            let right = days_of(right.trim_matches(['[', ']']), "2026-05-20");
            assert!(right.starts_with("202"), "{range}: {right}");
        }
        let wrong = days_of("february to foo", "2026-05-20");
        assert!(wrong.contains("\"foo\" is not a date."), "{wrong}");
    }
}
