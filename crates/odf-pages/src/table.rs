//! Tables on a page.

use craft_xml::El;
use deckcraft_model::style::{Dash, Fill};
use deckcraft_model::table::{Cell, Row, Table};
use deckcraft_model::text::{Align, Anchor};
use deckcraft_model::{ColorRef, Line, Rgba, TextBody};

use crate::shape::Canvas;
use crate::styles::Layers;
use crate::text::Base;
use crate::values::{color, length};

/// DeckCraft draws no table with more cells.
const MOST_CELLS: usize = 100_000;
const MOST_COLUMNS: usize = 1_000;
/// The same row this many times is longer than every page.
const MOST_COPIES: usize = 500;

/// The columns, the rows or the cells with their number. A hostile file repeats
/// one of them a million times.
pub fn repeated(element: &El, name: &str) -> usize {
    let count = element.attr(name).and_then(|count| count.parse().ok());
    count.unwrap_or(1_usize).max(1)
}

/// All elements with one of the names, also those in groups of columns or rows.
pub fn flat<'a>(parent: &'a El, names: &[&str], found: &mut Vec<&'a El>) {
    for element in parent.elements() {
        match element.name.as_str() {
            name if names.contains(&name) => found.push(element),
            "table:table-columns"
            | "table:table-column-group"
            | "table:table-header-columns"
            | "table:table-rows"
            | "table:table-row-group"
            | "table:table-header-rows" => {
                flat(element, names, found);
            }
            _ => {}
        }
    }
}

/// The parts of a table template that this table shows.
struct Look<'a> {
    /// The style of the cells in each column.
    columns: Vec<Option<&'a str>>,
    template: Option<&'a El>,
    has: [bool; 6],
}

const PARTS: [&str; 6] = [
    "table:use-first-row-styles",
    "table:use-last-row-styles",
    "table:use-first-column-styles",
    "table:use-last-column-styles",
    "table:use-banding-rows-styles",
    "table:use-banding-columns-styles",
];

impl<'a> Look<'a> {
    /// The names of the styles for a cell, the most general one first.
    fn styles(
        &self,
        (row, rows): (usize, usize),
        (column, columns): (usize, usize),
    ) -> Vec<&'a str> {
        let Some(template) = self.template else {
            return Vec::new();
        };
        let [
            first_row,
            last_row,
            first_column,
            last_column,
            rows_differ,
            columns_differ,
        ] = self.has;
        let mut parts = vec!["table:body"];
        // The first row after the head is an odd one.
        let below = row - usize::from(first_row && row > 0);
        let beside = column - usize::from(first_column && column > 0);
        if columns_differ {
            parts.push(if beside % 2 == 0 {
                "table:odd-columns"
            } else {
                "table:even-columns"
            });
        }
        if rows_differ {
            parts.push(if below % 2 == 0 {
                "table:odd-rows"
            } else {
                "table:even-rows"
            });
        }
        for (part, is_there) in [
            ("table:first-column", first_column && column == 0),
            ("table:last-column", last_column && column + 1 == columns),
            ("table:first-row", first_row && row == 0),
            ("table:last-row", last_row && row + 1 == rows),
        ] {
            if is_there {
                parts.push(part);
            }
        }
        let styles = parts.into_iter().filter_map(|part| {
            let part = template.child(part)?;
            part.attr("table:style-name")
                .or(part.attr("text:style-name"))
        });
        styles.collect()
    }
}

impl<'a> Canvas<'a, '_, '_> {
    /// `size` is the one of the frame, for a table without sizes of its own.
    pub fn table(&mut self, table: &'a El, base: &Base<'a>, size: (f64, f64)) -> Table {
        let mut look = Look {
            columns: Vec::new(),
            template: table
                .attr("table:template-name")
                .and_then(|name| self.styles.other("table:table-template", name)),
            has: PARTS.map(|name| table.attr(name) == Some("true")),
        };
        let mut widths = Vec::new();
        let mut columns = Vec::new();
        flat(table, &["table:table-column"], &mut columns);
        for column in columns {
            let width = self.sized(column, "table-column", "style:column-width");
            let count = repeated(column, "table:number-columns-repeated");
            let space = MOST_COLUMNS.saturating_sub(widths.len());
            self.store().lost.is_cut |= count > space;
            let count = count.min(space);
            widths.extend(std::iter::repeat_n(width, count));
            let style = column.attr("table:default-cell-style-name");
            look.columns.extend(std::iter::repeat_n(style, count));
        }
        let mut found = Vec::new();
        flat(table, &["table:table-row"], &mut found);
        // A file without columns has as many as its longest row has cells.
        let longest = found.iter().map(|row| {
            let cells = row
                .elements()
                .map(|cell| repeated(cell, "table:number-columns-repeated"));
            cells.fold(0_usize, usize::saturating_add)
        });
        let longest = longest.max().unwrap_or(0);
        if widths.is_empty() {
            self.store().lost.is_cut |= longest > MOST_COLUMNS;
            widths = vec![None; longest.min(MOST_COLUMNS)];
        }
        if widths.is_empty() {
            return Table::default();
        }
        let known: f64 = widths.iter().flatten().sum();
        let open = widths.iter().filter(|width| width.is_none()).count().max(1);
        let rest = ((size.0 - known) / open as f64).max(10.0);
        let cols: Vec<_> = widths
            .iter()
            .map(|width| width.unwrap_or(rest).max(1.0))
            .collect();

        let most = MOST_CELLS / cols.len();
        let mut rows = Vec::new();
        for row in found {
            let height = self.sized(row, "table-row", "style:row-height");
            let height = height.or_else(|| self.sized(row, "table-row", "style:min-row-height"));
            let count = repeated(row, "table:number-rows-repeated");
            let space = most.saturating_sub(rows.len()).min(MOST_COPIES);
            self.store().lost.is_cut |= count > space;
            rows.extend(std::iter::repeat_n((row, height), count.min(space)));
        }
        let count = rows.len();
        let usual = (size.1 / count.max(1) as f64).max(1.0);
        let rows = rows.into_iter().enumerate().map(|(at, (row, height))| {
            let height = height.unwrap_or(usual).max(1.0);
            let cells = self.row(row, cols.len(), &look, (at, count), base);
            Row { height, cells }
        });
        let mut rows: Vec<_> = rows.collect();
        merge(&mut rows, cols.len());
        Table {
            cols,
            rows,
            ..Table::default()
        }
    }

    fn sized(&self, element: &El, family: &str, name: &str) -> Option<f64> {
        let group = match family {
            "table-row" => "style:table-row-properties",
            _ => "style:table-column-properties",
        };
        let mut layers = Layers::default();
        let style = element.attr("table:style-name")?;
        layers.extend(self.styles.chain(family, style));
        layers
            .get(group, name)
            .and_then(length)
            .filter(|size| *size > 0.0)
    }

    fn row(
        &mut self,
        row: &'a El,
        columns: usize,
        look: &Look<'a>,
        place: (usize, usize),
        base: &Base<'a>,
    ) -> Vec<Cell> {
        let mut cells: Vec<Cell> = Vec::with_capacity(columns);
        let usual = row.attr("table:default-cell-style-name");
        for element in row.elements() {
            let is_covered = element.name == "table:covered-table-cell";
            if !is_covered && element.name != "table:table-cell" {
                continue;
            }
            if element.attr("table:formula").is_some() && element.deep_text().trim().is_empty() {
                self.store().lost.fields += 1;
            }
            for _ in 0..repeated(element, "table:number-columns-repeated") {
                if cells.len() == columns {
                    // A cell past the last column has no place on the page.
                    self.store().lost.is_cut |= !element.children.is_empty();
                    break;
                }
                let mut layers = base.layers.clone();
                let at = (cells.len(), columns);
                for style in look.styles(place, at) {
                    layers.extend(self.styles.chain("table-cell", style));
                }
                let column = look.columns.get(cells.len()).copied().flatten();
                let named = element.attr("table:style-name").or(usual).or(column);
                if let Some(style) = named {
                    layers.extend(self.styles.chain("table-cell", style));
                }
                let span = |name: &str| {
                    let count = element.attr(name).and_then(|count| count.parse().ok());
                    count.unwrap_or(1_u32).clamp(1, 100_000)
                };
                let mut cell = self.cell(&layers, base.layers.len());
                let own = Base {
                    layers,
                    levels: Vec::new(),
                    is_dark: self.is_on_dark(cell.fill.as_ref()),
                };
                let mut paragraphs = self.read(&own, element);
                // In a sheet, a number stands at the right side.
                let is_text = matches!(element.attr("office:value-type"), None | Some("string"));
                let props = "style:paragraph-properties";
                if !is_text && own.layers.get(props, "fo:text-align").is_none() {
                    for paragraph in &mut paragraphs {
                        paragraph.props.align = Some(Align::Right);
                    }
                }
                cell.text = TextBody {
                    paragraphs,
                    ..TextBody::default()
                };
                if !is_covered {
                    cell.grid_span = span("table:number-columns-spanned");
                    cell.row_span = span("table:number-rows-spanned");
                }
                cells.push(cell);
            }
        }
        cells.resize_with(columns, || Cell {
            grid_span: 1,
            row_span: 1,
            ..Cell::default()
        });
        cells
    }

    /// `below` is the number of styles that are the ones of the frame. They say
    /// nothing about a cell.
    fn cell(&mut self, layers: &Layers<'a>, below: usize) -> Cell {
        const GROUPS: [&str; 3] = [
            "style:table-cell-properties",
            "style:graphic-properties",
            "style:paragraph-properties",
        ];
        let own = layers.above(below);
        let get = |name: &str| GROUPS.iter().find_map(|group| own.get(group, name));
        let side =
            |name: &str, side: &str| GROUPS.iter().find_map(|group| own.side(group, name, side));
        let sides = ["left", "right", "top", "bottom"];
        let borders = sides.map(|at| side("fo:border", at).and_then(border));
        let space = sides.map(|at| side("fo:padding", at).and_then(length));
        let margins = space.iter().any(Option::is_some).then(|| {
            let [left, right, top, bottom] = space;
            [
                left.unwrap_or(7.2),
                right.unwrap_or(7.2),
                top.unwrap_or(3.6),
                bottom.unwrap_or(3.6),
            ]
        });
        let paint = self.paint();
        let store = self.store();
        let fill = paint.fill(
            &get,
            &mut |image| store.picture_or_line(image),
            (72.0, 72.0),
        );
        let fill = fill.or_else(|| {
            let ground = get("fo:background-color")?;
            Some(color(ground).map_or(Fill::None, |ground| Fill::solid(ColorRef::rgb(ground))))
        });
        let anchor = get("style:vertical-align").or(get("draw:textarea-vertical-align"));
        Cell {
            fill: Some(fill.unwrap_or(Fill::None)),
            borders: borders.map(|line| Some(line.unwrap_or_else(Line::none))),
            margins,
            anchor: Some(match anchor {
                Some("middle") => Anchor::Middle,
                Some("bottom") => Anchor::Bottom,
                _ => Anchor::Top,
            }),
            grid_span: 1,
            row_span: 1,
            ..Cell::default()
        }
    }
}

/// Marks the cells that a larger one covers.
fn merge(rows: &mut [Row], columns: usize) {
    for row in 0..rows.len() {
        for column in 0..columns {
            let cell = &rows[row].cells[column];
            if cell.h_merge || cell.v_merge {
                continue;
            }
            let wide = (cell.grid_span as usize).min(columns - column);
            let high = (cell.row_span as usize).min(rows.len() - row);
            // A cell that is already covered ends the larger one.
            let free = |row: usize, wide: usize| {
                let cells = rows[row].cells[column..column + wide].iter();
                cells
                    .take_while(|cell| !cell.h_merge && !cell.v_merge)
                    .count()
            };
            let wide = free(row, wide);
            let below = (row..row + high).take_while(|row| free(*row, wide) == wide);
            let high = below.count();
            for down in 0..high {
                for across in 0..wide {
                    let cell = &mut rows[row + down].cells[column + across];
                    cell.h_merge = across > 0;
                    cell.v_merge = down > 0;
                    (cell.grid_span, cell.row_span) = (1, 1);
                }
            }
            let cell = &mut rows[row].cells[column];
            cell.grid_span = u32::try_from(wide).unwrap_or(1);
            cell.row_span = u32::try_from(high).unwrap_or(1);
        }
    }
}

/// `0.05cm solid #000000`, in any order.
fn border(text: &str) -> Option<Line> {
    if text == "none" || text == "hidden" {
        return Some(Line::none());
    }
    let mut width = 0.75;
    let mut ink = Rgba::BLACK;
    let mut dash = None;
    for word in text.split_whitespace() {
        if let Some(size) = length(word) {
            width = size.clamp(0.25, 100.0);
        } else if let Some(rgb) = color(word) {
            ink = rgb;
        } else {
            dash = match word {
                "dotted" => Some("sysDot"),
                "dashed" => Some("dash"),
                "none" | "hidden" => return Some(Line::none()),
                _ => dash,
            };
        }
    }
    let mut line = Line::solid(ColorRef::rgb(ink), width);
    line.dash = dash.map(|name| Dash::Preset { name: name.into() });
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_border_has_its_values_in_any_order() {
        let line = border("0.06pt solid #ff0000").unwrap();
        assert_eq!(line.width, Some(0.25));
        assert!(border("dashed 1pt #000000").unwrap().dash.is_some());
        assert_eq!(border("none"), Some(Line::none()));
    }

    #[test]
    fn a_large_cell_covers_only_free_ones() {
        let cell = |grid_span, row_span| Cell {
            grid_span,
            row_span,
            ..Cell::default()
        };
        let row = |cells| Row { height: 1.0, cells };
        let mut rows = vec![
            row(vec![cell(1, 1), cell(9, 9), cell(1, 1)]),
            row(vec![cell(3, 1), cell(1, 1), cell(1, 1)]),
        ];
        merge(&mut rows, 3);
        let spans: Vec<_> = rows
            .iter()
            .flat_map(|row| &row.cells)
            .map(|cell| (cell.grid_span, cell.row_span, cell.h_merge, cell.v_merge))
            .collect();
        assert_eq!(spans[1], (2, 2, false, false));
        assert_eq!(spans[2], (1, 1, true, false));
        assert_eq!(spans[4], (1, 1, false, true));
        // The first cell of the second row stops before the covered ones.
        assert_eq!(spans[3], (1, 1, false, false));
    }
}
