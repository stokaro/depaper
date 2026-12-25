//! Pages with nothing on them. LibreOffice cuts a sheet into pages from its first
//! cell on, and then leaves out each page without a value, a line and a drawing.
//! The ground of a cell alone is not enough.

use std::collections::{HashMap, HashSet};

use gridcraft_core::{CellRef, RangeRef, Value};
use gridcraft_engine::cmd::print::SheetLayout;
use gridcraft_model::{Anchor, Fill, HAlign, PageOrder, Sheet, Style, StyleId, StyleTable};
use gridcraft_pdf::{Font, text_width};

use crate::looks::PIXEL;

/// Joined cells and drawings can lie on many pages, and a file can have many of them.
const MOST_STEPS: usize = 10_000_000;

/// Leaves out the empty pages, and keeps no more than this number of the others.
/// GridCraft counts the empty ones too when it stops, so the list is a new one.
/// Says whether pages with something on them are missing.
pub fn leave_out(
    sheet: &Sheet,
    styles: &StyleTable,
    layout: &mut SheetLayout,
    most: usize,
) -> bool {
    if layout.row_bands.len() == 1 && layout.col_bands.len() == 1 {
        return false;
    }
    let mut used = Used {
        rows: &layout.row_bands,
        columns: &layout.col_bands,
        pages: HashSet::new(),
        steps: 0,
    };
    let mut lines: HashMap<StyleId, bool> = HashMap::new();
    for (place, cell) in sheet.cells.iter_range(layout.area) {
        if sheet.row_height(place.row) <= 0.0 || sheet.col_width(place.col) <= 0.0 {
            continue;
        }
        if !cell.value.is_empty() {
            let columns = match &cell.value {
                Value::Text(text) => reach(sheet, place, text, styles.get(cell.style)),
                _ => (place.col, place.col),
            };
            used.add((place.row, place.row), columns);
        } else if *lines
            .entry(cell.style)
            .or_insert_with(|| has_lines(styles.get(cell.style)))
        {
            used.add((place.row, place.row), (place.col, place.col));
        }
    }
    let is_filled = |range: &&RangeRef| {
        let cell = sheet.cell(range.start);
        cell.is_some_and(|cell| !cell.value.is_empty())
    };
    for range in sheet.merges.iter().filter(is_filled) {
        used.add(
            (range.start.row, range.end.row),
            (range.start.col, range.end.col),
        );
    }
    for anchor in anchors(sheet) {
        let range = covered(sheet, anchor);
        used.add(
            (range.start.row, range.end.row),
            (range.start.col, range.end.col),
        );
    }
    let mut is_cut = used.steps > MOST_STEPS || used.pages.len() > most;
    let mut pages: Vec<_> = used.pages.into_iter().collect();
    pages.sort_unstable_by_key(|&(row, column)| match layout.settings.page_order {
        PageOrder::DownThenOver => (column, row),
        PageOrder::OverThenDown => (row, column),
    });
    pages.truncate(most);
    let last = layout.col_bands.last().map_or(0, |band| band.1);
    is_cut |= last < layout.area.end.col;
    layout.pages = pages;
    is_cut
}

/// Where the sheet goes on behind the last row that GridCraft has put on a page.
pub fn rest(sheet: &Sheet, layout: &SheetLayout) -> Option<RangeRef> {
    let area = layout.area;
    let next = layout.row_bands.last()?.1 + 1;
    if next > area.end.row {
        return None;
    }
    let rest = RangeRef::new(CellRef::new(next, area.start.col), area.end);
    let cell = sheet
        .cells
        .iter_range(rest)
        .map(|(place, _)| place.row)
        .min();
    let anchors = anchors(sheet).map(|anchor| covered(sheet, anchor));
    let drawings = anchors.filter(|range| range.end.row >= next);
    let drawing = drawings.map(|range| range.start.row.max(next)).min();
    let row = cell.into_iter().chain(drawing).min()?;
    Some(RangeRef::new(CellRef::new(row, area.start.col), area.end))
}

/// Long texts that go on over the next page. GridCraft draws a text only on the page
/// of its cell, but a joined cell on each of its pages.
pub fn long_texts(sheet: &Sheet, styles: &StyleTable, layout: &SheetLayout) -> Vec<RangeRef> {
    if layout.col_bands.len() < 2 {
        return Vec::new();
    }
    let is_plain = |column: u32, row: u32| {
        let cell = sheet.cell(CellRef::new(row, column));
        let style = cell.map(|cell| styles.get(cell.style));
        style.is_none_or(|style| style.fill == Fill::default() && !has_lines(style))
    };
    let mut long = Vec::new();
    for (place, cell) in sheet.cells.iter_range(layout.area) {
        let Value::Text(text) = &cell.value else {
            continue;
        };
        let (first, last) = reach(sheet, place, text, styles.get(cell.style));
        if first == place.col
            && on(&layout.col_bands, (first, last)).len() > 1
            && (first + 1..=last).all(|column| is_plain(column, place.row))
        {
            long.push(RangeRef::new(place, CellRef::new(place.row, last)));
        }
    }
    let inside = |range: &RangeRef| sheet.merges.iter().any(|merge| merge.contains(range.start));
    if long.len().saturating_mul(sheet.merges.len()) < MOST_STEPS {
        long.retain(|range| !inside(range));
    } else {
        long.clear();
    }
    long
}

fn anchors(sheet: &Sheet) -> impl Iterator<Item = &Anchor> {
    let charts = sheet.charts.iter().map(|chart| &chart.anchor);
    let images = sheet.images.iter().map(|image| &image.anchor);
    let shapes = sheet.shapes.iter().map(|shape| &shape.anchor);
    charts.chain(images).chain(shapes)
}

struct Used<'a> {
    rows: &'a [(u32, u32)],
    columns: &'a [(u32, u32)],
    pages: HashSet<(usize, usize)>,
    steps: usize,
}

impl Used<'_> {
    fn add(&mut self, rows: (u32, u32), columns: (u32, u32)) {
        for row in on(self.rows, rows) {
            for column in on(self.columns, columns) {
                self.steps += 1;
                if self.steps > MOST_STEPS {
                    return;
                }
                self.pages.insert((row, column));
            }
        }
    }
}

/// The parts of a side that these rows or columns are in.
fn on(bands: &[(u32, u32)], (first, last): (u32, u32)) -> std::ops::Range<usize> {
    let start = bands.partition_point(|band| band.1 < first);
    let end = bands.partition_point(|band| band.0 <= last);
    start..end.max(start)
}

fn has_lines(style: &Style) -> bool {
    let borders = &style.borders;
    let lines = [
        borders.left,
        borders.right,
        borders.top,
        borders.bottom,
        borders.diag_down,
        borders.diag_up,
    ];
    lines.iter().any(|line| !line.is_none())
}

/// A long text goes on over the cells beside it until one has a value.
fn reach(sheet: &Sheet, place: CellRef, text: &str, style: &Style) -> (u32, u32) {
    let align = &style.align;
    let own = (place.col, place.col);
    if align.wrap || align.shrink || align.rotation != 0 {
        return own;
    }
    let family = Font::family_for(&style.font.name);
    let font = Font::styled(family, style.font.bold, style.font.italic);
    let wide = f64::from(text_width(font, style.font.size, text)) / PIXEL;
    let more = wide - f64::from(sheet.col_width(place.col));
    let (left, right) = match align.h {
        HAlign::Right => (more, 0.0),
        HAlign::Center => (more / 2.0, more / 2.0),
        _ => (0.0, more),
    };
    let is_free = |column: u32| {
        let cell = sheet.cell(CellRef::new(place.row, column));
        cell.is_none_or(|cell| cell.value.is_empty())
    };
    let go = |mut more: f64, step: i64| {
        let mut column = place.col;
        while more > 0.0 {
            let next = u32::try_from(i64::from(column) + step).ok();
            // GridCraft draws no text over more cells than this.
            let Some(next) = next.filter(|it| it.abs_diff(place.col) < 256 && is_free(*it)) else {
                break;
            };
            column = next;
            more -= f64::from(sheet.col_width(column));
        }
        column
    };
    (go(left, -1), go(right, 1))
}

/// The cells under a drawing.
fn covered(sheet: &Sheet, anchor: &Anchor) -> RangeRef {
    let x = sheet.col_left(anchor.cell.col) + f64::from(anchor.dx);
    let y = sheet.row_top(anchor.cell.row) + f64::from(anchor.dy);
    let at = |x: f64, y: f64| CellRef::new(sheet.row_at(y.max(0.0)), sheet.col_at(x.max(0.0)));
    let (width, height) = (anchor.width.max(0.0), anchor.height.max(0.0));
    RangeRef::new(at(x, y), at(x + f64::from(width), y + f64::from(height)))
}
