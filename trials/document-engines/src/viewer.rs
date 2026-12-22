//! PDFium: pictures of pages and the text of a PDF.
//!
//! PDFium is C++ and reads files from strangers. The product must start it in
//! a child process with limits. This whole trial is such a process.

use std::path::Path;

use pdfium_render::prelude::*;

use crate::geometry::{Frame, POINTS_PER_INCH, Word};
use crate::picture::Picture;
use crate::{Result, fail};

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

    pub fn render(&self, page: usize, dpi: f32) -> Result<Picture> {
        let page = self.0.pages().get(page as PdfPageIndex)?;
        let settings = PdfRenderConfig::new()
            .scale_page_by_factor(dpi / POINTS_PER_INCH)
            .set_clear_color(PdfColor::WHITE);
        let image = page.render_with_config(&settings)?;
        let (width, height) = (image.width() as u32, image.height() as u32);
        let pixels: Vec<u8> = image
            .as_rgba_bytes()
            .chunks_exact(4)
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .collect();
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

    pub fn text(&self, page: usize) -> Result<String> {
        let page = self.0.pages().get(page as PdfPageIndex)?;
        Ok(page.text()?.all().replace("\r\n", "\n"))
    }

    /// The words of a page with their places on the upright page.
    /// `invisible` selects the text of an earlier text recognition.
    pub fn words(&self, page: usize, frame: Frame, invisible: Option<bool>) -> Result<Vec<Word>> {
        let page = self.0.pages().get(page as PdfPageIndex)?;
        let text = page.text()?;
        let mut words: Vec<Word> = Vec::new();
        let mut open = false;
        for letter in text.chars().iter() {
            let Some(unicode) = letter.unicode_char() else {
                continue;
            };
            if unicode.is_whitespace() || unicode.is_control() {
                open = false;
                continue;
            }
            if let Some(wanted) = invisible {
                let hidden = matches!(letter.render_mode(), Ok(PdfPageTextRenderMode::Invisible));
                if hidden != wanted {
                    open = false;
                    continue;
                }
            }
            let bounds = letter.loose_bounds()?;
            let (x1, y1) = frame.to_upright(bounds.left().value, bounds.bottom().value);
            let (x2, y2) = frame.to_upright(bounds.right().value, bounds.top().value);
            let (left, right) = (x1.min(x2), x1.max(x2));
            let (top, bottom) = (y1.min(y2), y1.max(y2));
            match words.last_mut().filter(|_| open) {
                Some(word) => {
                    word.text.push(unicode);
                    word.left = word.left.min(left);
                    word.right = word.right.max(right);
                    word.top = word.top.min(top);
                    word.bottom = word.bottom.max(bottom);
                }
                None => words.push(Word {
                    text: unicode.to_string(),
                    left,
                    top,
                    right,
                    bottom,
                }),
            }
            open = true;
        }
        Ok(words)
    }

    pub fn bookmarks(&self) -> usize {
        self.0.bookmarks().iter().count()
    }

    pub fn links(&self) -> usize {
        let pages = self.0.pages();
        pages.iter().map(|page| page.links().len() as usize).sum()
    }
}
