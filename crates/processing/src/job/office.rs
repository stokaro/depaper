//! Office files. The crate `depaper-office` does the work.

use std::path::Path;

use depaper_office::{Converted, Kind, Metadata, convert as read};
use serde::{Deserialize, Serialize};

use crate::child::plain;
use crate::error::{FileError, Result};
use crate::processing::{MOST_TEXT, cannot_read};

/// The server has all of these in its memory. One value of a file can be as
/// large as the file.
const LONGEST_VALUE: usize = 10_000;
const MOST_LINES: usize = 1_000;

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
    let (metadata, missing) = shortened(metadata, &missing);
    let contents = Contents {
        text,
        metadata,
        missing,
    };
    Ok((contents, pdf))
}

/// Cuts what is too long, and says so in the lines about missing parts.
fn shortened(mut metadata: Metadata, missing: &[String]) -> (Metadata, Vec<String>) {
    let Metadata {
        title,
        subject,
        author,
        keywords,
        description,
        category,
        last_author,
        created,
        modified,
    } = &mut metadata;
    let values = [
        ("title", title),
        ("subject", subject),
        ("author", author),
        ("keywords", keywords),
        ("description", description),
        ("category", category),
        ("last author", last_author),
        ("creation date", created),
        ("change date", modified),
    ];
    let mut lines = Vec::new();
    for (name, value) in values {
        if value.len() > LONGEST_VALUE {
            value.truncate(value.floor_char_boundary(LONGEST_VALUE));
            // The memory of the long value too.
            value.shrink_to_fit();
            lines.push(format!("the {name} in the metadata is cut, it is too long"));
        }
    }
    lines.extend(missing.iter().take(MOST_LINES).map(|line| plain(line)));
    if let Some(more @ 1..) = missing.len().checked_sub(MOST_LINES) {
        lines.push(format!("{more} more parts are missing"));
    }
    (metadata, lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_gets_no_endless_metadata() {
        let metadata = Metadata {
            // Two bytes for each letter, and an odd number of bytes before them.
            title: "a".to_owned() + &"\u{e4}".repeat(1 << 20),
            author: "Ada".into(),
            ..Metadata::default()
        };
        let missing: Vec<_> = (0..5_000).map(|page| format!("page {page}")).collect();
        let (metadata, lines) = shortened(metadata, &missing);
        assert_eq!(metadata.title.len(), LONGEST_VALUE - 1);
        assert_eq!(metadata.author, "Ada");
        assert_eq!(lines.len(), 1 + MOST_LINES + 1);
        assert!(lines[0].contains("title"), "{}", lines[0]);
        assert_eq!(lines[1], "page 0");
        assert_eq!(lines[1 + MOST_LINES], "4000 more parts are missing");
    }

    #[test]
    fn short_metadata_stay_as_they_are() {
        let metadata = Metadata {
            title: "t".repeat(LONGEST_VALUE),
            created: "2013-12-23T10:00:00Z".into(),
            ..Metadata::default()
        };
        let missing = vec!["a picture".to_owned(); MOST_LINES];
        let (same, lines) = shortened(metadata.clone(), &missing);
        assert_eq!((same, lines), (metadata, missing));
    }
}
