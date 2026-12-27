//! The data of a document that the texts of a workflow can use: the title that it gives,
//! and what it writes into a mail or a webhook.
//!
//! The language is the one of the names for files, but the variables are others. A name
//! here is the whole text and no part of a path, so `A/B` stays as it is. Only the texts in
//! custom fields are cleaned, because the templates of paperless-ngx v3.6.3 count on it.

use jiff::civil::{Date, DateTime};
use minijinja::Value;
use serde::{Deserialize, Serialize};

use crate::Failure;
use crate::document::{CustomField, dates, fields_by_name};
use crate::template::placeholder::without_marks;
use crate::template::{self, text_of_user};

/// Everything that a template of a workflow can know. Somebody without a correspondent, for
/// example, has an empty text here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placeholders {
    pub correspondent: String,
    pub document_type: String,
    pub owner_username: String,
    /// The time of the import, where the server is.
    pub added: DateTime,
    /// The seconds from UTC to the time there.
    pub added_offset: i32,
    /// At the start of an import, nobody knows the date yet. Then a template that asks for it
    /// fails.
    pub created: Option<Date>,
    /// The names of the files without their endings. A new document has no name in the media
    /// folder yet.
    pub original_filename: String,
    pub filename: String,
    pub custom_fields: Vec<CustomField>,
    /// A title that is made at the start of an import cannot use these.
    pub document: Option<DocumentPlaceholders>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentPlaceholders {
    pub title: String,
    /// The address of the document in the web interface.
    pub url: String,
    pub id: String,
}

const DOCUMENT: [&str; 3] = ["doc_title", "doc_url", "doc_id"];

const CREATED: [&str; 7] = [
    "created",
    "created_year",
    "created_year_short",
    "created_month",
    "created_month_name",
    "created_month_name_short",
    "created_day",
];

const ADDED: [&str; 7] = [
    "added",
    "added_year",
    "added_year_short",
    "added_month",
    "added_month_name",
    "added_month_name_short",
    "added_day",
];

/// The other names.
const OTHERS: [&str; 8] = [
    "correspondent",
    "document_type",
    "owner_username",
    "added_time",
    "created_time",
    "original_filename",
    "filename",
    "custom_fields",
];

/// Refuses a template with a mistake in its form, or with a name that no document has.
pub(crate) fn check(template: &str) -> Result<(), Failure> {
    let known = [&DOCUMENT[..], &CREATED, &ADDED, &OTHERS].concat();
    template::check_names(template, &known)
}

/// See [`Runner::text`](crate::Runner::text).
pub(crate) fn text(template: &str, placeholders: &Placeholders) -> Result<String, Failure> {
    let text = template::evaluate(template, placeholders.values())?;
    Ok(without_marks(&text).into_owned())
}

impl Placeholders {
    /// The time as ISO 8601 writes it, for example `2026-03-09T14:05:00.250000+01:00`.
    fn added(&self) -> String {
        let time = self.added.strftime("%Y-%m-%dT%H:%M:%S");
        let part = match self.added.subsec_nanosecond() / 1000 {
            0 => String::new(),
            microseconds => format!(".{microseconds:06}"),
        };
        let sign = if self.added_offset < 0 { '-' } else { '+' };
        let offset = self.added_offset.unsigned_abs();
        let (hours, minutes, seconds) = (offset / 3600, offset / 60 % 60, offset % 60);
        let seconds = match seconds {
            0 => String::new(),
            // A few places had such an offset before 1950.
            seconds => format!(":{seconds:02}"),
        };
        format!("{time}{part}{sign}{hours:02}:{minutes:02}{seconds}")
    }

    fn values(&self) -> Value {
        let mut all = vec![
            ("correspondent", text_of_user(&self.correspondent)),
            ("document_type", text_of_user(&self.document_type)),
            ("owner_username", text_of_user(&self.owner_username)),
            ("original_filename", text_of_user(&self.original_filename)),
            ("filename", text_of_user(&self.filename)),
            ("custom_fields", fields_by_name(&self.custom_fields)),
        ];
        all.extend(dates(ADDED, self.added.date()));
        all.extend([
            ("added", self.added().into()),
            (
                "added_time",
                self.added.strftime("%H:%M").to_string().into(),
            ),
        ]);
        if let Some(day) = self.created {
            all.extend(dates(CREATED, day));
            all.push(("created_time", "00:00".into()));
        }
        if let Some(document) = &self.document {
            let DocumentPlaceholders { title, url, id } = document;
            let values = [title, url, id].map(|text| text_of_user(text));
            all.extend(DOCUMENT.into_iter().zip(values));
        }
        // The last value of a name counts.
        Value::from_pairs(all)
    }
}
