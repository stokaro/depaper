//! Text documents.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use wordcraft_doc::props::VMerge;
use wordcraft_doc::{Block, Document, InlineObject, StoryRef};
use wordcraft_docbin::DocbinError;
use wordcraft_docx::{AltChunk, ReadOptions};
use wordcraft_layout::{DocLayout, LayoutCache, Placed, StrictOutput};
use wordcraft_pdf::PdfOptions;

use super::inserted::Inserted;
use super::rich_text::{self, RichText};
use super::unreadable;
use crate::{Converted, Error, Kind, Missing, Names, Result};

pub fn convert(file: &Path, content: &[u8], kind: Kind) -> Result<Converted> {
    let inserted = Inserted::default();
    let mut rich_text = (kind == Kind::Rtf).then(|| rich_text::read(content));
    let changed = rich_text.as_mut().map(|it| it.for_word_craft(content));
    let mut document = read(changed.as_deref().unwrap_or(content), kind, &inserted)?;
    let options = PdfOptions::default();
    let layout = paginated(&mut document, &options);
    let pdf = wordcraft_pdf::export_layout(&document, &layout, &options).map_err(unreadable)?;
    let shown = if kind == Kind::Rtf {
        joined(&document, document.shown_stories())
    } else {
        with_list_labels(&document, &layout)
    };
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
    if let Some(rich_text) = &rich_text {
        lost_from(rich_text, &document, &mut missing);
    }
    let parts = [shown.as_str(), &comments];
    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    Ok(Converted {
        text: parts.join("\n\n"),
        shown,
        source: rich_text.map(|rich_text| rich_text.text),
        missing,
        pdfs: vec![pdf],
    })
}

/// A paragraph can appear on several pages. Use its rendered label once in the text.
fn with_list_labels(document: &Document, layout: &DocLayout) -> String {
    let mut labels = BTreeMap::new();
    for item in layout.pages.iter().flat_map(|page| &page.items) {
        if let Placed::Lines {
            story, path, para, ..
        } = item
            && let Some(label) = &para.label
            && !label.text.trim().is_empty()
        {
            labels.entry((*story, path)).or_insert(&label.text);
        }
    }
    if labels.is_empty() {
        return joined(document, document.shown_stories());
    }
    let mut text = document.clone();
    for ((story, path), label) in labels {
        if let Ok(paragraph) = text.para_mut(story, path) {
            let _ =
                paragraph.insert_text(0, &format!("{} ", label.trim_end()), &Default::default());
        }
    }
    joined(&text, text.shown_stories())
}

/// WordCraft can split a row, but it can leave the contents of a cell
/// spanning several rows below the paper. Reflow only the merges that did.
pub(super) fn paginated(document: &mut Document, options: &PdfOptions) -> DocLayout {
    let layout_of = |document: &Document| {
        wordcraft_layout::layout(document, &mut LayoutCache::new(), &options.layout_options())
    };
    let layout = layout_of(document);
    let mut cut = BTreeSet::new();
    for page in &layout.pages {
        for item in &page.items {
            let (story, path) = match item {
                Placed::Lines { story, path, .. }
                | Placed::Image { story, path, .. }
                | Placed::Graphic { story, path, .. }
                | Placed::Object { story, path, .. } => (*story, path),
                _ => continue,
            };
            if item.vertical_span().1 <= page.h + 0.01 {
                continue;
            }
            let mut cell = path.cell();
            while let Some((table, row, column)) = cell {
                cell = table.cell();
                if let Some(Block::Table(contents)) = document.block(story, &table)
                    && contents
                        .rows
                        .get(row)
                        .and_then(|row| row.cells.get(column))
                        .is_some_and(|cell| cell.props.vmerge == VMerge::Restart)
                {
                    cut.insert((story, table, row, column));
                }
            }
        }
    }
    if cut.is_empty() {
        return layout;
    }
    for (story, path, row, column) in cut {
        let index = path.last();
        if let Ok(blocks) = document.container_mut(story, &path)
            && let Some(Block::Table(table)) = blocks.get_mut(index).map(std::sync::Arc::make_mut)
        {
            let grid = table.grid_col(row, column);
            table.rows[row].cells[column].props.vmerge = VMerge::None;
            for next in row + 1..table.rows.len() {
                let Some(column) = table.cell_at_grid(next, grid) else {
                    break;
                };
                if table.grid_col(next, column) != grid {
                    break;
                }
                let cell = &mut table.rows[next].cells[column];
                if cell.props.vmerge != VMerge::Continue {
                    break;
                }
                cell.props.vmerge = VMerge::None;
            }
        }
    }
    layout_of(document)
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
pub fn joined(document: &Document, stories: Vec<StoryRef>) -> String {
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
pub fn missing(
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
    let drawings = Drawings::of(document);
    let count = not_read.total.saturating_add(total) + drawings.empty;
    missing.extend((drawings.in_parts > 0).then_some(Missing::Other));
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

/// Pictures that are lists of steps for drawing, in the formats of Windows.
/// WordCraft does not say which steps it cannot do.
#[derive(Default)]
struct Drawings {
    empty: u64,
    in_parts: u64,
}

impl Drawings {
    fn of(document: &Document) -> Self {
        let mut seen = HashSet::new();
        let mut found = Self::default();
        document.shown_stories_with_text_boxes(|object| {
            if let InlineObject::Image { media, .. } = object
                && seen.insert(media.clone())
                && let Some(picture) = document.media.get(media)
            {
                found.look_at(picture);
            }
            object.text_boxes()
        });
        found
    }

    fn look_at(&mut self, picture: &[u8]) {
        let Some(drawing) = craft_metafile::is_metafile(picture)
            .then(|| craft_metafile::parse(picture).ok())
            .flatten()
        else {
            return;
        };
        if drawing.skipped_records == 0 && drawing.dropped_images == 0 && !drawing.truncated {
            return;
        }
        if drawing.items.is_empty() {
            self.empty += 1;
        } else {
            self.in_parts += 1;
        }
    }
}

/// WordCraft leaves out what it does not know in a Rich Text file without a word,
/// so the numbers of things in the file count.
fn lost_from(rich_text: &RichText, document: &Document, missing: &mut Vec<Missing>) {
    let (mut pictures, mut shapes) = (0_u64, 0_u64);
    // All objects in the parts that a reader sees come by here.
    document.shown_stories_with_text_boxes(|object| {
        pictures += u64::from(matches!(object, InlineObject::Image { .. }));
        shapes += u64::from(matches!(object, InlineObject::Shape { .. }));
        object.text_boxes()
    });
    let own = &rich_text.counts;
    // WordCraft shows the copy of a shape that it does not know.
    let not_drawn = own.shapes.saturating_sub(shapes);
    let copies = own.copies.min(not_drawn);
    let more = pictures.saturating_sub(own.pictures);
    let lost = (own.pictures + copies).saturating_sub(pictures) + own.objects;
    let known = missing.iter_mut().find_map(|part| match part {
        Missing::Pictures(pictures) => Some(pictures),
        _ => None,
    });
    match known {
        Some(pictures) => pictures.count += lost,
        None if lost > 0 => missing.push(Missing::Pictures(Names {
            count: lost,
            names: Vec::new(),
        })),
        None => {}
    }
    let count = not_drawn - copies.max(more).min(not_drawn);
    missing.extend((count > 0).then_some(Missing::Shapes { count }));
    missing.extend((!rich_text.is_whole).then_some(Missing::DamagedParts { count: 1 }));
    let count = own.open_numbers;
    missing.extend((count > 0).then_some(Missing::ListNumbers { count }));
    if own.open_places > 0 && !missing.contains(&Missing::Other) {
        missing.push(Missing::Other);
    }
}

#[cfg(test)]
mod tests {
    use depaper_test_documents::rich_text::drawn;

    use super::*;

    #[test]
    fn only_a_merge_that_runs_below_the_paper_is_divided() {
        use depaper_test_documents::office::{docx, pack};
        use wordcraft_doc::Path;

        let table = |prefix: &str, count: usize| {
            let entries: String = (0..count)
                .map(|number| format!("<w:p><w:r><w:t>{prefix}{number}</w:t></w:r></w:p>"))
                .collect();
            format!(
                r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="3000"/></w:tblGrid>
                <w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr>{entries}</w:tc></w:tr>
                <w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr></w:tbl><w:p/>"#
            )
        };
        let mut parts = docx().parts;
        let xml = parts
            .iter_mut()
            .find(|(name, _)| name == "word/document.xml")
            .unwrap();
        let short = table("Short", 1);
        let long = table("Entry", 90);
        xml.1 = format!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
            <w:body>{short}{long}</w:body></w:document>"#
        )
        .into_bytes();
        let bytes = pack(&parts);
        let options = PdfOptions::default();
        let inserted = Inserted::default();
        let model = read(&bytes, Kind::Docx, &inserted).unwrap();
        let shared = craft_docx::read_with(&bytes, &Default::default()).unwrap();
        let variants = [
            (Kind::Doc, craft_doc_binary::write(&shared).unwrap()),
            (
                Kind::Odt,
                wordcraft_formats::export("odt", &model).unwrap().unwrap(),
            ),
            (
                Kind::Rtf,
                wordcraft_formats::export("rtf", &model).unwrap().unwrap(),
            ),
            (Kind::Docx, bytes),
        ];
        for (kind, bytes) in variants {
            let mut document = read(&bytes, kind, &inserted).unwrap();
            let layout = paginated(&mut document, &options);
            let mut on_paper = BTreeSet::new();
            for page in &layout.pages {
                for item in &page.items {
                    if let Placed::Lines {
                        story: StoryRef::Body,
                        path,
                        ..
                    } = item
                        && item.vertical_span().1 <= page.h
                        && let Some(paragraph) = document.para(StoryRef::Body, path)
                        && paragraph.text.starts_with("Entry")
                    {
                        on_paper.insert(paragraph.text.as_str());
                    }
                }
            }
            assert_eq!(on_paper.len(), 90, "{kind:?}");
            let Some(Block::Table(short)) = document.block(StoryRef::Body, &Path::top(0)) else {
                panic!("short table missing in {kind:?}");
            };
            assert_eq!(
                short.rows[0].cells[0].props.vmerge,
                VMerge::Restart,
                "{kind:?}"
            );
            assert_eq!(
                short.rows[1].cells[0].props.vmerge,
                VMerge::Continue,
                "{kind:?}"
            );
        }
    }

    /// A drawing with a header, these records and an end.
    fn metafile(records: &[u32]) -> Vec<u8> {
        let mut file = vec![0; 108];
        let mut put = |place: usize, number: u32| {
            file[place..place + 4].copy_from_slice(&number.to_le_bytes());
        };
        put(0, 1);
        put(4, 108);
        // The edges in pixels and in hundredths of a millimeter.
        for place in [16, 20, 32, 36] {
            put(place, 1000);
        }
        put(40, u32::from_le_bytes(*b" EMF"));
        for place in [72, 76, 80, 84] {
            put(place, 1000);
        }
        for number in records {
            file.extend(number.to_le_bytes());
        }
        for number in [14, 20, 0, 0, 20] {
            file.extend(u32::to_le_bytes(number));
        }
        file
    }

    #[test]
    fn a_drawing_with_unknown_steps_has_a_line() {
        // A form of a rectangle that WordCraft draws, and one that it does not.
        let known = [43, 24, 0, 0, 500, 500];
        let unknown = [71, 16, 0, 0];
        let both = [known.as_slice(), &unknown].concat();
        for (records, expected) in [
            (known.as_slice(), (0, 0)),
            (&unknown, (1, 0)),
            (&both, (0, 1)),
            (&[], (0, 0)),
        ] {
            let picture = drawn("emfblip", &metafile(records));
            let file = format!("{{\\rtf1 a{picture}b}}");
            let document = read(file.as_bytes(), Kind::Rtf, &Inserted::default()).unwrap();
            let drawings = Drawings::of(&document);
            assert_eq!(document.media.len(), 1, "{records:?}");
            assert_eq!((drawings.empty, drawings.in_parts), expected, "{records:?}");
        }
    }
}
