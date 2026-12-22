//! Tesseract, started as a separate program.

use std::path::Path;
use std::process::Command;

use image::GrayImage;

use crate::geometry::{POINTS_PER_INCH, Word};
use crate::{Result, fail};

#[derive(Default)]
pub struct Recognized {
    /// One entry for each line of text.
    pub lines: Vec<Vec<Word>>,
    /// The number of words that Tesseract is sure about.
    pub sure: usize,
}

impl Recognized {
    pub fn words(&self) -> Vec<Word> {
        self.lines.iter().flatten().cloned().collect()
    }

    /// Tells whether there are several lines with several words, and whether
    /// they are more than a guess.
    pub fn has_paragraph(&self) -> bool {
        self.sure >= 3 && self.lines.iter().filter(|line| line.len() >= 3).count() >= 3
    }

    pub fn text(&self) -> String {
        let lines = self.lines.iter().map(|line| {
            let words: Vec<_> = line.iter().map(|word| word.text.as_str()).collect();
            words.join(" ")
        });
        lines.collect::<Vec<_>>().join("\n")
    }
}

/// From 0 to 100.
const SURE: f32 = 70.0;

pub fn recognize(
    image: &GrayImage,
    dpi: f32,
    languages: &str,
    folder: &Path,
    page: usize,
) -> Result<Recognized> {
    let input = write(image, folder, page)?;
    let table = tesseract(&input, dpi, &["-l", languages, "--psm", "3", "tsv"])?
        .ok_or_else(|| fail("Tesseract could not read the page"))?;
    let mut lines: Vec<Vec<Word>> = Vec::new();
    let mut line_box = [0.0; 2];
    let mut sure = 0;
    let scale = POINTS_PER_INCH / dpi;
    for row in table.lines().skip(1) {
        let cells: Vec<_> = row.split('\t').collect();
        let [level, .., text] = cells.as_slice() else {
            continue;
        };
        if cells.len() != 12 {
            continue;
        }
        let number = |index: usize| cells[index].parse::<f32>().unwrap_or(0.0) * scale;
        let (left, top) = (number(6), number(7));
        let (right, bottom) = (left + number(8), top + number(9));
        match *level {
            "4" => {
                lines.push(Vec::new());
                line_box = [top, bottom];
            }
            "5" if !text.trim().is_empty() => {
                let confidence = cells[10].parse::<f32>().unwrap_or(0.0);
                let letters = text.chars().filter(|letter| letter.is_alphanumeric());
                sure += usize::from(confidence >= SURE && letters.count() >= 2);
                // Words of one line get the same height, so that a selection
                // looks even. In a line that is not level they do not.
                let even = line_box[1] - line_box[0] < 2.2 * (bottom - top);
                let [top, bottom] = if even { line_box } else { [top, bottom] };
                // Tesseract adds signs for the direction, which are not on the
                // page. A search would not find such a word.
                let is_direction = |letter| matches!(letter, '\u{200e}' | '\u{200f}');
                let word = Word {
                    text: text.trim().replace(is_direction, ""),
                    left,
                    top,
                    right,
                    bottom,
                };
                lines
                    .last_mut()
                    .ok_or_else(|| fail("a word without a line"))?
                    .push(word);
            }
            _ => {}
        }
    }
    lines.retain(|line| !line.is_empty());
    Ok(Recognized { lines, sure })
}

/// The clockwise turn that makes the page upright, and how sure Tesseract is.
/// A page with too little text has no answer.
pub fn orientation(
    image: &GrayImage,
    dpi: f32,
    folder: &Path,
    page: usize,
) -> Result<Option<(i64, f32)>> {
    let input = write(image, folder, page)?;
    let Some(answer) = tesseract(&input, dpi, &["-l", "osd", "--psm", "0"])? else {
        return Ok(None);
    };
    let value = |name: &str| {
        let line = answer.lines().find_map(|line| line.strip_prefix(name));
        line.and_then(|value| value.trim().parse::<f32>().ok())
    };
    Ok(value("Rotate:")
        .zip(value("Orientation confidence:"))
        .map(|(turn, confidence)| (turn as i64, confidence)))
}

fn write(image: &GrayImage, folder: &Path, page: usize) -> Result<std::path::PathBuf> {
    let path = folder.join(format!("page-{page}.pgm"));
    let mut data = format!("P5\n{} {}\n255\n", image.width(), image.height()).into_bytes();
    data.extend(image.as_raw());
    std::fs::write(&path, data)?;
    Ok(path)
}

/// Returns nothing if Tesseract does not accept the page.
fn tesseract(input: &Path, dpi: f32, arguments: &[&str]) -> Result<Option<String>> {
    let output = Command::new("tesseract")
        .arg(input)
        .arg("stdout")
        .args(["--dpi", &format!("{dpi:.0}")])
        .args(arguments)
        // One page uses one thread. Several pages run at the same time.
        .env("OMP_THREAD_LIMIT", "1")
        .output()
        .map_err(|error| format!("tesseract did not run: {error}"))?;
    let messages = String::from_utf8_lossy(&output.stderr);
    let has_no_languages = messages.contains("Error opening data file");
    match output.status.code() {
        _ if has_no_languages => return Err(fail("the data of a language is missing")),
        Some(0) => {}
        Some(1) => return Ok(None),
        // A missing library or a crash says nothing about the page.
        _ => return Err(format!("tesseract did not run: {}", output.status).into()),
    }
    Ok(Some(String::from_utf8(output.stdout)?))
}
