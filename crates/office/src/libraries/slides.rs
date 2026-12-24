//! Presentations.

use deckcraft_model::{Presentation, Shape, ShapeKind};
use deckcraft_pdf::PdfOptions;

use super::unreadable;
use crate::{Converted, Error, Kind, Metadata, Result};

pub fn convert(content: &[u8], kind: Kind) -> Result<Converted> {
    let (presentation, missing) = if kind == Kind::Ppt {
        deckcraft_ppt::import_checked(content).map_err(|error| match error {
            deckcraft_ppt::PptError::Encrypted => Error::Password,
            deckcraft_ppt::PptError::TooOld => Error::TooOld,
            _ if is_old(content) => Error::TooOld,
            error => unreadable(error),
        })?
    } else {
        if deckcraft_pptx::is_encrypted(content) {
            return Err(Error::Password);
        }
        let (presentation, lost, warnings) =
            deckcraft_pptx::import_report(content).map_err(unreadable)?;
        (presentation, lost.into_iter().chain(warnings).collect())
    };
    let options = PdfOptions::default();
    let pdf = deckcraft_pdf::export(&presentation, &options).map_err(unreadable)?;
    Ok(Converted {
        text: text(&presentation),
        metadata: metadata(&presentation),
        pdf,
        missing,
    })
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
/// on many slides, for example a footer. Hidden slides are there too.
fn text(presentation: &Presentation) -> String {
    let slides = presentation.slides.iter().map(|slide| {
        let mut lines = Vec::new();
        for shape in &slide.shapes {
            add(shape, &mut lines);
        }
        lines.push(slide.notes_text());
        lines.extend(slide.comments.iter().map(|comment| comment.text.clone()));
        lines.retain(|line| !line.trim().is_empty());
        lines.join("\n").replace('\u{b}', "\n")
    });
    let slides = slides.chain([masters(presentation)]);
    let slides: Vec<_> = slides.filter(|slide| !slide.is_empty()).collect();
    slides.join("\n\n")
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
        }
        _ => {}
    }
}

fn metadata(presentation: &Presentation) -> Metadata {
    let properties = presentation.props.clone();
    Metadata {
        title: properties.title,
        subject: properties.subject,
        author: properties.author,
        keywords: properties.keywords,
        description: properties.comments,
        category: properties.category,
        last_author: properties.last_modified_by,
        created: properties.created,
        modified: properties.modified,
    }
}
