//! PDFium: pictures of pages and the text of a PDF.
//!
//! PDFium is C++ and reads files from strangers. It is loaded only here, in a
//! child process with limits that lives for one document.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use pdfium_render::prelude::*;

use super::free_fonts::{FreeFonts, Replacement};
use super::geometry::{Frame, POINTS_PER_INCH, Word};
use super::order::{self, Letter};
use super::picture::Picture;
use crate::child::OUT_OF_MEMORY;
use crate::error::{Error, InstallationError, Result};
use crate::rules::{Facts, Protection};

/// Limits for a picture that Depaper draws. An A2 page has 35 million pixels
/// with 300 dpi. No format for pictures is safe above 32,000 pixels for a side.
pub const MOST_PIXELS: f32 = 36e6;
const LONGEST_SIDE: f32 = 32_000.0;

pub struct Viewer {
    library: Pdfium,
    free: FreeFonts,
}

pub struct OpenFile<'a> {
    document: PdfDocument<'a>,
    free: &'a FreeFonts,
}

/// The visible letters of a page that PDFium does not draw. Their font is not
/// in the file, and no replacement has them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Undrawn {
    /// The file says which letters these are.
    pub known: usize,
    /// The file gives only numbers, which had a meaning in the missing font.
    pub unknown: usize,
    /// The names in the PDF.
    pub fonts: BTreeSet<String>,
    /// The fonts with replacements, and how many letters these seem to have.
    replaced: BTreeMap<String, usize>,
}

impl Undrawn {
    /// The codes of this font choose letters only in the font itself, so the
    /// letters of the replacement are other ones.
    pub fn distrust(&mut self, font: &str) {
        if let Some(count) = self.replaced.remove(font) {
            self.known += count;
            self.fonts.insert(own_name(font));
        }
    }
}

/// Every call of PDFium that reads or draws something goes through here.
///
/// When PDFium gets no memory, it throws an exception of C++. The exception runs
/// through the binding, which then keeps its lock forever. The next call waits
/// for this lock, and the end of an open page or document is such a call. So
/// the process ends here, before anything is closed. For the same reason,
/// `call` must not hold a new page, text, picture or annotation while it asks
/// PDFium for more.
fn guarded<T>(call: impl FnOnce() -> T) -> T {
    struct EndOfProcess;
    impl Drop for EndOfProcess {
        fn drop(&mut self) {
            // An error of Rust releases the lock.
            if !std::thread::panicking() {
                eprintln!("{OUT_OF_MEMORY}");
                std::process::abort();
            }
        }
    }
    let end = EndOfProcess;
    let result = call();
    std::mem::forget(end);
    result
}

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
    /// `fonts` are the folders with the free fonts.
    pub fn load(library: &Path, fonts: &[PathBuf]) -> Result<Self> {
        let library = Pdfium::bind_to_library(library).map_err(|error| {
            // The message is the error of the system inside a Rust structure.
            let error = error.to_string();
            let reason = error.split('"').nth(1).unwrap_or(&error);
            Error::from(InstallationError::NotStarted {
                program: "PDFium".into(),
                reason: crate::child::plain(reason),
            })
        })?;
        let free = FreeFonts::find(fonts);
        let mut library = Pdfium::new(library);
        library.set_custom_font_provider(Box::new(free.clone()));
        Ok(Self { library, free })
    }

    pub fn open(&self, file: &Path) -> std::result::Result<OpenFile<'_>, NotOpened> {
        let free = &self.free;
        match guarded(|| self.library.load_pdf_from_file(file, None)) {
            Ok(document) if !document.pages().is_empty() => Ok(OpenFile { document, free }),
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
        usize::try_from(self.document.pages().len()).unwrap_or(0)
    }

    fn page(&self, page: usize) -> Result<PdfPage<'_>> {
        let index = PdfPageIndex::try_from(page).map_err(|_| Error::damaged("too many pages"))?;
        guarded(|| self.document.pages().get(index)).map_err(page_error)
    }

    /// Everything but the text of the pages.
    pub fn facts(&self) -> Facts {
        // An empty field for a signature is not a signature.
        let is_signed = guarded(|| {
            let mut signatures = self.document.signatures().iter();
            signatures.any(|signature| !signature.bytes().is_empty())
        });
        let revision = self.document.permissions().security_handler_revision();
        let is_open = matches!(revision, Ok(PdfSecurityHandlerRevision::Unprotected));
        Facts {
            pages: Vec::new(),
            is_tagged: self.document.catalog().is_tagged(),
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
        let mut pages = (0..self.page_count()).filter_map(|page| self.page(page).ok());
        pages.any(|page| {
            guarded(|| {
                let mut annotations = page.annotations().iter();
                annotations.any(|annotation| {
                    let kind = annotation.annotation_type();
                    !matches!(
                        kind,
                        PdfPageAnnotationType::Link | PdfPageAnnotationType::Popup
                    )
                })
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
        // The binding rounds in the same way.
        let pixels = |points: PdfPoints| (points.value * scale).round() as Pixels;
        let (mut across, mut down) = (pixels(page.width()), pixels(page.height()));
        if matches!(back.rem_euclid(360), 90 | 270) {
            (across, down) = (down, across);
        }
        let drawn = guarded(|| PdfBitmap::empty(across, down, PdfBitmapFormat::BGRx));
        let mut drawn = drawn.map_err(page_error)?;
        guarded(|| page.render_into_bitmap_with_config(&mut drawn, &settings))
            .map_err(page_error)?;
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

    /// Looks for letters that are missing when this page is drawn.
    ///
    /// The picture alone cannot tell it: a letter in white, below a picture or
    /// outside of the frame of its field leaves no ink either, and a box in
    /// place of a letter does.
    pub fn undrawn(&self, page: usize) -> Result<Undrawn> {
        let page = self.page(page)?;
        let text = guarded(|| page.text()).map_err(page_error)?;
        Ok(guarded(|| undrawn_letters(&text, self.free)))
    }

    /// The resolution of the sharpest picture on the page, and the number of
    /// pixels of the largest one.
    pub fn pictures(&self, page: usize) -> Result<(Option<f32>, u64)> {
        let page = self.page(page)?;
        Ok(guarded(|| pictures_on(&page)))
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
        let text = guarded(|| page.text()).map_err(page_error)?;
        guarded(|| lines_of(&text, frame))
    }
}

fn undrawn_letters(text: &PdfPageText<'_>, free: &FreeFonts) -> Undrawn {
    let mut undrawn = Undrawn::default();
    let mut replacements: Vec<(String, Replacement<'_>)> = Vec::new();
    for letter in text.chars().iter() {
        let unicode = letter.unicode_char().unwrap_or('\u{0}');
        if letter.is_generated().unwrap_or(true) || is_empty(unicode) {
            continue;
        }
        let Ok(object) = letter.text_object() else {
            continue;
        };
        let font = object.font();
        if object.render_mode() == PdfPageTextRenderMode::Invisible
            || font.is_embedded().unwrap_or(true)
        {
            continue;
        }
        let name = font.name();
        let known = replacements.iter().position(|(known, _)| *known == name);
        let place = known.unwrap_or_else(|| {
            let data = font.data().unwrap_or_default();
            let replacement = Replacement::new(name.clone(), data, free);
            replacements.push((name.clone(), replacement));
            replacements.len() - 1
        });
        // The binding gives the opposite of what PDFium says.
        let has_meaning = letter.has_unicode_map_error().unwrap_or(true);
        if !has_meaning {
            undrawn.unknown += 1;
        } else if !replacements[place].1.has(unicode) {
            undrawn.known += 1;
        } else {
            *undrawn.replaced.entry(name).or_default() += 1;
            continue;
        }
        undrawn.fonts.insert(own_name(&name));
    }
    undrawn
}

fn pictures_on(page: &PdfPage<'_>) -> (Option<f32>, u64) {
    let (mut best, mut most) = (None, 0);
    for object in page.objects().iter() {
        let Some(image) = object.as_image_object() else {
            continue;
        };
        let (Ok(width), Ok(height), Ok(bounds)) = (image.width(), image.height(), object.bounds())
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
    (best, most)
}

fn lines_of(text: &PdfPageText<'_>, frame: Frame) -> Result<Vec<Vec<Vec<Letter>>>> {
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

/// The name of a font for messages, without the mark for a part of a font.
fn own_name(font: &str) -> String {
    let name = font.split_once('+').filter(|(mark, _)| mark.len() == 6);
    crate::child::plain(name.map_or(font, |(_, name)| name))
}

/// Letters that no font shows.
fn is_empty(letter: char) -> bool {
    letter.is_whitespace()
        || matches!(
            letter,
            '\u{ad}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{feff}'
        )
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
