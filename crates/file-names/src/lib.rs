//! File names from the templates of users, and the texts of their workflows.
//!
//! A template such as `{{ created_year }}/{{ title }}` and the data of a
//! document give a text, and the text gives a name below the folder of the
//! documents. This crate reads no database and no files. A [`Runner`] does the
//! work in a process of its own.

mod document;
mod name;
mod old;
mod runner;
mod template;
mod workflow;

use serde::{Deserialize, Serialize};
use template::placeholder::without_marks;

pub use document::{CustomField, CustomValue, Document, Label};
pub use name::{Refusal, check_length, clean};
pub use old::modern;
pub use runner::{Runner, TASK, child_process};
pub use template::{DateWords, Failure, date_words};
pub use workflow::{DocumentPlaceholders, Placeholders};

/// Whether the template can ask for the text of the document. It is large, so
/// it is not read for the others.
#[must_use]
pub fn needs_content(template: &str) -> bool {
    /// The other fields of `document`. Everything else that a template can do
    /// with it, such as a loop, can reach the text.
    const OTHERS: [&str; 19] = [
        "id",
        "pk",
        "title",
        "page_count",
        "created",
        "added",
        "modified",
        "archive_serial_number",
        "mime_type",
        "checksum",
        "archive_checksum",
        "filename",
        "archive_filename",
        "original_filename",
        "owner",
        "tags",
        "correspondent",
        "document_type",
        "storage_path",
    ];
    let word = |text: &str| {
        let end = text.find(|c: char| c != '_' && !c.is_alphanumeric());
        end.unwrap_or(text.len())
    };
    template.match_indices("document").any(|(start, name)| {
        let rest = &template[start + name.len()..];
        // `document_type` is another variable.
        word(rest) == 0
            && !rest
                .strip_prefix('.')
                .is_some_and(|rest| OTHERS.contains(&&rest[..word(rest)]))
    })
}

/// Why a template gives no name for a document.
#[derive(Debug, thiserror::Error, Serialize, Deserialize)]
pub enum Error {
    #[error(transparent)]
    Template(#[from] Failure),
    #[error(transparent)]
    Name(#[from] Refusal),
    /// The template is perhaps a good one, but nothing can run it.
    #[error(transparent)]
    #[serde(skip)]
    Process(#[from] depaper_child::Error),
}

/// The text of a template, before the rules for names.
///
/// It runs in the process of the caller, so only the number of steps limits the
/// template. A [`Runner`] is for the templates of users.
///
/// # Errors
///
/// If the template has a mistake, or if it needs too many steps.
pub fn text(template: &str, document: &Document) -> Result<String, Failure> {
    let text = template::evaluate(template, document.values())?;
    Ok(without_marks(&text).into_owned())
}

/// See [`Runner::try_out`].
fn try_out(template: &str) -> Result<(), Error> {
    template::check(template)?;
    if !template.contains("custom_fields") {
        return name(template, &Document::example(), false).map(drop);
    }
    // Nobody knows the fields and their types here, so a mistake can be the fault
    // of the example. A way out of the folder is always one of the template.
    for document in [Document::example(), Document::with_fields_of(template)] {
        if let Err(error @ Error::Name(Refusal::Outside)) = name(template, &document, false) {
            return Err(error);
        }
    }
    Ok(())
}

/// See [`Runner::name`].
fn name(template: &str, document: &Document, removes_missing: bool) -> Result<String, Error> {
    let text = template::evaluate(template, document.values())?;
    Ok(name::relative(&text, removes_missing)?)
}
