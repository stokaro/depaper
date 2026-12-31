//! The work of the child process that reads documents.
//!
//! It lives for one document. It loads PDFium, starts qpdf and Tesseract, and
//! writes its answer into its private folder.

mod archive;
mod archive_fonts;
mod barcodes;
mod borders;
mod check;
mod content;
mod context;
mod convert;
mod document;
mod edit;
mod encode;
mod fonts;
mod free_fonts;
#[cfg(test)]
mod fuzz;
mod gaps;
mod geometry;
mod glyph_names;
mod keep;
mod known;
mod layer;
mod links;
mod logo;
mod loops;
mod losses;
mod lost_letters;
pub mod mail;
mod metadata;
mod named_fonts;
mod office;
mod order;
mod pages;
pub mod pgp;
mod picture;
mod picture_file;
mod pieces;
mod profile;
mod properties;
mod public_lists;
pub mod qpdf;
mod scan;
mod source;
mod svg;
mod tesseract;
mod text_picture;
mod tree;
mod viewer;
mod words;
mod zone;

use std::fs::File;
use std::io::{BufReader, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

use self::context::{Context, Wishes};
pub use self::convert::Converted;
pub use self::logo::LogoKind;
pub use self::named_fonts::UNKNOWN;
pub use self::office::Contents;
pub use self::properties::Property;
pub use self::svg::is_xml;
pub use self::text_picture::read_font;
use self::viewer::Viewer;
use crate::child::Bounds;
use crate::error::{Error, FileError, InstallationError, Result};
use crate::folder::is_full;
use crate::media_type::Source;
use crate::programs::Programs;
use crate::rules::{Facts, Reading};
use crate::settings::Settings;

/// The names of the files in the private folder.
const REQUEST: &str = "request.json";
const ANSWER: &str = "answer.json";
pub const ARCHIVE: &str = "archive.pdf";
pub const PICTURE: &str = "picture.webp";
pub const GRAY: &str = "page.gray";
pub const FORM_PAGE: &str = "form.jpg";
pub const LOGO: &str = "logo";
/// The pages of an office file or a mail.
pub const DRAWN: &str = "drawn.pdf";

#[derive(Debug, Serialize, Deserialize)]
pub struct Request {
    pub programs: Programs,
    pub bounds: Bounds,
    /// How long the work may take.
    pub seconds: f64,
    /// Only read.
    pub input: PathBuf,
    /// The same file, see [`Context::as_pdf`].
    pub named: Option<PathBuf>,
    /// See [`Call::read`](crate::child::Call).
    pub read: Vec<PathBuf>,
    /// The first process for this task ended before it had an answer.
    pub is_second_try: bool,
    pub task: Task,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Task {
    /// Only for a PDF.
    Facts,
    CheckPicture(u64),
    FormPage(i32),
    Barcodes {
        source: Source,
        settings: crate::BarcodeSettings,
    },
    ZonePage {
        source: Source,
        page: i32,
        pixels: Option<u64>,
    },
    Zone {
        size: (u32, u32),
        area: [u32; 4],
        reader: crate::ZoneReader,
    },
    Convert {
        source: Source,
        reading: Reading,
        archive: bool,
        settings: Box<Settings>,
    },
    Picture {
        source: Source,
        /// Counted from 0.
        page: usize,
        /// The largest size in pixels.
        size: (u32, u32),
        pixels: Option<u64>,
        /// For a text.
        font: Option<PathBuf>,
    },
    /// Only for a PDF.
    Properties,
    /// Only for an office file.
    OfficeProperties,
    MailProperties {
        /// For a time without a zone.
        #[serde(with = "jiff::fmt::serde::tz::required")]
        zone: TimeZone,
    },
    /// Looks at the parts of a file that is perhaps an office file.
    Recognize,
    /// Reads an office file and draws it as a PDF.
    Office {
        kind: depaper_office::Kind,
    },
    /// The same for a mail.
    Mail {
        layout: depaper_office::MailLayout,
        /// The one of the server, for the time on the pages.
        #[serde(with = "jiff::fmt::serde::tz::required")]
        zone: TimeZone,
    },
    /// Writes the files of a mail into the folder, see [`mail::part`].
    MailFiles {
        /// For a time without a zone.
        #[serde(with = "jiff::fmt::serde::tz::required")]
        zone: TimeZone,
    },
    /// Read the outer MIME envelope before passing the ciphertext to GnuPG.
    PgpEnvelope {
        #[serde(with = "jiff::fmt::serde::tz::required")]
        zone: TimeZone,
    },
    /// Supply the missing headers of the decrypted part.
    PgpMail {
        limit: u64,
    },
    /// Reads a list of headers without their mails.
    MailHeaders {
        #[serde(with = "jiff::fmt::serde::tz::required")]
        zone: TimeZone,
    },
    /// Checks a logo and writes it again.
    Logo {
        /// The most pixels.
        pixels: Option<u64>,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Answer {
    Facts(Facts),
    PictureChecked,
    Converted(Converted),
    /// The picture is in the folder. This is its size.
    Picture(u32, u32),
    Zone(String),
    Barcodes(Vec<crate::PageCode>),
    Properties(Vec<Property>),
    /// Nothing for another file.
    Recognized(Option<depaper_office::Recognized>),
    /// The PDF of an office file or a mail is in the folder.
    Drawn(Contents),
    MailFiles(depaper_office::Envelope),
    PgpEnvelope(Option<depaper_office::Envelope>),
    PgpMail,
    MailHeaders(Vec<depaper_office::Envelope>),
    /// The logo is in the folder.
    Logo(LogoKind),
}

impl Task {
    pub fn is_for_a_pdf(&self) -> bool {
        match self {
            Self::Facts | Self::FormPage(_) => true,
            Self::Convert { source, .. }
            | Self::Picture { source, .. }
            | Self::Barcodes { source, .. }
            | Self::ZonePage { source, .. } => *source == Source::Pdf,
            // PDFium has no part in these.
            Self::Properties
            | Self::CheckPicture(_)
            | Self::Zone { .. }
            | Self::OfficeProperties
            | Self::MailProperties { .. }
            | Self::Recognize
            | Self::Office { .. }
            | Self::Mail { .. }
            | Self::MailFiles { .. }
            | Self::PgpEnvelope { .. }
            | Self::PgpMail { .. }
            | Self::MailHeaders { .. }
            | Self::Logo { .. } => false,
        }
    }

    /// A font that an administrator has chosen. It can be anywhere.
    pub fn font(&self) -> Option<&Path> {
        match self {
            Self::Picture { font, .. } => font.as_deref(),
            _ => None,
        }
    }

    /// How much a program may write into one file for this task, in bytes.
    pub fn largest_file(&self) -> u64 {
        match self {
            // More than what is read, so that the reason is the file and not the
            // program. Somebody waits for the answer, and a small file can have a
            // stream of many gigabytes.
            Self::Properties => 8 * properties::LARGEST_PACKET as u64,
            _ => u64::MAX,
        }
    }
}

impl Request {
    pub fn write(&self, folder: &Path) -> Result<()> {
        write(&folder.join(REQUEST), self)
    }
}

pub fn read_answer(folder: &Path) -> Result<Answer> {
    /// The texts of all pages, with room for the signs that JSON writes in a
    /// longer way.
    const LARGEST: u64 = 6 * crate::processing::MOST_TEXT;
    let file = File::open(folder.join(ANSWER))?;
    let answer: std::result::Result<Result<Answer>, _> =
        serde_json::from_reader(BufReader::new(file.take(LARGEST)));
    answer.map_err(|error| Error::answer("Depaper", error))?
}

fn write(path: &Path, value: &impl Serialize) -> Result<()> {
    let mut file = std::io::BufWriter::new(File::create(path)?);
    let unusable = |error: serde_json::Error| Error::answer("Depaper", error);
    serde_json::to_writer(&mut file, value).map_err(unusable)?;
    std::io::Write::flush(&mut file)?;
    Ok(())
}

/// Reads the request in the current folder and writes the answer beside it.
pub fn run() -> ExitCode {
    let answer = catch_unwind(AssertUnwindSafe(work));
    // The same file would lead to the same error again.
    let answer = answer.unwrap_or_else(|_| Err(FileError::Defect.into()));
    let answer = answer
        .map_err(not_the_file_if_memory_was_short)
        .map_err(|error| error.unless_full(Path::new(".")));
    let written = write(Path::new(ANSWER), &answer).or_else(|error| {
        if !is_full(Path::new(".")) {
            return Err(error);
        }
        make_room()?;
        let answer: Result<Answer> = Err(Error::no_space());
        write(Path::new(ANSWER), &answer)
    });
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Removes everything but the output of this process, for a short answer.
fn make_room() -> Result<()> {
    for file in std::fs::read_dir(".")? {
        let path = file?.path();
        let is_output = path
            .extension()
            .is_some_and(|kind| kind == "out" || kind == "messages");
        if !is_output {
            std::fs::remove_file(path)?;
        }
    }
    Ok(())
}

fn request() -> Result<Request> {
    let request = serde_json::from_reader(BufReader::new(File::open(REQUEST)?));
    request.map_err(|error| Error::answer("Depaper", error))
}

/// PDFium says only that it cannot read a page, also when it got no memory for
/// it, and the libraries for office files have such errors too. Then the same
/// file can work with a higher limit.
fn not_the_file_if_memory_was_short(error: Error) -> Error {
    let is_about_the_file = matches!(
        error,
        Error::File(FileError::Damaged { .. } | FileError::OfficeNotReadable { .. })
    );
    let Ok(request) = request() else {
        return error;
    };
    if !is_about_the_file {
        return error;
    }
    let limit = request.bounds.memory;
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let highest = status.lines().find_map(|line| line.strip_prefix("VmHWM:"));
    let highest = highest.and_then(|line| line.split_whitespace().next()?.parse::<u64>().ok());
    let was_nearly_full = highest.is_some_and(|kilobytes| kilobytes << 10 > limit / 2);
    let quarter = usize::try_from(limit / 4).unwrap_or(usize::MAX);
    if was_nearly_full || check_memory(quarter).is_err() {
        too_little_memory()
    } else {
        error
    }
}

fn too_little_memory() -> Error {
    let limit = request().map_or(0, |request| request.bounds.memory);
    let error = InstallationError::OutOfMemory {
        program: "Depaper".into(),
        megabytes: limit >> 20,
    };
    error.into()
}

/// PDFium does not say why it draws nothing, so this is asked before.
fn check_memory(bytes: usize) -> Result<()> {
    let is_there = Vec::<u8>::new().try_reserve_exact(bytes).is_ok();
    is_there.then_some(()).ok_or_else(too_little_memory)
}

fn work() -> Result<Answer> {
    let request = request()?;
    let folder = std::env::current_dir()?;
    let context = Context {
        programs: &request.programs,
        folder: &folder,
        named: request.named.as_deref(),
        read: &request.read,
        bounds: request.bounds,
        end: Instant::now() + Duration::from_secs_f64(request.seconds),
        is_second_try: request.is_second_try,
    };
    let input = request.input.as_path();
    let viewer = || Viewer::load(&request.programs.pdfium, &request.programs.fonts);
    match request.task {
        Task::Facts => document::facts(&viewer()?, &context, input).map(Answer::Facts),
        Task::CheckPicture(limit) => {
            picture_file::check_dimensions(input, limit)?;
            Ok(Answer::PictureChecked)
        }
        Task::FormPage(page) => zone::preview(&context, input, page),
        Task::Barcodes { source, settings } => barcodes::read(&context, input, source, settings),
        Task::ZonePage {
            source,
            page,
            pixels,
        } => zone::draw(&context, input, source, page, pixels),
        Task::Zone { size, area, reader } => zone::read(&context, input, size, area, reader),
        Task::Convert {
            source,
            reading,
            archive,
            settings,
        } => {
            let wishes = Wishes {
                settings: &settings,
                reading,
                archive,
            };
            let output = context.file(ARCHIVE);
            let converted = match source {
                Source::Pdf => convert::pdf(&viewer()?, &context, input, &output, &wishes),
                Source::Picture => convert::pictures(&context, input, &output, &wishes),
                Source::Text => Err(unsupported("text/plain")),
            };
            converted.map(Answer::Converted)
        }
        Task::Picture {
            source,
            page,
            size,
            pixels,
            font,
        } => {
            let picture = match source {
                Source::Pdf => convert::page_picture(&viewer()?, &context, input, page, size)?,
                Source::Picture => picture_file::preview(input, page, size, pixels)?,
                Source::Text => {
                    text_picture::draw(input, font.as_deref(), &request.programs.fonts)?
                }
            };
            let (width, height) = (picture.width(), picture.height());
            let mut file = std::io::BufWriter::new(File::create(PICTURE)?);
            let encoder = image::codecs::webp::WebPEncoder::new_lossless(&mut file);
            let pixels = picture.rgb();
            let written = pixels.write_with_encoder(encoder);
            written.map_err(|error| Error::answer("the WebP writer", error))?;
            // The end of the picture would be lost in silence otherwise.
            std::io::Write::flush(&mut file)?;
            Ok(Answer::Picture(width, height))
        }
        Task::Properties => properties::read(&context, input).map(Answer::Properties),
        Task::OfficeProperties => Ok(Answer::Properties(office::properties(input))),
        Task::MailProperties { zone } => Ok(Answer::Properties(mail::properties(input, &zone))),
        Task::Recognize => Ok(Answer::Recognized(depaper_office::recognize(input))),
        Task::Office { kind } => {
            let output = context.file(DRAWN);
            let contents = office::convert(&viewer()?, &context, input, &output, kind)?;
            Ok(Answer::Drawn(contents))
        }
        Task::Mail { layout, zone } => {
            let output = context.file(DRAWN);
            let contents = mail::convert(&viewer()?, &context, input, &output, layout, &zone)?;
            Ok(Answer::Drawn(contents))
        }
        Task::MailFiles { zone } => mail::files(&context, input, &zone).map(Answer::MailFiles),
        Task::PgpEnvelope { zone } => pgp::split(&context, input, &zone).map(Answer::PgpEnvelope),
        Task::PgpMail { limit } => {
            pgp::join(&context, input, limit)?;
            Ok(Answer::PgpMail)
        }
        Task::MailHeaders { zone } => mail::headers(input, &zone).map(Answer::MailHeaders),
        Task::Logo { pixels } => {
            let (kind, content) = logo::read(input, pixels, &request.programs.fonts)?;
            std::fs::write(LOGO, content)?;
            Ok(Answer::Logo(kind))
        }
    }
}

fn unsupported(media_type: &str) -> Error {
    let media_type = media_type.into();
    FileError::Unsupported { media_type }.into()
}
