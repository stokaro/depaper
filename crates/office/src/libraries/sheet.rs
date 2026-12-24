//! Spreadsheets.

use gridcraft_engine::cmd::print::{
    HfContext, MAX_PAGES, PrintOptions, expand_header_footer, layouts, render_pdf,
};
use gridcraft_engine::display::cell_text;
use gridcraft_model::{Sheet, Visibility, Workbook};
use gridcraft_pdf::letters_without_font;
use gridcraft_xlsx::Format;

use super::unreadable;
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
    let (workbook, mut lost) = gridcraft_engine::io::open_bytes(name, content).map_err(refused)?;
    let options = PrintOptions {
        all_sheets: true,
        ..PrintOptions::default()
    };
    let pages = layouts(&workbook, &options);
    let pdf = render_pdf(&workbook, &pages, "", "").map_err(unreadable)?;
    if pdf.pages >= MAX_PAGES {
        // GridCraft stops there without a word.
        lost.push(format!("the pages after page {MAX_PAGES} are left out"));
    }
    let lost = lost.into_iter();
    let mut missing: Vec<_> = lost.map(|reason| Missing::Other { reason }).collect();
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
