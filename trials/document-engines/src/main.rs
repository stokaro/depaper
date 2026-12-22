//! A trial for a decision, not a part of Depaper. README.md says more.
//!
//! It turns a PDF or a picture into a PDF/A file with searchable text, only
//! with programs and libraries under permissive licenses: PDFium, qpdf and
//! Tesseract, and Rust crates.

mod archive;
mod fonts;
mod geometry;
mod keep;
mod measure;
mod ocr;
mod picture;
mod viewer;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

use lopdf::Document;
use serde_json::json;

use crate::archive::{Archive, Facts, Part, area, encode};
use crate::geometry::Frame;
use crate::keep::{Keeper, inherited};
use crate::ocr::Recognized;
use crate::picture::Picture;
use crate::viewer::{OpenFile, Viewer};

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
        from_pdf(input, &folder, settings)
    } else {
        from_pictures(input, &folder, settings)
    };
    std::fs::remove_dir_all(&folder)?;
    let (data, pages) = made?;
    std::fs::write(output, &data)?;
    let text: Vec<_> = pages.iter().map(|page| page.text.as_str()).collect();
    Ok(json!({
        "seconds": started.elapsed().as_secs_f32(),
        "size": data.len(),
        "text": text.join("\n\n"),
        "pages": pages.iter().map(|page| &page.how).collect::<Vec<_>>(),
    }))
}

struct Report {
    text: String,
    how: String,
}

fn from_pictures(
    input: &Path,
    folder: &Path,
    settings: &Settings,
) -> Result<(Vec<u8>, Vec<Report>)> {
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
            archive.add_picture(&page, encode(&page, lossless)?, &words)?;
            reports.push(Report {
                text: scan.recognized.text(),
                how: format!("picture{}", scan.changes()),
            });
        }
    }
    Ok((archive.finish(&Facts::default())?, reports))
}

fn from_pdf(input: &Path, folder: &Path, settings: &Settings) -> Result<(Vec<u8>, Vec<Report>)> {
    let clean = folder.join("repaired.pdf");
    repair(input, &clean)?;
    let source = Document::load(&clean)?;
    let viewer = library()?;
    let file = viewer.open(&clean)?;
    let ids: Vec<_> = source.page_iter().collect();
    if ids.len() != file.page_count() || ids.is_empty() {
        return Err(fail("the programs do not agree on the number of pages"));
    }
    let mut archive = Archive::new(settings.part);
    let mut keeper = Keeper::new(&source, settings.part);
    let mut reports = Vec::new();
    let numbers: Vec<usize> = (0..ids.len()).collect();
    for (_, group) in groups(&numbers, settings.jobs) {
        // PDFium draws one page at a time. The recognition runs in parallel.
        let mut drawn = Vec::new();
        for page in group {
            drawn.push(Drawn::new(&file, *page)?);
        }
        let scans = in_parallel(&drawn, |_, drawn| {
            let picture = drawn.picture.as_ref();
            picture
                .map(|picture| Scan::read(picture, folder, drawn.page, settings))
                .transpose()
        })?;
        for (drawn, scan) in drawn.into_iter().zip(scans) {
            let page = PageOfPdf {
                source: &source,
                file: &file,
                id: ids[drawn.page],
                number: drawn.page,
            };
            reports.push(page.add(drawn, scan, &mut keeper, &mut archive, settings)?);
        }
    }
    Ok((archive.finish(&Facts::of(&source))?, reports))
}

/// Lets qpdf rebuild the structure of the file, and draw into the pages what
/// stands above them: values of form fields, stamps and marks. What a viewer
/// does not show on the screen is left out.
fn repair(input: &Path, output: &Path) -> Result<()> {
    let status = Command::new("qpdf")
        .args([
            "--warning-exit-0",
            "--object-streams=disable",
            "--decode-level=generalized",
            "--recompress-flate",
            "--generate-appearances",
            "--flatten-annotations=screen",
        ])
        .args([input, output])
        .output()?;
    if status.status.success() {
        Ok(())
    } else {
        Err(fail("qpdf could not repair the file"))
    }
}

/// A page before the recognition. A page with text of its own has no picture.
struct Drawn {
    page: usize,
    text: String,
    picture: Option<Picture>,
}

impl Drawn {
    fn new(file: &OpenFile, page: usize) -> Result<Self> {
        let text = file.text(page)?;
        let picture = if text.trim().is_empty() {
            let dpi = file.resolution(page)?.unwrap_or(300.0).clamp(200.0, 600.0);
            Some(file.render(page, dpi)?)
        } else {
            None
        };
        Ok(Self {
            page,
            text,
            picture,
        })
    }
}

struct PageOfPdf<'a, 'file> {
    source: &'a Document,
    file: &'a OpenFile<'file>,
    id: lopdf::ObjectId,
    number: usize,
}

impl PageOfPdf<'_, '_> {
    fn add(
        &self,
        drawn: Drawn,
        scan: Option<Scan>,
        keeper: &mut Keeper,
        archive: &mut Archive,
        settings: &Settings,
    ) -> Result<Report> {
        let (media, mut frame) = self.frame()?;
        let text = scan
            .as_ref()
            .map_or(drawn.text, |scan| scan.recognized.text());
        let mut words = scan
            .as_ref()
            .map(|scan| scan.recognized.words())
            .unwrap_or_default();
        let must_redraw = if settings.gray {
            Some("it is turned gray".to_owned())
        } else {
            scan.as_ref().and_then(|scan| scan.redraw(settings))
        };
        let changes = scan.as_ref().map(Scan::changes).unwrap_or_default();
        let kept = match must_redraw {
            Some(reason) => Err(reason),
            None => keeper.page(self.id, &mut archive.document),
        };
        let reason = match kept {
            Ok(page) => {
                if page.had_invisible_text {
                    words = self.file.words(self.number, frame, Some(true))?;
                }
                if let Some(scan) = &scan {
                    frame.turn = (frame.turn + scan.turn) % 360;
                }
                archive.add_kept(page, frame, media, &words)?;
                return Ok(Report {
                    text,
                    how: format!("kept{changes}"),
                });
            }
            Err(reason) => reason,
        };
        let picture = match (&scan, drawn.picture) {
            (Some(scan), Some(picture)) => scan.corrected(picture, settings),
            _ => {
                words = self.file.words(self.number, frame, None)?;
                self.file.render(self.number, 300.0)?
            }
        };
        let picture = if settings.gray {
            picture.without_colors()
        } else {
            picture
        };
        archive.add_picture(&picture, encode(&picture, false)?, &words)?;
        Ok(Report {
            text,
            how: format!("picture{changes}, because {reason}"),
        })
    }

    fn frame(&self) -> Result<([f32; 4], Frame)> {
        let entry = |key: &[u8]| inherited(self.source, self.id, key);
        let media = entry(b"MediaBox").ok_or_else(|| fail("a page has no size"))?;
        let media = area(media, self.source)?;
        let crop = entry(b"CropBox")
            .map(|crop| area(crop, self.source))
            .transpose()?;
        // Only the part of the crop box inside the page counts.
        let crop = crop.map_or(media, |crop| {
            [
                crop[0].max(media[0]),
                crop[1].max(media[1]),
                crop[2].min(media[2]),
                crop[3].min(media[3]),
            ]
        });
        let turn = entry(b"Rotate")
            .and_then(|turn| turn.as_i64().ok())
            .unwrap_or(0);
        let [left, bottom, right, top] = crop;
        let frame = Frame {
            left,
            bottom,
            right,
            top,
            turn: turn.rem_euclid(360) / 90 * 90,
        };
        Ok((media, frame))
    }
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
                recognized: Recognized { lines: Vec::new() },
            });
        }
        let mut turn = 0;
        if settings.rotate {
            let found = ocr::orientation(&gray, picture.dpi, folder, page)?;
            turn = found
                .filter(|(_, sure)| *sure >= settings.threshold)
                .map_or(0, |(turn, _)| turn);
        }
        let upright = Picture {
            pixels: picture::Pixels::Gray(gray),
            dpi: picture.dpi,
        };
        let upright = upright.turned(turn);
        gray = upright.gray();
        let recognize = |mut gray| {
            if settings.clean != Clean::None {
                gray = picture::without_dots(gray, picture.dpi);
            }
            ocr::recognize(&gray, picture.dpi, &settings.languages, folder, page)
        };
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
