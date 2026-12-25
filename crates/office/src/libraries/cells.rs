//! Reads the cells of a table a second time.
//!
//! GridCraft leaves out the results of an array formula except the first one,
//! because its own calculation fills them again. Depaper does not calculate. It
//! shows the results that the file has, so they go back to their cells here.
//!
//! GridCraft also forgets which pictures and charts end at a cell, and which have
//! a size of their own.

use craft_xlsx::{
    CellValue, Drawing, Error, Item, Limits, Package, Placement, SheetKind, Value as Saved,
};
use gridcraft_core::{CellRef, MAX_COLS, MAX_ROWS, Value};
use gridcraft_model::{Anchor, Sheet, Workbook};

use crate::Missing;

/// GridCraft keeps an empty sheet in place of one with too many cells.
const MOST_RESTORED: usize = 1_000_000;

/// The place of a picture, a chart or a shape that begins in one cell and ends in
/// another one. The distances from the edges of the cells are points of a screen.
#[derive(Clone, Copy)]
pub struct Span {
    pub start: CellRef,
    pub right: f32,
    pub down: f32,
    pub last_column: u32,
    pub last_right: f32,
}

impl Span {
    /// The same numbers as those of GridCraft, but without the height.
    pub fn anchor(&self, sheet: &Sheet) -> Anchor {
        let left = sheet.col_left(self.start.col) + f64::from(self.right);
        let right = sheet.col_left(self.last_column) + f64::from(self.last_right);
        Anchor {
            cell: self.start,
            dx: self.right,
            dy: self.down,
            width: (right - left).max(0.0) as f32,
            ..Anchor::default()
        }
    }
}

#[derive(Default)]
struct Found {
    /// The places in each table.
    spans: Vec<Vec<Span>>,
    /// Formulas without a result, those with one, and among these the ones with 0
    /// or an empty text.
    without: u64,
    calculated: u64,
    empty: u64,
    /// The program that wrote the file wants a new calculation. Some programs
    /// write 0 as the result of each formula.
    is_old: bool,
    /// Sheets that are only a chart, a dialog or a macro.
    other_sheets: u64,
    /// Cells with a value that nobody can read, or at a place outside a sheet.
    unreadable: u64,
    is_damaged: bool,
}

/// Gives the cells of the workbook the results that it does not have, and says
/// what the file lacks itself.
pub fn complete(content: &[u8], workbook: &mut Workbook) -> (Vec<Missing>, Vec<Vec<Span>>) {
    // GridCraft has read the same file with the same library.
    let Ok(found) = read(content, workbook) else {
        return (vec![Missing::Other], Vec::new());
    };
    let mut missing = Vec::new();
    let mut add = |count, part: fn(u64) -> Missing| {
        if count > 0 {
            missing.push(part(count));
        }
    };
    add(found.without, |count| Missing::Formulas { count });
    if found.is_old {
        add(found.calculated, |count| Missing::OldResults { count });
    } else if found.empty == found.calculated {
        add(found.empty, |count| Missing::EmptyResults { count });
    }
    add(found.other_sheets, |count| Missing::OtherSheets { count });
    add(found.unreadable, |count| Missing::Cells { count });
    if found.is_damaged {
        missing.push(Missing::Other);
    }
    (missing, found.spans)
}

fn read(content: &[u8], workbook: &mut Workbook) -> Result<Found, Error> {
    let mut package = Package::open(content, &Limits::default())?;
    let list = package.workbook()?;
    let strings = package.shared_strings()?;
    let settings = list.root.child("calcPr");
    let mut found = Found {
        is_old: settings.is_some_and(|settings| settings.flag("fullCalcOnLoad", false)),
        ..Found::default()
    };
    let is_table = |kind: &SheetKind| *kind == SheetKind::Worksheet;
    for sheet in &list.sheets {
        match &sheet.kind {
            SheetKind::Worksheet => {}
            // The list names a sheet that the file does not have.
            SheetKind::Other(kind) if kind.is_empty() => found.is_damaged = true,
            _ => found.other_sheets += 1,
        }
    }
    let mut left = MOST_RESTORED;
    // GridCraft makes one sheet of each table, in this order.
    let tables = list.sheets.iter().filter(|sheet| is_table(&sheet.kind));
    for (number, table) in tables.enumerate() {
        let Some(sheet) = workbook.sheet(number) else {
            found.is_damaged = true;
            break;
        };
        let mut lost = Vec::new();
        let part = package.sheet(table, |row| {
            for cell in row.cells {
                let has_value = cell.value != CellValue::Empty;
                let value = cell.value.resolve(&strings, list.date_1904);
                if cell.formula.is_some() {
                    found.without += u64::from(!has_value);
                    found.calculated += u64::from(has_value);
                    let is_empty = matches!(&value, Saved::Number(0.0))
                        || matches!(&value, Saved::Text(text) if text.is_empty());
                    found.empty += u64::from(is_empty);
                }
                let value = match value {
                    Saved::Empty => {
                        found.unreadable += u64::from(has_value);
                        continue;
                    }
                    Saved::Number(number) => Value::Number(number),
                    Saved::Text(text) => Value::Text(text),
                    Saved::Bool(value) => Value::Bool(value),
                    // A person reads the same word.
                    Saved::Error(error) => Value::Text(error.as_str().into()),
                };
                let place = CellRef::new(cell.at.row, cell.at.col);
                let is_lost = sheet.value_ref(place).is_none_or(Value::is_empty);
                if !is_lost || value == Value::Text("".into()) {
                    continue;
                }
                if left == 0 {
                    found.unreadable += 1;
                    continue;
                }
                left -= 1;
                lost.push((place, value));
            }
            Ok(())
        });
        let Ok(part) = part else {
            found.is_damaged = true;
            continue;
        };
        let drawing = package.drawing(&part).ok().flatten();
        found.spans.resize_with(number, Vec::new);
        let spans = drawing.map(|(_, drawing, _)| spans(&drawing));
        found.spans.push(spans.unwrap_or_default());
        found.unreadable += part.dropped_cells;
        found.is_damaged |= part.damaged.is_some();
        let Some(sheet) = workbook.sheet_mut(number).filter(|_| !lost.is_empty()) else {
            continue;
        };
        for (place, value) in lost {
            sheet.set_value(place, value);
        }
    }
    Ok(found)
}

fn spans(drawing: &Drawing) -> Vec<Span> {
    let others = drawing.items.iter().filter_map(|item| match item {
        Item::Other(other) if other.name == "mc:AlternateContent" => Some(other),
        _ => None,
    });
    let others: Vec<_> = others.flat_map(Drawing::alternate_anchors).collect();
    let anchors = drawing.anchors().into_iter().chain(&others);
    let points = |length: i64| (length as f64 / 9525.0).clamp(0.0, 1e7) as f32;
    let spans = anchors.filter_map(|anchor| match &anchor.placement {
        Placement::TwoCell { from, to, .. } => Some(Span {
            start: CellRef::new(from.row.min(MAX_ROWS - 1), from.col.min(MAX_COLS - 1)),
            right: points(from.col_off),
            down: points(from.row_off),
            last_column: to.col.min(MAX_COLS - 1),
            last_right: points(to.col_off),
        }),
        _ => None,
    });
    spans.collect()
}
