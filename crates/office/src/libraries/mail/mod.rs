//! Mails.

mod clean;
mod files;
mod letter;
mod page;

use std::path::Path;
use std::sync::Arc;

use jiff::tz::TimeZone;
use wordcraft_doc::props::VMerge;
use wordcraft_doc::{Block, Document, SectionProps, Table};
use wordcraft_layout::{DocLayout, LayoutCache, Page, Placed};
use wordcraft_pdf::PdfOptions;

use self::clean::Cleaned;
pub use self::files::{read_header, take_apart};
use self::letter::{Letter, Picture};
use super::unreadable;
use crate::{Error, HeaderLine, Mail, MailLayout, Missing, Names, Result};

pub fn convert(file: &Path, layout: MailLayout, zone: &TimeZone) -> Result<Mail> {
    let mut letter = Letter::read(&std::fs::read(file)?)?;
    if letter.from.is_empty() {
        return Err(Error::NoSender);
    }
    let mut message = Cleaned::default();
    for html in &letter.html {
        message.add(html, &letter.pictures);
    }
    let mut pictures = std::mem::take(&mut letter.pictures);
    pictures.append(&mut message.inside);
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let plain = words(&letter.plain.join(" "));
    let mut text = page::text(&letter);
    let html_text = words(&message.text);
    if !html_text.is_empty() {
        text = format!("{text}\n\nHTML content: {html_text}");
    }
    if !plain.is_empty() {
        text = format!("{text}\n\n{plain}");
    }

    let mut mail = Mail {
        text,
        shown: String::new(),
        created: letter.date.map(|date| date.text()),
        pages: Vec::new(),
        missing: Vec::new(),
    };
    let of_letter = letter.closed_parts;
    mail.missing
        .extend((of_letter > 0).then_some(Missing::ClosedParts { count: of_letter }));
    let mut names = letter.charsets.clone();
    names.sort();
    names.dedup();
    let count = names.len() as u64;
    let charsets = Missing::Charsets(Names { count, names });
    mail.missing.extend((count > 0).then_some(charsets));
    for part in layout.parts(!letter.html.is_empty()) {
        let (html, shown) = match part {
            Part::Header => page::draw(&letter, zone),
            Part::Message => (std::mem::take(&mut message.html), words(&message.shown)),
        };
        mail.shown.push_str(&shown);
        mail.shown.push(' ');
        let (pdf, missing) = draw(&html, &pictures)?;
        mail.pages.push(pdf);
        mail.missing.extend(missing);
        if matches!(part, Part::Message) {
            mail.missing.extend(lost_pictures(&message));
        }
    }
    Ok(mail)
}

pub fn properties(file: &Path, zone: &TimeZone) -> Vec<HeaderLine> {
    let content = std::fs::read(file).unwrap_or_default();
    let (Ok(header), Ok(letter)) = (letter::header(&content), Letter::read(&content)) else {
        return Vec::new();
    };
    let line = |prefix: &str, (key, value)| HeaderLine {
        prefix: prefix.into(),
        key,
        value,
    };
    let mut lines: Vec<_> = header
        .into_iter()
        .map(|entry| line("header", entry))
        .collect();
    let files = letter.attachments.iter();
    let files: Vec<_> = files
        .map(|file| format!("{}({})", file.name, file.size()))
        .collect();
    lines.push(line("", ("attachments".into(), files.join(", "))));
    if let Some(date) = letter.date {
        lines.push(line("", ("date".into(), date.with_zone(zone))));
    }
    lines.sort_by(|one, other| (&one.prefix, &one.key).cmp(&(&other.prefix, &other.key)));
    lines
}

#[derive(Clone, Copy)]
enum Part {
    /// With the plain text.
    Header,
    /// The HTML of the mail.
    Message,
}

impl MailLayout {
    /// In the order of the pages.
    fn parts(self, has_html: bool) -> &'static [Part] {
        match self {
            _ if !has_html => &[Part::Header],
            Self::HeaderFirst => &[Part::Header, Part::Message],
            Self::HtmlFirst => &[Part::Message, Part::Header],
            Self::OnlyHtml => &[Part::Message],
            Self::OnlyHeader => &[Part::Header],
        }
    }
}

/// A4 with margins of a tenth of an inch.
fn paper() -> SectionProps {
    const MARGIN: f32 = 7.2;
    SectionProps {
        page_w: 595.3,
        page_h: 841.9,
        margin_left: MARGIN,
        margin_right: MARGIN,
        margin_top: MARGIN,
        margin_bottom: MARGIN,
        ..SectionProps::default()
    }
}

/// The library asks for each picture that the HTML names, and gets nothing but
/// the parts of the mail.
fn draw(html: &str, pictures: &[Picture]) -> Result<(Vec<u8>, Vec<Missing>)> {
    let own = |address: &str| {
        let place = pictures
            .iter()
            .enumerate()
            .find(|(place, _)| clean::address(*place) == address);
        place.map(|(_, picture)| Arc::new(picture.content.clone()))
    };
    let page = format!("<!DOCTYPE html><html><body>{html}</body></html>");
    let mut document =
        wordcraft_formats::html::import_on(&page, &own, &paper()).map_err(unreadable)?;
    fit(&mut document);
    let options = PdfOptions::default();
    let layout_of = |document: &Document| {
        let options = options.layout_options();
        wordcraft_layout::layout(document, &mut LayoutCache::new(), &options)
    };
    let mut layout = layout_of(&document);
    // The library does not divide a cell of several rows. What does not fit on the page
    // stands below the paper.
    if is_cut(&layout) && divide(document.body.iter_mut()) {
        layout = layout_of(&document);
    }
    let pdf = wordcraft_pdf::export_layout(&document, &layout, &options).map_err(unreadable)?;
    let missing = super::word::missing(&document, &layout, &options);
    Ok((pdf, missing))
}

/// Whether something begins or ends below its page.
fn is_cut(layout: &DocLayout) -> bool {
    let is_below = |page: &Page, item: &Placed| match item {
        Placed::Lines {
            para, l0, l1, y, ..
        } => {
            let lines = para.lines.get(*l0..*l1).unwrap_or_default();
            y + lines.iter().map(|line| line.height).sum::<f32>() > page.h
        }
        Placed::Image { rect, .. } => rect.y > page.h,
        _ => false,
    };
    let mut pages = layout.pages.iter();
    pages.any(|page| page.items.iter().any(|item| is_below(page, item)))
}

/// Gives all of a cell of several rows to its first row. The next rows get an empty cell.
/// Says whether there was such a cell.
fn divide<'a>(blocks: impl Iterator<Item = &'a mut Arc<Block>>) -> bool {
    let mut found = false;
    for block in blocks {
        if let Block::Table(table) = Arc::make_mut(block) {
            for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                found |= std::mem::take(&mut cell.props.vmerge) != VMerge::None;
                found |= divide(cell.blocks.iter_mut());
            }
        }
    }
    found
}

/// A table without widths gets columns of equal width from the library, and each
/// cell keeps this width. Without it, a column is as wide as its words need.
fn fit(document: &mut Document) {
    for block in document.body.iter_mut() {
        if let Block::Table(table) = Arc::make_mut(block) {
            fit_table(table);
        }
    }
}

fn fit_table(table: &mut Table) {
    let widths = table.grid.iter();
    let (least, most) = widths.fold((f32::MAX, 0_f32), |(least, most), width| {
        (least.min(*width), most.max(*width))
    });
    let is_equal = most - least < 0.5;
    for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
        if is_equal {
            cell.props.width = None;
        }
        for block in cell.blocks.iter_mut() {
            if let Block::Table(table) = Arc::make_mut(block) {
                fit_table(table);
            }
        }
    }
}

fn lost_pictures(message: &Cleaned) -> Vec<Missing> {
    let mut missing = Vec::new();
    if message.on_servers > 0 {
        missing.push(Missing::PicturesOnServers {
            count: message.on_servers,
        });
    }
    if !message.lost.is_empty() {
        missing.push(Missing::Pictures(Names {
            count: message.lost.len() as u64,
            names: message
                .lost
                .iter()
                .filter(|name| !name.is_empty())
                .cloned()
                .collect(),
        }));
    }
    missing
}
