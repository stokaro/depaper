//! A PDF that is open in the engines.

use std::collections::HashSet;
use std::path::Path;

use depaper_office::Missing;

use super::context::Context;
use super::encode::Pictures;
use super::gaps::{self, Gaps};
use super::geometry::Frame;
use super::loops;
use super::named_fonts::{Explained, UNKNOWN, explain};
use super::qpdf;
use super::source;
use super::tree;
use super::viewer::{NotOpened, OpenFile, Undrawn, Viewer};
use crate::error::{Error, FileError, Result};
use crate::pdf::{Object, PdfFile};
use crate::processing::cannot_read;
use crate::rules::{Facts, Protection, join};

pub struct Document<'a> {
    /// The file as it came in, or the repaired one if PDFium cannot read it. If
    /// it has fonts only with their names, this is a copy that says what their
    /// codes mean.
    pub shown: OpenFile<'a>,
    /// The same with the notes and form values drawn into the pages, if there
    /// are any.
    flat: Option<OpenFile<'a>>,
    /// The objects, if they were asked for.
    structure: Option<Structure>,
    /// What qpdf had to guess or to leave out.
    pub repairs: Vec<String>,
    /// PDFium could not read the file as it came in, or not all pages of it.
    was_damaged: bool,
    /// What the file says about itself, without the text of the pages.
    facts: Facts,
    /// The fonts that a picture can show with wrong letters.
    doubtful: HashSet<String>,
    /// How many pages the file names, as PDFium says it.
    named_pages: Option<usize>,
    /// qpdf cannot read the file, so only the pages are left of it.
    is_for_pdfium_only: bool,
    /// The pages that became pictures.
    pub pictures: Pictures,
    pub warnings: Vec<String>,
}

struct Structure {
    /// The file after the repair, with its links and form fields.
    whole: PdfFile,
    pages: Vec<u32>,
    /// The same file with the notes drawn into the pages.
    flat: Option<(PdfFile, Vec<u32>)>,
}

fn open_objects(path: &Path) -> Result<(PdfFile, Vec<u32>)> {
    let file = PdfFile::open(path)?;
    let pages = source::pages(&file)?;
    Ok((file, pages))
}

/// What the caller does with a document.
#[derive(Clone, Copy, PartialEq)]
pub enum Needs {
    /// It shows one page.
    OnePage,
    /// It reads the text.
    AllPages,
    /// It also uses the objects of the file.
    Structure,
}

/// How a document is opened.
#[derive(Clone, Copy)]
pub struct Way {
    pub needs: Needs,
    /// PDFium gets only the repaired file.
    pub is_repaired: bool,
}

/// Reads a document. PDFium can open some damaged files and then fails at a
/// page. In this case, the work starts again with a repaired file.
pub fn read<T>(context: &Context<'_>, needs: Needs, work: impl Fn(Way) -> Result<T>) -> Result<T> {
    let way = |is_repaired| Way { needs, is_repaired };
    if context.is_second_try {
        return work(way(true));
    }
    match work(way(false)) {
        Err(Error::File(FileError::Damaged { .. })) => work(way(true)),
        other => other,
    }
}

/// What was wrong with a file.
#[derive(Default)]
struct Repairs {
    /// What qpdf had to guess or to leave out.
    messages: Vec<String>,
    /// How many pages the file names, if only PDFium can read it.
    rescued_of: Option<usize>,
}

/// Writes a repaired file. Returns what was wrong with the one that came in.
fn repair(
    viewer: &Viewer,
    context: &Context<'_>,
    input: &Path,
    repaired: &Path,
) -> Result<Repairs> {
    let mut rescued_of = None;
    let mut repairs = match qpdf::repair(context, input, repaired) {
        Err(Error::File(FileError::Damaged { reason })) => {
            // PDFium can read more than qpdf.
            let copy = context.file("pages.pdf");
            let Some((found, said)) = viewer.rescue(input, &copy)? else {
                return Err(Error::damaged(reason));
            };
            rescued_of = Some(said);
            let mut repairs = vec![
                format!("{found} of its {said} pages can be read, and nothing else"),
                reason,
            ];
            repairs.extend(qpdf::repair(context, &copy, repaired)?);
            repairs
        }
        other => other?,
    };
    if let Some(pages) = tree::correct(repaired)? {
        repairs.insert(0, pages);
    }
    if context.is_second_try {
        match loops::cut(repaired)? {
            // Then the file needs so much memory for another reason.
            0 => return Err(super::too_little_memory()),
            count => repairs.push(format!(
                "drawings that contain themselves or too many others were left out in {count} \
                 places"
            )),
        }
    }
    Ok(Repairs {
        messages: repairs,
        rescued_of,
    })
}

impl<'a> Document<'a> {
    /// # Errors
    ///
    /// The file needs a password, or neither PDFium nor qpdf can read it.
    pub fn open(viewer: &'a Viewer, context: &Context<'_>, input: &Path, way: Way) -> Result<Self> {
        let needs_structure = way.needs == Needs::Structure;
        let repaired = context.file("repaired.pdf");
        let open = |path: &Path| match viewer.open(path) {
            Ok(file) => Ok(file),
            Err(NotOpened::NeedsPassword) => Err(Error::from(FileError::NeedsPassword)),
            Err(NotOpened::Damaged) => Err(Error::damaged("PDFium cannot read it")),
        };
        let mut warnings = Vec::new();
        let mut repairs = Vec::new();
        let original = viewer.open(input);
        // The repaired file can be without the signature.
        let is_signed = original.as_ref().is_ok_and(OpenFile::is_signed);
        // PDFium believes this number, and the repaired file has only what is there.
        let named_pages = original.as_ref().ok().map(OpenFile::page_count);
        let mut rescued_of = None;
        let mut is_for_pdfium_only = false;
        let mut opened = match original {
            _ if way.is_repaired => None,
            Err(NotOpened::NeedsPassword) => return Err(FileError::NeedsPassword.into()),
            Ok(file) => Some(file),
            Err(NotOpened::Damaged) => {
                // PDFium says the same if it may not read the file.
                std::fs::File::open(input).map_err(|error| cannot_read(&error))?;
                None
            }
        };
        let mut was_damaged = opened.is_none();
        if needs_structure || was_damaged {
            Repairs {
                messages: repairs,
                rescued_of,
            } = repair(viewer, context, input, &repaired)?;
        } else if way.needs == Needs::AllPages
            && let Some(file) = &opened
        {
            match qpdf::page_count(context, input) {
                Ok(count) if count != file.page_count() => {
                    let better = repair(viewer, context, input, &repaired).and_then(|more| {
                        let file = open(&repaired)?;
                        Ok((more, file))
                    });
                    match better {
                        Ok((more, file)) if file.page_count() == count => {
                            Repairs {
                                messages: repairs,
                                rescued_of,
                            } = more;
                            (opened, was_damaged) = (Some(file), true);
                        }
                        // The file is not the reason, so a later try can have all pages.
                        Err(error) if !matches!(error, Error::File(_)) => return Err(error),
                        // The pages that PDFium shows are better than nothing.
                        _ => warnings.push(format!(
                            "PDFium shows {} pages, and qpdf finds {count}",
                            file.page_count()
                        )),
                    }
                }
                Err(Error::File(FileError::Damaged { .. })) => is_for_pdfium_only = true,
                // PDFium has read the file, so nothing is lost without the answer. If only
                // the attachments need a password, qpdf asks for it and PDFium does not.
                _ => {}
            }
        }
        let is_repaired = needs_structure || was_damaged;
        let mut shown = match opened {
            Some(file) => file,
            None => open(&repaired)?,
        };
        let structure = if needs_structure {
            Some(open_objects(&repaired)?)
        } else {
            None
        };
        if let Some((_, pages)) = &structure {
            let whole = open(&repaired)?;
            if whole.page_count() != pages.len() {
                return Err(Error::damaged(
                    "the programs do not agree on the number of pages",
                ));
            }
            if shown.page_count() != pages.len() {
                let (before, after) = (shown.page_count(), pages.len());
                warnings.push(format!(
                    "PDFium shows {before} pages, and the repaired file has {after}"
                ));
                shown = whole;
            }
        }
        let mut facts = shown.facts();
        facts.is_signed |= is_signed;
        let mut doubtful = HashSet::new();
        let named = context.file("named.pdf");
        if needs_structure || shown.may_need_font_tables(way.needs == Needs::AllPages) {
            let explain = || {
                let more = if is_repaired {
                    Vec::new()
                } else {
                    qpdf::repair(context, input, &repaired)?
                };
                Ok((more, explain(viewer, &repaired, &named)?))
            };
            match explain() {
                Ok((more, explained)) => {
                    // What the repair lost can still be in the original.
                    let is_complete = repairs.is_empty() && more.is_empty();
                    if explained.is_written && (explained.is_needed || is_complete) {
                        let copy = open(&named)?;
                        if copy.page_count() == shown.page_count() {
                            shown = copy;
                            repairs.extend(more);
                        } else {
                            warnings.push(unexplained("the repaired file has other pages"));
                        }
                    }
                    doubtful = explained.doubtful;
                    shown.pieces = explained.pieces;
                }
                // The text of the other fonts is there.
                Err(Error::File(error)) if !needs_structure => {
                    warnings.push(unexplained(&error.to_string()));
                }
                Err(error) => return Err(error),
            }
        }
        let best = if is_repaired { &repaired } else { input };
        let path = context.file("flat.pdf");
        let named = context.file("named-flat.pdf");
        let mut flat = None;
        if shown.has_drawn_annotations() {
            let flatten = || {
                qpdf::flatten(context, best, &path)?;
                explain(viewer, &path, &named)
            };
            match flatten() {
                Ok(Explained {
                    is_written,
                    doubtful: more,
                    pieces,
                    ..
                }) => {
                    doubtful.extend(more);
                    let mut file = open(if is_written { &named } else { &path })?;
                    file.pieces = pieces;
                    if file.page_count() != shown.page_count() {
                        let reason = "the programs do not agree on the number of pages";
                        return Err(Error::damaged(reason));
                    }
                    flat = Some(file);
                }
                // The text of the pages is there without the text of the notes.
                Err(Error::File(error)) if !needs_structure => {
                    warnings.push(format!(
                        "the text of notes and form fields is missing: {error}"
                    ));
                }
                Err(error) => return Err(error),
            }
        }
        let structure = match structure {
            Some((whole, pages)) => {
                let flat = flat.as_ref().map(|_| open_objects(&path)).transpose()?;
                if flat
                    .as_ref()
                    .is_some_and(|(_, flat)| flat.len() != pages.len())
                {
                    let reason = "the programs do not agree on the number of pages";
                    return Err(Error::damaged(reason));
                }
                Some(Structure { whole, pages, flat })
            }
            None => None,
        };
        Ok(Self {
            shown,
            flat,
            structure,
            repairs,
            was_damaged,
            facts,
            doubtful,
            named_pages: rescued_of.or(named_pages),
            is_for_pdfium_only: is_for_pdfium_only || rescued_of.is_some(),
            pictures: Pictures::new(context.folder)?,
            warnings,
        })
    }

    /// The file whose pages contain all text.
    pub fn texts(&self) -> &OpenFile<'a> {
        self.flat.as_ref().unwrap_or(&self.shown)
    }

    /// The letters that a picture of the page does not show, or not for sure.
    pub fn undrawn(&self, page: usize) -> Result<Undrawn> {
        let mut undrawn = self.texts().undrawn(page)?;
        for font in &self.doubtful {
            undrawn.distrust(font);
        }
        Ok(undrawn)
    }

    /// What is wrong with the own text of a page.
    pub fn problems_of_text(&self, page: usize, text: &str) -> Result<Vec<String>> {
        let unknown = text.chars().filter(|letter| *letter == UNKNOWN).count();
        let pieces = self.texts().pieces(page);
        if unknown == 0 && pieces.operations.is_empty() && pieces.indirect.is_empty() {
            return Ok(Vec::new());
        }
        let undrawn = self.undrawn(page)?;
        let fonts = undrawn.names();
        let reason = if fonts.is_empty() {
            String::new()
        } else {
            format!(", because the file does not contain {fonts}")
        };
        let mut problems: Vec<_> = undrawn.indirect.into_iter().collect();
        if unknown > 0 {
            let fonts = undrawn.unmapped.into_iter().collect::<Vec<_>>().join(", ");
            let embedded = if fonts.is_empty() {
                String::new()
            } else {
                format!(". Embedded fonts with an unknown character: {fonts}")
            };
            problems.push(format!(
                "{unknown} letters have no known meaning{reason}. The text has the sign {UNKNOWN} \
                 in their place{embedded}"
            ));
        }
        if undrawn.unlisted > 0 {
            problems.push(format!(
                "{} letters are missing in the text{reason}",
                undrawn.unlisted
            ));
        }
        Ok(problems)
    }

    /// The objects of the pages with all notes drawn into them.
    pub fn structure(&self) -> Option<(&PdfFile, &[u32])> {
        let structure = self.structure.as_ref()?;
        let (file, pages) = match &structure.flat {
            Some((file, pages)) => (file, pages),
            None => (&structure.whole, &structure.pages),
        };
        Some((file, pages))
    }

    /// The objects with their notes and links.
    pub fn whole(&self) -> Option<(&PdfFile, &[u32])> {
        let structure = self.structure.as_ref()?;
        Some((&structure.whole, &structure.pages))
    }

    /// The visible area of a page, and the size of its unit in points.
    pub fn frame(&self, page: usize) -> Result<(Frame, f32)> {
        let Some((file, pages)) = self.structure() else {
            return Ok((self.shown.frame(page)?, 1.0));
        };
        let id = pages[page];
        let (_, frame) = source::frame(file, id)?;
        let entries = file.object(id).as_dictionary();
        let unit = entries.and_then(|page| file.entry(page, "UserUnit"));
        let unit = unit.and_then(Object::as_number).unwrap_or(1.0) as f32;
        if (1.0..=75_000.0).contains(&unit) {
            Ok((frame, unit))
        } else {
            Err(Error::damaged("a page has a size that no viewer can show"))
        }
    }

    pub fn media(&self, page: usize) -> Result<[f32; 4]> {
        let Some((file, pages)) = self.structure() else {
            return Ok(self.shown.frame(page)?.area());
        };
        Ok(source::frame(file, pages[page])?.0)
    }

    /// Tells whether nothing is on the page, for example because the repair
    /// did not find it.
    pub fn is_empty(&self, page: usize) -> bool {
        let Some((file, pages)) = self.structure() else {
            return false;
        };
        let entries = file.object(pages[page]).as_dictionary();
        let content = entries.map(|entries| super::keep::page_content(file, entries));
        matches!(content, Some(Ok(content)) if content.iter().all(u8::is_ascii_whitespace))
    }
}

/// What a page has lost if the repair found nothing of it.
pub const EMPTY: &str = "it is empty after the repair";

/// The first of these messages stands for all.
pub fn repair_warning(repairs: &[String]) -> Option<String> {
    let (first, others) = repairs.split_first()?;
    let more = match others.len() {
        0 => String::new(),
        count => format!(", and {count} more"),
    };
    Some(format!("the file was repaired: {first}{more}"))
}

/// What the document does not have, because the file is damaged. A repair alone is no
/// reason to say it: most of them lose nothing.
fn losses(document: &Document<'_>, gaps: Gaps) -> Vec<Missing> {
    let mut missing = losses_of_bytes(gaps);
    if missing.is_empty() && document.is_for_pdfium_only {
        missing.push(Missing::PartsOfPdf);
    }
    let found = document.texts().page_count() as u64;
    let said = document.named_pages.map(|pages| pages as u64);
    if let Some(said) = said.or(gaps.pages).filter(|said| *said > found) {
        missing.push(Missing::PagesOfPdf { said, found });
    }
    missing
}

fn losses_of_bytes(gaps: Gaps) -> Vec<Missing> {
    let loss = match gaps {
        Gaps { end: true, .. } => Some(Missing::EndOfPdf),
        Gaps { inside: true, .. } => Some(Missing::PartsOfPdf),
        _ => None,
    };
    loss.into_iter().collect()
}

/// What a person should know about a damaged file that is only read. PDFium
/// repairs a file without a word, so an empty page is the reason to ask qpdf.
fn damage(
    context: &Context<'_>,
    document: &Document<'_>,
    texts: &[String],
    input: &Path,
) -> Result<Vec<String>> {
    let mut empty = Vec::new();
    for (page, text) in texts.iter().enumerate() {
        if text.trim().is_empty() && document.texts().is_empty(page)? {
            empty.push(page);
        }
    }
    let mut state = EMPTY;
    let warning = if document.repairs.is_empty() && !empty.is_empty() {
        // PDFium has read the file, so it does not need the answer.
        match qpdf::look(context, input) {
            Ok(repairs) => repair_warning(&repairs),
            // PDFium can read more than qpdf.
            Err(Error::File(FileError::Damaged { reason })) => {
                state = "it is empty";
                Some(format!(
                    "the file is damaged and was read as far as possible: {reason}"
                ))
            }
            Err(_) => None,
        }
    } else {
        repair_warning(&document.repairs)
    };
    let Some(warning) = warning else {
        return Ok(Vec::new());
    };
    let empty = empty
        .iter()
        .map(|page| format!("page {}: {state}", page + 1));
    Ok([warning].into_iter().chain(empty).collect())
}

fn unexplained(reason: &str) -> String {
    format!(
        "letters can be wrong or missing, because some fonts are not in the file, and it could \
         not be repaired: {reason}"
    )
}

/// The facts of a PDF. A file that needs a password has facts too.
pub fn facts(viewer: &Viewer, context: &Context<'_>, input: &Path) -> Result<Facts> {
    read(context, Needs::AllPages, |way| {
        read_facts(viewer, context, input, way)
    })
}

/// The text that a person can see on the pages.
pub fn text_on_paper(viewer: &Viewer, context: &Context<'_>, input: &Path) -> Result<String> {
    read(context, Needs::AllPages, |way| {
        let document = Document::open(viewer, context, input, way)?;
        let texts = document.texts();
        let pages = (0..texts.page_count()).map(|page| texts.text_on_paper(page));
        Ok(join(&pages.collect::<Result<Vec<_>>>()?))
    })
}

fn read_facts(viewer: &Viewer, context: &Context<'_>, input: &Path, way: Way) -> Result<Facts> {
    let document = Document::open(viewer, context, input, way);
    let gaps = gaps::look(std::fs::File::open(input).map_err(|error| cannot_read(&error))?)?;
    let document = match document {
        Ok(document) => document,
        Err(Error::File(FileError::NeedsPassword)) => {
            return Ok(Facts {
                protection: Protection::Password,
                missing: losses_of_bytes(gaps),
                ..Facts::default()
            });
        }
        Err(error) => return Err(error),
    };
    let texts = document.texts();
    let text = |page| texts.text(page, texts.frame(page)?, super::viewer::Layer::All);
    let mut facts = document.facts.clone();
    // The repair also removes the protection.
    if document.was_damaged && qpdf::is_encrypted(context, input)? {
        facts.protection = Protection::Restricted;
    }
    facts.pages = (0..texts.page_count()).map(text).collect::<Result<_>>()?;
    facts.warnings = document.warnings.clone();
    facts.damage = damage(context, &document, &facts.pages, input)?;
    facts.missing = losses(&document, gaps);
    for (page, text) in facts.pages.iter().enumerate() {
        let problems = document.problems_of_text(page, text)?.into_iter();
        let problems = problems.map(|problem| format!("page {}: {problem}", page + 1));
        facts.warnings.extend(problems);
    }
    Ok(facts)
}
