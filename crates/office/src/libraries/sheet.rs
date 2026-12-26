//! Spreadsheets.

use std::collections::HashMap;

use gridcraft_core::{CellRef, Value};
use gridcraft_engine::cmd::print::{
    HfContext, MAX_PAGES, PrintOptions, SheetLayout, expand_header_footer, layouts, render_pdf,
};
use gridcraft_engine::display::cell_text;
use gridcraft_model::{Anchor, AnchorMode, Chart, ShapeKind, Sheet, StyleId, Visibility, Workbook};
use gridcraft_pdf::{Font, letters_without_font, text_width};
use gridcraft_xlsx::Format;

use super::cells::{self, Span};
use super::{old_sheets, pictures, unreadable};
use crate::{Converted, Error, Kind, Missing, Names, Result};

/// What GridCraft and Depaper read in a file.
struct Table {
    workbook: Workbook,
    /// The places that `widen` needs, only of the newer format.
    spans: Option<Vec<Vec<Span>>>,
    /// Texts that no page has, with the numbers of their sheets.
    texts: Vec<(usize, String)>,
    missing: Vec<Missing>,
}

pub fn convert(content: Vec<u8>, kind: Kind) -> Result<Converted> {
    let mut table = read(content, kind)?;
    widen(&mut table.workbook, table.spans.as_deref());
    let options = PrintOptions {
        all_sheets: true,
        ..PrintOptions::default()
    };
    let pages = layouts(&table.workbook, &options);
    draw(&mut table.workbook, &pages, &table.texts, table.missing)
}

/// The file leaves the memory here. Its pictures are in the workbook too, and the pages
/// need the room.
fn read(content: Vec<u8>, kind: Kind) -> Result<Table> {
    match gridcraft_xlsx::sniff(&content) {
        Format::Encrypted => return Err(Error::Password),
        Format::LegacyBinary => return Err(unreadable("it has no workbook")),
        Format::Xls => {}
        // GridCraft takes a file without a known form for a list of values.
        _ if kind == Kind::Xls => {
            return Err(match &content[..] {
                // The first record of Excel 2, 3 and 4.
                [0x09, 0 | 2 | 4, ..] => Error::TooOld,
                _ => unreadable("it has no workbook"),
            });
        }
        _ => {}
    }
    let name = match kind {
        Kind::Xls => "file.xls",
        _ => "file.xlsx",
    };
    // GridCraft refuses a file with names of sheets that Excel does not allow.
    let renamed = (kind == Kind::Xls).then(|| depaper_old_sheets::with_allowed_names(&content));
    let renamed = renamed.flatten();
    // It keeps the results that the formulas have in the file.
    let (mut workbook, lost) =
        gridcraft_engine::io::open_bytes(name, renamed.as_deref().unwrap_or(&content))
            .map_err(refused)?;
    drop(renamed);
    let mut sentences = lost;
    let mut texts = Vec::new();
    let mut spans = None;
    let mut missing = match kind {
        Kind::Xlsx => {
            let (missing, found) = cells::complete(&content, &mut workbook);
            spans = Some(found);
            missing
        }
        Kind::Xls => {
            sentences.retain(|sentence| !old_sheets::is_known(sentence));
            let rest = old_sheets::complete(&content, &mut workbook);
            texts = rest.texts;
            rest.missing
        }
        _ => Vec::new(),
    };
    missing.extend(sentences.iter().filter_map(|sentence| loss(sentence)));
    // GridCraft can save them, so it does not say that no page has them.
    if workbook
        .sheets
        .iter()
        .any(|sheet| !sheet.controls.is_empty())
    {
        missing.push(Missing::Controls);
    }
    Ok(Table {
        workbook,
        spans,
        texts,
        missing,
    })
}

/// Draws the pages of a workbook. `texts` has words that no page shows, with the
/// numbers of their sheets. The workbook has no pictures after that.
pub fn draw(
    workbook: &mut Workbook,
    pages: &[SheetLayout],
    texts: &[(usize, String)],
    mut missing: Vec<Missing>,
) -> Result<Converted> {
    let (aside, places) = pictures::put_aside(workbook);
    add_pictures(&mut missing, places);
    let workbook = &*workbook;
    let (pdf, has_left_out) = aside.draw(|| render_pdf(workbook, pages, "", ""));
    let pdf = pdf.map_err(unreadable)?;
    if has_left_out {
        // For example a damaged picture inside of a cell.
        missing.push(Missing::Other);
    }
    if pdf.pages >= MAX_PAGES {
        // GridCraft stops there without a word.
        let most = MAX_PAGES as u64;
        missing.push(Missing::LastPagesOnlyInText { most });
    }
    let text = self::text(workbook, pages, Some(texts));
    let letters = letters_without_font(&text);
    if !letters.is_empty() {
        missing.push(Missing::Letters(Names {
            count: letters.len() as u64,
            names: letters.keys().map(char::to_string).collect(),
        }));
    }
    let sheets = &workbook.sheets;
    if sheets.iter().any(|sheet| !sheet.comments.is_empty()) {
        missing.push(Missing::CommentsOnlyInText);
    }
    let is_hidden = |sheet: &Sheet| sheet.visibility != Visibility::Visible;
    if sheets
        .iter()
        .any(|it| is_hidden(it) && it.cells.iter().next().is_some())
    {
        missing.push(Missing::HiddenSheetsOnlyInText);
    }
    Ok(Converted {
        text,
        shown: self::text(workbook, pages, None),
        source: None,
        pdfs: vec![pdf.bytes],
        missing,
    })
}

/// A file counts the width of a column in digits of its usual font. GridCraft takes
/// 7 points of a screen for each digit, as Excel does on a screen with the usual
/// font. On paper a digit is wider, and a number that just fits would become `####`.
///
/// `spans` has the places of the pictures that begin in one cell and end in another
/// one. Their width follows the columns, and the others have a size of their own.
/// Without `spans`, all pictures lie on parts of cells.
fn widen(workbook: &mut Workbook, spans: Option<&[Vec<Span>]>) {
    let scale = widening(workbook);
    let columns = |sheet: &Sheet| {
        let mut columns = Sheet::new("");
        columns.default_col_width = sheet.default_col_width;
        columns.cols = sheet.cols.clone();
        columns
    };
    for index in 0..workbook.sheets.len() {
        let Some(sheet) = workbook.sheet_mut(index) else {
            continue;
        };
        let old = columns(sheet);
        sheet.default_col_width *= scale;
        let widths = sheet.cols.values_mut().filter_map(|it| it.size.as_mut());
        widths.for_each(|width| *width *= scale);
        let new = columns(sheet);
        let widths: Option<HashMap<_, _>> = spans.map(|spans| {
            let spans = spans.get(index).into_iter().flatten();
            let widths = spans.map(|span| (span.anchor(&old), span.anchor(&new).width));
            widths.map(|(old, width)| (key(&old), width)).collect()
        });
        let charts = sheet.charts.iter_mut().map(|chart| &mut chart.anchor);
        let images = sheet.images.iter_mut().map(|image| &mut image.anchor);
        let shapes = sheet.shapes.iter_mut().map(|shape| &mut shape.anchor);
        for anchor in charts.chain(images).chain(shapes) {
            let Some(widths) = &widths else {
                anchor.dx *= scale;
                anchor.width *= scale;
                continue;
            };
            if let Some(width) = widths.get(&key(anchor)) {
                anchor.width = *width;
            } else if anchor.mode == AnchorMode::Absolute {
                let left = old.col_left(anchor.cell.col) + f64::from(anchor.dx);
                anchor.cell.col = new.col_at(left);
                anchor.dx = (left - new.col_left(anchor.cell.col)) as f32;
            }
        }
    }
}

/// Adds to the line about pictures.
fn add_pictures(missing: &mut Vec<Missing>, places: Vec<String>) {
    if places.is_empty() {
        return;
    }
    let count = places.len() as u64;
    let known = missing.iter_mut().find_map(|missing| match missing {
        Missing::Pictures(names) => Some(names),
        _ => None,
    });
    if let Some(known) = known {
        known.count += count;
        known.names.extend(places);
    } else {
        let names = places;
        missing.push(Missing::Pictures(Names { count, names }));
    }
}

/// How much wider the columns become.
pub fn widening(workbook: &Workbook) -> f32 {
    let font = &workbook.styles.get(StyleId::default()).font;
    let regular = Font::styled(Font::family_for(&font.name), false, false);
    let digit = text_width(regular, font.size.clamp(1.0, 409.0), "0") * 96.0 / 72.0;
    (digit / 7.0).clamp(0.5, 5.0)
}

/// Two pictures with the same place have the same corners.
fn key(anchor: &Anchor) -> (CellRef, [u32; 3]) {
    let numbers = [anchor.dx, anchor.dy, anchor.width];
    (anchor.cell, numbers.map(f32::to_bits))
}

/// GridCraft tells its own users in sentences what it did not read, and some have
/// the name of a sheet. So no sentence goes further. Nothing if the document has
/// all of it, or if [`cells`] has counted it.
fn loss(sentence: &str) -> Option<Missing> {
    const NO_LOSS: [&str; 17] = [
        // About the next time that GridCraft saves the file.
        "links to external workbooks were kept",
        "is not kept on save",
        "the workbook's Data Model is kept for saving",
        "but can't be edited or refreshed here",
        // Each file of Google Sheets has it, and it is for that program only.
        "was dropped (GoogleSheetsCustomDataVersion1)",
        // The way to a database.
        "missing part xl/connections.xml",
        "connections part xl/connections.xml was dropped",
        "no styles part",
        "phonetic readings were dropped because",
        "phonetic runs were dropped (",
        "longer than Excel's limit",
        // Counted.
        "some numeric cells could not be read",
        "some date cells could not be read",
        "some cells refer to missing shared strings",
        "grid were dropped",
        "has no part; skipped",
        "and was skipped",
    ];
    if sentence.contains("embedded objects and form controls are not shown") {
        return Some(Missing::Controls);
    }
    if sentence.contains("pictures in the header and footer are not shown")
        || sentence.contains("header and footer pictures were dropped")
    {
        return Some(Missing::HeaderPictures);
    }
    if sentence.contains("conditional formatting in .xls files was not imported") {
        return Some(Missing::Rules);
    }
    let is_known = NO_LOSS.iter().any(|words| sentence.contains(words));
    (!is_known).then_some(Missing::Other)
}

/// GridCraft has only sentences here, which are for its own users. The commit
/// is fixed, and a test has a file for each of them.
fn refused(error: impl std::fmt::Display) -> Error {
    let reason = error.to_string();
    if reason.contains("(encrypted)") || reason.contains("encryption, which is not read") {
        return Error::Password;
    }
    if reason.contains("(BIFF5)") {
        return Error::TooOld;
    }
    let own = reason.split_once("': ");
    unreadable(own.map_or(reason.as_str(), |(_, rest)| rest))
}

/// Row by row, with a tab between the cells. `hidden` has texts that no page has,
/// with the numbers of their sheets. Without it, the hidden sheets, the comments,
/// the names of the sheets and the headers of sheets without a page are left out too.
fn text(workbook: &Workbook, pages: &[SheetLayout], hidden: Option<&[(usize, String)]>) -> String {
    let only_shown = hidden.is_none();
    let hidden = |number: usize| {
        let texts = hidden.unwrap_or_default().iter();
        texts
            .filter(move |text| text.0 == number)
            .map(|text| &text.1)
    };
    let mut text = String::new();
    for (number, sheet) in workbook.sheets.iter().enumerate() {
        if only_shown && sheet.visibility != Visibility::Visible {
            continue;
        }
        if !only_shown {
            text += &sheet.name;
        }
        let mut layouts = pages.iter().filter(|layout| layout.sheet == number);
        let has_page = layouts.any(|layout| !layout.pages.is_empty());
        let lines = (has_page || !only_shown).then(|| headers_and_footers(sheet));
        for line in lines.into_iter().flatten() {
            text.push('\n');
            text += &line;
        }
        let mut row = None;
        for (place, cell) in sheet.cells.iter() {
            let mut shown = cell_text(workbook, sheet, place);
            // The form of a cell can hide its value. Many tables hide only each 0.
            if shown.is_empty() && !only_shown && cell.value != Value::Number(0.0) {
                shown = cell.value.to_text().unwrap_or_default();
            }
            if shown.is_empty() {
                continue;
            }
            text.push(if row == Some(place.row) { '\t' } else { '\n' });
            row = Some(place.row);
            text += &shown;
        }
        for words in on_the_cells(sheet).chain(hidden(number).cloned()) {
            text.push('\n');
            text += &words;
        }
        for comment in sheet.comments.values().filter(|_| !only_shown) {
            let threads = comment.other_threads.iter();
            let threads = threads.map(|it| (&it.author, &it.text, &it.replies));
            let first = (&comment.author, &comment.text, &comment.replies);
            for (author, words, replies) in threads.chain([first]) {
                let replies = replies.iter().map(|(author, words)| (author, words));
                for (author, words) in [(author, words)].into_iter().chain(replies) {
                    text.push('\n');
                    text += &super::comment(author, words);
                }
            }
        }
        text += "\n\n";
    }
    for words in hidden(workbook.sheets.len()) {
        text += words;
        text += "\n\n";
    }
    text.truncate(text.trim_end().len());
    text
}

/// The words of shapes and charts.
fn on_the_cells(sheet: &Sheet) -> impl Iterator<Item = String> {
    // The text of the others is a name or a formula, and no page shows it.
    let is_text = |kind| !matches!(kind, ShapeKind::Icon | ShapeKind::Ink | ShapeKind::Equation);
    let shapes = sheet.shapes.iter().filter(move |shape| is_text(shape.kind));
    let shapes = shapes.map(|shape| shape.text.clone());
    let titles = |chart: &Chart| [&chart.title, &chart.x_title, &chart.y_title].map(Clone::clone);
    let charts = sheet.charts.iter().flat_map(titles).flatten();
    let texts = shapes.chain(charts);
    texts.filter(|text| !text.trim().is_empty())
}

/// Without the numbers of the pages and other values that change.
fn headers_and_footers(sheet: &Sheet) -> Vec<String> {
    let settings = &sheet.print;
    let mut all = vec![&settings.header, &settings.footer];
    if settings.different_first {
        all.extend([&settings.first_header, &settings.first_footer]);
    }
    if settings.different_odd_even {
        all.extend([&settings.even_header, &settings.even_footer]);
    }
    let context = HfContext {
        page: 1,
        pages: 1,
        sheet: sheet.name.clone(),
        file: String::new(),
        path: String::new(),
        date: String::new(),
        time: String::new(),
    };
    let sections = all
        .into_iter()
        .flat_map(|text| expand_header_footer(text, &context));
    let lines = sections.map(|section| section.text.trim().to_owned());
    let mut lines: Vec<_> = lines.filter(|line| !line.is_empty()).collect();
    lines.dedup();
    lines
}

#[cfg(test)]
mod tests {
    use gridcraft_model::{Cell, Image};

    use super::*;

    /// The picture after its table got wider columns than 100 points, and the width
    /// of a column.
    fn widened(anchor: Anchor, spans: Option<&[Vec<Span>]>) -> (Anchor, f32) {
        let mut workbook = Workbook::default();
        let sheet = workbook.sheet_mut(0).unwrap();
        sheet.default_col_width = 100.0;
        sheet.images.push(Image {
            id: 1,
            anchor,
            data: Default::default(),
            mime: "image/png".into(),
            alt: String::new(),
        });
        widen(&mut workbook, spans);
        let sheet = workbook.sheet(0).unwrap();
        assert!(sheet.default_col_width > 101.0);
        (sheet.images[0].anchor, sheet.default_col_width)
    }

    #[test]
    fn the_header_of_an_empty_sheet_is_on_no_page() {
        let mut workbook = Workbook::default();
        workbook.sheets.push(Sheet::new("Second").into());
        let first = workbook.sheet_mut(0).unwrap();
        first.name = "First".into();
        first.set_cell(
            CellRef::new(0, 0),
            Cell::styled(Value::Number(5.0), StyleId(0)),
        );
        for index in 0..2 {
            let sheet = workbook.sheet_mut(index).unwrap();
            sheet.print.header = "&CPart &A".into();
        }
        let options = PrintOptions {
            all_sheets: true,
            ..PrintOptions::default()
        };
        let pages = layouts(&workbook, &options);
        assert_eq!(text(&workbook, &pages, None).trim(), "Part First\n5");
        let all = "First\nPart First\n5\n\nSecond\nPart Second";
        assert_eq!(text(&workbook, &pages, Some(&[])), all);
    }

    #[test]
    fn only_a_picture_that_ends_in_a_cell_becomes_wider_with_the_columns() {
        let anchor = Anchor {
            cell: CellRef::new(4, 3),
            dx: 10.0,
            dy: 5.0,
            width: 210.0,
            height: 100.0,
            // The usual setting of a picture in Excel.
            mode: AnchorMode::MoveOnly,
        };
        let span = Span {
            start: anchor.cell,
            right: 10.0,
            down: 5.0,
            last_column: 5,
            last_right: 20.0,
        };
        let (spanned, column) = widened(anchor, Some(&[vec![span]]));
        let width = 2.0 * column + 10.0;
        assert_eq!(spanned, Anchor { width, ..anchor });

        // Its size is in the file.
        assert_eq!(widened(anchor, Some(&[])).0, anchor);

        // An old table counts in parts of cells.
        let (old, column) = widened(anchor, None);
        let (dx, width) = (0.1 * column, 2.1 * column);
        assert!((old.dx - dx).abs() < 0.01 && (old.width - width).abs() < 0.01);
    }

    #[test]
    fn a_picture_at_a_fixed_place_stays_there() {
        let anchor = Anchor {
            cell: CellRef::new(0, 3),
            dx: 1.0,
            width: 200.0,
            height: 100.0,
            mode: AnchorMode::Absolute,
            ..Anchor::default()
        };
        let (fixed, column) = widened(anchor, Some(&[]));
        assert_eq!((fixed.cell.col, fixed.width), (2, 200.0));
        assert!((fixed.dx + 2.0 * column - 301.0).abs() < 0.01, "{fixed:?}");
    }

    /// A sentence can have the name of a sheet, and the log and the record of the
    /// import get only what comes out here.
    #[test]
    fn a_sentence_of_the_library_goes_no_further() {
        let about = |what: &str| loss(&format!("sheet \"Secretword\": {what}; they are kept"));
        let pictures = "pictures in the header and footer are not shown";
        assert_eq!(about(pictures), Some(Missing::HeaderPictures));
        let controls = "embedded objects and form controls are not shown";
        assert_eq!(about(controls), Some(Missing::Controls));
        assert_eq!(about("something new"), Some(Missing::Other));
        assert_eq!(loss("links to external workbooks were kept"), None);
    }

    #[test]
    fn all_pictures_have_one_line() {
        let names =
            |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).into()).collect() };
        let mut missing = vec![Missing::Rules];
        add_pictures(&mut missing, Vec::new());
        assert_eq!(missing, [Missing::Rules]);
        add_pictures(&mut missing, names(&["First!B2"]));
        add_pictures(&mut missing, names(&["First!B9", "Second!A1"]));
        let names = names(&["First!B2", "First!B9", "Second!A1"]);
        let line = Missing::Pictures(Names { count: 3, names });
        assert_eq!(missing, [Missing::Rules, line]);
    }
}
