//! The way of a PDF through the engines.
//!
//! Each page stays as it is, or it becomes a picture with its text over it.
//! A page that stays is drawn before and after the conversion. If it does not
//! look the same, or if a word is lost, it becomes a picture too.

use std::path::Path;

use lopdf::{Document, Object, ObjectId, Stream};

use crate::archive::{Archive, Facts, area, encode};
use crate::geometry::{Frame, POINTS_PER_INCH, Word};
use crate::keep::{Keeper, inherited};
use crate::picture::Picture;
use crate::viewer::{OpenFile, Viewer};
use crate::{Made, Report, Result, Scan, Settings, check, fail, in_parallel, losses, qpdf};

const PICTURE_DPI: f32 = 300.0;
/// Pictures for the recognition that are in memory at the same time.
const PIXELS_AT_ONCE: f32 = 36e6;

/// The document in its forms.
struct Source<'a> {
    /// Repaired, with the annotations drawn into the pages.
    document: Document,
    /// The same file for PDFium.
    flat: OpenFile<'a>,
    /// The file as it came in, or the repaired one if PDFium cannot read it.
    shown: OpenFile<'a>,
}

pub fn convert(viewer: &Viewer, input: &Path, folder: &Path, settings: &Settings) -> Result<Made> {
    let (repaired, flat) = (folder.join("repaired.pdf"), folder.join("flat.pdf"));
    let warnings = qpdf::repair(input, &repaired)?;
    qpdf::flatten(&repaired, &flat)?;
    let original = Document::load(&repaired)?;
    let source = Source {
        document: Document::load(&flat)?,
        flat: viewer.open(&flat)?,
        shown: match viewer.open(input) {
            Ok(file) => file,
            Err(_) => viewer.open(&flat)?,
        },
    };
    let ids: Vec<_> = source.document.page_iter().collect();
    let count = source.flat.page_count();
    if ids.is_empty() || ids.len() != count || original.page_iter().count() != count {
        return Err(fail("the programs do not agree on the number of pages"));
    }
    let mut lost = losses::of_document(&original);
    if qpdf::is_encrypted(input)? {
        lost.push("the protection of the file".into());
    }
    if let Some(first) = warnings.first() {
        let others = warnings.len() - 1;
        lost.push(format!("what qpdf repaired: {first}, and {others} more"));
    }
    if source.shown.page_count() != count {
        let shown = source.shown.page_count();
        lost.push(format!(
            "PDFium shows {shown} pages, and qpdf found {count}"
        ));
    }

    let mut pages = Vec::new();
    for (number, (id, before)) in ids.iter().zip(original.page_iter()).enumerate() {
        let mut page = Page::new(&source, number, *id)?;
        page.lost.extend(losses::of_page(&original, before));
        if !warnings.is_empty() && page.is_empty(&source) {
            page.lost.push("it is empty after the repair".into());
        }
        pages.push(page);
    }
    recognize(&source, &mut pages, folder, settings)?;
    let data = loop {
        let data = assemble(&source, &mut pages, settings)?;
        let file = folder.join("check.pdf");
        std::fs::write(&file, &data)?;
        let made = viewer.open(&file)?;
        let mut is_right = true;
        for page in &mut pages {
            if page.picture.is_none() {
                let turn = page.scan.as_ref().map_or(0, |scan| scan.turn);
                let before = source.shown_page(page.number);
                if let Some(reason) =
                    check::difference(before, &made, page.number, page.frame, turn)?
                {
                    page.draw(&source, settings, reason)?;
                    is_right = false;
                }
            }
        }
        if is_right {
            break data;
        }
    };
    for page in &pages {
        let lost_here = page.lost.iter();
        lost.extend(lost_here.map(|loss| format!("page {}: {loss}", page.number + 1)));
    }
    Ok(Made {
        data,
        pages: pages.into_iter().map(Page::report).collect(),
        lost,
    })
}

impl<'a> Source<'a> {
    /// The file in which this page looks as the person knows it.
    fn shown_page(&self, page: usize) -> &OpenFile<'a> {
        if page < self.shown.page_count() {
            &self.shown
        } else {
            &self.flat
        }
    }
}

struct Page {
    number: usize,
    id: ObjectId,
    media: [f32; 4],
    frame: Frame,
    text: String,
    /// For a page without text of its own.
    scan: Option<Scan>,
    /// The resolution of a picture of this page.
    dpi: f32,
    /// The page is so large that its picture gets a lower resolution.
    is_limited: bool,
    /// The size of a unit of this page in points. PDFium does not know it.
    unit: f32,
    /// The page as a picture, with the reason and the size in points.
    picture: Option<(String, (f32, f32), Stream)>,
    lost: Vec<String>,
}

impl Page {
    fn new(source: &Source, number: usize, id: ObjectId) -> Result<Self> {
        let (media, frame) = frame(&source.document, id)?;
        let text = source.flat.text(number, frame)?;
        let shown = source.shown_page(number);
        let unit = source.document.get_dictionary(id)?.get(b"UserUnit");
        let unit = unit.and_then(Object::as_float).unwrap_or(1.0);
        if !(1.0..=75_000.0).contains(&unit) {
            return Err(fail("a page has a size that no viewer can show"));
        }
        let wanted = if text.trim().is_empty() {
            let dpi = shown.resolution(number)?.map(|dpi| dpi / unit);
            dpi.unwrap_or(PICTURE_DPI).clamp(200.0, 600.0)
        } else {
            PICTURE_DPI
        };
        let highest = shown.highest_resolution(number)? / unit;
        Ok(Self {
            number,
            id,
            media,
            frame,
            text,
            scan: None,
            dpi: wanted.min(highest),
            is_limited: highest < wanted,
            unit,
            picture: None,
            lost: Vec::new(),
        })
    }

    fn is_empty(&self, source: &Source) -> bool {
        let content = source.document.get_page_content(self.id);
        content.iter().all(u8::is_ascii_whitespace)
    }

    fn pixels(&self) -> f32 {
        let (width, height) = self.frame.size();
        width * height * (self.dpi * self.unit / POINTS_PER_INCH).powi(2)
    }

    fn render(&self, source: &Source) -> Result<Picture> {
        let shown = source.shown_page(self.number);
        let mut picture = shown.render(self.number, self.dpi * self.unit)?;
        picture.dpi = self.dpi;
        Ok(picture)
    }

    /// Turns the page into a picture.
    fn draw(&mut self, source: &Source, settings: &Settings, reason: String) -> Result<()> {
        let picture = self.render(source)?;
        self.set_picture(source, picture, settings, reason)
    }

    fn set_picture(
        &mut self,
        source: &Source,
        picture: Picture,
        settings: &Settings,
        reason: String,
    ) -> Result<()> {
        let picture = match &self.scan {
            Some(scan) => scan.corrected(picture, settings),
            None => picture,
        };
        let picture = if settings.gray {
            picture.without_colors()
        } else {
            picture
        };
        if self.is_limited {
            let dpi = self.dpi;
            let loss = format!("its picture has only {dpi:.0} dpi, because the page is large");
            self.lost.push(loss);
        }
        if says_what_colors_mean(&source.document, self.id) {
            let loss = "its picture does not use the color spaces that the page sets as default";
            self.lost.push(loss.into());
        }
        let stream = encode(&picture, false)?;
        self.picture = Some((reason, picture.size_in_points(), stream));
        Ok(())
    }

    /// The text for the invisible layer of a picture.
    fn words(&self, source: &Source) -> Result<Vec<Word>> {
        if let Some(scan) = &self.scan {
            return Ok(scan.recognized.words());
        }
        let mut words = source.flat.words(self.number, self.frame, None)?;
        // What the repair lost can still be readable in the original.
        let shown = source.shown_page(self.number);
        let before = shown.words(self.number, self.frame, None)?;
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
        for word in &mut words {
            for side in [
                &mut word.left,
                &mut word.top,
                &mut word.right,
                &mut word.bottom,
            ] {
                *side *= self.unit;
            }
        }
        Ok(words)
    }

    fn report(self) -> Report {
        let changes = self.scan.as_ref().map(Scan::changes).unwrap_or_default();
        let text = self.scan.map_or(self.text, |scan| scan.recognized.text());
        let how = match self.picture {
            Some((reason, ..)) => format!("picture{changes}, because {reason}"),
            None => format!("kept{changes}"),
        };
        Report { text, how }
    }
}

/// Reads the pages that have no text. PDFium draws one page at a time, and
/// the recognition runs in parallel.
fn recognize(
    source: &Source,
    pages: &mut [Page],
    folder: &Path,
    settings: &Settings,
) -> Result<()> {
    let mut waiting: Vec<_> = pages.iter_mut().collect();
    waiting.retain(|page| page.text.trim().is_empty());
    let mut waiting = &mut waiting[..];
    while !waiting.is_empty() {
        let mut pixels = 0.0;
        let fits = waiting
            .iter()
            .take(settings.jobs.max(1))
            .take_while(|page| {
                pixels += page.pixels();
                pixels <= PIXELS_AT_ONCE
            });
        let count = fits.count().max(1);
        let (group, others) = waiting.split_at_mut(count);
        waiting = others;
        let mut drawn = Vec::new();
        for page in group.iter() {
            drawn.push((page.number, page.render(source)?));
        }
        let scans = in_parallel(&drawn, |_, (page, picture)| {
            Scan::read(picture, folder, *page, settings)
        })?;
        for ((page, scan), (_, picture)) in group.iter_mut().zip(scans).zip(drawn) {
            let reason = scan.redraw(settings);
            page.scan = Some(scan);
            if let Some(reason) = reason {
                page.set_picture(source, picture, settings, reason)?;
            }
        }
    }
    Ok(())
}

fn assemble(source: &Source, pages: &mut [Page], settings: &Settings) -> Result<Vec<u8>> {
    let mut archive = Archive::new(settings.part);
    let mut keeper = Keeper::new(&source.document, settings.part);
    for page in pages {
        if settings.gray && page.picture.is_none() {
            page.draw(source, settings, "it is turned gray".into())?;
        }
        if page.picture.is_none() {
            match keeper.page(page.id, &mut archive.document) {
                Ok(kept) => {
                    let mut frame = page.frame;
                    let words = match &page.scan {
                        Some(scan) => {
                            frame.turn = (frame.turn + scan.turn) % 360;
                            scan.recognized.words()
                        }
                        None if kept.had_invisible_text => {
                            source.flat.words(page.number, frame, Some(true))?
                        }
                        None => Vec::new(),
                    };
                    archive.add_kept(kept, frame, page.media, &words)?;
                    continue;
                }
                Err(reason) => page.draw(source, settings, reason)?,
            }
        }
        if let Some((_, size, stream)) = &page.picture {
            archive.add_picture(*size, stream.clone(), &page.words(source)?)?;
        }
    }
    archive.finish(&Facts::of(&source.document))
}

/// The area of the whole page, and the visible part of it.
fn frame(document: &Document, page: ObjectId) -> Result<([f32; 4], Frame)> {
    let entry = |key: &[u8]| inherited(document, page, key);
    let media = entry(b"MediaBox").ok_or_else(|| fail("a page has no size"))?;
    let media = area(media, document)?;
    let crop = entry(b"CropBox").map(|crop| area(crop, document));
    // Only the part of the crop box inside the page counts.
    let crop = crop.transpose()?.map_or(media, |crop| {
        [
            crop[0].max(media[0]),
            crop[1].max(media[1]),
            crop[2].min(media[2]),
            crop[3].min(media[3]),
        ]
    });
    let turn = entry(b"Rotate").and_then(|turn| turn.as_i64().ok());
    let [left, bottom, right, top] = crop;
    let frame = Frame {
        left,
        bottom,
        right,
        top,
        turn: turn.unwrap_or(0).rem_euclid(360) / 90 * 90,
    };
    Ok((media, frame))
}

fn says_what_colors_mean(document: &Document, page: ObjectId) -> bool {
    let resources = inherited(document, page, b"Resources").and_then(|entry| entry.as_dict().ok());
    let spaces = resources
        .and_then(|resources| resources.get_deref(b"ColorSpace", document).ok())
        .and_then(|spaces: &Object| spaces.as_dict().ok());
    let names: [&[u8]; 3] = [b"DefaultGray", b"DefaultRGB", b"DefaultCMYK"];
    spaces.is_some_and(|spaces| names.iter().any(|name| spaces.has(name)))
}
