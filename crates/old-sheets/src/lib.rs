//! Reads from a file of Excel 97 to 2003 what stands around the cells: the size
//! of the paper, headers and footers, comments, text boxes, pictures, links, and
//! the words of charts.
//!
//! `craft-xls` reads the cells. It leaves out the parts here, and it does not
//! say so about all of them. This crate knows nothing about its model or about
//! documents: it only says what the file has.
//!
//! It is written from the descriptions of Microsoft: [MS-XLS] for the records of
//! Excel, [MS-ODRAW] for shapes and [MS-OSHARED] for links.

mod drawing;
mod link;
mod names;
mod page;
mod record;
mod sheet;
#[cfg(test)]
mod tests;

use craft_cfb::{CompoundFile, EntryKind};

pub use self::drawing::{Color, Corner, Fill, Form, Format, Letters, Picture, Place, Shape};
pub use self::link::Link;
pub use self::names::with_allowed_names;
pub use self::page::{Headers, Page};
use self::record::{Fields, Records};
pub use self::sheet::{Cell, Comment, Formulas, Kind, Sheet, Value};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    /// In the order of the file.
    pub sheets: Vec<Sheet>,
    /// The colors from number 8 on. Empty if the file has the usual ones.
    pub palette: Vec<[u8; 3]>,
    pub has_macros: bool,
    /// Files of other programs, and fields that a program draws.
    pub has_objects: bool,
    /// A program other than Excel wrote the file, and wants that Excel
    /// calculates all formulas.
    pub is_old: bool,
    /// A part of the file is not where the file says.
    pub is_damaged: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("it is no file of Excel 97 to 2003")]
    NoBook,
    #[error("the file is protected with a password")]
    Password,
}

/// A full sheet has 17 million cells, and this number is for all sheets together.
const MOST_RECORDS: usize = 40_000_000;

struct Font {
    name: Option<String>,
    size: f64,
    is_bold: bool,
    is_italic: bool,
    color: u16,
}

struct Head {
    place: u32,
    name: String,
    kind: Kind,
    is_visible: bool,
}

/// Reads a whole file.
///
/// # Errors
///
/// It is a file of another program or an older version, or its content is
/// encrypted. A file can be encrypted with a password that Excel knows itself.
pub fn read(content: &[u8]) -> Result<Book, Error> {
    let file = CompoundFile::open(content).map_err(|_| Error::NoBook)?;
    let stream = file.read_path("Workbook").map_err(|_| Error::NoBook)?;
    let entries = file.walk().into_iter().filter_map(|id| file.entry(id));
    let folders = entries.filter(|entry| entry.kind == EntryKind::Storage);
    let names: Vec<_> = folders.map(|entry| entry.name.to_uppercase()).collect();
    let mut book = of_stream(&stream)?;
    book.has_macros |= names.iter().any(|name| name == "_VBA_PROJECT_CUR");
    let is_object = |name: &String| name.starts_with("MBD") || name.starts_with("LNK");
    book.has_objects = names.iter().any(is_object) || file.has_stream("Ctls");
    Ok(book)
}

fn of_stream(stream: &[u8]) -> Result<Book, Error> {
    let mut records = Records::new(stream);
    let start = records.next().filter(|it| it.kind == sheet::START);
    let version = start.and_then(|start| start.fields().u16());
    if version != Some(0x0600) {
        return Err(Error::NoBook);
    }
    let mut book = Book {
        is_damaged: true,
        ..Book::default()
    };
    let mut heads = Vec::new();
    let mut fonts = Vec::new();
    let mut drawing = Vec::new();
    for record in records {
        let mut fields = record.fields();
        match record.kind {
            sheet::END => {
                book.is_damaged = false;
                break;
            }
            0x002f => return Err(Error::Password),
            0x0031 => fonts.push(font(fields)),
            names::HEAD => heads.push(head(fields)),
            0x0092 => book.palette = palette(fields),
            0x00eb => record.parts().for_each(|part| drawing.extend(part)),
            // The version of the program that calculated the formulas last.
            0x01c1 => book.is_old = fields.take(4).is_some() && fields.u32() == Some(0),
            _ => {}
        }
    }
    let pictures = drawing::pictures(&drawing);
    drop(drawing);
    let mut left = MOST_RECORDS;
    let all = heads.iter().map(|head| match head {
        Some(head) => head.name.as_str(),
        None => "",
    });
    let allowed = names::allowed(&all.collect::<Vec<_>>());
    for (head, allowed) in heads.into_iter().zip(allowed) {
        let Some(head) = head else {
            book.is_damaged = true;
            continue;
        };
        if head.kind == Kind::Macro {
            book.has_macros = true;
        }
        let place = usize::try_from(head.place).unwrap_or(usize::MAX);
        let records = stream.get(place..);
        let read = |records| sheet::read(records, head.kind, &mut left);
        let Some(mut sheet) = records.and_then(read) else {
            book.is_damaged = true;
            continue;
        };
        sheet.name = head.name;
        sheet.allowed_name = allowed;
        sheet.is_visible = head.is_visible;
        book.is_damaged |= sheet.is_cut_off;
        for shape in &mut sheet.shapes {
            let picture = shape.picture_number.and_then(|number| {
                let index = usize::try_from(number).ok()?.checked_sub(1)?;
                pictures.get(index)?.clone()
            });
            shape.picture = picture;
            describe(&mut shape.letters, &fonts);
        }
        book.sheets.push(sheet);
    }
    Ok(book)
}

fn head(mut fields: Fields<'_>) -> Option<Head> {
    let place = fields.u32()?;
    let state = fields.u8()?;
    let kind = match fields.u8()? {
        0 => Kind::Table,
        2 => Kind::Chart,
        // The second form has the text of a macro.
        _ => Kind::Macro,
    };
    Some(Head {
        place,
        name: fields.short_text()?,
        kind,
        is_visible: state & 3 == 0,
    })
}

fn font(mut fields: Fields<'_>) -> Option<Font> {
    let [height, flags, color, weight] = fields.u16s()?;
    fields.take(6)?;
    Some(Font {
        name: fields.short_text(),
        size: f64::from(height) / 20.0,
        is_bold: weight >= 600,
        is_italic: flags & 2 != 0,
        color,
    })
}

fn describe(letters: &mut Letters, fonts: &[Option<Font>]) {
    const USUAL: u16 = 0x7fff;
    // No font has the number 4.
    let index = letters.font.map(|font| match font {
        0..=3 => font,
        _ => font - 1,
    });
    let font = index.and_then(|index| fonts.get(usize::from(index))?.as_ref());
    if let Some(font) = font {
        letters.name.clone_from(&font.name);
        letters.size = (font.size > 0.0).then_some(font.size);
        letters.is_bold = font.is_bold;
        letters.is_italic = font.is_italic;
        letters.color = (font.color != USUAL).then_some(Color::Palette(font.color));
    }
}

fn palette(mut fields: Fields<'_>) -> Vec<[u8; 3]> {
    let count = fields.u16().unwrap_or_default();
    let color = |_| fields.take(4).map(|color| [color[0], color[1], color[2]]);
    (0..count).map_while(color).collect()
}
