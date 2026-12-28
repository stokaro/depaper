//! Turns the JSON of a field into the value that the old database would have.

use depaper_database::sea_query::Value;
use serde_json::value::RawValue;
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{Date, OffsetDateTime, UtcOffset};

use crate::old::{Column, Kind};

/// Nothing if the value does not fit. A person who reads the message looks for the name of the
/// field and the kind of the value, so neither has the value itself.
pub fn value(column: &Column, json: &RawValue) -> Option<Value> {
    let text = json.get();
    if text == "null" {
        return column.can_be_empty.then_some(Value::String(None));
    }
    let string = || serde_json::from_str::<String>(text).ok();
    Some(match column.kind {
        Kind::Int => serde_json::from_str::<i64>(text).ok()?.into(),
        Kind::Bool => serde_json::from_str::<bool>(text).ok()?.into(),
        Kind::Float => {
            let number = serde_json::from_str::<f64>(text).ok()?;
            number.is_finite().then_some(number)?.into()
        }
        Kind::Text | Kind::Uuid | Kind::Address => string()?.into(),
        Kind::Json => text.into(),
        Kind::Date => {
            let format = format_description!("[year]-[month]-[day]");
            let text = string()?;
            Date::parse(&text, format).ok()?;
            text.into()
        }
        Kind::Time => time(&string()?)?.into(),
    })
}

/// The form of a time in an old SQLite database: in UTC, with six digits behind the seconds.
fn time(text: &str) -> Option<String> {
    let format =
        format_description!("[year]-[month]-[day] [hour]:[minute]:[second].[subsecond digits:6]");
    let time = OffsetDateTime::parse(text, &Rfc3339).ok()?;
    time.checked_to_offset(UtcOffset::UTC)?.format(format).ok()
}

/// How a message names a kind of values.
pub fn name(kind: Kind) -> &'static str {
    match kind {
        Kind::Int => "a whole number",
        Kind::Bool => "true or false",
        Kind::Float => "a number",
        Kind::Text | Kind::Uuid | Kind::Address => "a text",
        Kind::Json => "JSON",
        Kind::Date => "a date such as 2024-05-01",
        Kind::Time => "a time such as 2024-05-01T10:00:00Z",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(kind: Kind, json: &str) -> Option<Value> {
        let json = serde_json::from_str::<Box<RawValue>>(json).unwrap();
        value(&Column::new("a", kind), &json)
    }

    #[test]
    fn a_value_has_to_fit() {
        for (kind, json, wanted) in [
            (Kind::Int, "5", Value::from(5_i64)),
            (Kind::Bool, "true", true.into()),
            (Kind::Float, "1", 1.0.into()),
            (Kind::Text, r#""a\n\"b\"""#, "a\n\"b\"".into()),
            // Nothing changes in it, also not the form of a number.
            (
                Kind::Json,
                r#"{"b": 1.50, "a": null}"#,
                r#"{"b": 1.50, "a": null}"#.into(),
            ),
            (Kind::Date, r#""2024-02-29""#, "2024-02-29".into()),
            (
                Kind::Time,
                r#""2026-12-22T16:44:17.939Z""#,
                "2026-12-22 16:44:17.939000".into(),
            ),
            (
                Kind::Time,
                r#""2026-12-22T00:30:00+02:00""#,
                "2026-12-21 22:30:00.000000".into(),
            ),
        ] {
            assert_eq!(read(kind, json), Some(wanted), "{json}");
        }
        for (kind, json) in [
            (Kind::Int, "1.5"),
            (Kind::Int, "99999999999999999999"),
            (Kind::Int, r#""5""#),
            (Kind::Bool, "1"),
            (Kind::Text, "5"),
            (Kind::Text, "null"),
            (Kind::Date, r#""2024-02-30""#),
            (Kind::Date, r#""2024-02-29T10:00:00Z""#),
            (Kind::Time, r#""2024-02-29 10:00""#),
        ] {
            assert_eq!(read(kind, json), None, "{json}");
        }
        let empty = Column::new("a", Kind::Int).or_empty();
        let null = serde_json::from_str::<Box<RawValue>>("null").unwrap();
        assert_eq!(value(&empty, &null), Some(Value::String(None)));
    }
}
