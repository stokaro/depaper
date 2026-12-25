//! Text documents.

use std::path::Path;

use wordcraft_doc::{Document, StoryRef};
use wordcraft_docbin::DocbinError;
use wordcraft_docx::{AltChunk, ReadOptions};
use wordcraft_layout::{LayoutCache, StrictOutput};
use wordcraft_pdf::PdfOptions;

use super::inserted::Inserted;
use super::unreadable;
use crate::{Converted, Error, Kind, Missing, Names, Result};

pub fn convert(file: &Path, content: &[u8], kind: Kind) -> Result<Converted> {
    let inserted = Inserted::default();
    let document = read(content, kind, &inserted)?;
    let options = PdfOptions::default();
    let layout = wordcraft_layout::layout(
        &document,
        &mut LayoutCache::new(),
        &options.layout_options(),
    );
    let pdf = wordcraft_pdf::export_layout(&document, &layout, &options).map_err(unreadable)?;
    let shown = joined(&document, document.shown_stories());
    let comments = document.comments.values();
    let comments = comments.map(|comment| {
        let words = joined(&document, vec![StoryRef::Part(comment.part)]);
        super::comment(&comment.author, &words)
    });
    let comments: Vec<_> = comments.filter(|comment| !comment.is_empty()).collect();
    let comments = comments.join("\n\n");
    let mut missing = missing(&document, &layout, &options);
    if !comments.is_empty() {
        missing.push(Missing::CommentsOnlyInText);
    }
    if kind == Kind::Doc && has_comments(content) {
        missing.push(Missing::Comments);
    }
    if kind == Kind::Docx {
        let count = inserted.incomplete(file);
        missing.extend((count > 0).then_some(Missing::InsertedFiles { count }));
    }
    let parts = [shown.as_str(), &comments];
    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    Ok(Converted {
        text: parts.join("\n\n"),
        shown,
        source: None,
        missing,
        pdf,
    })
}

/// The readers keep the result that a field has in the file. Only the engine
/// of WordCraft, which is not used here, writes the date of today into it.
fn read(content: &[u8], kind: Kind, inserted: &Inserted) -> Result<Document> {
    match kind {
        Kind::Docx if wordcraft_docx::is_encrypted(content) => Err(Error::Password),
        Kind::Docx => {
            let read = |file: &AltChunk<'_>| inserted.read(file);
            let options = ReadOptions {
                chunks: Some(&read),
                ..ReadOptions::default()
            };
            wordcraft_docx::read_with(content, &options).map_err(unreadable)
        }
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

/// A list of shown stories has the text, then headers, footers, notes and text
/// boxes.
fn joined(document: &Document, stories: Vec<StoryRef>) -> String {
    let parts = stories.into_iter().map(|part| {
        let text = document.shown_final_text(part);
        // Signs for a break of a page or a column, and for an object.
        text.replace(['\u{b}', '\u{c}', '\u{e}'], "\n")
            .replace('\u{fffc}', "")
    });
    let parts: Vec<_> = parts.filter(|part| !part.trim().is_empty()).collect();
    parts.join("\n\n")
}

/// WordCraft leaves out the comments of these files without a word. The number
/// of their letters is at a fixed place, after the four numbers for the text,
/// the footnotes, the headers and one that is not used.
fn has_comments(content: &[u8]) -> bool {
    const SINCE_WORD_97: u16 = 0xa5ec;
    const PLACE: usize = 0x5c;
    let read = |file: craft_cfb::CompoundFile<'_>| file.read_path("WordDocument");
    let start = craft_cfb::CompoundFile::open(content).and_then(read);
    let start = start.unwrap_or_default();
    let is_new = start.first_chunk().map(|mark| u16::from_le_bytes(*mark)) == Some(SINCE_WORD_97);
    let letters = start.get(PLACE..).and_then(|rest| rest.first_chunk());
    is_new && letters.is_some_and(|letters| i32::from_le_bytes(*letters) > 0)
}

/// WordCraft lists 256 letters and 256 pictures, and counts all of them.
fn missing(
    document: &Document,
    layout: &wordcraft_layout::DocLayout,
    options: &PdfOptions,
) -> Vec<Missing> {
    let mut missing = Vec::new();
    let display = options.display_options();
    let glyphs = layout.missing_glyphs(document, &display, None);
    if glyphs.total > 0 {
        let letters = glyphs.chars.iter();
        missing.push(Missing::Letters(Names {
            count: glyphs.total as u64,
            names: letters.map(|(letter, _)| letter.to_string()).collect(),
        }));
    }

    let not_read = &document.missing_pictures;
    let (not_drawn, _, total) =
        wordcraft_layout::undecodable_pictures(document, layout, None, &display, StrictOutput::Pdf);
    let count = not_read.total.saturating_add(total);
    if count > 0 {
        let pictures = not_read.list.iter().chain(&not_drawn);
        let name = |picture: &wordcraft_doc::MissingPicture| picture.part.clone();
        missing.push(Missing::Pictures(Names {
            count,
            names: pictures.map(name).collect(),
        }));
    }

    let mut stories = document.shown_stories().into_iter();
    if stories.any(|story| document.final_text(story) != document.plain_text(story)) {
        missing.push(Missing::DeletedText);
    }
    missing
}
