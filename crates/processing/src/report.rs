use std::fmt;

use serde::{Deserialize, Serialize};

/// What happened to a document. It never contains text of the document, so the
/// caller can write it to the log.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// Only for the pages of an archive file, and for pages that text
    /// recognition read.
    pub pages: Vec<PageReport>,
    /// What the original has and the archive file does not have.
    pub losses: Vec<String>,
    /// What a person should know, for example that the file was repaired.
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PageReport {
    /// The first page has the number 1.
    pub number: usize,
    /// Text recognition read this page.
    pub is_recognized: bool,
    /// The reason why the page is a picture in the archive file. Without one,
    /// the page is as it was, or the document was a picture from the start.
    pub picture: Option<String>,
    /// How far the page was turned clockwise, in degrees.
    pub turned: i64,
    /// The clockwise tilt that was removed, in degrees.
    pub leveled: Option<f32>,
    /// Dots and dark borders were removed from the page in the archive file.
    pub is_cleaned: bool,
    pub losses: Vec<String>,
    pub warnings: Vec<String>,
}

/// One line for each fact.
impl fmt::Display for Report {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for warning in &self.warnings {
            writeln!(out, "{warning}")?;
        }
        for loss in &self.losses {
            writeln!(out, "not in the archive file: {loss}")?;
        }
        for page in &self.pages {
            let number = page.number;
            if let Some(reason) = &page.picture {
                writeln!(out, "page {number} became a picture: {reason}")?;
            }
            if page.turned != 0 {
                writeln!(out, "page {number} was turned by {} degrees", page.turned)?;
            }
            if let Some(tilt) = page.leveled {
                writeln!(out, "page {number} was leveled by {tilt:.2} degrees")?;
            }
            if page.is_cleaned {
                writeln!(out, "page {number} was cleaned")?;
            }
            for warning in &page.warnings {
                writeln!(out, "page {number}: {warning}")?;
            }
            for loss in &page.losses {
                writeln!(out, "not in the archive file, page {number}: {loss}")?;
            }
        }
        Ok(())
    }
}
