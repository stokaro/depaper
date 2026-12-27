//! Mails. The crate `depaper-office` reads and draws them, like office files.

use std::path::Path;

use depaper_office::{Envelope, MailLayout, Missing, convert_mail};
use jiff::tz::TimeZone;

use super::context::Context;
use super::office::{Contents, drawn, limited, refused, write};
use super::properties::Property;
use super::viewer::Viewer;
use super::words::Text;
use crate::error::{Error, FileError, Result};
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

/// The name of a file of the mail in the private folder.
pub fn part(number: usize) -> String {
    format!("part-{number}")
}

/// Writes the files of the mail into the folder, see [`part`].
pub fn files(context: &Context<'_>, input: &Path, zone: &TimeZone) -> Result<Envelope> {
    let write = |number, content: &[u8]| std::fs::write(context.file(&part(number)), content);
    depaper_office::take_mail_apart(input, zone, write).map_err(refused)
}

/// Reads the list of [`headers_as_text`]. A header that nobody can read has an empty
/// envelope.
pub fn headers(input: &Path, zone: &TimeZone) -> Result<Vec<Envelope>> {
    let headers: Vec<Vec<u8>> = serde_json::from_reader(std::fs::File::open(input)?)
        .map_err(|error| Error::answer("Depaper", error))?;
    let headers = headers.iter();
    Ok(headers
        .map(|header| depaper_office::read_mail_header(header, zone))
        .collect())
}

pub fn headers_as_text(headers: &[Vec<u8>]) -> Vec<u8> {
    serde_json::to_vec(headers).expect("a list of bytes is JSON")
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
