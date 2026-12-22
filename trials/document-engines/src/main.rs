//! A trial for a decision, not a part of Depaper. README.md says more.
//!
//! It turns a PDF or a picture into a PDF/A file with searchable text, only
//! with programs and libraries under permissive licenses: PDFium, qpdf and
//! Tesseract, and Rust crates.

mod archive;
mod check;
mod fonts;
mod geometry;
mod keep;
mod losses;
mod measure;
mod ocr;
mod order;
mod pdf;
mod picture;
mod qpdf;
mod syntax;
mod viewer;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use serde_json::json;

use crate::archive::{Archive, Facts, Part, encode};
use crate::ocr::Recognized;
use crate::picture::Picture;
use crate::viewer::Viewer;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;

pub fn fail(message: &str) -> Error {
    message.into()
}

const USAGE: &str = "\
Usage:
  document-engines-trial archive <input> <output.pdf> [name=value ...]
  document-engines-trial measure <facts.json> <document> <archive.pdf>
  document-engines-trial compare <source.pdf> <archive.pdf>

Settings: languages=eng part=2 clean=clean deskew=true rotate=true
threshold=12 color=RGB jobs=4

PDFIUM names the library file of PDFium. qpdf and tesseract are in the PATH.";

#[derive(Clone, Copy, PartialEq)]
enum Clean {
    None,
    /// Only the picture that the text recognition reads.
    Input,
    /// The page of the archive file too.
    Final,
}

struct Settings {
    languages: String,
    part: Part,
    clean: Clean,
    deskew: bool,
    rotate: bool,
    threshold: f32,
    gray: bool,
    jobs: usize,
}

impl Settings {
    fn read(arguments: &[String]) -> Result<Self> {
        let mut settings = Self {
            languages: "eng".into(),
            part: Part::Two,
            clean: Clean::Input,
            deskew: true,
            rotate: true,
            threshold: 12.0,
            gray: false,
            jobs: 4,
        };
        for argument in arguments {
            let (name, value) = argument.split_once('=').ok_or_else(|| fail(USAGE))?;
            match (name, value) {
                ("languages", _) => settings.languages = value.into(),
                ("part", "1") => settings.part = Part::One,
                ("part", "2") => settings.part = Part::Two,
                ("part", "3") => settings.part = Part::Three,
                ("clean", "none") => settings.clean = Clean::None,
                ("clean", "clean") => settings.clean = Clean::Input,
                ("clean", "clean-final") => settings.clean = Clean::Final,
                ("deskew", _) => settings.deskew = value.parse()?,
                ("rotate", _) => settings.rotate = value.parse()?,
                ("threshold", _) => settings.threshold = value.parse()?,
                ("color", "RGB") => settings.gray = false,
                ("color", "Gray") => settings.gray = true,
                ("jobs", _) => settings.jobs = value.parse()?,
                _ => return Err(format!("unknown setting {argument}\n\n{USAGE}").into()),
            }
        }
        Ok(settings)
    }
}

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        ["archive", input, output, rest @ ..] => {
            let rest: Vec<_> = rest.iter().map(|text| (*text).to_owned()).collect();
            Settings::read(&rest)
                .and_then(|settings| make(Path::new(input), Path::new(output), &settings))
        }
        ["measure", facts, name, file] => library()
            .and_then(|viewer| measure::run(&viewer, Path::new(facts), name, Path::new(file))),
        ["compare", source, archive] => library()
            .and_then(|viewer| measure::compare(&viewer, Path::new(source), Path::new(archive))),
        _ => Err(fail(USAGE)),
    };
    match result {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn library() -> Result<Viewer> {
    let path = std::env::var_os("PDFIUM").ok_or_else(|| fail("PDFIUM is not set"))?;
    Viewer::load(&PathBuf::from(path))
}

/// Makes the archive file and returns a report. The input is only read.
fn make(input: &Path, output: &Path, settings: &Settings) -> Result<serde_json::Value> {
    let started = Instant::now();
    let folder = output.with_extension("work");
    std::fs::create_dir_all(&folder)?;
    let head = std::fs::read(input)?;
    let is_pdf = head
        .windows(5)
        .take(1024 * 16)
        .any(|bytes| bytes == b"%PDF-");
    let made = if is_pdf {
        library().and_then(|viewer| pdf::convert(&viewer, input, &folder, settings))
    } else {
        from_pictures(input, &folder, settings)
    };
    std::fs::remove_dir_all(&folder)?;
    let Made { data, pages, lost } = made?;
    std::fs::write(output, &data)?;
    let text: Vec<_> = pages.iter().map(|page| page.text.as_str()).collect();
    Ok(json!({
        "seconds": started.elapsed().as_secs_f32(),
        "size": data.len(),
        "text": text.join("\n\n"),
        "pages": pages.iter().map(|page| &page.how).collect::<Vec<_>>(),
        "lost": lost,
    }))
}

/// The archive file and what a person must know about it.
struct Made {
    data: Vec<u8>,
    pages: Vec<Report>,
    /// What the original has and the archive file does not have.
    lost: Vec<String>,
}

struct Report {
    text: String,
    how: String,
}

fn from_pictures(input: &Path, folder: &Path, settings: &Settings) -> Result<Made> {
    let mut archive = Archive::new(settings.part);
    let mut reports = Vec::new();
    let pictures = picture::read(input)?;
    // Only a JPEG file already lost something, so it may lose a little more.
    let lossless = !matches!(
        input.extension().and_then(|extension| extension.to_str()),
        Some("jpg" | "jpeg" | "heic" | "webp")
    );
    for (first, group) in groups(&pictures, settings.jobs) {
        let scans = in_parallel(group, |index, picture| {
            Scan::read(picture, folder, first + index, settings)
        })?;
        for (picture, scan) in group.iter().zip(scans) {
            let page = scan.corrected(picture.clone(), settings);
            let words = scan.recognized.words();
            archive.add_picture(page.size_in_points(), encode(&page, lossless)?, &words)?;
            reports.push(Report {
                text: scan.recognized.text(),
                how: format!("picture{}", scan.changes()),
            });
        }
    }
    Ok(Made {
        data: archive.finish(&Facts::default())?,
        pages: reports,
        lost: Vec::new(),
    })
}

/// What the recognition found on a picture of a page.
struct Scan {
    /// The clockwise turn that makes the page upright.
    turn: i64,
    /// The clockwise tilt of the lines after that.
    tilt: Option<f32>,
    recognized: Recognized,
}

impl Scan {
    fn read(picture: &Picture, folder: &Path, page: usize, settings: &Settings) -> Result<Self> {
        let mut gray = picture.gray();
        if picture::is_empty(&gray) {
            return Ok(Self {
                turn: 0,
                tilt: None,
                recognized: Recognized::default(),
            });
        }
        let recognize = |mut gray| {
            if settings.clean != Clean::None {
                gray = picture::without_dots(gray, picture.dpi);
            }
            ocr::recognize(&gray, picture.dpi, &settings.languages, folder, page)
        };
        let mut upright = Picture {
            pixels: picture::Pixels::Gray(gray),
            dpi: picture.dpi,
        };
        let mut turn = 0;
        if settings.rotate {
            let found = ocr::orientation(&upright.gray(), picture.dpi, folder, page)?;
            let found = found.filter(|(turn, sure)| *turn != 0 && *sure >= settings.threshold);
            if let Some((wanted, _)) = found {
                // Only words prove a turn. A pattern can look like letters
                // that stand on their head. Tesseract also reads lines that
                // stand on their side, so the number of words can be equal.
                let turned = upright.clone().turned(wanted);
                let after = recognize(turned.gray())?;
                let before = recognize(upright.gray())?;
                if after.sure > 0 && after.sure * 10 >= before.sure * 9 {
                    (turn, upright) = (wanted, turned);
                }
            }
        }
        gray = upright.gray();
        let tilt = settings
            .deskew
            .then(|| picture::tilt(&gray, picture.dpi))
            .flatten();
        if let Some(tilt) = tilt {
            let recognized = recognize(upright.clone().leveled(tilt).gray())?;
            // Only lines of text prove a tilt. A slanted drawing stays as it is.
            if recognized.has_paragraph() {
                return Ok(Self {
                    turn,
                    tilt: Some(tilt),
                    recognized,
                });
            }
        }
        Ok(Self {
            turn,
            tilt: None,
            recognized: recognize(gray)?,
        })
    }

    /// The reason why the page must be drawn again, if there is one. A turn by
    /// a quarter is only a mark on the page.
    fn redraw(&self, settings: &Settings) -> Option<String> {
        if self.tilt.is_some() {
            Some("it was not level".into())
        } else if settings.clean == Clean::Final {
            Some("it was cleaned".into())
        } else {
            None
        }
    }

    fn corrected(&self, picture: Picture, settings: &Settings) -> Picture {
        let mut picture = picture.turned(self.turn);
        if let Some(tilt) = self.tilt {
            picture = picture.leveled(tilt);
        }
        if settings.clean == Clean::Final {
            let dpi = picture.dpi;
            picture.pixels = picture::Pixels::Gray(picture::without_dots(picture.gray(), dpi));
        }
        picture
    }

    fn changes(&self) -> String {
        let turn = (self.turn != 0).then(|| format!(", turned by {}", self.turn));
        let tilt = self.tilt.map(|tilt| format!(", tilt {tilt:.2} removed"));
        [turn, tilt].into_iter().flatten().collect()
    }
}

/// Parts of a list with the number of their first entry.
fn groups<T>(items: &[T], size: usize) -> impl Iterator<Item = (usize, &[T])> {
    let size = size.max(1);
    items
        .chunks(size)
        .enumerate()
        .map(move |(index, group)| (index * size, group))
}

fn in_parallel<T: Sync, R: Send>(
    items: &[T],
    work: impl Fn(usize, &T) -> Result<R> + Sync,
) -> Result<Vec<R>> {
    std::thread::scope(|scope| {
        let work = &work;
        let threads: Vec<_> = items
            .iter()
            .enumerate()
            .map(|(index, item)| scope.spawn(move || work(index, item)))
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().map_err(|_| fail("the recognition stopped"))?)
            .collect()
    })
}
