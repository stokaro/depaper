//! Office files. The crate `depaper-office` does the work.

use std::path::Path;

use depaper_office::{Converted, Kind, Metadata, convert as read};
use serde::{Deserialize, Serialize};

use crate::child::plain;
use crate::error::{FileError, Result};
use crate::processing::{MOST_TEXT, cannot_read};

/// All results but the PDF.
#[derive(Debug, Serialize, Deserialize)]
pub struct Contents {
    pub text: String,
    pub metadata: Metadata,
    pub missing: Vec<String>,
}

pub fn convert(input: &Path, kind: Kind) -> Result<(Contents, Vec<u8>)> {
    let content = std::fs::read(input).map_err(|error| cannot_read(&error))?;
    let converted = read(&content, kind).map_err(|error| match error {
        depaper_office::Error::Password => FileError::OfficeNeedsPassword,
        depaper_office::Error::TooOld => FileError::OfficeTooOld,
        depaper_office::Error::Unreadable(reason) => FileError::OfficeNotReadable {
            reason: plain(&reason),
        },
    })?;
    let Converted {
        text,
        metadata,
        pdf,
        missing,
    } = converted;
    if text.len() as u64 > MOST_TEXT {
        return Err(FileError::TextTooLong { limit: MOST_TEXT }.into());
    }
    let missing = missing.iter().map(|line| plain(line)).collect();
    let contents = Contents {
        text,
        metadata,
        missing,
    };
    Ok((contents, pdf))
}
