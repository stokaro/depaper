//! Sheets, rows and cells.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use craft_odf::style::Styles;
use craft_odf::units;
use craft_xml::El;
use depaper_odf_pages::Cell as Point;
use depaper_odf_pages::Files;
use depaper_odf_pages::address::parts;
use gridcraft_core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef, Value};
use gridcraft_engine::cmd::print::print_range;
use gridcraft_engine::display::{format_in, value_text_as};
use gridcraft_engine::numfmt::NumberFormat;
use gridcraft_model::{
    Cell, Color, Comment, Hyperlink, LineInfo, NumFmt, Sheet, StyleId, Visibility, Workbook,
};

use crate::drawing::{Charts, Drawer, Known, Sharp};
use crate::edge::{self, Part};
use crate::heights;
use crate::looks::{Form, Looks, Own, PIXEL, usual};
use crate::paper::{Print, hides_zeros, setup};
use crate::results::{Missing, missing};
use crate::rules;
use crate::values::{AsSaved, Saved, Words, cut, unread, value, words};
use crate::{Lost, Read, address};

/// The process has 1 GB, and a cell needs about 200 bytes.
const MOST_CELLS: usize = 1_000_000;
/// Rows and columns with a size of their own.
const MOST_LINES: usize = 2_000_000;
const MOST_SHEETS: usize = 1_000;
/// Parts of a file with empty cells that look the same.
const MOST_BLOCKS: usize = 1_000_000;
/// Columns with a style of their own that all rows together look at.
const MOST_STEPS: usize = 50_000_000;
const MOST_MERGED: usize = 100_000;
/// Ranges of a sheet with rules in their styles.
const MOST_RULED: usize = 10_000;
/// Cells that one part of a chart shows, for example a series, and those that all charts
/// look at. A hidden row counts as one.
const MOST_POINTS: usize = 200_000;
const MOST_READ: usize = 3_000_000;
/// Numbers of a sheet that need a style of their own, because a rule reads them.
const MOST_FIXED: usize = 20_000;
/// The usual width of a column and height of a row in LibreOffice, in points.
const WIDTH: f64 = 64.0;
const HEIGHT: f64 = 12.8;
/// The columns and rows of a joined cell that make a sheet larger.
const MOST_JOINED: u32 = 1_000;

const REPEATED_ROWS: &str = "table:number-rows-repeated";
const REPEATED_COLUMNS: &str = "table:number-columns-repeated";
const USUAL: &str = "Default";

/// Columns next to each other with the same properties.
struct Columns {
    first: u32,
    count: u32,
    /// The style of the cells that have none.
    style: Option<String>,
}

/// Cells without a value, but with a ground or lines.
struct Block {
    rows: (u32, u32),
    columns: (u32, u32),
    style: String,
}

/// The sheet that the reader is in.
struct Open {
    sheet: Sheet,
    print: Print,
    columns: Vec<Columns>,
    /// The number of the next row and of the next column.
    row: u32,
    column: u32,
    blocks: Vec<Block>,
    /// Rows without a value. They count only if one with a value follows.
    waiting: Vec<(u32, u32, LineInfo)>,
    /// The last row with a value in each column.
    values: Vec<Option<u32>>,
    /// The last row and column of the joined cells.
    joined: (u32, u32),
    has_matrix: bool,
    first_header: (Option<u32>, Option<u32>),
    /// Numbers that stand in the workbook as a text.
    shown: BTreeMap<CellRef, (f64, String, String)>,
    /// The same numbers for the charts, and those that no page shows.
    numbers: BTreeMap<CellRef, f64>,
    drawings: Vec<(El, Option<CellRef>)>,
    texts: Vec<String>,
    rules: Vec<El>,
    /// The ranges of each style that has rules.
    ruled: BTreeMap<String, Vec<RangeRef>>,
    ruled_ranges: usize,
}

/// What a sheet needs again when all others are there.
struct Closed {
    /// The last row and column of the joined cells.
    joined: (u32, u32),
    /// The last row and column with something in it.
    used: (u32, u32),
    numbers: BTreeMap<CellRef, f64>,
    /// The frames with charts.
    waiting: Vec<(El, Option<CellRef>)>,
}

/// Results with an empty paragraph as their text, although their form shows them. LibreOffice
/// 4.2 wrote many of them in this way. Every version writes a zero or a `false` in this way
/// if it stands for an empty cell that `VLOOKUP` or a matrix found, and shows nothing.
#[derive(Default)]
struct Bare {
    has_zero: bool,
    has_other: bool,
    /// The program left out the texts, so a zero is one.
    is_known: bool,
}

pub struct Reader<'f> {
    looks: Looks,
    files: &'f mut dyn Files,
    workbook: Workbook,
    prints: Vec<Print>,
    texts: Vec<(usize, String)>,
    lost: Lost,
    /// Formulas without a value that perhaps give an empty text.
    unsure: u64,
    bare: Bare,
    open: Option<Open>,
    closed: Vec<Closed>,
    has_usual: bool,
    /// A sheet has rules in a part of their own. LibreOffice looks at no rules in
    /// styles from there on.
    has_own_rules: bool,
    cells: usize,
    lines: usize,
    blocks: usize,
    steps: usize,
    row_looks: HashMap<String, (LineInfo, bool, bool)>,
    pictures: Known,
}

impl<'f> Reader<'f> {
    pub fn new(styles: Styles, files: &'f mut dyn Files) -> Self {
        let mut workbook = Workbook::new();
        workbook.sheets.clear();
        Self {
            looks: Looks::new(styles),
            files,
            workbook,
            prints: Vec::new(),
            texts: Vec::new(),
            lost: Lost::default(),
            unsure: 0,
            bare: Bare::default(),
            open: None,
            closed: Vec::new(),
            has_usual: false,
            has_own_rules: false,
            cells: 0,
            lines: 0,
            blocks: 0,
            steps: 0,
            row_looks: HashMap::new(),
            pictures: Known::new(),
        }
    }

    /// Whether some zeros are missing. Only the end of the file tells, so it is read again
    /// with [`Self::with_zeros`].
    pub fn lacks_zeros(&self) -> bool {
        self.bare.has_zero && self.bare.has_other && !self.bare.is_known
    }

    pub fn with_zeros(mut self) -> Self {
        self.bare.is_known = true;
        self
    }

    /// Whether a value with an empty paragraph as its text is on the page.
    fn is_shown(&mut self, open: &Open, cell: &El, number: f64) -> bool {
        // The other cells of a matrix have no formula of their own.
        let is_result = open.has_matrix || cell.attr("table:formula").is_some();
        if number != 0.0 {
            self.bare.has_other |= is_result;
        } else if is_result {
            self.bare.has_zero = true;
            return self.bare.is_known;
        }
        true
    }

    pub fn styles(&mut self, list: &El) {
        if list.name == "office:font-face-decls" {
            self.looks.styles.add_fonts(list);
        } else {
            self.looks.styles.add_automatic(list);
        }
    }

    pub fn start(&mut self, element: &El) {
        match element.name.as_str() {
            "table:table" => self.sheet(element),
            "table:table-header-rows" => {
                if let Some(open) = &mut self.open {
                    open.first_header.0 = Some(open.row);
                }
            }
            "table:table-header-columns" => {
                if let Some(open) = &mut self.open {
                    open.first_header.1 = Some(open.column);
                }
            }
            _ => {}
        }
    }

    pub fn end(&mut self, name: &str) {
        let Some(open) = &mut self.open else { return };
        let span = |first: Option<u32>, next: u32| {
            let last = next.checked_sub(1)?;
            first.filter(|first| *first <= last).map(|it| (it, last))
        };
        match name {
            "table:table" => self.close(),
            "table:table-header-rows" => {
                let rows = span(open.first_header.0.take(), open.row);
                let titles = &mut open.sheet.print.title_rows;
                *titles = titles.or(rows);
            }
            "table:table-header-columns" => {
                let columns = span(open.first_header.1.take(), open.column);
                let titles = &mut open.sheet.print.title_cols;
                *titles = titles.or(columns);
            }
            _ => {}
        }
    }

    pub fn whole(&mut self, element: &El) {
        match element.name.as_str() {
            "table:table-column" => self.column(element),
            "table:table-row" => self.row(element),
            "table:shapes" => {
                if let Some(open) = &mut self.open {
                    let shapes = element.elements().cloned();
                    open.drawings.extend(shapes.map(|shape| (shape, None)));
                }
            }
            "calcext:conditional-formats" => {
                if let Some(open) = &mut self.open {
                    open.rules.extend(element.elements().cloned());
                    self.has_own_rules |= !open.rules.is_empty();
                }
            }
            "calcext:sparkline-groups" => {
                let parts = element.descendants();
                let small = parts.filter(|part| part.name == "calcext:sparkline");
                self.lost.sparklines += small.count() as u64;
            }
            "table:tracked-changes" => {
                self.lost.has_changes |= element.elements().next().is_some();
            }
            "office:forms" => self.lost.has_controls |= element.elements().next().is_some(),
            _ => {}
        }
    }

    fn sheet(&mut self, element: &El) {
        if !self.has_usual {
            self.has_usual = true;
            usual(&mut self.looks, &mut self.workbook);
            if let Some(region) = self.looks.region() {
                self.workbook.region = region;
            }
        }
        // A table inside a table is a part of a row, so this is a mistake in the file.
        self.close();
        let name = element.attr("table:name").unwrap_or_default();
        // LibreOffice keeps the cells of other files that a formula reads, and never
        // shows them. Nobody who opens the table knows that they are there.
        if name.starts_with('\'') && name.contains("'#") {
            return;
        }
        let mut sheet = Sheet::new(name);
        sheet.default_col_width = (WIDTH / PIXEL) as f32;
        sheet.default_row_height = (HEIGHT / PIXEL) as f32;
        let styles = &self.looks.styles;
        let own = element.attr("table:style-name");
        let chain = own
            .map(|own| styles.chain("table", own))
            .unwrap_or_default();
        let master = chain.iter().find_map(|style| style.master_page.as_deref());
        let looks = styles.resolve("table", own);
        let get = |name: &str| looks.get("style:table-properties", name);
        if get("table:display") == Some("false") {
            sheet.visibility = Visibility::Hidden;
        }
        sheet.right_to_left = get("style:writing-mode").is_some_and(|it| it.starts_with("rl"));
        let has_pictures = &mut self.lost.has_header_pictures;
        let mut print = setup(styles, master, &mut sheet.print, has_pictures);
        sheet.show_zeros = !hides_zeros(styles, master);
        let ranges = element.attr("table:print-ranges").unwrap_or_default();
        print.ranges = address::ranges(ranges);
        print.is_left_out = element.attr("table:print") == Some("false");
        self.open = Some(Open {
            sheet,
            print,
            columns: Vec::new(),
            row: 0,
            column: 0,
            blocks: Vec::new(),
            waiting: Vec::new(),
            values: Vec::new(),
            joined: (0, 0),
            has_matrix: false,
            first_header: (None, None),
            shown: BTreeMap::new(),
            numbers: BTreeMap::new(),
            drawings: Vec::new(),
            texts: Vec::new(),
            rules: Vec::new(),
            ruled: BTreeMap::new(),
            ruled_ranges: 0,
        });
    }

    fn column(&mut self, element: &El) {
        let Some(open) = &mut self.open else { return };
        let count = repeated(element, REPEATED_COLUMNS).min(MAX_COLS - open.column);
        if count == 0 {
            return;
        }
        let first = open.column;
        open.column += count;
        let looks = self
            .looks
            .styles
            .resolve("table-column", element.attr("table:style-name"));
        let get = |name: &str| looks.get("style:table-column-properties", name);
        let width = get("style:column-width").and_then(units::length_pt);
        let width = width.map(|width| (width.clamp(0.0, 10_000.0) / PIXEL) as f32);
        let info = LineInfo {
            size: width.filter(|width| (width - open.sheet.default_col_width).abs() > 0.01),
            hidden: is_hidden(element),
            ..LineInfo::default()
        };
        if get("fo:break-before") == Some("page") && first > 0 {
            open.sheet.print.col_breaks.push(first);
        }
        if info != LineInfo::default() {
            for column in first..first + count {
                if self.lines >= MOST_LINES {
                    break;
                }
                self.lines += 1;
                open.sheet.cols.insert(column, info);
            }
        }
        let style = element.attr("table:default-cell-style-name");
        match open.columns.last_mut() {
            Some(last) if last.style.as_deref() == style => last.count += count,
            _ if count == 0 => {}
            _ => open.columns.push(Columns {
                first,
                count,
                style: style.map(str::to_owned),
            }),
        }
    }

    fn row(&mut self, element: &El) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        self.read_row(element, &mut open);
        self.open = Some(open);
    }

    fn read_row(&mut self, element: &El, open: &mut Open) {
        let count = repeated(element, REPEATED_ROWS).min(MAX_ROWS - open.row);
        if count == 0 {
            // LibreOffice can have sheets with more columns, but not with more rows.
            self.lost.cells += element.elements().filter(|cell| has_content(cell)).count() as u64;
            return;
        }
        let first = open.row;
        open.row += count;
        let (info, is_optimal, has_break) = self.row_look(element, open);
        if has_break && first > 0 {
            open.sheet.print.row_breaks.push(first);
        }
        let usual = element.attr("table:default-cell-style-name");
        let mut column = 0;
        let mut has_values = false;
        // The space that the lines of a text need, in points.
        let mut needed = 0.0_f64;
        let room = info.size.map(|size| f64::from(size) * PIXEL);
        for cell in element.elements() {
            let is_covered = cell.name == "table:covered-table-cell";
            if !is_covered && cell.name != "table:table-cell" {
                continue;
            }
            let wide = repeated(cell, REPEATED_COLUMNS).min(MAX_COLS - column);
            let start = column;
            column += wide;
            let own = cell.attr("table:style-name").or(usual);
            if !has_content(cell) {
                self.empty(open, (first, count), (start, wide), own);
                self.merge(open, cell, (first, start));
                continue;
            }
            if wide == 0 {
                self.lost.cells += 1;
                continue;
            }
            let style = own
                .or_else(|| open.usual(start))
                .unwrap_or(USUAL)
                .to_owned();
            self.ruled(open, &style, (first, count), (start, wide));
            self.objects(open, cell, CellRef::new(first, start));
            let Some((value, own)) = self.value(open, cell, &style, CellRef::new(first, start))
            else {
                // Only a note or a drawing.
                self.empty(open, (first, count), (start, wide), Some(&style));
                self.merge(open, cell, (first, start));
                continue;
            };
            has_values = true;
            let merged = self.merge(open, cell, (first, start));
            let end = merged.map_or(CellRef::new(first, start), |it| it.end);
            if end.row - first < MOST_JOINED && end.col - start < MOST_JOINED {
                open.reach(end.row, (end.col, end.col));
                let (row, column) = open.joined;
                open.joined = (row.max(end.row), column.max(end.col));
            }
            let mut own = own;
            if end.row == first && matches!(own.form, Form::Text | Form::Lines) {
                let width = (start..=end.col).map(|it| f64::from(open.sheet.col_width(it)));
                let look = self.looks.style(&style, &own);
                if let Value::Text(text) = &value {
                    let width = width.sum::<f64>() * PIXEL;
                    let fit = heights::fit(text, &look, width, room);
                    own.size = fit.size;
                    needed = needed.max(fit.height);
                }
            }
            let id = self.looks.id(&style, own, &mut self.workbook.styles);
            let number = open.numbers.get(&CellRef::new(first, start)).copied();
            'rows: for row in first..first + count {
                for column in start..start + wide {
                    if self.cells >= MOST_CELLS {
                        let all = u64::from(count) * u64::from(wide);
                        let done = u64::from(row - first) * u64::from(wide);
                        self.lost.cells += all - done - u64::from(column - start);
                        break 'rows;
                    }
                    self.cells += 1;
                    let place = CellRef::new(row, column);
                    open.sheet.set_cell(place, Cell::styled(value.clone(), id));
                    if let Some(number) = number {
                        open.numbers.insert(place, number);
                    }
                }
            }
            open.reach(first + count - 1, (start, start + wide - 1));
        }
        let mut info = info;
        if needed > 0.0 && room.is_none_or(|room| is_optimal && needed > room + 0.1) {
            let usual = f64::from(open.sheet.default_row_height) * PIXEL;
            info.size = Some((needed.max(room.unwrap_or(usual)) / PIXEL) as f32);
        }
        if has_values {
            for (first, count, info) in std::mem::take(&mut open.waiting) {
                self.set_rows(&mut open.sheet, first, count, &info);
            }
            self.set_rows(&mut open.sheet, first, count, &info);
        } else if info != LineInfo::default() {
            open.waiting.push((first, count, info));
        }
    }

    fn set_rows(&mut self, sheet: &mut Sheet, first: u32, count: u32, info: &LineInfo) {
        if *info == LineInfo::default() {
            return;
        }
        for row in first..first + count {
            if self.lines >= MOST_LINES {
                return;
            }
            self.lines += 1;
            sheet.rows.insert(row, *info);
        }
    }

    /// The height, whether the program chose it, and whether a page begins here.
    fn row_look(&mut self, element: &El, open: &Open) -> (LineInfo, bool, bool) {
        let name = element.attr("table:style-name").unwrap_or_default();
        if !self.row_looks.contains_key(name) {
            let looks = self.looks.styles.resolve("table-row", Some(name));
            let get = |name: &str| looks.get("style:table-row-properties", name);
            let height = get("style:row-height").and_then(units::length_pt);
            let height = height.map(|height| (height.clamp(0.0, 10_000.0) / PIXEL) as f32);
            let usual = open.sheet.default_row_height;
            let info = LineInfo {
                size: height.filter(|height| (height - usual).abs() > 0.01),
                ..LineInfo::default()
            };
            let is_optimal = get("style:use-optimal-row-height") != Some("false");
            let has_break = get("fo:break-before") == Some("page");
            self.row_looks
                .insert(name.to_owned(), (info, is_optimal, has_break));
        }
        let (mut info, is_optimal, has_break) = self.row_looks[name];
        info.hidden = is_hidden(element);
        (info, is_optimal, has_break)
    }

    /// Remembers cells without a value, if something is drawn for them.
    fn empty(
        &mut self,
        open: &mut Open,
        (row, rows): (u32, u32),
        (column, columns): (u32, u32),
        style: Option<&str>,
    ) {
        if columns == 0 {
            return;
        }
        if let Some(style) = style {
            self.ruled(open, style, (row, rows), (column, columns));
        }
        let last = column + columns - 1;
        let start = open
            .columns
            .partition_point(|part| part.first + part.count <= column);
        let end = open.columns.partition_point(|part| part.first <= last);
        if style.is_none() {
            self.steps += end.saturating_sub(start);
            if self.steps > MOST_STEPS {
                self.lost.is_cut = true;
                return;
            }
        }
        let rows = (row, row + rows - 1);
        let mut add = |first: u32, last: u32, style: &str| {
            if !self.looks.look(style).is_visible {
                return;
            }
            match open.blocks.last_mut() {
                Some(before)
                    if before.rows == rows
                        && before.columns.1 + 1 == first
                        && before.style == style =>
                {
                    before.columns.1 = last;
                }
                _ if self.blocks >= MOST_BLOCKS => self.lost.is_cut = true,
                _ => {
                    self.blocks += 1;
                    open.blocks.push(Block {
                        rows,
                        columns: (first, last),
                        style: style.to_owned(),
                    });
                }
            }
        };
        if let Some(style) = style {
            add(column, last, style);
            return;
        }
        for part in &open.columns[start..end.max(start)] {
            let end = (part.first + part.count - 1).min(last);
            if let Some(style) = &part.style {
                add(part.first.max(column), end, style);
            }
        }
    }

    /// Remembers cells whose style has rules.
    fn ruled(
        &mut self,
        open: &mut Open,
        style: &str,
        (row, rows): (u32, u32),
        (column, columns): (u32, u32),
    ) {
        if self.has_own_rules || self.looks.look(style).maps.is_empty() {
            return;
        }
        let range = RangeRef::new(
            CellRef::new(row, column),
            CellRef::new(row + rows - 1, column + columns - 1),
        );
        let ranges = open.ruled.entry(style.to_owned()).or_default();
        let above = ranges.iter_mut().rev().take(100).find(|it| {
            it.end.row + 1 == row && (it.start.col, it.end.col) == (column, range.end.col)
        });
        if let Some(above) = above {
            above.end = range.end;
        } else if open.ruled_ranges < MOST_RULED {
            open.ruled_ranges += 1;
            ranges.push(range);
        } else {
            self.lost.has_rules = true;
        }
    }

    fn merge(&mut self, open: &mut Open, cell: &El, at: (u32, u32)) -> Option<RangeRef> {
        let span = |name: &str| cell.attr_u32(name).unwrap_or(1).max(1);
        let rows = span("table:number-rows-spanned").min(MAX_ROWS - at.0);
        let columns = span("table:number-columns-spanned").min(MAX_COLS - at.1);
        if (rows, columns) == (1, 1) || open.sheet.merges.len() >= MOST_MERGED {
            return None;
        }
        let range = RangeRef::new(
            CellRef::new(at.0, at.1),
            CellRef::new(at.0 + rows - 1, at.1 + columns - 1),
        );
        open.sheet.merges.push(range);
        Some(range)
    }

    /// The notes and drawings of a cell.
    fn objects(&mut self, open: &mut Open, cell: &El, place: CellRef) {
        for child in cell.elements() {
            if child.name == "office:annotation" {
                let text = words(child, &AsSaved).text;
                let author = child
                    .child("dc:creator")
                    .or(child.child("meta:creator-initials"));
                let author = author.map(|author| author.text().trim().to_owned());
                let comment = Comment {
                    uid: Default::default(),
                    author: author.unwrap_or_default(),
                    text,
                    replies: Vec::new(),
                    other_threads: Vec::new(),
                    threaded: false,
                    resolved: false,
                    visible: false,
                    dates: Vec::new(),
                    note_box: None,
                    preserved_note_text: None,
                };
                open.sheet.comments.insert(place, comment);
            } else if child.name.starts_with("draw:") || child.name.starts_with("dr3d:") {
                open.drawings.push((child.clone(), Some(place)));
            }
        }
    }

    /// The value that goes into the workbook, and what it changes in the style.
    /// Nothing if the cell has none, or if no page shows it.
    fn value(
        &mut self,
        open: &mut Open,
        cell: &El,
        style: &str,
        place: CellRef,
    ) -> Option<(Value, Own)> {
        open.has_matrix |= cell.attr("table:number-matrix-rows-spanned").is_some();
        let mut found = words(cell, &AsSaved);
        open.texts.append(&mut found.readings);
        self.shorten(&mut found.text, &mut open.texts);
        let saved = value(cell);
        let look = self.looks.look(style);
        if look.is_not_printed {
            open.texts.push(found.text);
            if let Saved::Number(number) | Saved::Date(number) | Saved::Time(number) = saved {
                open.numbers.insert(place, number);
            }
            return None;
        }
        if let Some(target) = &found.link {
            open.link(target, place);
        }
        let code = look.style.num_fmt.as_str().to_owned();
        let number = match saved {
            Saved::Nothing | Saved::Text => {
                let is_there = found.is_there;
                let mut text = match cell.attr("office:string-value") {
                    Some(text) if found.text.trim().is_empty() => text.to_owned(),
                    _ => found.text,
                };
                self.shorten(&mut text, &mut open.texts);
                if text.is_empty() {
                    if let Some(value) = unread(cell) {
                        self.lost.cells += 1;
                        open.texts.push(value.to_owned());
                    } else {
                        self.count_missing(cell, is_there);
                    }
                    return None;
                }
                let form = if text.contains('\n') {
                    Form::Lines
                } else {
                    Form::Text
                };
                let own = Own {
                    form,
                    letters: found.style,
                    size: None,
                };
                return Some((Value::Text(text.into()), own));
            }
            Saved::Truth(is_true) => {
                let own = if is_true { "TRUE" } else { "FALSE" };
                let is_empty = found.text.trim().is_empty();
                if is_empty && found.is_there && !self.is_shown(open, cell, f64::from(is_true)) {
                    return None;
                }
                let text = if is_empty { own.into() } else { found.text };
                return shown(f64::from(is_true), text, Color::Auto, found.style);
            }
            Saved::Number(number) | Saved::Date(number) | Saved::Time(number) => number,
        };
        let value = Value::Number(number);
        let formatted = format_in(&value, &code, &self.workbook, self.workbook.region);
        let is_moment = matches!(saved, Saved::Date(_) | Saved::Time(_));
        let is_foreign = is_moment && is_before_the_calendar(number, &code);
        let own = if is_foreign {
            depaper_odf_pages::saved(cell).unwrap_or_default()
        } else {
            value_text_as(&self.workbook, &value, &code)
        };
        let color = formatted.color.and_then(|color| color.rgb());
        let color = color.map_or(Color::Auto, |[red, green, blue]| {
            Color::rgb(red, green, blue)
        });
        let Words {
            text,
            is_there,
            style: letters,
            ..
        } = found;
        let is_empty = text.trim().is_empty();
        if is_empty && is_there && !own.trim().is_empty() && !self.is_shown(open, cell, number) {
            open.numbers.insert(place, number);
            return None;
        }
        // Some programs write the number of the day as the text of a date.
        let is_bare = is_moment && text.trim().parse().is_ok_and(|bare: f64| bare == number);
        let is_plain = cell.attr("office:value-type") == Some("float");
        let text = match saved {
            _ if !is_empty && !is_bare => text,
            _ if code != "General" => own.clone(),
            // GridCraft writes 12345678901234 as 1.23457E+13, and LibreOffice does not.
            _ if is_plain && !(own.contains('E') && number.abs() >= 1.0) => own.clone(),
            // The program that wrote the file leaves the text to the reader.
            _ => depaper_odf_pages::saved(cell).unwrap_or_else(|| own.clone()),
        };
        if text.is_empty() {
            // The form of the cell hides its number. A chart shows it.
            open.numbers.insert(place, number);
            return None;
        }
        if text == own && !is_foreign {
            let own = Own {
                form: Form::Number,
                letters,
                size: None,
            };
            return Some((value, own));
        }
        open.numbers.insert(place, number);
        open.shown
            .insert(place, (number, style.to_owned(), text.clone()));
        shown(number, text, color, letters)
    }

    /// Counts a formula that has no result in the file.
    fn count_missing(&mut self, cell: &El, has_paragraph: bool) {
        let Some(formula) = cell.attr("table:formula") else {
            return;
        };
        let kind = cell.attr("office:value-type");
        match kind.or_else(|| cell.attr("table:value-type")) {
            // The result is an empty text, or an error that has no text.
            Some("string") => {}
            None if has_paragraph && missing(formula) == Missing::Maybe => self.unsure += 1,
            _ => self.lost.formulas += 1,
        }
    }

    /// The page shows the beginning of a very long text.
    fn shorten(&mut self, text: &mut String, texts: &mut Vec<String>) {
        let rest = cut(text);
        self.lost.is_cut |= rest.is_some();
        texts.extend(rest);
    }

    fn close(&mut self) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        let number = self.workbook.sheets.len();
        if number >= MOST_SHEETS {
            self.lost.cells += open.sheet.cells.len() as u64;
            return;
        }
        if !open.rules.is_empty() || !self.has_own_rules && !open.ruled.is_empty() {
            self.rules(&mut open);
        }
        let blocks = std::mem::take(&mut open.blocks);
        let parts = blocks.iter().map(|block| {
            let look = self.looks.look(&block.style);
            Part {
                rows: block.rows,
                columns: block.columns,
                look: look.empty_look,
            }
        });
        let parts: Vec<_> = parts.collect();
        if let Some(end) = edge::end(&parts, &open.values) {
            for block in &blocks {
                self.block(&mut open, block, end);
            }
        }
        drop((blocks, parts));
        let last = open.sheet.used_range().map_or(0, |used| used.end.row);
        for (first, count, info) in std::mem::take(&mut open.waiting) {
            if first <= last {
                let count = count.min(last - first + 1);
                self.set_rows(&mut open.sheet, first, count, &info);
            }
        }
        let (mut waiting, mut axes) = (Vec::new(), None);
        let mut drawer = Drawer {
            files: self.files,
            known: &mut self.pictures,
            styles: &self.looks.styles,
            lost: &mut self.lost,
            texts: &mut open.texts,
            waiting: &mut waiting,
            axes: &mut axes,
        };
        for (shape, cell) in &open.drawings {
            drawer.draw(shape, *cell, &mut open.sheet);
        }
        let used = open.sheet.used_range().map(|used| used.end);
        let used = open.numbers.keys().copied().chain(used);
        self.closed.push(Closed {
            joined: open.joined,
            used: used.fold((0, 0), |(row, column), it| {
                (row.max(it.row), column.max(it.col))
            }),
            numbers: open.numbers,
            waiting,
        });
        self.texts
            .extend(open.texts.into_iter().map(|text| (number, text)));
        self.prints.push(open.print);
        self.workbook.sheets.push(Arc::new(open.sheet));
    }

    /// Draws the cells of a block that are on a page.
    fn block(&mut self, open: &mut Open, block: &Block, (last_row, last_column): (u32, u32)) {
        let rows = block.rows.0..=block.rows.1.min(last_row);
        if rows.is_empty() || block.columns.0 > last_column {
            return;
        }
        let id = self
            .looks
            .id(&block.style, Own::default(), &mut self.workbook.styles);
        for row in rows {
            for column in block.columns.0..=block.columns.1.min(last_column) {
                if self.cells >= MOST_CELLS {
                    return;
                }
                self.cells += 1;
                open.sheet.set_style(CellRef::new(row, column), id);
            }
        }
    }

    /// Colors that depend on values. They need numbers in the place of texts.
    fn rules(&mut self, open: &mut Open) {
        for rule in &open.rules {
            let is_known = rules::read(rule, &self.looks, &mut open.sheet.cond_formats);
            self.lost.has_rules |= !is_known;
        }
        if open.rules.is_empty() {
            for (style, ranges) in &open.ruled {
                let maps = self.looks.look(style).maps.clone();
                let formats = &mut open.sheet.cond_formats;
                let is_known = rules::of_style(&maps, ranges, &self.looks, formats);
                self.lost.has_rules |= !is_known;
            }
        }
        let formats = &open.sheet.cond_formats;
        // A formula can read a number that stands in another place.
        let reads_others = formats.iter().any(|it| rules::reads_others(&it.rule));
        let in_rules = |place: &CellRef| {
            let mut ranges = formats.iter().flat_map(|format| &format.ranges);
            reads_others || ranges.any(|range| range.contains(*place))
        };
        let shown = std::mem::take(&mut open.shown);
        let mut shown: Vec<_> = shown.into_iter().filter(|it| in_rules(&it.0)).collect();
        if shown.len() > MOST_FIXED {
            shown.truncate(MOST_FIXED);
            self.lost.has_rules = true;
        }
        for (place, (number, style, text)) in shown {
            let own = Own {
                form: Form::Fixed(text),
                ..Own::default()
            };
            let id = self.looks.id(&style, own, &mut self.workbook.styles);
            open.sheet
                .set_cell(place, Cell::styled(Value::Number(number), id));
        }
    }

    /// The charts, which can read the cells of all sheets.
    fn charts(&mut self) {
        let frames = self.closed.iter().flat_map(|sheet| &sheet.waiting);
        let mut sharp = Sharp::new(frames.map(|(frame, _)| frame));
        let budget = ChartCells {
            left: std::cell::Cell::new(MOST_READ),
            reached_limit: std::cell::Cell::new(false),
        };
        let mut known = Charts::new();
        for index in 0..self.closed.len() {
            let mut axes = None;
            for (frame, cell) in std::mem::take(&mut self.closed[index].waiting) {
                let (mut texts, mut none) = (Vec::new(), Vec::new());
                let mut drawer = Drawer {
                    files: self.files,
                    known: &mut self.pictures,
                    styles: &self.looks.styles,
                    lost: &mut self.lost,
                    texts: &mut texts,
                    waiting: &mut none,
                    axes: &mut axes,
                };
                let (workbook, closed) = (&self.workbook, &self.closed);
                let sheets = |address: &str, with_hidden: bool| {
                    points(workbook, closed, address, with_hidden, &budget)
                };
                let sheet = &workbook.sheets[index];
                let picture = drawer.chart(&frame, cell, sheet, &sheets, &mut sharp, &mut known);
                if let Some(sheet) = self.workbook.sheet_mut(index) {
                    match picture {
                        Some(picture) => sheet.images.push(picture),
                        None => drawer.image(&frame, cell, sheet),
                    }
                }
                self.texts
                    .extend(texts.into_iter().map(|text| (index, text)));
            }
        }
        self.lost.chart_cell_limit = budget.reached_limit.get();
    }

    /// Nothing if the file has no table.
    pub fn finish(mut self, is_whole: bool) -> Option<Read> {
        self.close();
        self.lost.is_cut |= !is_whole;
        if self.workbook.sheets.is_empty() {
            return None;
        }
        self.charts();
        let mut look = self.workbook.styles.get(StyleId::default()).clone();
        look.num_fmt = NumFmt::new("@");
        let id = self.workbook.styles.intern(look);
        for (index, closed) in self.closed.iter().enumerate() {
            let sheet = self.workbook.sheet_mut(index)?;
            if print_range(sheet).is_none() {
                continue;
            }
            // The pages of LibreOffice go from the first cell to the last joined one,
            // and the ones of GridCraft to the last cell that is not a usual one.
            for (row, column) in [(0, 0), closed.joined] {
                let place = CellRef::new(row, column);
                if sheet.cell(place).is_none() {
                    sheet.set_style(place, id);
                }
            }
        }
        // A program that does not calculate leaves out all results.
        if self.lost.formulas > 0 {
            self.lost.formulas += self.unsure;
        }
        Some(Read {
            workbook: self.workbook,
            prints: self.prints,
            texts: self.texts,
            lost: self.lost,
        })
    }
}

/// Whether GridCraft would write another day than LibreOffice. It counts the days as Excel
/// does, where 1900 has a February 29 and nothing comes before that year.
fn is_before_the_calendar(number: f64, code: &str) -> bool {
    let has_day = || {
        let shape = NumberFormat::parse(code).date_shape(number);
        shape.is_some_and(|(has_day, _)| has_day)
    };
    number < 0.0 || number < 61.0 && has_day()
}

struct ChartCells {
    left: std::cell::Cell<usize>,
    reached_limit: std::cell::Cell<bool>,
}

impl ChartCells {
    fn take(&self, count: &mut usize) -> Option<()> {
        let left = self.left.get();
        if left == 0 || *count >= MOST_POINTS {
            self.reached_limit.set(true);
            return None;
        }
        self.left.set(left - 1);
        *count += 1;
        Some(())
    }
}

/// The rows of cells for a chart. Scanning hidden columns uses the same
/// budget as reading visible cells.
fn points(
    workbook: &Workbook,
    closed: &[Closed],
    address: &str,
    with_hidden: bool,
    budget: &ChartCells,
) -> Option<Vec<Vec<Point>>> {
    let (mut points, mut count) = (Vec::new(), 0);
    for part in parts(address, char::is_whitespace) {
        let (name, range) = address::range(part)?;
        let name = name?;
        let index = workbook.sheets.iter().position(|it| it.name == name)?;
        let (sheet, closed) = (&workbook.sheets[index], closed.get(index)?);
        let is_hidden = |line: Option<&LineInfo>| !with_hidden && line.is_some_and(|it| it.hidden);
        // Whole columns go on to the end of the sheet.
        let last_row = range.end.row.min(closed.used.0.max(range.start.row));
        let last_column = range.end.col.min(closed.used.1.max(range.start.col));
        for row in range.start.row..=last_row {
            if is_hidden(sheet.rows.get(&row)) {
                budget.take(&mut count)?;
                continue;
            }
            let mut own = Vec::new();
            for column in range.start.col..=last_column {
                budget.take(&mut count)?;
                if is_hidden(sheet.cols.get(&column)) {
                    continue;
                }
                let place = CellRef::new(row, column);
                let number = closed.numbers.get(&place).copied();
                let cell = sheet.cell(place);
                let text = match cell.map(|cell| &cell.value) {
                    Some(Value::Text(text)) => text.to_string(),
                    Some(value @ Value::Number(_)) => {
                        let style = cell.map(|cell| cell.style).unwrap_or_default();
                        let form = &workbook.styles.get(style).num_fmt;
                        value_text_as(workbook, value, form.as_str())
                    }
                    _ => String::new(),
                };
                let value = match cell.map(|cell| &cell.value) {
                    Some(Value::Number(number)) => Some(*number),
                    _ => number,
                };
                own.push(Point { value, text });
            }
            points.push(own);
        }
    }
    Some(points)
}

impl Open {
    fn reach(&mut self, row: u32, (first, last): (u32, u32)) {
        let (first, last) = (first as usize, last as usize);
        if self.values.len() <= last {
            self.values.resize(last + 1, None);
        }
        for value in &mut self.values[first..=last] {
            *value = Some(value.unwrap_or(0).max(row));
        }
    }

    /// The style that the cells of a column have without one of their own.
    fn usual(&self, column: u32) -> Option<&str> {
        let before = |it: &Columns| it.first + it.count <= column;
        let at = self.columns.partition_point(before);
        self.columns.get(at)?.style.as_deref()
    }

    fn link(&mut self, target: &str, place: CellRef) {
        let inner = target.strip_prefix('#');
        let target = match inner {
            Some(inner) => match address::range(inner) {
                Some((Some(name), range)) => {
                    format!("'{}'!{}", name.replace('\'', "''"), range.a1())
                }
                Some((None, range)) => range.a1(),
                None => return,
            },
            None => target.to_owned(),
        };
        let link = Hyperlink {
            target,
            tooltip: None,
            external: inner.is_none(),
            auto_pasted: false,
        };
        self.sheet.hyperlinks.insert(place, link);
    }
}

fn shown(number: f64, text: String, color: Color, letters: Option<String>) -> Option<(Value, Own)> {
    debug_assert!(number.is_finite(), "the reader of values takes no others");
    let own = Own {
        form: Form::Shown(color),
        letters,
        size: None,
    };
    Some((Value::Text(text.into()), own))
}

fn repeated(element: &El, name: &str) -> u32 {
    element.attr_u32(name).unwrap_or(1).max(1)
}

fn is_hidden(element: &El) -> bool {
    matches!(
        element.attr("table:visibility"),
        Some("collapse" | "filter")
    )
}

fn has_content(cell: &El) -> bool {
    cell.elements().next().is_some()
        || cell.attr("office:value-type").is_some()
        || cell.attr("table:value-type").is_some()
        || cell.attr("table:formula").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_columns_use_the_chart_budget() {
        let mut workbook = Workbook::default();
        let mut sheet = Sheet::new("One");
        sheet.cols.insert(
            0,
            LineInfo {
                hidden: true,
                ..LineInfo::default()
            },
        );
        workbook.sheets = vec![Arc::new(sheet)];
        let closed = [Closed {
            joined: (0, 0),
            used: (0, 1),
            numbers: Default::default(),
            waiting: Vec::new(),
        }];
        let budget = ChartCells {
            left: std::cell::Cell::new(1),
            reached_limit: std::cell::Cell::new(false),
        };
        assert!(points(&workbook, &closed, "One.A1:.B1", false, &budget).is_none());
        assert!(budget.reached_limit.get());
    }
}
