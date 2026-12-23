//! PDFium: pictures of pages and the text of a PDF.
//!
//! PDFium is C++ and reads files from strangers. The product must start it in
//! a child process with limits. This whole trial is such a process.

use std::path::Path;

use pdfium_render::prelude::*;

use crate::geometry::{Frame, POINTS_PER_INCH, Word};
use crate::order::{self, Letter};
use crate::picture::Picture;
use crate::{Result, fail};

/// Limits for the picture of a page. An A2 page has 35 million pixels with
/// 300 dpi. No format for pictures is safe above 32,000 pixels for a side.
const MOST_PIXELS: f32 = 36e6;
const LONGEST_SIDE: f32 = 32_000.0;

pub struct Viewer(Pdfium);

pub struct OpenFile<'a>(PdfDocument<'a>);

impl Viewer {
    pub fn load(library: &Path) -> Result<Self> {
        Ok(Self(Pdfium::new(Pdfium::bind_to_library(library)?)))
    }

    pub fn open(&self, file: &Path) -> Result<OpenFile<'_>> {
        Ok(OpenFile(self.0.load_pdf_from_file(file, None)?))
    }
}

impl OpenFile<'_> {
    pub fn page_count(&self) -> usize {
        self.0.pages().len() as usize
    }

    /// Size of the upright page in points.
    pub fn size(&self, page: usize) -> Result<(f32, f32)> {
        let page = self.0.pages().get(page as PdfPageIndex)?;
        Ok((page.width().value, page.height().value))
    }

    /// The visible area of a page and its rotation mark.
    pub fn frame(&self, page: usize) -> Result<Frame> {
        let page = self.0.pages().get(page as PdfPageIndex)?;
        let boxes = page.boundaries();
        let area = boxes.crop().or_else(|_| boxes.media())?.bounds;
        let turn = match page.rotation()? {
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

    /// Draws the page as a viewer shows it on the screen.
    pub fn render(&self, page: usize, dpi: f32) -> Result<Picture> {
        self.render_turned(page, dpi, 0)
    }

    /// `back` is a turn against the clock, in degrees.
    pub fn render_turned(&self, page: usize, dpi: f32, back: i64) -> Result<Picture> {
        let page = self.0.pages().get(page as PdfPageIndex)?;
        let rotation = match back.rem_euclid(360) {
            90 => PdfPageRenderRotation::Degrees270,
            180 => PdfPageRenderRotation::Degrees180,
            270 => PdfPageRenderRotation::Degrees90,
            _ => PdfPageRenderRotation::None,
        };
        let settings = PdfRenderConfig::new()
            .scale_page_by_factor(dpi / POINTS_PER_INCH)
            .rotate(rotation, true)
            .set_clear_color(PdfColor::WHITE);
        let image = page.render_with_config(&settings)?;
        let (width, height) = (image.width() as u32, image.height() as u32);
        let bytes = image.as_rgba_bytes();
        let (colors, _) = bytes.as_chunks::<4>();
        let colors = colors.iter();
        let pixels = colors.flat_map(|[red, green, blue, _]| [*red, *green, *blue]);
        let pixels = pixels.collect();
        Picture::from_rgb(width, height, dpi, pixels)
            .ok_or_else(|| fail("PDFium returned a picture of the wrong size"))
    }

    /// The resolution of the sharpest picture on the page, if there is one.
    pub fn resolution(&self, page: usize) -> Result<Option<f32>> {
        let page = self.0.pages().get(page as PdfPageIndex)?;
        let mut best: Option<f32> = None;
        for object in page.objects().iter() {
            let Some(image) = object.as_image_object() else {
                continue;
            };
            let bounds = object.bounds()?;
            let width = bounds.width().value.max(bounds.height().value);
            let pixels = image.width()?.max(image.height()?) as f32;
            if width > 0.0 {
                let dpi = pixels * POINTS_PER_INCH / width;
                best = Some(best.map_or(dpi, |known| known.max(dpi)));
            }
        }
        Ok(best)
    }

    /// The text of the page in reading order.
    pub fn text(&self, page: usize, frame: Frame) -> Result<String> {
        let lines = self.lines(page, frame)?;
        let lines = lines.iter().map(|line| {
            let words = line.iter().map(|word| string(word));
            words.collect::<Vec<_>>().join(" ")
        });
        Ok(lines.collect::<Vec<_>>().join("\n"))
    }

    /// The words of a page with their places on the upright page.
    /// `invisible` selects the text of an earlier text recognition.
    pub fn words(&self, page: usize, frame: Frame, invisible: Option<bool>) -> Result<Vec<Word>> {
        let is_wanted = |letter: &Letter| invisible.is_none_or(|wanted| letter.hidden == wanted);
        let mut words = self.lines(page, frame)?.concat();
        for word in &mut words {
            word.retain(is_wanted);
        }
        words.retain(|word| !word.is_empty());
        let words = words.iter().map(|word| {
            let least = |value: fn(&Letter) -> f32| {
                let values = word.iter().map(value);
                values.fold(f32::INFINITY, f32::min)
            };
            Word {
                text: string(word),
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
        let page = self.0.pages().get(page as PdfPageIndex)?;
        let text = page.text()?;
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
            let bounds = letter.loose_bounds()?;
            let (x1, y1) = frame.to_upright(bounds.left().value, bounds.bottom().value);
            let (x2, y2) = frame.to_upright(bounds.right().value, bounds.top().value);
            let (x, y) = letter.origin()?;
            let (origin, baseline) = frame.to_upright(x.value, y.value);
            let mut middle = (x1 + x2) / 2.0;
            if order::is_mark(unicode) {
                let ink = letter.tight_bounds()?;
                let (x1, _) = frame.to_upright(ink.left().value, ink.bottom().value);
                let (x2, _) = frame.to_upright(ink.right().value, ink.top().value);
                middle = (x1 + x2) / 2.0;
            }
            line.push(Letter {
                unicode,
                left: x1.min(x2),
                top: y1.min(y2),
                right: x1.max(x2),
                bottom: y1.max(y2),
                origin,
                baseline,
                size: letter.scaled_font_size().value,
                middle,
                hidden: matches!(letter.render_mode(), Ok(PdfPageTextRenderMode::Invisible)),
            });
        }
        lines.push(order::words(&line));
        Ok(lines)
    }

    pub fn bookmarks(&self) -> usize {
        self.0.bookmarks().iter().count()
    }

    pub fn links(&self) -> usize {
        let pages = self.0.pages();
        pages.iter().map(|page| page.links().len()).sum()
    }
}

fn string(word: &[Letter]) -> String {
    word.iter().map(|letter| letter.unicode).collect()
}
