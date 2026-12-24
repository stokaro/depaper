//! The part with the libraries of ArtCraft.

mod sheet;
mod slides;
mod word;

use crate::{Converted, Error, Kind, Result};

pub fn convert(content: &[u8], kind: Kind) -> Result<Converted> {
    match kind {
        Kind::Docx | Kind::Doc | Kind::Odt | Kind::Rtf => word::convert(content, kind),
        Kind::Xlsx | Kind::Xls | Kind::Ods => sheet::convert(content, kind),
        Kind::Pptx | Kind::Ppt => slides::convert(content, kind),
    }
}

/// The page has an empty box in the place of the letter.
fn no_font(letter: char, count: u64) -> String {
    let code = u32::from(letter);
    format!("no font has the letter U+{code:04X}, which the file has {count} times")
}

fn unreadable(error: impl std::fmt::Display) -> Error {
    Error::Unreadable(error.to_string())
}
