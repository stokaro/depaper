//! The error of the database library, without the values of a row.
//!
//! PostgreSQL adds the whole row to the details when it refuses one, and MariaDB repeats a
//! value in the message. Such a value can be the text of a document or a secret, and each
//! error can get into a log that others read. So [`Error`](crate::Error) has the one of the
//! library only in this form. Nobody can print a value by mistake, also not with `{:?}`.

use std::borrow::Cow;
use std::fmt;

use sqlx::error::DatabaseError;

pub struct Reason(sqlx::Error);

impl From<sqlx::Error> for Reason {
    fn from(error: sqlx::Error) -> Self {
        Self(error)
    }
}

impl Reason {
    /// Only for questions about the error. Its texts can have values.
    pub(crate) fn error(&self) -> &sqlx::Error {
        &self.0
    }

    /// What the database has answered, if it has.
    pub(crate) fn answer(&self) -> Option<&(dyn DatabaseError + 'static)> {
        match &self.0 {
            sqlx::Error::Database(answer) => Some(&**answer),
            _ => None,
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = self.0.to_string();
        let can_have_values = match &self.0 {
            sqlx::Error::Database(answer) => is_about_values(&answer.code().unwrap_or_default()),
            sqlx::Error::Decode(_) | sqlx::Error::ColumnDecode { .. } => true,
            _ => false,
        };
        formatter.write_str(&match can_have_values {
            true => without_values(&text),
            false => text.into(),
        })
    }
}

impl fmt::Debug for Reason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Reason({self})")
    }
}

impl std::error::Error for Reason {
    /// The text has all others already.
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.0 {
            sqlx::Error::Io(error) => Some(error),
            _ => None,
        }
    }
}

/// The classes of the SQL standard for a wrong value and for a refused row, and the one that
/// MariaDB uses for everything without a class. SQLite has numbers and repeats no value.
fn is_about_values(code: &str) -> bool {
    ["22", "23", "HY"]
        .iter()
        .any(|class| code.starts_with(class))
        && code.len() == 5
}

/// After these words, the text in quotation marks is a name and not a value.
const NAMED: [&str; 9] = [
    "column",
    "constraint",
    "encoding",
    "function",
    "index",
    "key",
    "relation",
    "table",
    "type",
];

/// Puts `[value]` in the place of each value. A value can have quotation marks too, so this
/// rather takes too much away.
fn without_values(message: &str) -> Cow<'_, str> {
    let mut from = 0;
    while let Some(place) = message[from..].find(['\'', '"']) {
        let start = from + place;
        let (before, quoted) = message.split_at(start);
        let (mark, inside) = quoted.split_at(1);
        let word = before.trim_end().rsplit(' ').next().unwrap_or_default();
        if NAMED.contains(&word) {
            // Without its end, the rest is a name.
            let Some(end) = inside.find(mark) else { break };
            from = start + 1 + end + 1;
            continue;
        }
        // MariaDB says the name of the key or of the column after the value.
        let end = inside.rfind(&format!("{mark} for "));
        let end = end.or_else(|| inside.rfind(mark)).unwrap_or(inside.len());
        let rest = inside.get(end + 1..).unwrap_or_default();
        return format!("{before}[value]{rest}").into();
    }
    message.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_not_in_the_text() {
        for (message, expected) in [
            (
                "Duplicate entry 'O'Brien \"x\"-1' for key 'depaper_tags.name'",
                "Duplicate entry [value] for key 'depaper_tags.name'",
            ),
            (
                r"Incorrect string value: '\xF0\x9F' for column `a`.`b`.`content` at row 1",
                "Incorrect string value: [value] for column `a`.`b`.`content` at row 1",
            ),
            (
                "Truncated incorrect DOUBLE value: 'my secret'",
                "Truncated incorrect DOUBLE value: [value]",
            ),
            (
                "invalid input syntax for type integer: \"my \"secret\"",
                "invalid input syntax for type integer: [value]",
            ),
            (
                "value \"99999999999\" is out of range for type integer",
                "value [value] is out of range for type integer",
            ),
            ("a value that ends 'here", "a value that ends [value]"),
        ] {
            assert_eq!(without_values(message), expected);
        }
        for message in [
            "Data too long for column 'content' at row 1",
            "duplicate key value violates unique constraint \"depaper_tags_name\"",
            "new row for relation \"a\" violates check constraint \"b\"",
            "null value in column \"name\" of relation \"a\" violates not-null constraint",
            "value too long for type character varying(128)",
            "UNIQUE constraint failed: depaper_tags.name",
            "a name without an end in column 'a",
            "",
        ] {
            assert_eq!(without_values(message), message);
        }
    }

    #[test]
    fn only_some_answers_are_about_values() {
        for code in ["22P02", "22007", "23505", "23000", "HY000"] {
            assert!(is_about_values(code), "{code}");
        }
        // The last three are the numbers of SQLite.
        for code in ["42P01", "42S02", "28P01", "", "2067", "2205", "23"] {
            assert!(!is_about_values(code), "{code}");
        }
    }

    #[test]
    fn a_column_that_cannot_be_read_does_not_show_its_content() {
        let reason = Reason::from(sqlx::Error::ColumnDecode {
            index: "\"data\"".into(),
            source: "invalid type: string \"my secret\", expected a map".into(),
        });
        for text in [reason.to_string(), format!("{reason:?}")] {
            assert!(text.contains("\"data\""), "{text}");
            assert!(!text.contains("secret"), "{text}");
        }
    }
}
