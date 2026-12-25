//! Reads the cells of a table a second time.
//!
//! GridCraft leaves out the results of an array formula except the first one,
//! because its own calculation fills them again. Depaper does not calculate. It
//! shows the results that the file has, so they go back to their cells here.

use craft_xlsx::{CellValue, Error, Limits, Package, SheetKind, Value as Saved};
use gridcraft_core::{CellRef, Value};
use gridcraft_model::Workbook;

use crate::Missing;

/// GridCraft keeps an empty sheet in place of one with too many cells.
const MOST_RESTORED: usize = 1_000_000;

#[derive(Default)]
struct Found {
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
pub fn complete(content: &[u8], workbook: &mut Workbook) -> Vec<Missing> {
    // GridCraft has read the same file with the same library.
    let Ok(found) = read(content, workbook) else {
        return vec![Missing::Other];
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
    missing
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
