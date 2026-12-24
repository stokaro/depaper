//! Spreadsheets.

use gridcraft_engine::cmd::print::{
    HfContext, MAX_PAGES, PrintOptions, expand_header_footer, layouts, render_pdf,
};
use gridcraft_engine::display::cell_text;
use gridcraft_model::{Sheet, Workbook};
use gridcraft_pdf::letters_without_font;

use crate::{Converted, Error, Kind, Metadata, Result, no_font, unreadable};

pub fn convert(content: &[u8], kind: Kind) -> Result<Converted> {
    if gridcraft_xlsx::sniff(content) == gridcraft_xlsx::Format::Encrypted {
        return Err(Error::Password);
    }
    let name = match kind {
        Kind::Ods => "file.ods",
        Kind::Xls => "file.xls",
        _ => "file.xlsx",
    };
    // It keeps the results that the formulas have in the file.
    let (workbook, mut missing) =
        gridcraft_engine::io::open_bytes(name, content).map_err(unreadable)?;
    let options = PrintOptions {
        all_sheets: true,
        ..PrintOptions::default()
    };
    let pages = layouts(&workbook, &options);
    let pdf = render_pdf(&workbook, &pages, "", "").map_err(unreadable)?;
    if pdf.pages >= MAX_PAGES {
        // GridCraft stops there without a word.
        missing.push(format!("the pages after page {MAX_PAGES}"));
    }
    let text = text(&workbook);
    let letters = letters_without_font(&text).into_iter();
    missing.extend(letters.map(|(letter, count)| no_font(letter, count)));
    Ok(Converted {
        text,
        metadata: metadata(&workbook),
        pdf: pdf.bytes,
        missing,
    })
}

/// Row by row, with a tab between the cells. Hidden sheets are there too.
fn text(workbook: &Workbook) -> String {
    let mut text = String::new();
    for sheet in &workbook.sheets {
        text += &sheet.name;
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
        for comment in sheet.comments.values() {
            text.push('\n');
            text += &comment.text;
            for (_, reply) in &comment.replies {
                text.push('\n');
                text += reply;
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

fn metadata(workbook: &Workbook) -> Metadata {
    let properties = workbook.props.clone();
    Metadata {
        title: properties.title,
        subject: properties.subject,
        author: properties.author,
        keywords: properties.keywords,
        description: properties.description,
        ..Metadata::default()
    }
}
