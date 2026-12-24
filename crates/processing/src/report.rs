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

/// One fact of a report, for the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// A person should know it. The other facts only explain the archive file.
    pub is_warning: bool,
    pub text: String,
}

impl Report {
    pub fn lines(&self) -> Vec<Line> {
        let line = |is_warning, text| Line { is_warning, text };
        let warnings = self.warnings.iter();
        let mut lines: Vec<_> = warnings.map(|text| line(true, text.clone())).collect();
        let losses = self.losses.iter();
        lines.extend(losses.map(|loss| line(false, format!("not in the archive file: {loss}"))));
        for page in &self.pages {
            let number = page.number;
            if let Some(reason) = &page.picture {
                lines.push(line(
                    false,
                    format!("page {number} became a picture: {reason}"),
                ));
            }
            if page.turned != 0 {
                let text = format!("page {number} was turned by {} degrees", page.turned);
                lines.push(line(false, text));
            }
            if let Some(tilt) = page.leveled {
                let text = format!("page {number} was leveled by {tilt:.2} degrees");
                lines.push(line(false, text));
            }
            if page.is_cleaned {
                lines.push(line(false, format!("page {number} was cleaned")));
            }
            let warnings = page.warnings.iter();
            lines.extend(warnings.map(|text| line(true, format!("page {number}: {text}"))));
            let losses = page.losses.iter();
            lines.extend(losses.map(|loss| {
                let text = format!("not in the archive file, page {number}: {loss}");
                line(false, text)
            }));
        }
        lines
    }
}

impl fmt::Display for Report {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for line in self.lines() {
            writeln!(out, "{}", line.text)?;
        }
        Ok(())
    }
}
