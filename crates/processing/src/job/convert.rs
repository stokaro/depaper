//! The way of a document through the engines.
//!
//! Each page of a PDF stays as it is, or it becomes a picture with its text
//! over it. A page that stays is drawn before and after the conversion. If it
//! does not look the same, or if a word is lost, it becomes a picture too.

use std::path::Path;

use depaper_office::{Missing, Names};
use serde::{Deserialize, Serialize};

use super::archive::{Archive, PageParts, Whole};
use super::check::Pair;
use super::context::{Context, Wishes, in_parallel};
use super::document::{self, Document, EMPTY, Needs, repair_warning};
use super::edit;
use super::encode::{Loss, Pictures, encode, from_jpeg};
use super::geometry::Frame;
use super::keep::Keeper;
use super::links::{Goals, Link};
use super::losses;
use super::metadata::Metadata;
use super::office::limited;
use super::pages::{PICTURE_DPI, Page, check_size, recognize, whole_page};
use super::picture::Picture;
use super::picture_file::{self, PictureFile};
use super::profile;
use super::scan::{Scan, cleans_page};
use super::tesseract::Scanned;
use super::viewer::{Layer, Viewer};
use crate::error::{Error, FileError, Result};
use crate::report::{PageReport, Report};
use crate::rules::Reading;
use crate::settings::{Colors, Mode, Output};

#[derive(Debug, Serialize, Deserialize)]
pub struct Converted {
    /// The text of each page.
    pub pages: Vec<String>,
    pub report: Report,
    /// An archive file was wanted, and it shows everything.
    pub has_archive: bool,
    /// Only for pictures: what the pages do not have, because the file is damaged.
    pub missing: Vec<Missing>,
}

/// Reads a PDF, and writes the archive file to `output` if it is wanted.
pub fn pdf(
    viewer: &Viewer,
    context: &Context<'_>,
    input: &Path,
    output: &Path,
    wishes: &Wishes<'_>,
) -> Result<Converted> {
    let needs = if wishes.archive {
        Needs::Structure
    } else {
        Needs::AllPages
    };
    document::read(context, needs, |way| {
        let document = Document::open(viewer, context, input, way)?;
        convert(viewer, context, input, &document, output, wishes)
    })
}

fn convert(
    viewer: &Viewer,
    context: &Context<'_>,
    input: &Path,
    document: &Document<'_>,
    output: &Path,
    wishes: &Wishes<'_>,
) -> Result<Converted> {
    let count = document.texts().page_count();
    let mut pages = Vec::new();
    for index in 0..count {
        let mut page = Page::new(document, wishes, index)?;
        if wishes.archive {
            check_size(wishes.settings.output, index, &page.frame.scaled(page.unit))?;
            if !document.repairs.is_empty() && document.is_empty(index) {
                page.losses.push(EMPTY.into());
            }
        }
        pages.push(page);
    }
    recognize(context, document, &mut pages, wishes)?;
    let mut report = Report {
        warnings: document.warnings.clone(),
        ..Report::default()
    };
    report.warnings.extend(repair_warning(&document.repairs));
    let mut has_archive = wishes.archive;
    let mut is_right = !wishes.archive;
    let mut replacements = Vec::new();
    while !is_right {
        if wishes.is_pdf_a() {
            replacements = pdf_a(document, &mut pages, output, wishes, &mut report)?;
        } else {
            edit::write(document, input, &mut pages, output, wishes)?;
        }
        is_right = pages_are_right(viewer, document, &mut pages, output, wishes)?;
        // The archive file would show less than the original.
        if pages.iter().any(|page| page.missing_letters().is_some()) {
            has_archive = false;
            break;
        }
    }
    let texts = pages.iter().map(Page::text).collect();
    if has_archive == wishes.archive {
        report.warnings.extend(replacements);
        report.pages = pages.into_iter().map(|page| page.report(wishes)).collect();
    } else {
        report.losses.clear();
        for page in pages {
            let missing = page.missing_letters();
            report.warnings.extend(missing.map(|missing| {
                let number = page.index + 1;
                format!("there is no archive file, because of page {number}: {missing}")
            }));
            report.pages.push(page.report_of_text());
        }
    }
    Ok(Converted {
        pages: texts,
        report,
        has_archive,
        missing: Vec::new(),
    })
}

/// Compares all pages that were kept. The other ones become pictures.
fn pages_are_right(
    viewer: &Viewer,
    document: &Document<'_>,
    pages: &mut [Page],
    output: &Path,
    wishes: &Wishes<'_>,
) -> Result<bool> {
    let wrong = || Error::answer("Depaper", "PDFium cannot read the new archive file");
    let made = viewer.open(output).map_err(|_| wrong())?;
    if made.page_count() != pages.len() {
        return Err(wrong());
    }
    let mut is_right = true;
    for page in pages {
        if page.picture.is_some() {
            continue;
        }
        let is_replaced = page.scan.is_some() && page.reading == Reading::Redo;
        let pair = Pair {
            before: &document.shown,
            after: &made,
            page: page.index,
            frame: page.frame,
            turn: page.turn(),
            layer: if is_replaced {
                Layer::Visible
            } else {
                Layer::All
            },
            is_bare: !wishes.is_pdf_a(),
        };
        if let Some(reason) = pair.difference()? {
            page.draw(document, wishes, reason)?;
            is_right = false;
        }
    }
    Ok(is_right)
}

fn pdf_a(
    document: &Document<'_>,
    pages: &mut [Page],
    output: &Path,
    wishes: &Wishes<'_>,
    report: &mut Report,
) -> Result<Vec<String>> {
    let (Some((whole, whole_pages)), Some((flat, flat_pages))) =
        (document.whole(), document.structure())
    else {
        return Err(Error::answer(
            "Depaper",
            "the structure of the file is missing",
        ));
    };
    let settings = wishes.settings;
    let scales = pages.iter().map(|page| page.unit).collect();
    let mut archive = Archive::new(output, settings.output, scales)?;
    let mut keeper = Keeper::new(flat, settings.output);
    keeper.substitutes.free = Some(document.shown.free);
    let goals = Goals::new(whole, whole_pages);
    for page in pages.iter_mut() {
        let index = page.index;
        if settings.colors == Colors::Gray && page.picture.is_none() {
            page.draw(document, wishes, "it is turned gray".into())?;
        }
        let links = goals.links(whole_pages[index]);
        let mut kept = None;
        if page.picture.is_none() {
            match keeper.page(flat_pages[index], &mut archive.target)? {
                Ok(page) => kept = Some(page),
                Err(reason) => page.draw(document, wishes, reason)?,
            }
        }
        let had_hidden_text = kept.as_ref().is_some_and(|kept| kept.had_hidden_text);
        let words = page.words(document, kept.is_some(), had_hidden_text)?;
        let words = words.into_iter().map(|word| word.scaled(page.unit));
        let words: Vec<_> = words.collect();
        let media = document.media(index)?;
        let parts = PageParts {
            index,
            media: media.map(|value| value * page.unit),
            frame: page.upright().scaled(page.unit),
            words: &words,
            links: &links.items,
        };
        match (kept, &page.picture) {
            (Some(kept), _) => archive.add_kept(kept, &parts)?,
            (None, Some((_, picture))) => {
                archive.add_picture(picture, whole_page(&parts.frame), &parts)?;
            }
            (None, None) => return Err(Error::answer("Depaper", "a page is missing")),
        }
    }
    // The next round finds the same losses again.
    report.losses = losses::of_document(whole);
    for page in pages.iter_mut() {
        let id = whole_pages[page.index];
        let mut lost = losses::of_page(whole, id);
        lost.extend(
            goals
                .links(id)
                .lost
                .iter()
                .map(|(what, count)| format!("{count} x link {what}")),
        );
        for loss in lost {
            if !page.losses.contains(&loss) {
                page.losses.push(loss);
            }
        }
    }
    let bookmarks = goals.bookmarks();
    let lost = bookmarks.lost.iter();
    report
        .losses
        .extend(lost.map(|(what, count)| format!("{count} x bookmark {what}")));
    let (metadata, lost) = Metadata::of(whole);
    report.losses.extend(lost);
    let replacements = keeper.write_substitutes(&mut archive.target)?;
    archive.finish(&Whole {
        metadata: metadata.with_settings(settings),
        bookmarks: bookmarks.items,
        view: losses::view(whole),
    })?;
    Ok(replacements)
}

/// Reads a file with pictures. Each picture becomes a page.
pub fn pictures(
    context: &Context<'_>,
    input: &Path,
    output: &Path,
    wishes: &Wishes<'_>,
) -> Result<Converted> {
    let settings = wishes.settings;
    let mut file = PictureFile::open(input)?;
    let rules = picture_file::Rules {
        pixels: settings.pixel_limit(),
        input_pixels: settings.input_pixels,
        dpi: settings.image_dpi.map(|dpi| dpi as f32),
        dpi_wins: settings.mode == Mode::Off,
    };
    let count = file.frame_count(&rules);
    let languages = settings.languages.joined();
    // The size of a page is known only after a look at its picture.
    let mut archive = if wishes.archive {
        Some(Archive::new(output, settings.output, vec![1.0; count])?)
    } else {
        None
    };
    let mut converted = Converted {
        pages: Vec::new(),
        report: Report::default(),
        has_archive: wishes.archive,
        missing: Vec::new(),
    };
    let mut damaged = Names::default();
    let indexes: Vec<_> = (0..count).collect();
    for group in indexes.chunks(settings.pages_at_once.max(1)) {
        let mut frames = Vec::new();
        for index in group {
            frames.push((*index, file.frame(*index, &rules)?));
        }
        let scans = in_parallel(&frames, |_, (index, frame)| {
            let is_read = wishes.reading != Reading::Own && settings.pages.contains(index + 1);
            let paper = Scanned {
                context,
                languages: &languages,
                page: *index,
                dpi: frame.picture.dpi,
            };
            let read = || Scan::read(&frame.picture, &paper, settings, wishes.reading);
            is_read.then(read).transpose()
        })?;
        for ((index, frame), scan) in frames.into_iter().zip(scans) {
            if frame.is_damaged {
                damaged.count += 1;
                damaged.names.push((index + 1).to_string());
            }
            let mut report = PageReport {
                number: index + 1,
                is_recognized: scan.is_some(),
                warnings: frame.notes.clone(),
                ..PageReport::default()
            };
            if let Some(archive) = &mut archive {
                add_picture(
                    context,
                    archive,
                    &file,
                    index,
                    frame,
                    scan.as_ref(),
                    wishes,
                    &mut report,
                )?;
            }
            let recognized = scan.as_ref().map(|scan| &scan.recognized);
            let problem = recognized.and_then(|recognized| recognized.problem.clone());
            report.warnings.extend(problem);
            let text = recognized.map(|recognized| recognized.text());
            converted.pages.push(text.unwrap_or_default());
            converted.report.pages.push(report);
        }
    }
    if damaged.count > 0 {
        converted.missing.push(Missing::PartsOfPictures(damaged));
    }
    if file.lacks_frames() {
        let warning = "the list of the frames is damaged, so pages can be missing at the end";
        converted.report.warnings.push(warning.into());
        converted.missing.push(Missing::LastPictures);
    }
    converted.missing = limited(converted.missing);
    if let Some(archive) = archive {
        archive.finish(&Whole {
            metadata: Metadata::default().with_settings(settings),
            ..Whole::default()
        })?;
    }
    Ok(converted)
}

#[expect(clippy::too_many_arguments, reason = "one step of the loop above")]
fn add_picture(
    context: &Context<'_>,
    archive: &mut Archive,
    file: &PictureFile,
    index: usize,
    frame: picture_file::Frame,
    scan: Option<&Scan>,
    wishes: &Wishes<'_>,
    report: &mut PageReport,
) -> Result<()> {
    let settings = wishes.settings;
    let picture_file::Frame {
        picture,
        profile: own_profile,
        jpeg,
        ..
    } = frame;
    let turn = scan.map_or(0, |scan| scan.turn);
    report.turned = turn;
    let is_redrawn = scan.is_some_and(|scan| scan.redraw(settings, wishes.reading).is_some());
    let picture = match scan {
        Some(scan) if is_redrawn => {
            report.leveled = scan.tilt;
            report.is_cleaned = cleans_page(settings, wishes.reading);
            scan.corrected(picture, settings, wishes.reading)
        }
        _ => picture,
    };
    let is_gray = settings.colors == Colors::Gray && wishes.is_pdf_a();
    let picture = if is_gray {
        picture.without_colors()
    } else {
        picture
    };
    let channels = jpeg.as_ref().map(|jpeg| i64::from(jpeg.channels));
    // The profile describes the colors of the file, and not a change of them.
    let own_profile = own_profile.filter(|_| !is_gray).filter(|data| {
        let channels = channels.unwrap_or_else(|| channel_count(&picture));
        let check = profile::check(data, channels, settings.output);
        if check.is_err() && settings.output != Output::Pdf {
            let loss = "the color profile of the picture, which this kind of PDF/A does not allow";
            report.losses.push(loss.into());
        }
        settings.output == Output::Pdf || check.is_ok()
    });
    let jpeg = jpeg.filter(|jpeg| {
        let has_known_colors = jpeg.channels != 4 || own_profile.is_some();
        !is_redrawn && has_known_colors && !(is_gray && jpeg.channels != 1) && settings.optimize < 2
    });
    // The pixels that Depaper read from a CMYK picture are not CMYK any more.
    let is_described = channels != Some(4) || jpeg.is_some();
    let own_profile = own_profile.filter(|_| is_described);
    let (width, height) = picture.size_in_points();
    let area = Frame {
        left: 0.0,
        bottom: 0.0,
        right: width,
        top: height,
        turn: if is_redrawn { 0 } else { turn },
    };
    check_size(settings.output, index, &area)?;
    let (encoded, stored) = match &jpeg {
        Some(jpeg) => (
            from_jpeg(jpeg, &file.data()?, own_profile.as_deref())?,
            jpeg.upright,
        ),
        None => {
            let loss = match (settings.optimize, file.is_lossy() || is_redrawn) {
                (2.., _) => Loss::Visible,
                (_, true) => Loss::Small,
                (_, false) => Loss::None,
            };
            // The archive file has the picture at the end of this step.
            let pictures = Pictures::new(context.folder)?;
            let encoded = encode(&pictures, &picture, loss, own_profile.as_deref())?;
            (encoded, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
        }
    };
    let [a, b, c, d, e, f] = stored;
    let place = [
        a * width,
        b * height,
        c * width,
        d * height,
        e * width,
        f * height,
    ];
    let words = scan.map(|scan| scan.recognized.words()).unwrap_or_default();
    let links: [Link; 0] = [];
    archive.add_picture(
        &encoded,
        place,
        &PageParts {
            index,
            media: area.area(),
            frame: area,
            words: &words,
            links: &links,
        },
    )
}

fn channel_count(picture: &Picture) -> i64 {
    match picture.pixels {
        super::picture::Pixels::Gray(_) => 1,
        super::picture::Pixels::Rgb(_) => 3,
    }
}

/// Draws one page as a person sees it, for a preview.
pub fn page_picture(
    viewer: &Viewer,
    context: &Context<'_>,
    input: &Path,
    page: usize,
    size: (u32, u32),
) -> Result<Picture> {
    document::read(context, Needs::OnePage, |way| {
        let document = Document::open(viewer, context, input, way)?;
        draw_page(&document, page, size)
    })
}

fn draw_page(document: &Document<'_>, page: usize, (width, height): (u32, u32)) -> Result<Picture> {
    if page >= document.shown.page_count() {
        return Err(FileError::NoSuchPage { page: page + 1 }.into());
    }
    let (points_wide, points_high) = document.shown.size(page)?;
    let scale = (width as f32 / points_wide).min(height as f32 / points_high);
    // A small page does not become larger than on paper.
    let dpi = (scale * super::geometry::POINTS_PER_INCH).min(PICTURE_DPI);
    // A very flat page would get a side without pixels.
    let least = super::geometry::POINTS_PER_INCH / points_wide.min(points_high);
    let highest = document.shown.highest_resolution(page)?;
    document
        .shown
        .render(page, dpi.max(least).min(highest), 0, true)
}
