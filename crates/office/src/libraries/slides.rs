//! Presentations.

use std::sync::Arc;

use deckcraft_model::text::RunKind;
use deckcraft_model::{Comment, Presentation, Shape, ShapeKind, TextBody};

use super::unreadable;
use crate::{Converted, Damage, Error, Kind, Missing, Result};

pub fn convert(content: Vec<u8>, kind: Kind) -> Result<Converted> {
    let (mut presentation, lost, has_warnings) = if kind == Kind::Ppt {
        let imported = deckcraft_ppt::import_checked(&content);
        let (presentation, lost) = imported.map_err(|error| match error {
            deckcraft_ppt::PptError::Encrypted => Error::Password,
            deckcraft_ppt::PptError::TooOld => Error::TooOld,
            _ if is_old(&content) => Error::TooOld,
            error => unreadable(error),
        })?;
        (presentation, lost, false)
    } else {
        if deckcraft_pptx::is_encrypted(&content) {
            return Err(Error::Password);
        }
        let (presentation, lost, warnings) =
            deckcraft_pptx::import_report(&content).map_err(unreadable)?;
        (presentation, lost, !warnings.is_empty())
    };
    // The photos are in the presentation too, and the PDF file needs the memory.
    drop(content);
    let empty_dates = keep_dates(&mut presentation);
    let mut missing = missing(&presentation, &lost, has_warnings);
    let pdf = pdf(&presentation, &mut missing)?;
    if empty_dates > 0 {
        missing.push(Missing::Fields { count: empty_dates });
    }
    Ok(Converted {
        text: text(&presentation, false),
        shown: text(&presentation, true),
        source: None,
        pdfs: vec![pdf],
        missing,
    })
}

pub fn pdf(presentation: &Presentation, missing: &mut Vec<Missing>) -> Result<Vec<u8>> {
    let exported = depaper_slide_pdf::export(presentation).map_err(|error| match error {
        depaper_slide_pdf::Error::NoPages => Error::Unreadable(Damage::NoPages),
        error => unreadable(error),
    })?;
    if exported.has_covered_parts && !missing.contains(&Missing::CoveredParts) {
        missing.push(Missing::CoveredParts);
    }
    Ok(exported.pdf)
}

/// DeckCraft writes the day of the conversion into a date field. The author saw
/// another day, and most files have it as the last text of the field. Gives the
/// number of fields on the slides without one. They stay empty.
fn keep_dates(presentation: &mut Presentation) -> u64 {
    let mut empty = 0;
    for slide in &mut presentation.slides {
        for shape in &mut Arc::make_mut(slide).shapes {
            empty += keep_dates_of(shape);
        }
    }
    for master in &mut presentation.masters {
        let master = Arc::make_mut(master);
        let layouts = master.layouts.iter_mut();
        let shapes = layouts.flat_map(|layout| &mut layout.shapes);
        for shape in shapes.chain(&mut master.shapes) {
            // A slide has a field of its own in place of these examples.
            let is_example = shape.ph.is_some();
            let count = keep_dates_of(shape);
            empty += if is_example { 0 } else { count };
        }
    }
    empty
}

fn keep_dates_of(shape: &mut Shape) -> u64 {
    let mut empty = shape.text.as_mut().map_or(0, keep_dates_in);
    match &mut shape.kind {
        ShapeKind::Group { children, .. } => {
            empty += children.iter_mut().map(keep_dates_of).sum::<u64>();
        }
        ShapeKind::Table(table) => {
            let cells = table.rows.iter_mut().flat_map(|row| &mut row.cells);
            empty += cells.map(|cell| keep_dates_in(&mut cell.text)).sum::<u64>();
        }
        _ => {}
    }
    empty
}

fn keep_dates_in(text: &mut TextBody) -> u64 {
    let mut empty = 0;
    let runs = text.paragraphs.iter_mut();
    for run in runs.flat_map(|paragraph| &mut paragraph.runs) {
        if matches!(&run.kind, RunKind::Field { field } if field.starts_with("datetime")) {
            run.kind = RunKind::Text;
            empty += u64::from(run.text.trim().is_empty());
        }
    }
    empty
}

pub fn missing(presentation: &Presentation, lost: &[String], has_warnings: bool) -> Vec<Missing> {
    let mut missing = Vec::new();
    if !lost.is_empty() {
        let count = lost.len() as u64;
        missing.push(Missing::Slides { count });
    }
    let slides = &presentation.slides;
    if slides
        .iter()
        .any(|slide| !slide.notes_text().trim().is_empty())
    {
        missing.push(Missing::NotesOnlyInText);
    }
    if slides.iter().any(|slide| !slide.comments.is_empty()) {
        missing.push(Missing::CommentsOnlyInText);
    }
    if slides.iter().any(|slide| slide.hidden) {
        missing.push(Missing::HiddenSlidesOnlyInText);
    }
    if has_warnings {
        missing.push(Missing::Other);
    }
    missing
}

/// PowerPoint 4 and 95 have parts with these names in their files, and later
/// versions have others. The library calls such a file damaged.
fn is_old(content: &[u8]) -> bool {
    ["PP40", "Text_Content"].iter().any(|name| {
        let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        content.windows(name.len()).any(|part| part == name)
    })
}

/// Slide by slide, each with its notes and comments, and then what is the same
/// on many slides, for example a footer. `only_shown` leaves out what a page does
/// not have: notes, comments and hidden slides.
pub fn text(presentation: &Presentation, only_shown: bool) -> String {
    let slides = presentation.slides.iter();
    let slides = slides.filter(|slide| !(only_shown && slide.hidden));
    let slides = slides.map(|slide| {
        let mut lines = Vec::new();
        for shape in &slide.shapes {
            add(shape, &mut lines);
        }
        if !only_shown {
            lines.push(slide.notes_text());
            add_comments(&slide.comments, &mut lines);
        }
        lines.retain(|line| !line.trim().is_empty());
        lines.join("\n").replace('\u{b}', "\n")
    });
    let slides = slides.chain([masters(presentation)]);
    let slides: Vec<_> = slides.filter(|slide| !slide.is_empty()).collect();
    slides.join("\n\n")
}

fn add_comments(comments: &[Comment], lines: &mut Vec<String>) {
    for comment in comments {
        lines.push(super::comment(&comment.author, &comment.text));
        add_comments(&comment.replies, lines);
    }
}

/// The text of the masters and layouts that the slides show. The fields for the
/// text of a slide have only an example there.
fn masters(presentation: &Presentation) -> String {
    let mut lines = Vec::new();
    for slide in presentation
        .slides
        .iter()
        .filter(|it| it.show_master_shapes)
    {
        let Some((master, layout)) = presentation.layout(slide.layout) else {
            continue;
        };
        let shapes = layout.shapes.iter();
        let above = layout.show_master_shapes.then_some(&master.shapes);
        for shape in shapes.chain(above.into_iter().flatten()) {
            let mut found = Vec::new();
            if shape.ph.is_none() {
                add(shape, &mut found);
            }
            for line in found {
                if !line.trim().is_empty() && !lines.contains(&line) {
                    lines.push(line);
                }
            }
        }
    }
    lines.join("\n").replace('\u{b}', "\n")
}

fn add(shape: &Shape, lines: &mut Vec<String>) {
    lines.extend(shape.text.as_ref().map(|text| text.text()));
    match &shape.kind {
        ShapeKind::Group { children, .. } => {
            for child in children {
                add(child, lines);
            }
        }
        ShapeKind::Table(table) => {
            for row in &table.rows {
                let cells: Vec<_> = row.cells.iter().map(|cell| cell.text.text()).collect();
                lines.push(cells.join("\t"));
            }
        }
        ShapeKind::Chart(chart) => {
            lines.extend(chart.title.clone());
            lines.push(chart.categories.join("\t"));
            lines.extend(chart.series.iter().map(|series| series.name.clone()));
            let (across, up) = &chart.axis_titles;
            lines.extend([across, up].into_iter().flatten().cloned());
        }
        _ => {}
    }
}
