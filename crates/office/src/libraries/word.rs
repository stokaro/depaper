//! Text documents.

use wordcraft_doc::{Document, StoryRef};
use wordcraft_docbin::DocbinError;
use wordcraft_layout::{LayoutCache, StrictOutput};
use wordcraft_pdf::PdfOptions;

use super::{no_font, unreadable};
use crate::{Converted, Error, Kind, Metadata, Result};

pub fn convert(content: &[u8], kind: Kind) -> Result<Converted> {
    let document = read(content, kind)?;
    let options = PdfOptions::default();
    let layout = wordcraft_layout::layout(
        &document,
        &mut LayoutCache::new(),
        &options.layout_options(),
    );
    let pdf = wordcraft_pdf::export_layout(&document, &layout, &options).map_err(unreadable)?;
    Ok(Converted {
        text: text(&document),
        metadata: metadata(&document),
        missing: missing(&document, &layout, &options),
        pdf,
    })
}

/// The readers keep the result that a field has in the file. Only the engine
/// of WordCraft, which is not used here, writes the date of today into it.
fn read(content: &[u8], kind: Kind) -> Result<Document> {
    match kind {
        Kind::Docx if wordcraft_docx::is_encrypted(content) => Err(Error::Password),
        Kind::Docx => wordcraft_docx::read(content).map_err(unreadable),
        Kind::Doc if wordcraft_docbin::is_encrypted(content) => Err(Error::Password),
        Kind::Doc => wordcraft_docbin::read(content).map_err(|error| refused(content, &error)),
        _ => {
            let name = if kind == Kind::Odt { "odt" } else { "rtf" };
            let document = wordcraft_formats::import(name, content);
            document
                .unwrap_or_else(|| Err("unknown format".into()))
                .map_err(unreadable)
        }
    }
}

/// The library reads most files of Word 6 and 95, and tells the others apart
/// only in its sentences. The files of Word 1 and 2 are no compound files, and
/// begin with a number of their own.
fn refused(content: &[u8], error: &DocbinError) -> Error {
    let sentence = error.to_string();
    let is_old = matches!(content, [0x9b | 0xdb, 0xa5, ..])
        || [
            "Word 6.0/95",
            "magic 0xA697",
            "magic 0xA698",
            "magic 0xA699",
        ]
        .iter()
        .any(|words| sentence.contains(words));
    if is_old {
        Error::TooOld
    } else {
        unreadable(error)
    }
}

/// The text, then headers, footers, notes and text boxes, then the comments.
fn text(document: &Document) -> String {
    let stories = document.shown_stories().into_iter();
    let comments = document.comments.values();
    let comments = comments.map(|comment| StoryRef::Part(comment.part));
    let parts = stories.chain(comments).map(|part| {
        let text = document.shown_final_text(part);
        // Signs for a break of a page or a column, and for an object.
        text.replace(['\u{b}', '\u{c}', '\u{e}'], "\n")
            .replace('\u{fffc}', "")
    });
    let parts: Vec<_> = parts.filter(|part| !part.trim().is_empty()).collect();
    parts.join("\n\n")
}

fn metadata(document: &Document) -> Metadata {
    let core = document.core.clone();
    Metadata {
        title: core.title,
        subject: core.subject,
        author: core.creator,
        keywords: core.keywords,
        description: core.description,
        category: core.category,
        last_author: core.last_modified_by,
        created: core.created,
        modified: core.modified,
    }
}

/// WordCraft lists 256 letters and 256 pictures, and counts all of them.
fn missing(
    document: &Document,
    layout: &wordcraft_layout::DocLayout,
    options: &PdfOptions,
) -> Vec<String> {
    let display = options.display_options();
    let glyphs = layout.missing_glyphs(document, &display, None);
    let letters = glyphs.chars.iter();
    let mut lines: Vec<_> = letters
        .map(|(letter, count)| no_font(*letter, *count))
        .collect();
    let more = glyphs.total.saturating_sub(glyphs.chars.len());
    if more > 0 {
        lines.push(format!("no font has {more} more letters of the file"));
    }

    let not_read = &document.missing_pictures;
    let (not_drawn, _, total) =
        wordcraft_layout::undecodable_pictures(document, layout, None, &display, StrictOutput::Pdf);
    lines.extend(not_read.list.iter().chain(&not_drawn).map(|picture| {
        let reason = picture.reason.label();
        format!("the picture {:?} is left out: {reason}", picture.part)
    }));
    let listed = not_read.list.len() + not_drawn.len();
    let more = not_read
        .total
        .saturating_add(total)
        .saturating_sub(listed as u64);
    if more > 0 {
        lines.push(format!("{more} more pictures are left out"));
    }
    lines
}
