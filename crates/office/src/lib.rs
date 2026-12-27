//! Reads an office file or a mail and draws it as a PDF.
//!
//! A file goes in. Its text, its properties, a PDF and a list of what is missing
//! in them come out. This crate knows no database, no settings and no server.
//! It has no limits of its own for time and memory, so the caller runs it in a
//! process that has them. It starts no program and opens no connection.

mod damage;
mod libraries;

use std::fmt;
use std::path::Path;

use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

pub use self::damage::Damage;

/// A type of office file that this crate reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Docx,
    Doc,
    Odt,
    Rtf,
    Xlsx,
    Xls,
    Ods,
    /// Also a slide show, `.ppsx`.
    Pptx,
    Ppt,
    Odp,
    Odg,
}

/// What the parts of a file say about its type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Recognized {
    /// The media type of an office file. This crate cannot read each of them.
    Type(String),
    /// Everything is encrypted, also the type.
    NeedsPassword,
}

/// What came out of a file.
#[derive(Debug)]
pub struct Converted {
    /// In reading order, the parts without a place on the pages too.
    pub text: String,
    /// The part of the text that a person must find on the pages.
    pub shown: String,
    /// All words that the file has, in any order. Depaper reads them without the
    /// libraries, so it can tell what they lose. The formats before 2007 and the
    /// tables have none.
    pub source: Option<String>,
    /// The pages. A PDF has pages of one size, so a drawing with other ones has
    /// more of these.
    pub pdfs: Vec<Vec<u8>>,
    pub missing: Vec<Missing>,
}

/// Something that the file has, and that the text or the pages do not have.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Missing {
    /// No font has these letters. The pages have an empty box in their place.
    Letters(Names),
    /// Pictures that are not on the pages.
    Pictures(Names),
    /// Pages of a file with pictures, by their numbers. The file is cut or damaged, so a
    /// part of the picture is missing there, or it can be wrong.
    PartsOfPictures(Names),
    /// The list of the pictures in a file is damaged, so there can be more of them.
    LastPictures,
    /// Slides that the file only names.
    Slides {
        count: u64,
    },
    /// Somebody deleted it while the program recorded the changes.
    DeletedText,
    /// The text has them, and the pages do not.
    CommentsOnlyInText,
    NotesOnlyInText,
    HiddenSlidesOnlyInText,
    HiddenSheetsOnlyInText,
    /// The comments of a file that Word 97 to 2003 wrote.
    Comments,
    /// Text boxes inside each other after the fourth one.
    DeepTextBoxes,
    /// Tables inside each other after the ninth one. The text has them.
    DeepTables,
    /// Nothing is missing here: a form over a photo was too wild to say what it hides, so
    /// a part that somebody covered can still be in the PDF file.
    CoveredParts,
    /// Files of another format that a Word file takes into its text. Their text
    /// or their pictures are not complete.
    InsertedFiles {
        count: u64,
    },
    /// Formulas that have no result in the file, so their cells are empty.
    Formulas {
        count: u64,
    },
    /// Formulas whose results the file calls old.
    OldResults {
        count: u64,
    },
    /// All formulas of the file have the result 0 or an empty text. Programs that
    /// do not calculate write that, and it can be right too.
    EmptyResults {
        count: u64,
    },
    /// Sheets that are no tables, for example one with only a chart.
    OtherSheets {
        count: u64,
    },
    /// Cells of a damaged table.
    Cells {
        count: u64,
    },
    /// The chart reader stopped at its limit for cells.
    ChartCellLimit,
    /// Buttons, fields and embedded objects of a table.
    Controls,
    /// Pictures in the headers and footers of a table.
    HeaderPictures,
    /// Charts whose names are only in the text.
    Charts {
        count: u64,
    },
    /// Lines, arrows and other drawn things without a picture.
    Shapes {
        count: u64,
    },
    /// Entries of lists whose number is missing or can be wrong.
    ListNumbers {
        count: u64,
    },
    /// Colors and other looks that depend on the values of the cells.
    Rules,
    /// Programs in the file. Depaper never runs them.
    Macros,
    /// The pages end after this number.
    LastPagesOnlyInText {
        most: u64,
    },
    /// Words that neither the text nor a page has.
    Words(Names),
    WordsOnlyInText(Names),
    WordsOnlyOnPages(Names),
    /// Inserted documents, 3D scenes, form fields, videos and others on a page of
    /// an OpenDocument file.
    Objects {
        count: u64,
    },
    /// Formulas on a page of an OpenDocument file. They have no fractions and no
    /// roots there, and are one line of text.
    Equations {
        count: u64,
    },
    /// Fields and calculated cells that the program behind the file never filled.
    Fields {
        count: u64,
    },
    /// The libraries read a damaged part up to the damage, or not at all.
    DamagedParts {
        count: u64,
    },
    /// Pictures that a mail program would load from a server.
    PicturesOnServers {
        count: u64,
    },
    /// Parts of a mail that are too deep inside each other, or too many.
    ClosedParts {
        count: u64,
    },
    /// Character sets of a mail that Depaper cannot read, or not all of it.
    Charsets(Names),
    /// A PDF file ends too early, so its last pages or their contents can be missing.
    EndOfPdf,
    /// Something in the middle of a PDF file is missing.
    PartsOfPdf,
    /// A PDF file names more pages than anybody can read.
    PagesOfPdf {
        said: u64,
        found: u64,
    },
    /// Nobody could look whether words are lost.
    NotCompared,
    /// Something that only a sentence of a library describes. The sentence can
    /// have words of the document, and only its developers understand it.
    Other,
}

/// How many there are, and the first of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Names {
    pub count: u64,
    pub names: Vec<String>,
}

impl Missing {
    /// Whether the document lacks something. The parts that only the text has are
    /// there, and nobody expects them on a page.
    #[must_use]
    pub fn is_loss(&self) -> bool {
        !matches!(
            self,
            Self::CommentsOnlyInText
                | Self::NotesOnlyInText
                | Self::HiddenSlidesOnlyInText
                | Self::HiddenSheetsOnlyInText
                | Self::Macros
                | Self::PicturesOnServers { .. }
        )
    }
}

/// A line for the log. It has no word of the document.
impl fmt::Display for Missing {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // In Korean or Chinese, a letter can be a word, and a few are a name.
            Self::Letters(Names { count, .. }) => {
                let count = counted(*count, "letter");
                write!(
                    out,
                    "no font has {count}, and the pages have empty boxes in their place"
                )
            }
            // The name can be a path on the computer of the author.
            Self::Pictures(Names { count, .. }) => {
                write!(out, "not on the pages: {}", counted(*count, "picture"))
            }
            Self::PartsOfPictures(Names { count, .. }) => {
                let count = counted(*count, "page");
                write!(
                    out,
                    "damaged in the file, with a part that is missing or can be wrong: {count}"
                )
            }
            Self::LastPictures => {
                out.write_str("the list of the pictures is damaged, so pages can be missing")
            }
            Self::Slides { count } => {
                let count = counted(*count, "slide");
                write!(out, "missing in the file itself: {count}")
            }
            Self::DeletedText => out.write_str("the text that was deleted in the file is left out"),
            Self::CommentsOnlyInText => out.write_str("the comments are only in the text"),
            Self::NotesOnlyInText => out.write_str("the notes are only in the text"),
            Self::HiddenSlidesOnlyInText => out.write_str("the hidden slides are only in the text"),
            Self::HiddenSheetsOnlyInText => out.write_str("the hidden sheets are only in the text"),
            Self::Comments => out.write_str("the comments of this old format are left out"),
            Self::DeepTextBoxes => out.write_str(
                "text boxes that are more than four times inside each other are left out",
            ),
            Self::DeepTables => out.write_str(
                "tables that are more than nine times inside each other are only in the text",
            ),
            Self::CoveredParts => out.write_str(
                "a part of a photo that is covered on a slide can still be in the PDF file",
            ),
            Self::InsertedFiles { count } => {
                let count = counted(*count, "inserted file");
                write!(out, "in another format, and not read completely: {count}")
            }
            Self::Formulas { count } => {
                let count = counted(*count, "formula");
                write!(out, "without a result in the file: {count}")
            }
            Self::OldResults { count } => {
                let count = counted(*count, "formula");
                write!(out, "with a result that the file calls old: {count}")
            }
            Self::EmptyResults { count } => {
                let count = counted(*count, "formula");
                write!(out, "with 0 or nothing as each result in the file: {count}")
            }
            Self::OtherSheets { count } => {
                let count = counted(*count, "sheet");
                write!(out, "left out, because they are no tables: {count}")
            }
            Self::Cells { count } => {
                let count = counted(*count, "cell");
                write!(out, "not readable in the file: {count}")
            }
            Self::ChartCellLimit => {
                out.write_str("Depaper stopped reading chart data at its cell limit")
            }
            Self::Controls => {
                out.write_str("the form fields and embedded objects of the table are left out")
            }
            Self::HeaderPictures => {
                out.write_str("the pictures in headers and footers of the table are left out")
            }
            Self::Charts { count } => {
                write!(out, "not on the pages: {}", counted(*count, "chart"))
            }
            Self::Shapes { count } => {
                write!(out, "not on the pages: {}", counted(*count, "shape"))
            }
            Self::Rules => {
                out.write_str("the colors that depend on the values of the cells are left out")
            }
            Self::Macros => out.write_str("the file has macros, and Depaper does not run them"),
            Self::LastPagesOnlyInText { most } => {
                write!(out, "the pages after page {most} are only in the text")
            }
            Self::Words(Names { count, .. }) => {
                let count = counted(*count, "word");
                write!(out, "neither in the text nor on a page: {count}")
            }
            Self::WordsOnlyInText(Names { count, .. }) => {
                write!(out, "not found on the pages: {}", counted(*count, "word"))
            }
            Self::WordsOnlyOnPages(Names { count, .. }) => {
                write!(out, "only on the pages: {}", counted(*count, "word"))
            }
            Self::ListNumbers { count } => {
                let count = counted(*count, "paragraph");
                write!(
                    out,
                    "the number in a list is missing or can be wrong: {count}"
                )
            }
            Self::Objects { count } => {
                let count = counted(*count, "object");
                write!(out, "not on the pages, or without its picture: {count}")
            }
            Self::Equations { count } => {
                let count = counted(*count, "formula");
                write!(out, "on the pages as one line of text: {count}")
            }
            Self::Fields { count } => {
                let count = counted(*count, "field");
                write!(out, "empty, because the file has no result: {count}")
            }
            Self::DamagedParts { count } => {
                write!(out, "damaged in the file: {}", counted(*count, "part"))
            }
            Self::PicturesOnServers { count } => {
                let count = counted(*count, "picture");
                write!(out, "not loaded from the internet: {count}")
            }
            Self::ClosedParts { count } => {
                let count = counted(*count, "part");
                write!(out, "too deep inside the mail, and not read: {count}")
            }
            // The names come from the mail.
            Self::Charsets(Names { count, .. }) => {
                let count = counted(*count, "character set");
                write!(
                    out,
                    "not known, so letters of the mail can be wrong: {count}"
                )
            }
            Self::EndOfPdf => {
                out.write_str("the file ends too early, so pages or parts of them can be missing")
            }
            Self::PartsOfPdf => out.write_str(
                "bytes are missing in the file, so pages or parts of them can be missing or wrong",
            ),
            Self::PagesOfPdf { said, found } => {
                write!(out, "the file names {said} pages, and {found} can be read")
            }
            Self::NotCompared => out.write_str(
                "nobody knows whether words are missing, because the file cannot be read for the \
                 comparison",
            ),
            Self::Other => out.write_str(
                "the converter did not read all of the file, so something can be missing or look \
                 different",
            ),
        }
    }
}

fn counted(count: u64, name: &str) -> String {
    match count {
        1 => format!("1 {name}"),
        _ => format!("{count} {name}s"),
    }
}

/// A value that the file has about itself, for example `dcterms:created`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Property {
    pub key: String,
    pub value: String,
}

/// Which pages a mail gets, and in which order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MailLayout {
    /// The header with the plain text, then the HTML of the mail.
    #[default]
    HeaderFirst,
    HtmlFirst,
    OnlyHtml,
    /// A mail without HTML has these pages in each layout.
    OnlyHeader,
}

/// What came out of a mail.
#[derive(Debug)]
pub struct Mail {
    pub text: String,
    /// The part of the text that a person must find on the pages.
    pub shown: String,
    /// The time in the header: a point in time, or a local time if the header
    /// names no zone.
    pub created: Option<String>,
    /// PDF files whose pages follow each other.
    pub pages: Vec<Vec<u8>>,
    pub missing: Vec<Missing>,
}

/// What a mail says about itself. A text is empty if the mail does not have it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    pub subject: String,
    /// Without the angle brackets.
    pub message_id: String,
    pub sender_name: String,
    pub sender_address: String,
    /// The time in the header, in microseconds since 1970.
    pub sent_at: Option<i64>,
    pub files: Vec<MailFile>,
    /// The mail has more or longer lines than Depaper reads, so some files can be
    /// missing here.
    pub is_cut: bool,
    /// Nothing in the mail shows that it is here as a whole. The line that ends the last
    /// of several parts is missing, or the mail has no parts, and then no such line.
    pub lacks_end: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailFile {
    /// As the sender wrote it, so it can have a path.
    pub name: String,
    /// The sender wanted it beside the text. Otherwise it can be a part of the text,
    /// for example a picture.
    pub is_attached: bool,
}

/// A line of the header, and also what Depaper says about the mail itself. These
/// have an empty prefix.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderLine {
    pub prefix: String,
    pub key: String,
    pub value: String,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("the file is protected with a password")]
    Password,
    /// The formats of these programs are different ones.
    #[error("the file is from a version of Office before 97")]
    TooOld,
    #[error("the mail has no sender")]
    NoSender,
    #[error("{0}")]
    Unreadable(Damage),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Reads a file and draws it.
///
/// # Errors
///
/// The file is damaged, is no file of this kind, is too old, or needs a
/// password.
pub fn convert(file: &Path, kind: Kind) -> Result<Converted> {
    libraries::convert(file, kind)
}

/// Reads a mail and draws it. Times are shown in `zone`.
///
/// # Errors
///
/// The file is no mail, or the mail has no sender.
pub fn convert_mail(file: &Path, layout: MailLayout, zone: &TimeZone) -> Result<Mail> {
    libraries::convert_mail(file, layout, zone)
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
    libraries::take_mail_apart(file, zone, take)
}

/// The same for the lines of a header without their mail. If nobody can read them,
/// everything is empty.
#[must_use]
pub fn read_mail_header(lines: &[u8], zone: &TimeZone) -> Envelope {
    libraries::read_mail_header(lines, zone)
}

/// The lines in the header of a mail, its attachments and its time. `zone` is for
/// a time without one. A file that nobody can read has an empty list.
#[must_use]
pub fn mail_properties(file: &Path, zone: &TimeZone) -> Vec<HeaderLine> {
    libraries::mail_properties(file, zone)
}

/// What a file says about itself: the title, the times, the numbers of pages and
/// words, and others. A file that nobody can read has an empty list.
#[must_use]
pub fn properties(file: &Path) -> Vec<Property> {
    libraries::properties(file)
}

/// Looks into a file for which `file` has no clear answer. The result is
/// nothing if it is no office file.
#[must_use]
pub fn recognize(file: &Path) -> Option<Recognized> {
    libraries::recognize(file)
}

impl Kind {
    /// The kind of files with this media type.
    #[must_use]
    pub fn of(media_type: &str) -> Option<Self> {
        Some(match media_type {
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => Self::Docx,
            "application/msword" => Self::Doc,
            "application/vnd.oasis.opendocument.text" => Self::Odt,
            "text/rtf" => Self::Rtf,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => Self::Xlsx,
            "application/vnd.ms-excel" => Self::Xls,
            "application/vnd.oasis.opendocument.spreadsheet" => Self::Ods,
            "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            | "application/vnd.openxmlformats-officedocument.presentationml.slideshow" => {
                Self::Pptx
            }
            "application/vnd.ms-powerpoint" => Self::Ppt,
            "application/vnd.oasis.opendocument.presentation" => Self::Odp,
            "application/vnd.oasis.opendocument.graphics" => Self::Odg,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_for_the_log_has_no_word_of_the_document() {
        let names = |names: &[&str]| Names {
            count: 1_200,
            names: names.iter().map(|name| (*name).into()).collect(),
        };
        let kinds: [fn(Names) -> Missing; 3] = [
            Missing::Words,
            Missing::WordsOnlyInText,
            Missing::WordsOnlyOnPages,
        ];
        for kind in kinds {
            let line = kind(names(&["Secretword"])).to_string();
            assert!(line.contains("1200 words"), "{line}");
            assert!(!line.contains("Secretword"), "{line}");
        }
        let line = Missing::Pictures(names(&["Secretword.png"])).to_string();
        assert_eq!(line, "not on the pages: 1200 pictures");
        let line = Missing::Letters(names(&["\u{ae40}", "\u{cca0}"])).to_string();
        assert!(line.contains("1200 letters") && line.is_ascii(), "{line}");
        assert!(!line.contains("U+"), "{line}");
        assert_eq!(counted(1, "word"), "1 word");
    }
}
