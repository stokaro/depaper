//! Connects the worker's files and ArcForge directories to Uturis.
//! The worker still enforces the memory and time limits for the whole conversion.

mod log;
mod package;

use jiff::tz::TimeZone;
pub use log::LogLine;
pub use package::Package as Directory;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use uturis_base::{Limits, Stop};
pub use uturis_office::{
    Converted, Damage, Envelope, Error, HeaderLine, Kind, Mail, MailFile, MailLayout, Missing,
    Names, Property, Recognized, Result, read_mail_header,
};
use uturis_office::{Input, package::Budget};

fn mail_file<T>(file: &Path, work: impl FnOnce(Input<'_>) -> Result<T>) -> Result<T> {
    let stop = Stop::new();
    let limits = Limits::none();
    let bytes = uturis_office::read_file(&mut File::open(file)?, &limits, &stop)?;
    work(Input::new(&bytes, &limits, &stop)?)
}

/// What a reader needs of a file that is a package, beside its parts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Needs {
    /// Its library opens the package again.
    WholeFile,
    /// The first bytes, which say what the file is. A talk with many photos is not in the memory
    /// as a whole then.
    Start,
}

/// The longest sign at the start of a file that a reader looks for.
const START: u64 = 8;

fn office_file<T>(
    file: &Path,
    needs: Needs,
    work: impl FnOnce(Input<'_, Vec<u8>>) -> Result<T>,
) -> Result<T> {
    let clean = package::without_trailer(file)?;
    let path = clean.as_ref().map_or(file, tempfile::NamedTempFile::path);
    let stop = Stop::new();
    let limits = Limits::none();
    let directory = package::Package::open(path);
    let mut content = File::open(path)?;
    let mut bytes = Vec::new();
    if directory.is_some() && needs == Needs::Start {
        content.take(START).read_to_end(&mut bytes)?;
    } else {
        bytes = uturis_office::read_file(&mut content, &limits, &stop)?;
    }
    let input = Input::from_vec(bytes, &limits, &stop)?;
    let Some(directory) = directory else {
        return work(input);
    };
    // Each reader has a limit for the part that it asks for, and says so in the report. The
    // child process has the limit for all of them together. A limit here would refuse a file
    // because of one large part that nobody needs.
    let budget = Budget {
        part: u64::MAX,
        total: u64::MAX,
        ..Budget::default()
    };
    let parts =
        uturis_office::package::Package::open(&directory, budget, &stop).map_err(Error::Package)?;
    work(input.with_parts(&parts))
}

/// Reads a file and draws it.
///
/// # Errors
///
/// The file is damaged, is no file of this kind, is too old, or needs a
/// password.
pub fn convert(file: &Path, kind: Kind) -> Result<Converted> {
    let needs = match kind {
        Kind::Ods | Kind::Odp | Kind::Odg => Needs::Start,
        _ => Needs::WholeFile,
    };
    office_file(file, needs, |input| {
        uturis_office::convert_owned(input, kind)
    })
}

/// Reads a mail and draws it. Times are shown in `zone`.
///
/// # Errors
///
/// The file is no mail, or the mail has no sender.
pub fn convert_mail(file: &Path, layout: MailLayout, zone: &TimeZone) -> Result<Mail> {
    mail_file(file, |input| {
        uturis_office::convert_mail(input, layout, zone)
    })
}

/// What a mail says about itself, and its files. Each file goes to `take` with its
/// number in the list, so that not all of them are in memory. `zone` is for a time
/// without one.
///
/// # Errors
///
/// The file is no mail, or `take` had a problem.
pub fn take_mail_apart(
    file: &Path,
    zone: &TimeZone,
    take: impl FnMut(usize, &[u8]) -> std::io::Result<()>,
) -> Result<Envelope> {
    mail_file(file, |input| {
        uturis_office::take_mail_apart(input, zone, take)
    })
}

/// The lines in the header of a mail, its attachments and its time. `zone` is for
/// a time without one. A file that nobody can read has an empty list.
#[must_use]
pub fn mail_properties(file: &Path, zone: &TimeZone) -> Vec<HeaderLine> {
    mail_file(file, |input| uturis_office::mail_properties(input, zone)).unwrap_or_default()
}

/// What a file says about itself: the title, the times, the numbers of pages and
/// words, and others. A file that nobody can read has an empty list.
#[must_use]
pub fn properties(file: &Path) -> Vec<Property> {
    office_file(file, Needs::Start, |input| {
        uturis_office::properties(input.as_borrowed())
    })
    .unwrap_or_default()
}

/// Looks into a file for which `file` has no clear answer. The result is
/// nothing if it is no office file.
#[must_use]
pub fn recognize(file: &Path) -> Option<Recognized> {
    office_file(file, Needs::Start, |input| {
        uturis_office::recognize(input.as_borrowed())
    })
    .ok()
    .flatten()
}
