//! Tesseract, started as a separate program for each page.

use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use image::GrayImage;

use super::context::Context;
use super::geometry::{POINTS_PER_INCH, Word};
use crate::child::plain;
use crate::error::{Error, InstallationError, Result, SettingsError};

/// A page with text takes seconds. A page with a pattern can keep Tesseract
/// busy for a very long time, and it must not stop the whole document.
const LONGEST_PAGE: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, Default)]
pub struct Recognized {
    /// One entry for each line of text.
    pub lines: Vec<Vec<Word>>,
    /// The number of words that Tesseract is sure about.
    pub sure: usize,
    /// The number of lines with several words.
    full_lines: usize,
    /// Why there is no text, if this is not a result of the page.
    pub problem: Option<String>,
}

impl Recognized {
    fn without_text(problem: String) -> Self {
        Self {
            problem: Some(problem),
            ..Self::default()
        }
    }

    pub fn words(&self) -> Vec<Word> {
        self.lines.concat()
    }

    /// Tells whether there are several lines with several words, and whether
    /// they are more than a guess.
    pub fn has_paragraph(&self) -> bool {
        self.sure >= 3 && self.full_lines >= 3
    }

    /// The words of a leveled picture at their places on the page, which is
    /// still tilted. The size of the page is in points.
    pub fn on_tilted_page(mut self, tilt: f32, (width, height): (f32, f32)) -> Self {
        let (sine, cosine) = tilt.to_radians().sin_cos();
        for word in self.lines.iter_mut().flatten() {
            let x = (word.left + word.right - width) / 2.0;
            let y = (word.top + word.bottom - height) / 2.0;
            let right = x * cosine - y * sine - x;
            let down = x * sine + y * cosine - y;
            word.left += right;
            word.right += right;
            word.top += down;
            word.bottom += down;
        }
        self
    }

    pub fn text(&self) -> String {
        let lines = self.lines.iter().map(|line| {
            let words: Vec<_> = line.iter().map(|word| word.text.as_str()).collect();
            words.join(" ")
        });
        lines.collect::<Vec<_>>().join("\n")
    }
}

/// A gray picture of a page in a file for Tesseract. The name is not used by
/// another page at the same time.
pub struct Scanned<'a> {
    pub context: &'a Context<'a>,
    pub languages: &'a str,
    pub page: usize,
    pub dpi: f32,
}

pub fn write_gray(image: &GrayImage, path: &std::path::Path) -> Result<()> {
    let mut file = std::fs::File::create(path)?;
    write!(file, "P5\n{} {}\n255\n", image.width(), image.height())?;
    file.write_all(image.as_raw())?;
    Ok(())
}

impl Scanned<'_> {
    /// One block, with the time limit of the surrounding zone process.
    pub fn block(&self, image: &GrayImage) -> Result<String> {
        match self.tesseract(image, &["-l", self.languages, "--psm", "6"])? {
            Answer::Text(text) => Ok(text),
            Answer::Refused | Answer::TookTooLong => {
                Err(Error::answer("tesseract", "could not read the zone"))
            }
        }
    }

    pub fn recognize(&self, image: &GrayImage) -> Result<Recognized> {
        let answer = self.tesseract(image, &["-l", self.languages, "--psm", "3", "tsv"])?;
        match answer {
            Answer::Text(table) => Ok(read_table(&table, POINTS_PER_INCH / self.dpi)),
            // Tesseract does not accept a tiny page.
            Answer::Refused => Ok(Recognized::default()),
            Answer::TookTooLong => Ok(Recognized::without_text(
                "text recognition took too long and was stopped".into(),
            )),
        }
    }

    /// The clockwise turn that makes the page upright, and how sure Tesseract
    /// is. A page with too little text has no answer.
    pub fn orientation(&self, image: &GrayImage) -> Result<Option<(i64, f64)>> {
        let Answer::Text(answer) = self.tesseract(image, &["-l", "osd", "--psm", "0"])? else {
            return Ok(None);
        };
        let value = |name: &str| {
            let line = answer.lines().find_map(|line| line.strip_prefix(name));
            line.and_then(|value| value.trim().parse::<f64>().ok())
        };
        let found = value("Rotate:").zip(value("Orientation confidence:"));
        Ok(found.map(|(turn, confidence)| (turn as i64, confidence)))
    }

    fn write(&self, image: &GrayImage) -> Result<PathBuf> {
        let path = self.context.file(&format!("page-{}.pgm", self.page));
        write_gray(image, &path)?;
        Ok(path)
    }

    fn tesseract(&self, image: &GrayImage, arguments: &[&str]) -> Result<Answer> {
        let input = self.write(image)?;
        let dpi = format!("{:.0}", self.dpi.clamp(70.0, 2400.0));
        let mut all = vec![
            input.clone().into(),
            "stdout".into(),
            "--dpi".into(),
            dpi.into(),
        ];
        all.extend(arguments.iter().map(Into::into));
        // One page uses one thread. Several pages run at the same time.
        let mut environment = vec![("OMP_THREAD_LIMIT", "1".into())];
        if let Some(data) = &self.context.programs.language_data {
            environment.push(("TESSDATA_PREFIX", data.into()));
        }
        let end = Instant::now() + LONGEST_PAGE;
        let program = &self.context.programs.tesseract;
        let ended = self
            .context
            .run("tesseract", program, all, environment, end);
        std::fs::remove_file(input)?;
        let ended = match ended {
            Err(Error::Installation(InstallationError::TookTooLong { .. }))
                if end < self.context.end =>
            {
                return Ok(Answer::TookTooLong);
            }
            other => other?,
        };
        if ended.messages.contains("Error opening data file") {
            let language = missing_language(&ended.messages, arguments[1]);
            return Err(SettingsError::MissingLanguage { language }.into());
        }
        const NOT_OPENED: &str = "cannot read input file ";
        if let Some((_, reason)) = ended.messages.split_once(NOT_OPENED) {
            let reason = plain(reason.lines().next().unwrap_or("no reason"));
            return Err(Error::no_access("tesseract", reason));
        }
        match ended.code {
            0 => {
                let answer = String::from_utf8(ended.output);
                answer
                    .map(Answer::Text)
                    .map_err(|error| Error::answer("tesseract", error))
            }
            // It always says why, but there was no place for it.
            1 if ended.messages.trim().is_empty() => {
                Err(Error::incomplete("tesseract", self.context.folder))
            }
            1 => Ok(Answer::Refused),
            code => Err(Error::answer("tesseract", format!("exit code {code}"))),
        }
    }
}

enum Answer {
    Text(String),
    Refused,
    TookTooLong,
}

/// Tesseract names the file that it did not find: `.../pol.traineddata`.
fn missing_language(messages: &str, wanted: &str) -> String {
    let words = messages.split_whitespace();
    let mut files = words.filter_map(|word| word.strip_suffix(".traineddata"));
    let found = files.find_map(|file| {
        let mut codes = wanted.split('+');
        codes.find(|code| file.ends_with(&format!("/{code}")))
    });
    found.unwrap_or(wanted).to_owned()
}

fn read_table(table: &str, scale: f32) -> Recognized {
    /// From 0 to 100.
    const SURE: f32 = 70.0;
    /// Tesseract also reads words in a pattern of small shapes. It is sure of
    /// one in seventeen there. On a noisy scan it is sure of three in four, and
    /// of one in five when the page stands on its head.
    const MANY: usize = 100;
    const FEW_OF_THEM: usize = 10;
    let mut lines: Vec<Vec<Word>> = Vec::new();
    let mut line_box = [0.0; 2];
    let mut sure = 0;
    for row in table.lines().skip(1) {
        let cells: Vec<_> = row.split('\t').collect();
        let [
            level,
            _,
            _,
            _,
            _,
            _,
            left,
            top,
            width,
            height,
            confidence,
            text,
        ] = cells[..]
        else {
            continue;
        };
        let number = |cell: &str| cell.parse::<f32>().unwrap_or(0.0);
        let (left, top) = (number(left) * scale, number(top) * scale);
        let (right, bottom) = (left + number(width) * scale, top + number(height) * scale);
        // Tesseract adds signs for the direction, which are not on the page. A
        // search would not find such a word.
        let text = text.trim().replace(['\u{200e}', '\u{200f}'], "");
        match level {
            "4" => {
                lines.push(Vec::new());
                line_box = [top, bottom];
            }
            "5" if !text.is_empty() => {
                let letters = text.chars().filter(|letter| letter.is_alphanumeric());
                let is_word = letters.count() >= 2 || text.contains(needs_no_spaces);
                sure += usize::from(number(confidence) >= SURE && is_word);
                // Words of one line get the same height, so that a selection
                // looks even. In a line that is not level they do not.
                let is_even = line_box[1] - line_box[0] < 2.2 * (bottom - top);
                let [top, bottom] = if is_even { line_box } else { [top, bottom] };
                let word = Word {
                    text,
                    left,
                    top,
                    right,
                    bottom,
                };
                match lines.last_mut() {
                    Some(line) => line.push(word),
                    None => lines.push(vec![word]),
                }
            }
            _ => {}
        }
    }
    lines.retain(|line| !line.is_empty());
    let count: usize = lines.iter().map(Vec::len).sum();
    if count >= MANY && sure * FEW_OF_THEM < count {
        return Recognized::without_text(format!(
            "text recognition found {count} words and is sure of only {sure}, so they are left out"
        ));
    }
    Recognized {
        full_lines: lines.iter().filter(|line| line.len() >= 3).count(),
        lines: lines.into_iter().map(joined).collect(),
        sure,
        problem: None,
    }
}

/// Chinese and Japanese have no spaces between words.
fn needs_no_spaces(letter: char) -> bool {
    matches!(letter,
        '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
}

/// Tesseract gives nearly each Chinese or Japanese letter as a word. A search
/// for a word of two letters would not find it, so letters that stand side by
/// side become one word.
fn joined(line: Vec<Word>) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::with_capacity(line.len());
    // Some of these letters are only a stroke, so one of them says little.
    let height = |word: &Word| word.bottom - word.top;
    let highest = line.iter().map(height).fold(0.0, f32::max);
    for word in line {
        if let Some(last) = words.last_mut()
            && last.text.ends_with(needs_no_spaces)
            && word.text.starts_with(needs_no_spaces)
            && word.left - last.right < highest
        {
            last.text.push_str(&word.text);
            last.top = last.top.min(word.top);
            last.right = last.right.max(word.right);
            last.bottom = last.bottom.max(word.bottom);
        } else {
            words.push(word);
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_becomes_lines_of_words() {
        let table = "level\tpage\tblock\tpar\tline\tword\tleft\ttop\twidth\theight\tconf\ttext\n\
                     4\t1\t1\t1\t1\t0\t10\t20\t100\t10\t-1\t\n\
                     5\t1\t1\t1\t1\t1\t10\t22\t40\t8\t96.5\tHello\n\
                     5\t1\t1\t1\t1\t2\t60\t20\t50\t9\t12\t\u{200f}42\u{200e}\n\
                     4\t1\t1\t1\t2\t0\t10\t40\t100\t10\t-1\t\n\
                     5\t1\t1\t1\t2\t1\t10\t40\t40\t8\t95\t \n\
                     5\tbroken\n";
        let read = read_table(table, 0.5);
        assert_eq!(read.text(), "Hello 42");
        assert_eq!(read.sure, 1);
        let place = |word: &Word| (word.left, word.top, word.right, word.bottom);
        assert_eq!(place(&read.lines[0][0]), (5.0, 10.0, 25.0, 15.0));
    }

    #[test]
    fn a_pattern_has_no_words() {
        let table = |sure: usize, all: usize| {
            let rows = (0..all).map(|word| {
                let confidence = if word < sure { 90 } else { 30 };
                format!("5\t1\t1\t1\t1\t1\t0\t0\t9\t9\t{confidence}\tAhi\n")
            });
            read_table(&format!("title\n{}", rows.collect::<String>()), 1.0)
        };
        assert_eq!(table(10, 100).words().len(), 100);
        assert_eq!(table(0, 99).words().len(), 99);
        let pattern = table(9, 100);
        assert_eq!((pattern.words().len(), pattern.sure), (0, 0));
        assert!(pattern.problem.unwrap().contains("found 100 words"));
    }

    #[test]
    fn chinese_and_japanese_letters_become_words() {
        let word = |text: &str, left: f32| Word {
            text: text.into(),
            left,
            top: 0.0,
            right: left + 10.0,
            bottom: 12.0,
        };
        let join = |words: &[(&str, f32)]| {
            let line = words.iter().map(|(text, left)| word(text, *left)).collect();
            let words = joined(line).into_iter();
            words
                .map(|word| (word.text, word.left, word.right))
                .collect::<Vec<_>>()
        };
        let place = |text: &str, left, right| (text.to_owned(), left, right);
        assert_eq!(
            join(&[("会", 0.0), ("议", 11.0)]),
            [place("会议", 0.0, 21.0)]
        );
        // The next column of a table is another word.
        assert_eq!(join(&[("会", 0.0), ("议", 60.0)]).len(), 2);
        assert_eq!(join(&[("meeting", 0.0), ("room", 11.0)]).len(), 2);
        assert_eq!(join(&[("是", 0.0), ("85", 11.0)]).len(), 2);
    }

    #[test]
    fn the_missing_language_has_its_name() {
        let messages = "Error opening data file /usr/share/tessdata/pol.traineddata\nPlease";
        assert_eq!(missing_language(messages, "deu+pol"), "pol");
        assert_eq!(
            missing_language("Error opening data file", "deu+pol"),
            "deu+pol"
        );
    }
}
