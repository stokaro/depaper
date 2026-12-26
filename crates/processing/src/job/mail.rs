//! Mails. The crate `depaper-office` reads and draws them, like office files.

use std::path::Path;

use depaper_office::{MailLayout, Missing, convert_mail};
use jiff::tz::TimeZone;

use super::context::Context;
use super::office::{Contents, drawn, limited, refused, write};
use super::properties::Property;
use super::viewer::Viewer;
use super::words::Text;
use crate::error::{FileError, Result};
use crate::processing::MOST_TEXT;

/// Writes the PDF to `output`.
pub fn convert(
    viewer: &Viewer,
    context: &Context<'_>,
    input: &Path,
    output: &Path,
    layout: MailLayout,
    zone: &TimeZone,
) -> Result<Contents> {
    let mail = convert_mail(input, layout, zone).map_err(refused)?;
    if mail.text.len() as u64 > MOST_TEXT {
        return Err(FileError::TextTooLong { limit: MOST_TEXT }.into());
    }
    write(viewer, &mail.pages, output)?;
    drop(mail.pages);
    let pages = Text::new(&drawn(viewer, context, output)?);
    // The pages have words that the mail does not have, such as the labels.
    let not_drawn = Text::new(&mail.shown).lost_in(&[&pages], |_| true);
    let mut missing = mail.missing;
    missing.extend((not_drawn.count > 0).then_some(Missing::WordsOnlyInText(not_drawn)));
    Ok(Contents {
        text: mail.text,
        created: mail.created,
        missing: limited(missing),
    })
}

/// The header of the mail, in the form for the details of a stored file.
pub fn properties(input: &Path, zone: &TimeZone) -> Vec<Property> {
    let lines = depaper_office::mail_properties(input, zone).into_iter();
    let property = |line: depaper_office::HeaderLine| Property {
        namespace: String::new(),
        prefix: line.prefix,
        key: line.key,
        value: line.value,
    };
    lines.map(property).collect()
}
