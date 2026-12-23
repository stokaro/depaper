//! PDFium: pictures of pages and the text of a PDF.
//!
//! PDFium is C++ and reads files from strangers. It is loaded only here, in a
//! child process with limits that lives for one document.

use std::path::Path;

use pdfium_render::prelude::*;

use super::geometry::{Frame, POINTS_PER_INCH, Word};
use super::order::{self, Letter};
use super::picture::Picture;
use crate::error::{Error, InstallationError, Result};
use crate::rules::{Facts, Protection};

/// Limits for a picture that Depaper draws. An A2 page has 35 million pixels
/// with 300 dpi. No format for pictures is safe above 32,000 pixels for a side.
pub const MOST_PIXELS: f32 = 36e6;
const LONGEST_SIDE: f32 = 32_000.0;

pub struct Viewer(Pdfium);

pub struct OpenFile<'a>(PdfDocument<'a>);

/// Why PDFium did not open a file.
#[derive(Debug, PartialEq, Eq)]
pub enum NotOpened {
    NeedsPassword,
    Damaged,
}

/// Which text of a page counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    All,
    /// What a person can see.
    Visible,
    /// The result of an earlier text recognition, over a picture.
    Invisible,
}

impl Viewer {
    pub fn load(library: &Path) -> Result<Self> {
        let library = Pdfium::bind_to_library(library).map_err(|error| {
            // The message is the error of the system inside a Rust structure.
            let error = error.to_string();
            let reason = error.split('"').nth(1).unwrap_or(&error);
            Error::from(InstallationError::NotStarted {
                program: "PDFium".into(),
                reason: crate::child::plain(reason),
            })
        })?;
        Ok(Self(Pdfium::new(library)))
    }

    pub fn open(&self, file: &Path) -> std::result::Result<OpenFile<'_>, NotOpened> {
        match self.0.load_pdf_from_file(file, None) {
            Ok(document) if !document.pages().is_empty() => Ok(OpenFile(document)),
            Err(PdfiumError::PdfiumLibraryInternalError(
                PdfiumInternalError::PasswordError | PdfiumInternalError::SecurityError,
            )) => Err(NotOpened::NeedsPassword),
            _ => Err(NotOpened::Damaged),
        }
    }
}

/// PDFium reads a page of a file that it already opened. If that fails, the
/// page is the reason.
fn page_error(_: PdfiumError) -> Error {
    // The error of the library has no details for this case.
    Error::damaged("PDFium cannot read one of its pages")
}

impl OpenFile<'_> {
    pub fn page_count(&self) -> usize {
        usize::try_from(self.0.pages().len()).unwrap_or(0)
    }

    fn page(&self, page: usize) -> Result<PdfPage<'_>> {
        let index = PdfPageIndex::try_from(page).map_err(|_| Error::damaged("too many pages"))?;
        self.0.pages().get(index).map_err(page_error)
    }

    /// Everything but the text of the pages.
    pub fn facts(&self) -> Facts {
        // An empty field for a signature is not a signature.
        let is_signed = self
            .0
            .signatures()
            .iter()
            .any(|signature| !signature.bytes().is_empty());
        let revision = self.0.permissions().security_handler_revision();
        let is_open = matches!(revision, Ok(PdfSecurityHandlerRevision::Unprotected));
        Facts {
            pages: Vec::new(),
            is_tagged: self.0.catalog().is_tagged(),
            is_signed,
            protection: if is_open {
                Protection::None
            } else {
                Protection::Restricted
            },
        }
    }

    /// Whether something stands above the pages that has a text, such as the
    /// values of a form.
    pub fn has_drawn_annotations(&self) -> bool {
        let pages = self.0.pages();
        pages.iter().any(|page| {
            let mut annotations = page.annotations().iter();
            annotations.any(|annotation| {
                let kind = annotation.annotation_type();
                !matches!(
                    kind,
                    PdfPageAnnotationType::Link | PdfPageAnnotationType::Popup
                )
            })
        })
    }

    /// Size of the upright page in points.
    pub fn size(&self, page: usize) -> Result<(f32, f32)> {
        let page = self.page(page)?;
        let (width, height) = (page.width().value, page.height().value);
        if width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite() {
            Ok((width, height))
        } else {
            Err(Error::damaged("a page has no size"))
        }
    }

    /// The visible area of a page and its rotation mark.
    pub fn frame(&self, page: usize) -> Result<Frame> {
        let page = self.page(page)?;
        // The other boxes are only there if the page itself has them, and not
        // if it takes them from a group of pages.
        let area = page.boundaries().bounding().map_err(page_error)?.bounds;
        let turn = match page.rotation().map_err(page_error)? {
            PdfPageRenderRotation::None => 0,
            PdfPageRenderRotation::Degrees90 => 90,
            PdfPageRenderRotation::Degrees180 => 180,
            PdfPageRenderRotation::Degrees270 => 270,
        };
        Ok(Frame {
            left: area.left().value,
            bottom: area.bottom().value,
            right: area.right().value,
            top: area.top().value,
            turn,
        })
    }

    /// The resolution that a picture of this page can have at most.
    pub fn highest_resolution(&self, page: usize) -> Result<f32> {
        let (width, height) = self.size(page)?;
        let by_area = (MOST_PIXELS / (width * height)).sqrt();
        let by_side = LONGEST_SIDE / width.max(height);
        Ok(by_area.min(by_side) * POINTS_PER_INCH)
    }

    /// Draws the page as a viewer shows it on the screen, or without the notes
    /// and form fields above it. `back` is a turn against the clock, in
    /// degrees.
    pub fn render(&self, page: usize, dpi: f32, back: i64, has_notes: bool) -> Result<Picture> {
        let settings = PdfRenderConfig::new()
            .scale_page_by_factor(dpi / POINTS_PER_INCH)
            .render_annotations(has_notes)
            .render_form_data(has_notes);
        self.draw(page, dpi, back, settings)
    }

    fn draw(&self, page: usize, dpi: f32, back: i64, settings: PdfRenderConfig) -> Result<Picture> {
        let (width, height) = self.size(page)?;
        let scale = dpi / POINTS_PER_INCH;
        // Four bytes for each pixel.
        super::check_memory(
            (width * scale).ceil() as usize * (height * scale).ceil() as usize * 4,
        )?;
        let page = self.page(page)?;
        let rotation = match back.rem_euclid(360) {
            90 => PdfPageRenderRotation::Degrees270,
            180 => PdfPageRenderRotation::Degrees180,
            270 => PdfPageRenderRotation::Degrees90,
            _ => PdfPageRenderRotation::None,
        };
        let settings = settings
            .rotate(rotation, true)
            .set_format(PdfBitmapFormat::BGRx)
            .set_clear_color(PdfColor::WHITE);
        let drawn = page.render_with_config(&settings).map_err(page_error)?;
        let (width, height) = (drawn.width() as u32, drawn.height() as u32);
        let mut pixels = drawn.as_raw_bytes();
        drop(drawn);
        // Each pixel has red, green, blue and an unused byte.
        let count = pixels.len() / 4;
        for index in 0..count {
            pixels.copy_within(index * 4..index * 4 + 3, index * 3);
        }
        pixels.truncate(count * 3);
        Picture::from_rgb(width, height, dpi, pixels)
            .ok_or_else(|| Error::answer("PDFium", "a picture has the wrong size"))
    }

    /// The resolution of the sharpest picture on the page, and the number of
    /// pixels of the largest one.
    pub fn pictures(&self, page: usize) -> Result<(Option<f32>, u64)> {
        let page = self.page(page)?;
        let (mut best, mut most) = (None, 0);
        for object in page.objects().iter() {
            let Some(image) = object.as_image_object() else {
                continue;
            };
            let (Ok(width), Ok(height), Ok(bounds)) =
                (image.width(), image.height(), object.bounds())
            else {
                continue;
            };
            let (width, height) = (width.max(0) as u64, height.max(0) as u64);
            most = most.max(width * height);
            let length = bounds.width().value.max(bounds.height().value);
            if length > 0.0 {
                let dpi = width.max(height) as f32 * POINTS_PER_INCH / length;
                best = Some(dpi.max(best.unwrap_or(0.0)));
            }
        }
        Ok((best, most))
    }

    /// The text of the page in reading order.
    pub fn text(&self, page: usize, frame: Frame, layer: Layer) -> Result<String> {
        let lines = self.lines(page, frame)?;
        let lines = lines.iter().filter_map(|line| {
            let words = line.iter().map(|word| layer.of(word));
            let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
            let words: Vec<_> = words.iter().map(|word| string(word)).collect();
            // Without the letters of another layer, a line can be empty. Other
            // empty lines separate paragraphs.
            let stays = !words.is_empty() || line.is_empty();
            stays.then(|| words.join(" "))
        });
        Ok(lines.collect::<Vec<_>>().join("\n"))
    }

    /// The words of a page with their places on the upright page.
    pub fn words(&self, page: usize, frame: Frame, layer: Layer) -> Result<Vec<Word>> {
        let words = self.lines(page, frame)?.concat();
        let words = words.iter().map(|word| layer.of(word));
        let words = words.filter(|word| !word.is_empty()).map(|word| {
            let least = |value: fn(&Letter) -> f32| {
                let values = word.iter().map(value);
                values.fold(f32::INFINITY, f32::min)
            };
            Word {
                text: string(&word),
                left: least(|letter| letter.left),
                top: least(|letter| letter.top),
                right: -least(|letter| -letter.right),
                bottom: -least(|letter| -letter.bottom),
            }
        });
        Ok(words.collect())
    }

    /// The letters of each word in each line.
    fn lines(&self, page: usize, frame: Frame) -> Result<Vec<Vec<Vec<Letter>>>> {
        let page = self.page(page)?;
        let text = page.text().map_err(page_error)?;
        let mut lines = Vec::new();
        let mut line = Vec::new();
        for letter in text.chars().iter() {
            let unicode = match letter.unicode_char() {
                // PDFium marks a hyphen at the end of a line this way.
                Some('\u{2}') => '-',
                Some('\n') => {
                    lines.push(order::words(&line));
                    line.clear();
                    continue;
                }
                Some(unicode) if unicode.is_control() => ' ',
                Some(unicode) => unicode,
                None => continue,
            };
            let place = letter.loose_bounds().and_then(|bounds| {
                let (x, y) = letter.origin()?;
                let ink = if order::is_mark(unicode) {
                    letter.tight_bounds()?
                } else {
                    bounds
                };
                Ok((bounds, x, y, ink))
            });
            let (bounds, x, y, ink) = place.map_err(page_error)?;
            let across = |rectangle: PdfRect| {
                let (left, bottom) = (rectangle.left().value, rectangle.bottom().value);
                let (right, top) = (rectangle.right().value, rectangle.top().value);
                (frame.to_upright(left, bottom), frame.to_upright(right, top))
            };
            let ((x1, y1), (x2, y2)) = across(bounds);
            let (origin, baseline) = frame.to_upright(x.value, y.value);
            let ((ink_1, _), (ink_2, _)) = across(ink);
            line.push(Letter {
                unicode,
                left: x1.min(x2),
                top: y1.min(y2),
                right: x1.max(x2),
                bottom: y1.max(y2),
                origin,
                baseline,
                size: letter.scaled_font_size().value,
                middle: (ink_1 + ink_2) / 2.0,
                hidden: matches!(letter.render_mode(), Ok(PdfPageTextRenderMode::Invisible)),
            });
        }
        lines.push(order::words(&line));
        Ok(lines)
    }
}

impl Layer {
    fn of(self, word: &[Letter]) -> Vec<Letter> {
        let mut word = word.to_vec();
        word.retain(|letter| match self {
            Self::All => true,
            Self::Visible => !letter.hidden,
            Self::Invisible => letter.hidden,
        });
        word
    }
}

fn string(word: &[Letter]) -> String {
    word.iter().map(|letter| letter.unicode).collect()
}
