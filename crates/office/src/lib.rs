//! Reads an office file and draws it as a PDF.
//!
//! A file goes in. Its text, its metadata, a PDF and a list of what is missing
//! in them come out. This crate knows no database, no settings and no server.
//! It has no limits of its own for time and memory, so the caller runs it in a
//! process that has them. It starts no program and opens no connection.

#[cfg(feature = "libraries")]
mod libraries;

use serde::{Deserialize, Serialize};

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
}

/// What came out of a file.
#[derive(Debug)]
pub struct Converted {
    /// In reading order. Text that the PDF does not show is here too, for
    /// example notes of slides and hidden sheets.
    pub text: String,
    pub metadata: Metadata,
    pub pdf: Vec<u8>,
    /// Sentences about parts of the file that are missing in the result.
    pub missing: Vec<String>,
}

/// What the file says about itself. A missing value is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metadata {
    pub title: String,
    pub subject: String,
    pub author: String,
    pub keywords: String,
    pub description: String,
    pub category: String,
    pub last_author: String,
    /// As the file has it, usually by RFC 3339.
    pub created: String,
    pub modified: String,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the file is protected with a password")]
    Password,
    /// The formats of these programs are different ones.
    #[error("the file is from a version of Office before 97")]
    TooOld,
    /// The words of the library.
    #[error("{0}")]
    Unreadable(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Reads a file and draws it.
///
/// # Errors
///
/// The file is damaged, is no file of this kind, is too old, or needs a
/// password.
#[cfg(feature = "libraries")]
pub fn convert(content: &[u8], kind: Kind) -> Result<Converted> {
    libraries::convert(content, kind)
}

/// This build has no libraries for office files.
///
/// # Errors
///
/// Always.
#[cfg(not(feature = "libraries"))]
pub fn convert(_content: &[u8], _kind: Kind) -> Result<Converted> {
    let reason = "this build of Depaper cannot read office files";
    Err(Error::Unreadable(reason.into()))
}

impl Kind {
    /// The kind of files with this media type, if this build can read them.
    #[must_use]
    pub fn of(media_type: &str) -> Option<Self> {
        if !cfg!(feature = "libraries") {
            return None;
        }
        Some(match media_type {
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => Self::Docx,
            "application/msword" => Self::Doc,
            "application/vnd.oasis.opendocument.text" => Self::Odt,
            "application/rtf" | "text/rtf" => Self::Rtf,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => Self::Xlsx,
            "application/vnd.ms-excel" => Self::Xls,
            "application/vnd.oasis.opendocument.spreadsheet" => Self::Ods,
            "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            | "application/vnd.openxmlformats-officedocument.presentationml.slideshow" => {
                Self::Pptx
            }
            "application/vnd.ms-powerpoint" => Self::Ppt,
            _ => return None,
        })
    }
}
