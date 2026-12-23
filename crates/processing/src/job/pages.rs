//! The pages of a PDF on their way to an archive file.

use super::check;
use super::context::{Context, Wishes, in_parallel};
use super::document::Document;
use super::encode::{Encoded, Loss, encode};
use super::geometry::{Frame, POINTS_PER_INCH, Word};
use super::picture::Picture;
use super::scan::{Scan, cleans_page};
use super::source::says_what_colors_mean;
use super::tesseract::Scanned;
use super::viewer::{Layer, Undrawn};
use crate::error::{FileError, Result};
use crate::report::PageReport;
use crate::rules::Reading;
use crate::settings::{Colors, Mode, Output};

pub const PICTURE_DPI: f32 = 300.0;
/// Pictures for the recognition that are in memory at the same time.
const PIXELS_AT_ONCE: f32 = 36e6;

pub struct Page {
    /// Counted from 0.
    pub index: usize,
    /// The visible area as in the source, in its units.
    pub frame: Frame,
    /// The size of a unit in points. PDFium does not know it.
    pub unit: f32,
    /// How this page gets its text. It can differ from the wish for the file.
    pub reading: Reading,
    /// All text that the page had, also the invisible one.
    own_text: String,
    visible_text: String,
    /// What is wrong with the own text.
    problems: Vec<String>,
    /// The letters that are missing in a picture of the page, once it is known.
    undrawn: Option<Undrawn>,
    is_read: bool,
    pub scan: Option<Scan>,
    /// The resolution of a picture of this page.
    dpi: f32,
    /// The page is so large that its picture gets a lower resolution.
    is_limited: bool,
    /// The page as a picture, with the reason.
    pub picture: Option<(String, Encoded)>,
    pub losses: Vec<String>,
    pub warnings: Vec<String>,
}

impl Page {
    pub fn new(document: &Document<'_>, wishes: &Wishes<'_>, index: usize) -> Result<Self> {
        let settings = wishes.settings;
        let (frame, unit) = document.frame(index)?;
        let texts = document.texts();
        let own_text = texts.text(index, frame, Layer::All)?;
        let visible_text = texts.text(index, frame, Layer::Visible)?;
        let (sharpest, pixels) = document.shown.pictures(index)?;
        let mut undrawn = None;
        let mut reading = wishes.reading;
        if reading == Reading::Force && !visible_text.trim().is_empty() {
            let missing = document.undrawn(index)?;
            // Without a picture, all letters come from the file, so there is
            // nothing to guess. The recognition would only read them worse, and
            // it cannot read what is missing in the picture.
            let is_known = settings.mode == Mode::Auto && pixels == 0;
            if is_known || missing.count() > 0 {
                reading = Reading::Redo;
            }
            undrawn = Some(missing);
        }
        let is_wanted = match reading {
            Reading::Own => false,
            Reading::Missing => own_text.trim().is_empty(),
            Reading::Redo | Reading::Force => true,
        };
        let is_read = is_wanted && settings.pages.contains(index + 1);
        let mut warnings = Vec::new();
        let mut wanted = PICTURE_DPI;
        if visible_text.trim().is_empty() {
            wanted = sharpest.map_or(PICTURE_DPI, |dpi| (dpi / unit).clamp(200.0, 600.0));
            if let Some(limit) = settings.pixel_limit()
                && is_read
                && pixels > limit
            {
                if pixels > limit.saturating_mul(2) {
                    return Err(FileError::PictureTooLarge { pixels, limit }.into());
                }
                warnings.push(format!(
                    "a picture has {pixels} pixels, which is more than the limit of {limit}"
                ));
            }
        }
        let highest = document.shown.highest_resolution(index)? / unit;
        let problems = document.problems_of_text(index, &own_text)?;
        Ok(Self {
            index,
            frame,
            unit,
            reading,
            own_text,
            visible_text,
            problems,
            undrawn,
            is_read,
            scan: None,
            dpi: wanted.min(highest),
            is_limited: highest < wanted,
            picture: None,
            losses: Vec::new(),
            warnings,
        })
    }

    /// The page as the person sees it at the end.
    pub fn upright(&self) -> Frame {
        self.frame.turned(self.turn())
    }

    pub fn turn(&self) -> i64 {
        self.scan.as_ref().map_or(0, |scan| scan.turn)
    }

    /// Why an archive file with this page would not show everything that the
    /// original shows.
    pub fn missing_letters(&self) -> Option<String> {
        self.picture.as_ref()?;
        let undrawn = self.undrawn.as_ref()?;
        let count = undrawn.count();
        if count == 0 {
            return None;
        }
        let fonts = undrawn.names();
        Some(format!(
            "{count} letters are missing in a picture of it, because the file does not contain \
             {fonts}. No free font has them, or nobody can know which ones they are"
        ))
    }

    /// Whether the recognition read the page as it lies in the scanner, because
    /// the page keeps its other text.
    fn can_be_leveled(&self) -> bool {
        self.reading == Reading::Redo && self.scan.is_some()
    }

    fn pixels(&self) -> f32 {
        let (width, height) = self.frame.size();
        width * height * (self.dpi * self.unit / POINTS_PER_INCH).powi(2)
    }

    fn render(&self, document: &Document<'_>, has_notes: bool) -> Result<Picture> {
        let dpi = self.dpi * self.unit;
        let mut picture = document.shown.render(self.index, dpi, 0, has_notes)?;
        picture.dpi = self.dpi;
        Ok(picture)
    }

    /// Turns the page into a picture.
    pub fn draw(
        &mut self,
        document: &Document<'_>,
        wishes: &Wishes<'_>,
        reason: String,
    ) -> Result<()> {
        // In a normal PDF, the notes stay above the page.
        let picture = self.render(document, wishes.is_pdf_a())?;
        self.set_picture(document, picture, wishes, reason)
    }

    fn set_picture(
        &mut self,
        document: &Document<'_>,
        picture: Picture,
        wishes: &Wishes<'_>,
        reason: String,
    ) -> Result<()> {
        let settings = wishes.settings;
        if self.undrawn.is_none() {
            // A normal PDF keeps its notes, and here they are a part of the page.
            self.undrawn = Some(document.undrawn(self.index)?);
        }
        let picture = match &self.scan {
            Some(scan) => scan.corrected(picture, settings, self.reading),
            None => picture,
        };
        let picture = if settings.colors == Colors::Gray && wishes.is_pdf_a() {
            picture.without_colors()
        } else {
            picture
        };
        if self.is_limited {
            let dpi = self.dpi;
            let loss = format!("its picture has only {dpi:.0} dpi, because the page is large");
            self.losses.push(loss);
        }
        if document
            .structure()
            .is_some_and(|(file, pages)| says_what_colors_mean(file, pages[self.index]))
        {
            let loss = "its picture does not use the color spaces that the page sets as default";
            self.losses.push(loss.into());
        }
        let loss = if settings.optimize >= 2 {
            Loss::Visible
        } else {
            Loss::Small
        };
        self.picture = Some((reason, encode(&document.pictures, &picture, loss, None)?));
        Ok(())
    }

    /// The invisible text for the page, in the units of the source and on the
    /// upright page. `is_kept` says that the page still has its visible text,
    /// and `had_hidden_text` that its invisible text is gone.
    pub fn words(
        &self,
        document: &Document<'_>,
        is_kept: bool,
        had_hidden_text: bool,
    ) -> Result<Vec<Word>> {
        let upright = self.upright();
        let own = |layer| document.texts().words(self.index, upright, layer);
        if let Some(scan) = &self.scan
            && scan.recognized.problem.is_none()
        {
            let words = scan.recognized.words().into_iter();
            let mut words: Vec<_> = words.map(|word| word.scaled(1.0 / self.unit)).collect();
            if self.reading == Reading::Redo && !is_kept {
                words.extend(own(Layer::Visible)?);
            }
            return Ok(words);
        }
        if is_kept {
            return if had_hidden_text {
                own(Layer::Invisible)
            } else {
                Ok(Vec::new())
            };
        }
        let mut words = own(Layer::All)?;
        // What the repair lost can still be readable in the original.
        let before = document.shown.words(self.index, upright, Layer::All)?;
        let texts =
            |words: &[Word]| -> Vec<_> { words.iter().map(|word| word.text.clone()).collect() };
        let (before_texts, texts) = (texts(&before), texts(&words));
        let mut lost = check::lost_words(&before_texts, &texts);
        for word in before {
            if let Some(at) = lost.iter().position(|text| *text == word.text) {
                lost.swap_remove(at);
                words.push(word);
            }
        }
        Ok(words)
    }

    /// The text of the page for the search.
    pub fn text(&self) -> String {
        match &self.scan {
            Some(scan) if scan.recognized.problem.is_none() => {
                let found = scan.recognized.text();
                let visible = self.visible_text.trim_end();
                if self.reading != Reading::Redo || visible.is_empty() {
                    found
                } else {
                    format!("{visible}\n{found}")
                }
            }
            _ => self.own_text.clone(),
        }
    }

    /// Whether the text of the page is, at least in part, the one of the file.
    /// An empty one can be empty because letters are missing.
    fn has_own_text(&self) -> bool {
        let is_read = self
            .scan
            .as_ref()
            .is_some_and(|scan| scan.recognized.problem.is_none());
        let is_joined = self.reading == Reading::Redo && !self.visible_text.trim().is_empty();
        !is_read || is_joined || self.own_text.trim().is_empty()
    }

    /// The report when there is no archive file after all.
    pub fn report_of_text(mut self) -> PageReport {
        let warnings = self.take_warnings();
        let scan = self.scan.as_ref();
        PageReport {
            number: self.index + 1,
            is_recognized: scan.is_some(),
            warnings,
            ..PageReport::default()
        }
    }

    fn take_warnings(&mut self) -> Vec<String> {
        let mut warnings = std::mem::take(&mut self.warnings);
        let scan = self.scan.as_ref();
        warnings.extend(scan.and_then(|scan| scan.recognized.problem.clone()));
        if self.has_own_text() {
            warnings.append(&mut self.problems);
        }
        warnings
    }

    pub fn report(mut self, wishes: &Wishes<'_>) -> PageReport {
        let warnings = self.take_warnings();
        let scan = self.scan.as_ref();
        let is_picture = self.picture.is_some();
        PageReport {
            number: self.index + 1,
            is_recognized: scan.is_some(),
            turned: self.scan.as_ref().map_or(0, |scan| scan.turn),
            leveled: self.scan.as_ref().and_then(|scan| scan.tilt),
            is_cleaned: is_picture && scan.is_some() && cleans_page(wishes.settings, self.reading),
            picture: self.picture.map(|(reason, _)| reason),
            losses: self.losses,
            warnings,
        }
    }
}

/// Reads the pages that need it. PDFium draws one page at a time, and the
/// recognition runs in parallel.
pub fn recognize(
    context: &Context<'_>,
    document: &Document<'_>,
    pages: &mut [Page],
    wishes: &Wishes<'_>,
) -> Result<()> {
    read(context, document, pages, wishes, None)?;
    let is_empty = pages.iter().all(|page| page.text().trim().is_empty());
    if is_empty && wishes.settings.deskew && pages.iter().any(Page::can_be_leveled) {
        // The recognition reads some tilted pages only when they are level.
        read(context, document, pages, wishes, Some(Reading::Force))?;
    }
    Ok(())
}

/// `again` is the way for the second attempt, after the first one found no text
/// in the whole file.
fn read(
    context: &Context<'_>,
    document: &Document<'_>,
    pages: &mut [Page],
    wishes: &Wishes<'_>,
    again: Option<Reading>,
) -> Result<()> {
    let settings = wishes.settings;
    let languages = settings.languages.joined();
    let is_wanted = |page: &&mut Page| match again {
        Some(_) => page.can_be_leveled(),
        None => page.is_read,
    };
    let mut waiting: Vec<_> = pages.iter_mut().filter(is_wanted).collect();
    let mut waiting = &mut waiting[..];
    while !waiting.is_empty() {
        let mut pixels = 0.0;
        let group = waiting.iter().take(settings.pages_at_once.max(1));
        let fits = group.take_while(|page| {
            pixels += page.pixels();
            pixels <= PIXELS_AT_ONCE
        });
        let count = fits.count().max(1);
        let (group, others) = waiting.split_at_mut(count);
        waiting = others;
        let mut drawn = Vec::new();
        for page in group.iter() {
            let picture = page.render(document, true)?;
            // The visible text is known, so nobody needs to guess it.
            let visible = match page.reading {
                Reading::Redo => document
                    .texts()
                    .words(page.index, page.frame, Layer::Visible)?,
                _ => Vec::new(),
            };
            let unit = page.unit;
            let areas = visible.into_iter().map(|word| {
                let word = word.scaled(unit);
                [word.left, word.top, word.right, word.bottom]
            });
            let areas: Vec<_> = areas.collect();
            let seen = if areas.is_empty() {
                None
            } else {
                Some(picture.clone().without_areas(areas.into_iter()))
            };
            let reading = again.unwrap_or(page.reading);
            drawn.push((page.index, reading, picture, seen));
        }
        let scans = in_parallel(&drawn, |_, (page, reading, picture, seen)| {
            let paper = Scanned {
                context,
                languages: &languages,
                page: *page,
                dpi: picture.dpi,
            };
            Scan::read(seen.as_ref().unwrap_or(picture), &paper, settings, *reading)
        })?;
        for ((page, scan), (_, _, picture, _)) in group.iter_mut().zip(scans).zip(drawn) {
            let reason = match again {
                None => scan.redraw(settings, page.reading),
                // The same picture was read before, and it had no text.
                Some(_) if scan.tilt.is_none() => continue,
                Some(reading) => {
                    let reason = scan.redraw(settings, page.reading);
                    page.reading = reading;
                    reason
                }
            };
            page.scan = Some(scan);
            if let Some(reason) = reason.filter(|_| wishes.archive) {
                let picture = if wishes.is_pdf_a() {
                    picture
                } else {
                    page.render(document, false)?
                };
                page.set_picture(document, picture, wishes, reason.into())?;
            }
        }
    }
    Ok(())
}

/// The way from a square with sides of one to an upright area of a page.
pub fn whole_page(frame: &Frame) -> [f32; 6] {
    let (width, height) = frame.size();
    let [a, b, c, d, e, f] = frame.matrix();
    [a * width, b * width, c * height, d * height, e, f]
}

/// PDF/A does not allow very small and very large pages.
pub fn check_size(output: Output, page: usize, frame: &Frame) -> Result<()> {
    if output == Output::Pdf || super::archive::allows_size(frame) {
        return Ok(());
    }
    let (width, height) = frame.size();
    let page = page + 1;
    Err(FileError::PageSize {
        page,
        width,
        height,
    }
    .into())
}
