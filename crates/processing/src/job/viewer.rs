//! PDFium: pictures of pages and the text of a PDF.
//!
//! PDFium is C++ and reads files from strangers. It is loaded only here, in a
//! child process with limits that lives for one document.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use pdfium_render::prelude::*;

use super::free_fonts::{FreeFonts, Replacement};
use super::geometry::{Frame, POINTS_PER_INCH, Word};
use super::lost_letters::{indirect_letters, lost_letters};
use super::named_fonts::UNKNOWN;
use super::order::{self, Letter};
use super::picture::Picture;
use super::pieces::Pieces;
use super::public_lists::{self, Letters};
use super::source::MOST_PAGES;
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
    /// By the names of the encoding and of the list.
    public: RefCell<HashMap<(String, String), Rc<Letters>>>,
}

pub struct OpenFile<'a> {
    document: PdfDocument<'a>,
    pub(super) free: &'a FreeFonts,
    /// What the pages show in the fonts that are not in the file, if there are
    /// any. PDFium leaves some of these letters out.
    pub pieces: Vec<Pieces>,
}

/// The visible letters of a page that PDFium does not draw. Their font is not
/// in the file, and no replacement has them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Undrawn {
    /// The file says which letters these are.
    pub known: usize,
    /// The file gives only numbers, which had a meaning in the missing font.
    pub unknown: usize,
    /// How many of the unknown ones are not even in the text.
    pub unlisted: usize,
    /// The names in the PDF.
    pub fonts: BTreeSet<String>,
    /// The glyphs are present but lack a text equivalent. Keep them out of
    /// the count of missing glyphs that determines whether to draw a page.
    pub unmapped: BTreeSet<String>,
    pub indirect: BTreeSet<String>,
    /// The fonts with replacements, and how many letters these seem to have.
    replaced: BTreeMap<String, usize>,
}

impl Undrawn {
    /// The codes of this font choose letters only in the font itself, so the
    /// letters of the replacement are other ones.
    pub fn distrust(&mut self, font: &str) {
        let mut count = 0;
        self.replaced.retain(|name, letters| {
            let is_same = is_same_font(name, font);
            count += if is_same { *letters } else { 0 };
            !is_same
        });
        if count > 0 {
            self.known += count;
            self.fonts.insert(own_name(font));
        }
    }

    pub fn count(&self) -> usize {
        self.known + self.unknown
    }

    /// The fonts that are not in the file, for a message.
    pub fn names(&self) -> String {
        let names: Vec<_> = self.fonts.iter().map(String::as_str).collect();
        names.join(", ")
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
        Ok(Self {
            library,
            free,
            public: RefCell::default(),
        })
    }

    /// What the codes of a public encoding mean. `folder` is for a file that
    /// nobody needs afterwards.
    pub fn public_letters(&self, folder: &Path, encoding: &str, list: &str) -> Result<Rc<Letters>> {
        // The codes for vertical lines have the same meaning, but other places.
        let encoding = match encoding.strip_suffix('V') {
            Some(start) if start.is_empty() || start.ends_with('-') => format!("{start}H"),
            _ => encoding.to_owned(),
        };
        let names = (encoding, list.to_owned());
        if let Some(known) = self.public.borrow().get(&names) {
            return Ok(Rc::clone(known));
        }
        let file = folder.join("codes.pdf");
        public_lists::write(&file, &names.0, list)?;
        let wrong = || Error::answer("PDFium", "it cannot read a list of codes");
        let codes = self.open(&file).map_err(|_| wrong())?;
        let page = codes.page(0)?;
        let text = guarded(|| page.text()).map_err(page_error)?;
        let letters = Rc::new(guarded(|| public_lists::letters(&text)));
        self.public.borrow_mut().insert(names, Rc::clone(&letters));
        Ok(letters)
    }

    pub fn open(&self, file: &Path) -> std::result::Result<OpenFile<'_>, NotOpened> {
        let free = &self.free;
        match guarded(|| self.library.load_pdf_from_file(file, None)) {
            Ok(document) if !document.pages().is_empty() => Ok(OpenFile {
                document,
                free,
                pieces: Vec::new(),
            }),
            Err(PdfiumError::PdfiumLibraryInternalError(
                PdfiumInternalError::PasswordError | PdfiumInternalError::SecurityError,
            )) => Err(NotOpened::NeedsPassword),
            _ => Err(NotOpened::Damaged),
        }
    }

    /// Writes a new file with the pages that PDFium can read, and nothing else
    /// of a damaged one. Returns how many pages these are, and how many the
    /// file says it has.
    pub fn rescue(&self, damaged: &Path, output: &Path) -> Result<Option<(usize, usize)>> {
        let Ok(file) = self.open(damaged) else {
            return Ok(None);
        };
        let said = file.page_count();
        let pages = (0..said.min(MOST_PAGES)).filter(|page| file.page(*page).is_ok());
        let pages: Vec<_> = pages.map(|page| (page + 1).to_string()).collect();
        if pages.is_empty() {
            return Ok(None);
        }
        let copy = || {
            let mut copy = self.library.create_new_pdf()?;
            let list = pages.join(",");
            copy.pages_mut()
                .copy_pages_from_document(&file.document, &list, 0)?;
            copy.save_to_file(output)
        };
        guarded(copy).map_err(page_error)?;
        Ok(Some((pages.len(), said)))
    }
}

impl Viewer {
    /// Writes the pages of some files into one, in the same order.
    pub fn join(&self, files: &[Vec<u8>], output: &Path) -> Result<()> {
        let join = || {
            let mut all = self.library.create_new_pdf()?;
            for file in files {
                let file = self.library.load_pdf_from_byte_slice(file, None)?;
                all.pages_mut().append(&file)?;
            }
            all.save_to_file(output)
        };
        guarded(join).map_err(|_| Error::answer("PDFium", "it cannot join the pages"))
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

    /// An empty field for a signature is not a signature.
    pub fn is_signed(&self) -> bool {
        guarded(|| {
            let mut signatures = self.document.signatures().iter();
            signatures.any(|signature| !signature.bytes().is_empty())
        })
    }

    /// Everything but the text of the pages.
    pub fn facts(&self) -> Facts {
        let revision = self.document.permissions().security_handler_revision();
        let is_open = matches!(revision, Ok(PdfSecurityHandlerRevision::Unprotected));
        Facts {
            is_tagged: self.document.catalog().is_tagged(),
            is_signed: self.is_signed(),
            protection: if is_open {
                Protection::None
            } else {
                Protection::Restricted
            },
            ..Facts::default()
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

    /// Drawing a page needs substitutes for missing fonts. Reading the text
    /// also needs the meaning of private codes in embedded symbol fonts.
    pub fn may_need_font_tables(&self, for_text: bool) -> bool {
        let mut pages = (0..self.page_count()).filter_map(|page| self.page(page).ok());
        pages.any(|page| {
            guarded(|| {
                need_tables(page.objects().iter(), for_text)
                    || page
                        .annotations()
                        .iter()
                        .any(|note| need_tables(note.objects().iter(), for_text))
            })
        })
    }

    /// Tells whether nothing is on the page.
    pub fn is_empty(&self, page: usize) -> Result<bool> {
        let page = self.page(page)?;
        Ok(guarded(|| page.objects().is_empty()))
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
        let pieces = self.pieces(page);
        let page = self.page(page)?;
        let text = guarded(|| page.text()).map_err(page_error)?;
        Ok(guarded(|| undrawn_letters(&page, &text, pieces, self.free)))
    }

    /// The resolution of the sharpest picture on the page, and the number of
    /// pixels of the largest one.
    pub fn pictures(&self, page: usize) -> Result<(Option<f32>, u64)> {
        let page = self.page(page)?;
        Ok(guarded(|| pictures_on(&page)))
    }

    /// The text of the page in reading order.
    pub fn text(&self, page: usize, frame: Frame, layer: Layer) -> Result<String> {
        Ok(text_of(&self.lines(page, frame)?, layer))
    }

    /// The text that stands on the paper. A program can draw below the end of a page. Then
    /// PDFium has the words, and nobody can see them.
    pub fn text_on_paper(&self, page: usize) -> Result<String> {
        let frame = self.frame(page)?;
        let (width, height) = frame.size();
        let mut lines = self.lines(page, frame)?;
        for line in &mut lines {
            line.retain(|word| {
                word.iter().any(|letter| {
                    letter.left < width
                        && letter.right > 0.0
                        && letter.top < height
                        && letter.bottom > 0.0
                })
            });
        }
        Ok(text_of(&lines, Layer::All))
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
        let pieces = self.pieces(page);
        let page = self.page(page)?;
        let text = guarded(|| page.text()).map_err(page_error)?;
        let mut lines = guarded(|| {
            let indirect = indirect_letters(&page, &text, &pieces.operations);
            lines_of(&text, frame, &indirect)
        })?;
        guarded(|| {
            lost_letters(&page, &pieces.operations, &mut |_, lost| {
                lost.insert(&mut lines, frame);
            })
        });
        let lines = order::joined(lines);
        Ok(lines.iter().map(|line| order::words(line)).collect())
    }

    /// What the page shows in the fonts that are not in the file.
    pub fn pieces(&self, page: usize) -> &Pieces {
        static NONE: Pieces = Pieces {
            operations: Vec::new(),
            joined: Vec::new(),
            indirect: BTreeSet::new(),
            unrecognized: BTreeSet::new(),
        };
        self.pieces.get(page).unwrap_or(&NONE)
    }
}

/// What PDFium has in its text for a hyphen at the end of a line.
const HYPHEN_AT_END: char = '\u{2}';

/// The free fonts for the names on a page.
struct Replacements<'a> {
    free: &'a FreeFonts,
    // One name can stand for two fonts, for example SimSun for Latin and for
    // Chinese letters. They have different replacements.
    known: Vec<((String, String), Replacement<'a>)>,
}

impl<'a> Replacements<'a> {
    fn of(&mut self, font: &PdfFont<'_>) -> &Replacement<'a> {
        let names = (font.name(), font.family());
        let known = self.known.iter().position(|(known, _)| *known == names);
        let place = known.unwrap_or_else(|| {
            let data = font.data().unwrap_or_default();
            let replacement = Replacement::new(names.0.clone(), data, self.free);
            self.known.push((names, replacement));
            self.known.len() - 1
        });
        &self.known[place].1
    }
}

fn undrawn_letters(
    page: &PdfPage<'_>,
    text: &PdfPageText<'_>,
    pieces: &Pieces,
    free: &FreeFonts,
) -> Undrawn {
    let mut undrawn = Undrawn {
        indirect: pieces.indirect.clone(),
        ..Default::default()
    };
    let mut replacements = Replacements {
        free,
        known: Vec::new(),
    };
    for letter in text.chars().iter() {
        let unicode = match letter.unicode_char() {
            Some(HYPHEN_AT_END) => '-',
            unicode => unicode.unwrap_or('\u{0}'),
        };
        if letter.is_generated().unwrap_or(true) || is_empty(unicode) {
            continue;
        }
        let Ok(object) = letter.text_object() else {
            continue;
        };
        let font = object.font();
        if unicode == UNKNOWN && font.is_embedded().unwrap_or(false) {
            undrawn.unmapped.insert(own_name(&font.name()));
            continue;
        }
        if object.render_mode() == PdfPageTextRenderMode::Invisible
            || font.is_embedded().unwrap_or(true)
        {
            continue;
        }
        let name = font.name();
        if unicode == UNKNOWN || !has_meaning(&letter) {
            undrawn.unknown += 1;
        } else if !replacements.of(&font).has(unicode) {
            undrawn.known += 1;
        } else {
            *undrawn.replaced.entry(name).or_default() += 1;
            continue;
        }
        undrawn.fonts.insert(own_name(&name));
    }
    let unclear = lost_letters(page, &pieces.operations, &mut |font, lost| {
        if lost.hidden {
            return;
        }
        let name = font.name();
        if lost.unicode == UNKNOWN {
            undrawn.unknown += 1;
        } else if !replacements.of(font).has(lost.unicode) {
            undrawn.known += 1;
        } else {
            *undrawn.replaced.entry(name).or_default() += 1;
            return;
        }
        undrawn.fonts.insert(own_name(&name));
    });
    for joined in &pieces.joined {
        let mut fonts = replacements.known.iter();
        let is_drawn = joined.letter.is_some_and(|letter| {
            fonts.any(|((name, _), font)| is_same_font(name, &joined.font) && font.has(letter))
        });
        if !is_drawn {
            undrawn.known += 1;
            undrawn.fonts.insert(own_name(&joined.font));
        }
    }
    undrawn.unknown += unclear.count;
    undrawn.unlisted = unclear.count;
    if unclear.count > 0 {
        let fonts = unclear.fonts.iter();
        undrawn.fonts.extend(fonts.map(|font| own_name(font)));
    }
    undrawn
}

/// Whether PDFium found a letter for the code.
pub fn has_meaning(letter: &PdfPageTextChar<'_>) -> bool {
    // The binding gives the opposite of what PDFium says.
    letter.has_unicode_map_error().unwrap_or(true)
}

fn is_named_only(letter: &PdfPageTextChar<'_>) -> bool {
    let object = letter.text_object();
    object.is_ok_and(|object| !object.font().is_embedded().unwrap_or(true))
}

/// A missing font or a symbolic font is worth checking before extraction.
fn need_tables<'a>(mut objects: impl Iterator<Item = PdfPageObject<'a>>, for_text: bool) -> bool {
    objects.any(|object| {
        if let Some(text) = object.as_text_object() {
            let font = text.font();
            return !font.is_embedded().unwrap_or(true) || (for_text && font.is_symbolic());
        }
        let form = object.as_x_object_form_object();
        form.is_some_and(|form| need_tables(form.iter(), for_text))
    })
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

fn text_of(lines: &[Vec<Vec<Letter>>], layer: Layer) -> String {
    let mut text: Vec<String> = Vec::new();
    let mut last: Option<Vec<Letter>> = None;
    for line in lines {
        let words = line.iter().map(|word| layer.of(word));
        let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
        if words.is_empty() {
            // Without the letters of another layer, a line can be empty.
            // Other empty lines separate paragraphs.
            if line.is_empty() {
                text.push(String::new());
            }
            continue;
        }
        let letters = words.concat();
        let is_apart = last.is_some_and(|last| !order::follows(&last, &letters));
        if is_apart && text.last().is_some_and(|line| !line.is_empty()) {
            text.push(String::new());
        }
        last = Some(letters);
        let words: Vec<_> = words.iter().map(|word| string(word)).collect();
        text.push(words.join(" "));
    }
    text.join("\n")
}

fn lines_of(
    text: &PdfPageText<'_>,
    frame: Frame,
    indirect: &BTreeSet<usize>,
) -> Result<Vec<Vec<Letter>>> {
    let mut lines = Vec::new();
    let mut line = Vec::new();
    for letter in text.chars().iter() {
        let unicode = match letter.unicode_char() {
            Some(c) if !c.is_whitespace() && indirect.contains(&letter.index()) => UNKNOWN,
            // Here PDFium gives the code of the letter in the missing font.
            _ if !has_meaning(&letter) && is_named_only(&letter) => UNKNOWN,
            Some(HYPHEN_AT_END) => '-',
            Some('\n') => {
                lines.push(std::mem::take(&mut line));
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
    lines.push(line);
    Ok(lines)
}

/// Whether `font` is the name in the PDF of the font with the name `known` in
/// PDFium. It has an own name for some usual fonts, for example Helvetica for
/// Arial.
fn is_same_font(known: &str, font: &str) -> bool {
    const RENAMED: [(&str, &str); 3] = [
        ("Arial", "Helvetica"),
        ("TimesNewRoman", "Times"),
        ("CourierNew", "Courier"),
    ];
    let mut renamed = RENAMED.iter();
    known == font || renamed.any(|(old, new)| font.starts_with(old) && known.starts_with(new))
}

/// The name of a font for messages, without the mark for a part of a font.
fn own_name(font: &str) -> String {
    let name = font.split_once('+').filter(|(mark, _)| mark.len() == 6);
    match name.map_or(font, |(_, name)| name) {
        "" => "a font without a readable name".into(),
        name => crate::child::plain(name),
    }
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
