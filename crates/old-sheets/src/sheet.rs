//! The records of one sheet ([MS-XLS] 2.1.7.20.5).

use std::collections::{HashMap, HashSet};

use crate::drawing::{self, Form, Letters, Shape};
use crate::link::{self, Link};
use crate::page::{self, Page};
use crate::record::{Fields, Record, Records, long_text};

pub(crate) const START: u16 = 0x0809;
pub(crate) const END: u16 = 0x000a;
const START_OF_VIEW: u16 = 0x01aa;
const END_OF_VIEW: u16 = 0x01ab;
const OBJECT: u16 = 0x005d;
const TEXT: u16 = 0x01b6;
const NAME_IN_CHART: u16 = 0x100d;

/// The numbers of objects.
const CHART: u16 = 0x05;
const PICTURE: u16 = 0x08;
const COMMENT: u16 = 0x19;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub name: String,
    /// The same name, or another one if Excel does not allow it. See
    /// [`crate::with_allowed_names`].
    pub allowed_name: String,
    pub kind: Kind,
    pub is_visible: bool,
    pub page: Page,
    /// The width of a column without a width of its own, in letters.
    pub column_width: Option<f64>,
    /// The first and the last column of a group, and their width in letters.
    pub columns: Vec<(u16, u16, f64)>,
    pub comments: Vec<Comment>,
    pub shapes: Vec<Shape>,
    pub links: Vec<Link>,
    /// The results of a formula that fills several cells, without the first one.
    pub results: Vec<(Cell, Value)>,
    /// The words of a sheet that is only a chart, and comments that belong to no
    /// cell.
    pub words: Vec<String>,
    /// The headers and footers have pictures.
    pub has_header_pictures: bool,
    /// The program that wrote the file did not calculate the formulas.
    pub is_old: bool,
    pub formulas: Formulas,
    /// The file ends inside of the sheet.
    pub is_cut_off: bool,
}

/// The numbers of formulas. One can count for several of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Formulas {
    pub all: u64,
    /// With a result that has to be calculated again when somebody opens the file.
    pub old: u64,
    /// The result is 0 or an empty text.
    pub empty: u64,
    /// The result is a text that the file does not have.
    pub lost: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Table,
    Chart,
    /// A window that somebody drew, for a macro.
    Dialog,
    Macro,
}

/// A row and a column, counted from 0.
pub type Cell = (u16, u16);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub cell: Cell,
    pub author: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Text(String),
    Truth(bool),
    /// The number of an error, for example 7 for a division by zero.
    Error(u8),
}

/// What Excel knows about a shape. The shape itself stands in the list of the
/// drawing.
struct Object {
    kind: u16,
    number: u16,
    /// Excel shows it only while somebody works, for example the button of a
    /// filter.
    is_tool: bool,
    text: String,
    letters: Letters,
}

#[derive(Default)]
struct Reader {
    sheet: Sheet,
    page: page::Reader,
    drawing: Vec<u8>,
    objects: Vec<Object>,
    /// Cell, number of the object with the text, and author.
    comments: Vec<(Cell, u16, String)>,
    /// The first cells of formulas that fill several cells.
    formulas: HashSet<Cell>,
    /// The record behind this one has the text of the result.
    waits_for_text: Option<Cell>,
    is_text_open: bool,
    letters_wide: Option<u16>,
    own_width: Option<u16>,
}

/// Reads the records from the start of the sheet. Nothing if there is no sheet.
/// `left` is the number of records that the whole file can still have. Many
/// sheets can begin at the same place.
pub fn read(content: &[u8], kind: Kind, left: &mut usize) -> Option<Sheet> {
    let mut records = Records::new(content);
    let mut head = records.next().filter(|it| it.kind == START)?.fields();
    let [_, form] = head.u16s()?;
    let kind = match (kind, form) {
        (Kind::Table, 0x0010) | (Kind::Chart, 0x0020) | (Kind::Macro, _) => kind,
        _ => return None,
    };
    let mut reader = Reader::default();
    reader.sheet.kind = kind;
    reader.sheet.is_cut_off = true;
    // A chart in the sheet has its own start and end.
    let mut depth = 0_usize;
    let mut is_view = false;
    for record in records {
        let Some(less) = left.checked_sub(1) else {
            break;
        };
        *left = less;
        match record.kind {
            START => depth += 1,
            END if depth == 0 => {
                reader.sheet.is_cut_off = false;
                break;
            }
            END => {
                depth -= 1;
                if depth == 0 {
                    reader.more_drawing(&record);
                }
            }
            // Somebody can save the same sheet with other settings, under a name.
            START_OF_VIEW => is_view = true,
            END_OF_VIEW => is_view = false,
            _ if is_view => {}
            _ if depth > 0 => reader.chart(&record),
            _ => {
                reader.record(&record);
            }
        }
    }
    Some(reader.finish())
}

impl Reader {
    /// A record that is too short is as one that is not there.
    fn record(&mut self, record: &Record<'_>) -> Option<()> {
        if self.page.read(record) {
            let is_dialog = |mut fields: Fields<'_>| fields.u16().is_some_and(|it| it & 0x10 != 0);
            if record.kind == 0x0081 && is_dialog(record.fields()) {
                self.sheet.kind = Kind::Dialog;
            }
            return Some(());
        }
        let mut fields = record.fields();
        // The parts of a formula for several cells can stand before its text.
        if !matches!(record.kind, 0x0207 | 0x0221 | 0x0236 | 0x04bc) {
            self.sheet.formulas.lost += u64::from(std::mem::take(&mut self.is_text_open));
        }
        match record.kind {
            0x0006 => {
                self.count(fields);
                self.result(fields)?;
            }
            0x001c => {
                let [row, column, _, object] = fields.u16s()?;
                let author = fields.text().unwrap_or_default();
                self.comments.push(((row, column), object, author));
            }
            0x0055 => self.letters_wide = Some(fields.u16()?),
            0x005e => self.sheet.is_old = true,
            0x007d => {
                let [first, last, width] = fields.u16s()?;
                let width = f64::from(width) / 256.0;
                self.sheet.columns.push((first, last, width));
            }
            0x0099 => self.own_width = Some(fields.u16()?),
            0x00ec => record.parts().for_each(|part| self.drawing.extend(part)),
            0x01b8 => self.sheet.links.push(link::link(fields)?),
            0x0207 => {
                self.is_text_open = false;
                let cell = self.waits_for_text.take()?;
                let length = fields.u16()?.into();
                let first = std::iter::once(fields.0);
                let mut parts = first.chain(record.parts().skip(1));
                let text = Value::Text(long_text(&mut parts, length));
                self.sheet.results.push((cell, text));
            }
            0x0221 => {
                let [row, _] = fields.u16s()?;
                self.formulas.insert((row, fields.u8()?.into()));
            }
            0x0866 => self.sheet.has_header_pictures = true,
            OBJECT => {
                let [_, _, kind, number, flags] = fields.u16s()?;
                self.objects.push(Object {
                    kind,
                    number,
                    is_tool: flags & 0x0100 != 0,
                    text: String::new(),
                    letters: Letters::default(),
                });
                self.more_drawing(record);
            }
            TEXT => {
                let mut parts = record.parts();
                let (text, letters) = text(&mut parts)?;
                // See `more_drawing`.
                parts.for_each(|part| self.drawing.extend(part));
                if let Some(object) = self.objects.last_mut() {
                    (object.text, object.letters) = (text, letters);
                } else {
                    self.sheet.words.push(text);
                }
            }
            NAME_IN_CHART => self.sheet.words.extend(name(fields)),
            _ => {}
        }
        Some(())
    }

    /// Excel puts the rest of a long drawing also behind an object, behind its
    /// text and behind a chart. These records are never long themselves.
    fn more_drawing(&mut self, record: &Record<'_>) {
        let parts = record.parts().skip(1);
        parts.for_each(|part| self.drawing.extend(part));
    }

    /// A record of a chart that stands in a table.
    fn chart(&mut self, record: &Record<'_>) {
        let words = match record.kind {
            NAME_IN_CHART => name(record.fields()),
            TEXT => text(&mut record.parts()).map(|(text, _)| text),
            _ => None,
        };
        if let (Some(words), Some(chart)) = (words, self.objects.last_mut()) {
            chart.text += &words;
            chart.text.push('\n');
        }
    }

    fn count(&mut self, mut fields: Fields<'_>) {
        const OLD: u16 = 2;
        let formulas = &mut self.sheet.formulas;
        let (Some(_), Some(result), Some(settings)) =
            (fields.take(6), fields.take(8), fields.u16())
        else {
            return;
        };
        formulas.all += 1;
        formulas.old += u64::from(settings & OLD != 0);
        let is_empty = matches!(result, [0, 0, 0, 0, 0, 0, 0, 0] | [3, .., 0xff, 0xff]);
        formulas.empty += u64::from(is_empty);
        self.is_text_open = matches!(result, [0, .., 0xff, 0xff]);
    }

    /// Keeps the result of a cell that belongs to the formula of another one.
    fn result(&mut self, mut fields: Fields<'_>) -> Option<()> {
        self.waits_for_text = None;
        let [row, column, _] = fields.u16s()?;
        let mut value = fields;
        fields.take(8 + 2 + 4)?;
        let formula = fields.take(5 + 2)?;
        let [5, 0, 1, row_low, row_high, column_low, column_high] = *formula else {
            return None;
        };
        let first = (
            u16::from_le_bytes([row_low, row_high]),
            u16::from_le_bytes([column_low, column_high]),
        );
        let cell = (row, column);
        if first == cell || !self.formulas.contains(&first) {
            return None;
        }
        let number = value.f64()?;
        // A number that is none stands for the other kinds.
        let [kind, _, content, _, _, _, 0xff, 0xff] = number.to_le_bytes() else {
            self.sheet.results.push((cell, Value::Number(number)));
            return Some(());
        };
        let value = match kind {
            0 => {
                self.waits_for_text = Some(cell);
                return Some(());
            }
            1 => Value::Truth(content != 0),
            2 => Value::Error(content),
            _ => return None,
        };
        self.sheet.results.push((cell, value));
        Some(())
    }

    fn finish(self) -> Sheet {
        let mut sheet = self.sheet;
        sheet.formulas.lost += u64::from(self.is_text_open);
        sheet.page = self.page.finish();
        sheet.column_width = match (self.own_width, self.letters_wide) {
            (Some(width), _) => Some(f64::from(width) / 256.0),
            // Without the room between the cells, which is 5 of 7 points of a
            // letter in the usual font.
            (None, Some(letters)) if letters != 8 => Some(f64::from(letters) + 5.0 / 7.0),
            _ => None,
        };
        let texts = self.objects.iter().filter(|object| object.kind == COMMENT);
        let mut texts: HashMap<_, _> = texts
            .map(|object| (object.number, object.text.clone()))
            .collect();
        for (cell, number, author) in self.comments {
            sheet.comments.push(Comment {
                cell,
                author,
                text: texts.remove(&number).unwrap_or_default(),
            });
        }
        let mut lonely: Vec<_> = texts.into_iter().collect();
        lonely.retain(|(_, text)| !text.is_empty());
        lonely.sort_unstable();
        sheet.words.extend(lonely.into_iter().map(|(_, text)| text));
        let mut objects = self.objects.into_iter();
        for mut shape in drawing::shapes(&self.drawing) {
            // Both lists have the same order.
            let object = objects.by_ref().take(usize::from(shape.has_object)).next();
            if object.is_none_or(|object| object.describe(&mut shape)) {
                sheet.shapes.push(shape);
            }
        }
        for object in objects {
            let mut shape = Shape::default();
            if object.describe(&mut shape) {
                sheet.shapes.push(shape);
            }
        }
        sheet
    }
}

impl Object {
    /// Whether the shape is a part of the document.
    fn describe(self, shape: &mut Shape) -> bool {
        match self.kind {
            COMMENT => return false,
            _ if self.is_tool => return false,
            CHART => shape.form = Form::Chart,
            0x07 | 0x0b..=0x14 => shape.form = Form::Control,
            PICTURE => shape.form = Form::Picture,
            _ => {}
        }
        if !self.text.is_empty() {
            shape.text = self.text;
            shape.letters = self.letters;
        }
        true
    }
}

/// The text of a shape, and how most of its letters look. Takes the parts of the
/// record that belong to it.
fn text<'a>(parts: &mut impl Iterator<Item = &'a [u8]>) -> Option<(String, Letters)> {
    let mut fields = Fields(parts.next()?);
    let flags = fields.u16()?;
    fields.take(8)?;
    let [length, mut fonts] = fields.u16s()?;
    let text = long_text(parts, length.into());
    // The first letter of each piece, its font, and four bytes without a meaning.
    // The last entry is the end of the text.
    let mut pieces = Vec::new();
    while fonts > 0
        && let Some(part) = parts.next()
    {
        let entries = part.as_chunks::<8>().0.iter();
        pieces.extend(entries.filter_map(|entry| Fields(entry).u16s::<2>()));
        fonts = fonts.saturating_sub(part.len().try_into().unwrap_or(u16::MAX));
    }
    let mut lengths: HashMap<u16, u32> = HashMap::new();
    for pair in pieces.windows(2) {
        let [[start, font], [end, _]] = *pair else {
            continue;
        };
        *lengths.entry(font).or_default() += u32::from(end.saturating_sub(start));
    }
    let longest = lengths
        .into_iter()
        .max_by_key(|(font, length)| (*length, *font));
    let first = pieces.first().map(|[_, font]| *font);
    let font = longest.map(|(font, _)| font).or(first);
    let letters = Letters {
        font,
        side: (flags >> 1 & 7) as u8,
        height: (flags >> 4 & 7) as u8,
        ..Letters::default()
    };
    Some((text, letters))
}

fn name(mut fields: Fields<'_>) -> Option<String> {
    fields.u16()?;
    fields.short_text().filter(|name| !name.is_empty())
}
