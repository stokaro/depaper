//! Reads the cells of a table a second time.
//!
//! GridCraft leaves out the results of an array formula except the first one,
//! because its own calculation fills them again. Depaper does not calculate. It
//! shows the results that the file has, so they go back to their cells here.
//!
//! GridCraft also forgets which pictures and charts end at a cell, and which have
//! a size of their own, and what the author of a picture cut away.

use craft_xlsx::{
    Anchor as Object, CellValue, Drawing, Error, Item, Limits, Package, Placement, SheetKind,
    Value as Saved,
};
use gridcraft_core::{CellRef, MAX_COLS, MAX_ROWS, Value};
use gridcraft_model::{Anchor, Sheet, Workbook};

use super::pictures::{Cut, Pictures};
use super::sheet::widening;
use crate::{Missing, Names};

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
    /// The places of pictures that nobody can draw.
    pictures: Vec<String>,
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
    if !found.pictures.is_empty() {
        missing.push(Missing::Pictures(Names {
            count: found.pictures.len() as u64,
            names: found.pictures,
        }));
    }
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
    let mut pictures = Pictures::new(widening(workbook));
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
        let (mut cuts, mut places) = (Vec::new(), Vec::new());
        if let Some((_, drawing, links)) = drawing {
            let others = in_two_forms(&drawing);
            let objects: Vec<_> = drawing.anchors().into_iter().chain(&others).collect();
            found.spans.push(spans(&objects));
            let is_there = |id: &str| {
                let link = links.by_id(id).filter(|link| !link.external);
                link.is_some_and(|link| package.opc().has(&link.target))
            };
            (cuts, places) = self::cuts(&objects, is_there);
        }
        found.unreadable += part.dropped_cells;
        found.is_damaged |= part.damaged.is_some();
        let Some(sheet) = workbook.sheet_mut(number) else {
            continue;
        };
        places.extend(check(sheet, cuts, &mut pictures));
        let places = places.into_iter().map(|cell| match cell.as_str() {
            "" => sheet.name.clone(),
            cell => format!("{}!{cell}", sheet.name),
        });
        found.pictures.extend(places);
        for (place, value) in lost {
            sheet.set_value(place, value);
        }
    }
    Ok(found)
}

const TWO_FORMS: &str = "mc:AlternateContent";

/// The objects that also have a form for older programs. For GridCraft, they are
/// the last ones.
fn in_two_forms(drawing: &Drawing) -> Vec<Object> {
    let others = drawing.items.iter().filter_map(|item| match item {
        Item::Other(other) if other.name == TWO_FORMS => Some(other),
        _ => None,
    });
    others.flat_map(Drawing::alternate_anchors).collect()
}

fn spans(objects: &[&Object]) -> Vec<Span> {
    let points = |length: i64| (length as f64 / 9525.0).clamp(0.0, 1e7) as f32;
    let spans = objects.iter().filter_map(|object| match &object.placement {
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

/// What the author cut away from each picture, in the order of GridCraft. Also the
/// places of the pictures that GridCraft leaves out without a word: the file has
/// only the address of the picture, or the picture is the area of a shape.
fn cuts(objects: &[&Object], mut is_there: impl FnMut(&str) -> bool) -> (Vec<Cut>, Vec<String>) {
    let (mut cuts, mut left_out) = (Vec::new(), Vec::new());
    for object in objects {
        let place = match &object.placement {
            Placement::TwoCell { from, .. } | Placement::OneCell { from, .. } => {
                CellRef::new(from.row, from.col).a1()
            }
            Placement::Absolute { .. } => String::new(),
        };
        let object = &object.object;
        let forms = if object.name == TWO_FORMS {
            let first = object.child("mc:Choice");
            let first = first.filter(|first| first.child("xdr:graphicFrame").is_some());
            let form = first.or_else(|| object.child("mc:Fallback"));
            form.map(|form| form.elements().collect())
                .unwrap_or_default()
        } else {
            vec![object]
        };
        for form in forms {
            if form.name == "xdr:sp" {
                let area = form.child("xdr:spPr");
                let is_picture = area.is_some_and(|area| area.child("a:blipFill").is_some());
                left_out.extend(is_picture.then(|| place.clone()));
                continue;
            }
            let Some(fill) = form.child("xdr:blipFill") else {
                continue;
            };
            let Some(id) = fill.child_attr("a:blip", "r:embed") else {
                let address = fill.child_attr("a:blip", "r:link");
                left_out.extend(address.map(|_| place.clone()));
                continue;
            };
            if !is_there(id) {
                continue;
            }
            // In thousandths of a percent, or with a sign.
            let part = |name| {
                let part = fill.child_attr("a:srcRect", name)?;
                let (part, whole) = match part.strip_suffix('%') {
                    Some(part) => (part, 100.0),
                    None => (part, 100_000.0),
                };
                let part = part.parse::<f64>().ok()? / whole;
                // A number below 0 makes the frame larger than the picture.
                Some(part.clamp(0.0, 1.0))
            };
            cuts.push(["l", "t", "r", "b"].map(|side| part(side).unwrap_or_default()));
        }
    }
    (cuts, left_out)
}

/// Cuts the pictures of a sheet, and takes away those that nobody can draw. Says
/// where they were.
fn check(sheet: &mut Sheet, mut cuts: Vec<Cut>, pictures: &mut Pictures) -> Vec<String> {
    if cuts.len() != sheet.images.len() {
        // Nobody knows which picture has the cut.
        let is_cut = cuts.iter().any(|cut| *cut != Cut::default());
        cuts = vec![if is_cut { [1.0; 4] } else { [0.0; 4] }; sheet.images.len()];
    }
    let mut cuts = cuts.into_iter();
    let mut lost = Vec::new();
    sheet.images.retain_mut(|image| {
        let cut = cuts.next().unwrap_or_default();
        let most = pictures.size(&image.anchor, &sheet.print);
        // The whole picture goes before the next one comes.
        let shown = pictures.shown(std::mem::take(&mut image.data), cut, most);
        let is_shown = shown.is_some();
        match shown {
            Some(data) => image.data = data,
            None => lost.push(image.anchor.cell.a1()),
        }
        is_shown
    });
    lost
}
