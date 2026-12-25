//! Spreadsheets.

use gridcraft_engine::cmd::print::{
    HfContext, MAX_PAGES, PrintOptions, expand_header_footer, layouts, render_pdf,
};
use gridcraft_engine::display::cell_text;
use gridcraft_model::{Sheet, Visibility, Workbook};
use gridcraft_pdf::letters_without_font;
use gridcraft_xlsx::Format;

use super::{cells, unreadable};
use crate::{Converted, Error, Kind, Missing, Names, Result};

pub fn convert(content: &[u8], kind: Kind) -> Result<Converted> {
    match gridcraft_xlsx::sniff(content) {
        Format::Encrypted => return Err(Error::Password),
        Format::LegacyBinary => return Err(unreadable("it has no workbook")),
        _ => {}
    }
    let name = match kind {
        Kind::Ods => "file.ods",
        Kind::Xls => "file.xls",
        _ => "file.xlsx",
    };
    // It keeps the results that the formulas have in the file.
    let (mut workbook, lost) = gridcraft_engine::io::open_bytes(name, content).map_err(refused)?;
    let mut missing = if kind == Kind::Xlsx {
        cells::complete(content, &mut workbook)
    } else {
        Vec::new()
    };
    missing.extend(lost.iter().filter_map(|sentence| loss(sentence)));
    // GridCraft can save them, so it does not say that no page has them.
    if workbook
        .sheets
        .iter()
        .any(|sheet| !sheet.controls.is_empty())
    {
        missing.push(Missing::Controls);
    }
    let options = PrintOptions {
        all_sheets: true,
        ..PrintOptions::default()
    };
    let pages = layouts(&workbook, &options);
    let pdf = render_pdf(&workbook, &pages, "", "").map_err(unreadable)?;
    if pdf.pages >= MAX_PAGES {
        // GridCraft stops there without a word.
        let most = MAX_PAGES as u64;
        missing.push(Missing::LastPagesOnlyInText { most });
    }
    let text = self::text(&workbook, false);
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
        shown: self::text(&workbook, true),
        source: None,
        pdf: pdf.bytes,
        missing,
    })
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

/// Row by row, with a tab between the cells. `only_shown` leaves out what no page
/// has: hidden sheets, comments and the names of the sheets.
fn text(workbook: &Workbook, only_shown: bool) -> String {
    let mut text = String::new();
    for sheet in &workbook.sheets {
        if only_shown && sheet.visibility != Visibility::Visible {
            continue;
        }
        if !only_shown {
            text += &sheet.name;
        }
        for line in headers_and_footers(sheet) {
            text.push('\n');
            text += &line;
        }
        let mut row = None;
        for (place, _) in sheet.cells.iter() {
            let cell = cell_text(workbook, sheet, place);
            if cell.is_empty() {
                continue;
            }
            text.push(if row == Some(place.row) { '\t' } else { '\n' });
            row = Some(place.row);
            text += &cell;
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
    text.truncate(text.trim_end().len());
    text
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
    use super::*;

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
}
