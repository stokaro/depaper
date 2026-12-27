//! Charts. The values stand in a table inside of the chart, and the series name
//! its cells.

mod known;
mod picture;
#[cfg(test)]
mod rules;
mod values;

use craft_odf::number::{DataStyles, Kind};
use craft_xml::El;
use deckcraft_model::Rgba;
use deckcraft_model::chart::{
    Chart, ChartType, LegendEntry, Series, Trendline, TrendlineType, axis_scale,
};
use deckcraft_model::numfmt;
use deckcraft_model::style::{ColorRef, Fill};

use self::known::Fit;
pub use self::picture::picture;
use self::values::{Empty, Numbers, Pile, Row, longest};
use crate::address::{name, parts};
use crate::paint::Paint;
use crate::styles::{Layers, Styles};
use crate::values::{color, faded, length, number, percent};

const CHART: &str = "style:chart-properties";
const GRAPHIC: &str = "style:graphic-properties";
const TEXT: &str = "style:text-properties";
/// Cells in the table of a chart, and points of all its series together.
const MOST_CELLS: usize = 200_000;
/// Cells that all series of a chart read together. Several can name the same ones.
const MOST_READ: usize = 400_000;
/// Nobody sees a color with less of it.
const LEAST_OPACITY: f64 = 0.05;
const MOST_SERIES: usize = 500;
/// Columns and parts of circles in one chart. DeckCraft needs 7 KB for each of them, and
/// nobody sees so many.
const MOST_BLOCKS: usize = 20_000;
/// The ground behind the values in LibreOffice, if the file does not name one.
const WALL: Rgba = Rgba::rgb(0xd9, 0xd9, 0xd9);
/// DeckCraft draws the grid in the same gray as the default wall.
const WALL_WITH_GRID: Rgba = Rgba::rgb(0x78, 0x78, 0x78);
/// Numbers of one series that are only in the text.
const MOST_NUMBERS: usize = 10_000;

/// A name that stands in no cell is a text of a formula: `"Goal ""2025"""`.
fn unquoted(text: &str) -> String {
    let inner = text.strip_prefix('"').and_then(|it| it.strip_suffix('"'));
    inner.map_or_else(|| text.to_owned(), |inner| inner.replace("\"\"", "\""))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub value: Option<f64>,
    pub text: String,
}

/// The rows of cells of an address on the sheets around a chart. The second part says
/// if hidden ones count. Nothing if there is no such place.
pub type Sheets<'a> = dyn Fn(&str, bool) -> Option<Vec<Vec<Cell>>> + 'a;

/// The table with the values.
struct Table {
    name: Option<String>,
    rows: Vec<Vec<Cell>>,
    is_cut: bool,
}

/// The first and the last cell of a range, as (row, column).
type Range = ((usize, usize), (usize, usize));

struct Reader<'a> {
    styles: Styles<'a>,
    formats: DataStyles,
    table: Table,
    sheets: Option<&'a Sheets<'a>>,
    /// How many cells more the series may read.
    cells_left: std::cell::Cell<usize>,
    with_hidden: bool,
    has_tenths: bool,
    /// Set if the chart names values or a picture that are not in it.
    lacks_parts: std::cell::Cell<bool>,
    /// How much of the chart DeckCraft draws.
    fit: std::cell::Cell<Fit>,
    /// Set if some numbers have no place on the page.
    lacks_numbers: std::cell::Cell<bool>,
    /// The kind of the numbers at the axis under the points.
    form: std::cell::Cell<Option<Kind>>,
    /// Set if the names under the axis are days, and the first one is not 1.
    has_days: std::cell::Cell<bool>,
}

pub struct Drawn {
    pub chart: Chart,
    /// Texts that the chart of DeckCraft has no place for, for example labels of
    /// single points.
    pub others: Vec<String>,
    /// There are more values than anybody reads.
    pub is_cut: bool,
    /// Something is not drawn: values or a picture of another file, labels with a
    /// text, bars for errors and others. What is drawn is right.
    pub is_simpler: bool,
    pub size: (f64, f64),
}

/// Nothing for a part without a chart, and for one that is not in the list of what
/// DeckCraft draws right. The picture in the file is better then. A chart on a slide has
/// no `sheets` around it.
pub fn chart(
    root: &El,
    common: Option<&El>,
    has_tenths: bool,
    sheets: Option<&Sheets<'_>>,
) -> Option<Drawn> {
    let element = root
        .child("office:body")?
        .child("office:chart")?
        .child("chart:chart")?;
    let area = element.child("chart:plot-area")?;
    let mut formats = DataStyles::default();
    for part in [common, Some(root)].into_iter().flatten() {
        for list in ["office:styles", "office:automatic-styles"] {
            if let Some(list) = part.child(list) {
                formats.add(list);
            }
        }
    }
    let mut reader = Reader {
        styles: Styles::new(common, Some(root)),
        formats,
        table: Table::read(element.child("table:table")),
        sheets,
        cells_left: MOST_READ.into(),
        with_hidden: true,
        has_tenths,
        lacks_parts: false.into(),
        fit: Fit::Right.into(),
        lacks_numbers: element.child("loext:data-table").is_some().into(),
        form: None.into(),
        has_days: false.into(),
    };
    reader.mark(known::parts(element, |part| reader.look(part)));
    let class = element.attr("chart:class")?;
    let look = reader.look(area);
    reader.with_hidden = look.get(CHART, "chart:include-hidden-cells") != Some("false");
    let (kind, _) = kind(class, class, &look)?;
    let own = reader.look(element);
    let mut chart = Chart {
        kind,
        title: text(element.child("chart:title")),
        legend: element.child("chart:legend").map(|legend| {
            match legend.attr("chart:legend-position") {
                Some("start") => "l",
                Some("top") => "t",
                Some("bottom") => "b",
                _ => "r",
            }
            .into()
        }),
        gridlines: false,
        chart_fill: reader.fill(&own, Some(Rgba::WHITE)),
        vary_colors: matches!(class, "chart:circle" | "chart:ring"),
        text_size: element
            .child("chart:legend")
            .and_then(|legend| reader.size(legend)),
        title_size: element
            .child("chart:title")
            .and_then(|title| reader.size(title)),
        text_color: Some(ColorRef::rgb(reader.ink(element, kind))),
        style: 2,
        gap_width: 1.0,
        overlap: 0.0,
        ..Chart::default()
    };
    spaces(&look, &mut chart);
    let mut series = area.children("chart:series");
    let values = series.find_map(|series| series.attr("chart:values-cell-range-address"));
    let are_across = values.is_some_and(is_row);
    for axis in area.children("chart:axis") {
        reader.axis(axis, are_across, &mut chart);
    }
    let has_grid = chart.gridlines || chart.minor_gridlines;
    chart.plot_fill = Some(reader.wall(area, kind, has_grid));
    let mut others = others(element, &chart);
    let size = {
        let side = |name: &str| element.attr(name).and_then(length).unwrap_or(0.0);
        (side("svg:width"), side("svg:height"))
    };
    let rows = reader.rows(area, &look, class, &mut others)?;
    if !others.is_empty() {
        reader.mark(Fit::Less);
    }
    let has_values = |row: &Row| row.series.values.iter().any(Option::is_some);
    // A chart without its numbers says something wrong. Its picture is better.
    if rows.is_empty() || reader.lacks_parts.get() && !rows.iter().any(has_values) {
        return None;
    }
    let numbers = numbers(&rows);
    let is_circle = rows.iter().all(|row| row.kind == ChartType::Pie);
    // The values would stand over the names of others.
    let count = rows.iter().take(if is_circle { 1 } else { MOST_SERIES });
    let count = count.map(|row| row.series.values.len()).max().unwrap_or(0);
    let has_names = !matches!(kind, ChartType::Scatter | ChartType::Bubble);
    let names = chart.categories.len();
    if has_names && names > 0 && count > 0 && names != count {
        return None;
    }
    reader.arrange(rows, size, &mut chart)?;
    if reader.lacks_numbers.get() {
        reader.mark(Fit::Less);
        others.extend(numbers);
    } else if is_circle {
        // Only the first series is on the page, as in LibreOffice.
        others.extend(numbers.into_iter().skip(1));
    }
    if reader.fit.get() == Fit::Wrong {
        return None;
    }
    if chart.categories.is_empty() {
        let longest = chart.series.iter().map(|series| series.values.len()).max();
        chart.categories = (1..=longest.unwrap_or(0))
            .map(|number| number.to_string())
            .collect();
    }
    others.extend(values::names(&mut chart, size));
    Some(Drawn {
        chart,
        others,
        is_cut: reader.table.is_cut || area.children("chart:series").nth(MOST_SERIES).is_some(),
        is_simpler: reader.lacks_parts.get() || reader.fit.get() == Fit::Less,
        size,
    })
}

/// The texts that stand in the chart and are not one of its titles.
fn others<'a>(element: &'a El, chart: &Chart) -> Vec<String> {
    let mut shown: Vec<_> = [&chart.title, &chart.axis_titles.0, &chart.axis_titles.1]
        .into_iter()
        .flatten()
        .collect();
    let mut others = Vec::new();
    // The first one that waits is the last one here.
    let inside = |element: &'a El| {
        let mut parts: Vec<_> = element.elements().collect();
        parts.reverse();
        parts
    };
    let mut waiting = inside(element);
    while let Some(part) = waiting.pop() {
        if part.name == "table:table" {
            continue;
        }
        // LibreOffice writes the label of a single point into an attribute.
        let label = part.attr("loext:custom-label-field").map(str::to_owned);
        others.extend(label.filter(|label| !label.trim().is_empty()));
        if let Some(text) = text(Some(part)) {
            match shown.iter().position(|title| **title == text) {
                Some(at) => drop(shown.remove(at)),
                None => others.push(text),
            }
        }
        waiting.extend(inside(part));
    }
    others
}

fn is_on(look: &Layers<'_>, name: &str) -> bool {
    look.get(CHART, name) == Some("true")
}

/// `chart` is the class of the whole chart, and `class` the one of a series.
fn kind(chart: &str, class: &str, look: &Layers<'_>) -> Option<(ChartType, Pile)> {
    let is_on = |name: &str| is_on(look, name);
    let mut pile = if is_on("chart:percentage") {
        Pile::Shares
    } else if is_on("chart:stacked") {
        Pile::Sums
    } else {
        Pile::No
    };
    if class == "chart:line" && chart != class && pile == Pile::Sums {
        // Lines over columns do not stand on each other.
        pile = Pile::No;
    }
    let is_lying = is_on("chart:vertical");
    let kind = match class.strip_prefix("chart:")? {
        "bar" if is_lying => ChartType::Bar,
        "bar" => ChartType::Column,
        "circle" => ChartType::Pie,
        "ring" => ChartType::Doughnut,
        // DeckCraft draws all others upright.
        _ if is_lying => return None,
        "line" => ChartType::Line,
        "area" => ChartType::Area,
        // The others here do not stand on each other.
        "stock" => ChartType::Stock,
        _ if pile != Pile::No => return None,
        // DeckCraft joins the points only in charts of bubbles, and these have
        // the size of points there.
        "scatter" if look.get(GRAPHIC, "draw:stroke") == Some("none") => ChartType::Scatter,
        "scatter" => ChartType::Bubble,
        "radar" => ChartType::Radar,
        "filled-radar" => ChartType::FilledRadar,
        // The sizes of real bubbles would be lost.
        _ => return None,
    };
    let can_stand = kind.is_bar_like() || matches!(class, "chart:line" | "chart:area");
    Some((kind, if can_stand { pile } else { Pile::No }))
}

/// The space between columns, which a file has at the chart or at an axis.
fn spaces(look: &Layers<'_>, chart: &mut Chart) {
    if let Some(gap) = look.get(CHART, "chart:gap-width").and_then(value) {
        chart.gap_width = (gap / 100.0).clamp(0.0, 5.0);
    }
    if let Some(overlap) = look.get(CHART, "chart:overlap").and_then(value) {
        chart.overlap = (overlap / 100.0).clamp(-1.0, 1.0);
    }
}

/// The names and the values of all series, for the text.
fn numbers(rows: &[Row]) -> Vec<String> {
    let rows = rows.iter().map(|row| {
        let values = row.series.values.iter().flatten().take(MOST_NUMBERS);
        let values = values.map(|value| numfmt::format("General", *value, None));
        let words = std::iter::once(row.series.name.clone()).chain(values);
        words.collect::<Vec<_>>().join(" ").trim().to_owned()
    });
    rows.collect()
}

fn text(element: Option<&El>) -> Option<String> {
    let lines: Vec<_> = element?.children("text:p").map(El::deep_text).collect();
    let text = lines.join(" ");
    (!text.trim().is_empty()).then_some(text)
}

/// Some numbers of a chart stand there as a percentage.
fn value(text: &str) -> Option<f64> {
    number(text).or_else(|| percent(text).map(|part| part * 100.0))
}

impl<'a> Reader<'a> {
    fn mark(&self, fit: Fit) {
        self.fit.set(self.fit.get().max(fit));
    }

    fn look(&self, element: &El) -> Layers<'a> {
        let mut layers = Layers::default();
        if let Some(name) = element.attr("chart:style-name") {
            layers.extend(self.styles.chain("chart", name));
        }
        layers
    }

    fn size(&self, element: &El) -> Option<f64> {
        let size = self
            .look(element)
            .get(TEXT, "fo:font-size")
            .and_then(length);
        size.map(|size| size.clamp(1.0, 400.0))
    }

    /// The style of a point can have only the opacity, for the color of its series.
    fn point_fill(&self, series: &El, point: &El) -> Option<Fill> {
        let own = self.look(point);
        let names = ["draw:fill", "draw:fill-color", "draw:opacity"];
        names.iter().find_map(|name| own.get(GRAPHIC, name))?;
        let mut look = self.look(series);
        look.extend(own.styles());
        self.fill(&look, None)
    }

    /// Circles and nets have no wall. On spreadsheets, the default gray must
    /// let the grid show through.
    fn wall(&self, area: &El, kind: ChartType, has_grid: bool) -> Fill {
        let is_round = matches!(
            kind,
            ChartType::Pie | ChartType::Doughnut | ChartType::Radar | ChartType::FilledRadar
        );
        if is_round {
            return Fill::None;
        }
        let look = area.child("chart:wall").map(|wall| self.look(wall));
        let default = if self.sheets.is_some() && has_grid {
            WALL_WITH_GRID
        } else {
            WALL
        };
        let fill = self.fill(&look.unwrap_or_default(), Some(default));
        fill.unwrap_or(Fill::None)
    }

    /// The color of the words. DeckCraft has one for all of them, and the ones at the
    /// axes are the most.
    fn ink(&self, chart: &El, kind: ChartType) -> Rgba {
        let area = chart.child("chart:plot-area");
        let mut axes = area
            .into_iter()
            .flat_map(|area| area.children("chart:axis"));
        let axis = axes.find(|axis| {
            let look = self.look(axis);
            look.get(CHART, "chart:display-label") != Some("false")
        });
        // A circle has axes in the file, but not on the page.
        let is_circle = matches!(kind, ChartType::Pie | ChartType::Doughnut);
        let words = axis
            .filter(|_| !is_circle)
            .or_else(|| chart.child("chart:legend"))
            .or_else(|| chart.child("chart:title"));
        let own = words.map(|words| self.look(words));
        let own = own.and_then(|look| look.get(TEXT, "fo:color").and_then(color));
        own.unwrap_or(Rgba::BLACK)
    }

    /// Pictures in a chart are rare, and a plain color stands for them. LibreOffice does
    /// not write the `usual` color of a ground.
    fn fill(&self, look: &Layers<'a>, usual: Option<Rgba>) -> Option<Fill> {
        let paint = Paint {
            styles: &self.styles,
            has_tenths: self.has_tenths,
        };
        let get = |name: &str| look.get(GRAPHIC, name);
        let ink = get("draw:fill-color").and_then(color);
        let is_there = |attribute: &str, element: &str| {
            let own = get(attribute).and_then(|name| self.styles.other(element, name));
            own.is_some()
        };
        // A part of a chart is solid if the file has only a color for it. A pattern that
        // the file does not have must not hide the values.
        let is_known = match get("draw:fill") {
            None => false,
            Some("solid") => ink.is_some(),
            Some("gradient") => is_there("draw:fill-gradient-name", "draw:gradient"),
            Some("hatch") => is_there("draw:fill-hatch-name", "draw:hatch"),
            Some(_) => true,
        };
        if !is_known {
            // LibreOffice writes the opacity of a series without the word "solid".
            let opacity = get("draw:opacity").and_then(percent).unwrap_or(1.0);
            if opacity < LEAST_OPACITY {
                return Some(Fill::None);
            }
            return ink.or(usual).map(|rgb| Fill::solid(faded(rgb, opacity)));
        }
        let mut picture = |_: &El| {
            self.lacks_parts.set(true);
            None
        };
        let fill = paint.fill(&get, &mut picture, (100.0, 100.0));
        match fill {
            Some(Fill::Solid { color }) if color.alpha() < LEAST_OPACITY => Some(Fill::None),
            fill => fill,
        }
    }

    fn cells(&self, address: &str) -> Vec<Vec<Cell>> {
        let left = self.cells_left.get();
        if left == 0 {
            self.mark(Fit::Wrong);
            return Vec::new();
        }
        let cells = match self.sheets {
            Some(sheets) => {
                let own = self.table.cells(address, false);
                own.or_else(|| sheets(address, self.with_hidden))
            }
            // The addresses can still have the names of the sheets that the chart
            // comes from. LibreOffice takes the same places of the table in it.
            None => self.table.cells(address, true),
        };
        if cells.is_none() {
            self.lacks_parts.set(true);
        }
        let cells = cells.unwrap_or_default();
        let count: usize = cells.iter().map(Vec::len).sum();
        self.cells_left.set(left.saturating_sub(count));
        cells
    }

    /// `are_across` says if the points of a series are in one row.
    fn axis(&self, axis: &El, are_across: bool, chart: &mut Chart) {
        let look = self.look(axis);
        let get = |name: &str| look.get(CHART, name);
        let is_second = axis
            .attr("chart:name")
            .is_some_and(|name| name.starts_with("secondary"));
        let is_hidden = get("chart:display-label") == Some("false");
        let mut styles = look.styles().rev();
        let form = styles.find_map(|style| style.attr("style:data-style-name"));
        let format = form.and_then(|name| self.formats.format_code(name));
        let form = form.and_then(|name| self.formats.kind(name));
        let title = text(axis.child("chart:title"));
        let is_value = axis.attr("chart:dimension") == Some("y")
            || matches!(chart.kind, ChartType::Scatter | ChartType::Bubble);
        let is_across = axis.attr("chart:dimension") == Some("x");
        let is_other_way = is_on(&look, "chart:reverse-direction");
        let is_logarithmic = is_on(&look, "chart:logarithmic") && (is_across || is_second);
        // DeckCraft draws only one axis like this, the first one for values. A
        // circle has axes in the file, but not on the page.
        let is_circle = matches!(chart.kind, ChartType::Pie | ChartType::Doughnut);
        if is_value && !is_circle && (is_other_way || is_logarithmic) {
            self.mark(Fit::Less);
        }
        match axis.attr("chart:dimension") {
            Some("x") if !is_second => {
                chart.axis_titles.0 = title;
                chart.cat_reversed = is_other_way;
                let range = axis.child("chart:categories");
                let range = range.and_then(|range| range.attr("table:cell-range-address"));
                self.form.set(form);
                if let Some(range) = range {
                    let cells = joined(self.cells(range), are_across);
                    let form = format.filter(|_| matches!(form, Some(Kind::Date | Kind::Time)));
                    chart.categories = self.categories(axis, cells, form.as_deref());
                }
            }
            Some("y") if is_second => {
                chart.y2_min = get("chart:minimum").and_then(number);
                chart.y2_max = get("chart:maximum").and_then(number);
                chart.y2_major = get("chart:interval-major").and_then(number);
                chart.y2_format = format;
                chart.y2_hidden = is_hidden;
            }
            Some("y") => {
                chart.axis_titles.1 = title;
                spaces(&look, chart);
                chart.y_min = get("chart:minimum").and_then(number);
                chart.y_max = get("chart:maximum").and_then(number);
                chart.y_major = get("chart:interval-major").and_then(number);
                chart.y_major = chart.y_major.filter(|step| *step > 0.0);
                chart.y_format = format;
                chart.y_hidden = is_hidden;
                if is_on(&look, "chart:logarithmic") {
                    chart.y_log_base = Some(10.0);
                }
                for grid in axis.children("chart:grid") {
                    if grid.attr("chart:class") == Some("minor") {
                        chart.minor_gridlines = true;
                    } else {
                        chart.gridlines = true;
                    }
                }
                if chart.text_size.is_none() {
                    chart.text_size = self.size(axis);
                }
            }
            _ => {}
        }
    }

    /// The names under an axis. LibreOffice writes a day into the table of a chart as
    /// the number that a table calculates with, and the axis has the form for it.
    fn categories(&self, axis: &El, cells: Vec<Cell>, form: Option<&str>) -> Vec<String> {
        let mut kinds = ["chartooo:axis-type", "chart:axis-type"].iter();
        let kind = kinds.find_map(|name| axis.attr(name));
        let has_scale = ["chartooo:date-scale", "chart:date-scale"]
            .iter()
            .any(|name| axis.child(*name).is_some());
        // Other numbers, for example years, are only names there.
        let is_found = kind == Some("auto") && has_scale && form.is_some();
        if kind == Some("date") || is_found {
            self.has_days.set(true);
            let days: Vec<_> = cells.iter().filter_map(|cell| cell.value).collect();
            let steps = days.windows(2).map(|pair| pair[1] - pair[0]);
            let (least, most) = steps.fold((f64::INFINITY, 0.0_f64), |(least, most), step| {
                (least.min(step), most.max(step))
            });
            // DeckCraft gives the same space to each day in the order of the file. The
            // months have it, with 28 to 31 days.
            if days.len() > 1 && (least <= 0.0 || most > least * 1.2) {
                self.mark(Fit::Less);
            }
        }
        let name = |cell: Cell| match (form, cell.value) {
            (Some(form), Some(value)) if number(&cell.text).is_some() => {
                numfmt::format(form, value, None)
            }
            _ => cell.text,
        };
        cells.into_iter().map(name).collect()
    }

    /// The series as the file has them. Nothing if DeckCraft does not know the kind of
    /// one. The texts without a place go to the others.
    fn rows(
        &self,
        area: &El,
        look: &Layers<'a>,
        class: &str,
        others: &mut Vec<String>,
    ) -> Option<Vec<Row>> {
        let mut shared: Vec<Vec<Option<f64>>> = Vec::new();
        let mut rows = Vec::new();
        let all = area.children("chart:series").take(MOST_SERIES);
        for (place, element) in all.enumerate() {
            let mut layers = look.clone();
            layers.join(&self.look(element));
            let cells = |address: Option<&str>| {
                let cells = address.map(|address| self.cells(address));
                cells.unwrap_or_default()
            };
            let numbers = |cells: Vec<Vec<Cell>>| -> Vec<Option<f64>> {
                cells.into_iter().flatten().map(|it| it.value).collect()
            };
            let address = element.attr("chart:values-cell-range-address");
            if address.is_none() && self.table.has_numbers_from(place + 1) {
                // LibreOffice looks for the values in the next column of the table. It
                // writes a series without an address if it is empty.
                self.mark(Fit::Wrong);
            }
            let values = cells(address);
            if !values.is_empty() && values.iter().all(Vec::is_empty) {
                // Its column is hidden, and LibreOffice leaves it out.
                continue;
            }
            let values = numbers(values);
            let name = element.attr("chart:label-cell-address").map(|label| {
                let cells = self
                    .cells(label)
                    .into_iter()
                    .flatten()
                    .map(|cell| cell.text);
                cells.collect::<Vec<_>>().join(" ").trim().to_owned()
            });
            let name = name.or_else(|| element.attr("loext:label-string").map(unquoted));
            let domains = element.children("chart:domain");
            let domains = domains.map(|it| numbers(cells(it.attr("table:cell-range-address"))));
            let domains: Vec<_> = domains.take(2).collect();
            if !domains.is_empty() {
                shared.clone_from(&domains);
            }
            // LibreOffice writes the class of a circle at each ring.
            let own_class = element.attr("chart:class");
            let own_class = own_class.filter(|_| class != "chart:ring").unwrap_or(class);
            let (kind, pile) = kind(class, own_class, &layers)?;
            let get = |name: &str| layers.get(CHART, name);
            let mut row = Row {
                kind,
                pile,
                empty: match (kind, get("chart:treat-empty-cells")) {
                    (ChartType::Area, Some("ignore")) if pile == Pile::No => Empty::Across,
                    (ChartType::Area, _) => Empty::Zero,
                    (ChartType::Column | ChartType::Bar, _) => Empty::Across,
                    (_, Some("use-zero")) => Empty::Zero,
                    (_, Some("ignore")) => Empty::Across,
                    _ => Empty::Gap,
                },
                series: Series {
                    name: name.unwrap_or_default(),
                    values,
                    fill: self.fill(&self.look(element), None),
                    line: self.line(&layers),
                    smooth: get("chart:interpolation").is_some_and(|it| it.contains("spline")),
                    marker: match get("chart:symbol-type") {
                        Some("none") | None => Some("none".into()),
                        Some(_) => None,
                    },
                    secondary_axis: element
                        .attr("chart:attached-axis")
                        .is_some_and(|axis| axis.starts_with("secondary")),
                    ..Series::default()
                },
                // The legend of a circle has its parts.
                is_unlisted: !matches!(kind, ChartType::Pie | ChartType::Doughnut)
                    && element.attr("loext:hide-legend") == Some("true"),
                ..Row::default()
            };
            if matches!(kind, ChartType::Scatter | ChartType::Bubble) {
                let xs = shared.first().cloned().unwrap_or_default();
                // Names in place of numbers, or nothing. The points have the numbers 1, 2, 3.
                let is_named = !xs.iter().any(Option::is_some);
                let count = 1..=row.series.values.len();
                row.series.x_values = if is_named {
                    count.map(|at| Some(at as f64)).collect()
                } else {
                    xs
                };
            }
            self.labels(element, &layers, &mut row);
            others.extend(self.trends(element, &layers, &mut row.series));
            let mut at = 0_usize;
            for point in element.children("chart:data-point") {
                let count = point.attr("chart:repeated").and_then(|it| it.parse().ok());
                let count: usize = count.unwrap_or(1);
                if let Some(fill) = self.point_fill(element, point) {
                    let last = at.saturating_add(count).min(row.series.values.len());
                    let fills = (at..last).map(|at| (at, fill.clone()));
                    row.series.point_fills.extend(fills);
                }
                at = at.saturating_add(count);
            }
            rows.push(row);
        }
        Some(rows)
    }

    /// Puts the series into the chart, in the form that DeckCraft draws right. Nothing
    /// if there is none.
    fn arrange(&self, mut rows: Vec<Row>, size: (f64, f64), chart: &mut Chart) -> Option<()> {
        self.mark(known::together(&rows));
        let is_stock = chart.kind == ChartType::Stock;
        let values = || rows.iter().flat_map(|row| &row.series.values);
        let is_block = |row: &&Row| {
            row.kind.is_bar_like() || matches!(row.kind, ChartType::Pie | ChartType::Doughnut)
        };
        let blocks = rows.iter().filter(is_block);
        if blocks.map(|row| row.series.values.len()).sum::<usize>() > MOST_BLOCKS {
            return None;
        }
        match rows.first()?.kind {
            ChartType::Stock => {
                // Low, high and close, or open and these. Another one is the volume.
                // DeckCraft wants the high ones before the low ones.
                if !matches!(rows.len(), 3 | 4) {
                    return None;
                }
                // DeckCraft leaves out the closing value of a day without an opening one, and
                // it turns the names of an axis without the prices.
                let has_values = |row: &&Row| row.series.values.iter().any(Option::is_some);
                // Without any closing value, it shows the low and the high ones.
                let known = rows.iter().filter(has_values).count();
                let is_known = known == rows.len() || rows.len() == 3 && !has_values(&&rows[2]);
                let mut days = (0..longest(&rows)).map(|at| {
                    let value = |row: &Row| row.series.values.get(at).copied().flatten();
                    rows.iter().filter(|row| value(row).is_some()).count()
                });
                if chart.cat_reversed || !is_known || days.any(|count| count != 0 && count != known)
                {
                    return None;
                }
                chart.up_down_bars = rows.len() > 3;
                let low = rows.len() - 3;
                rows.swap(low, low + 1);
            }
            // Only the first one is drawn. For a circle, LibreOffice does the same.
            ChartType::Doughnut if rows.len() > 1 => return None,
            // A part of a circle cannot be less than nothing.
            ChartType::Pie | ChartType::Doughnut => {
                if values().flatten().any(|value| *value < 0.0) {
                    return None;
                }
                rows.truncate(1);
            }
            // DeckCraft draws a line to the middle.
            ChartType::Radar | ChartType::FilledRadar => {
                let is_open = |row: &Row| row.empty != Empty::Zero;
                if rows.iter().any(is_open) && values().any(Option::is_none) {
                    return None;
                }
            }
            ChartType::Scatter | ChartType::Bubble => self.points(&rows),
            _ => {}
        }
        for row in &mut rows {
            // DeckCraft would draw it at the height of the values alone.
            if row.pile != Pile::No && !row.series.trendlines.is_empty() {
                row.series.trendlines.clear();
                self.mark(Fit::Less);
            }
        }
        values::colors(&mut rows);
        if values::opacity(&mut rows, values::ground(chart)) {
            self.mark(Fit::Less);
        }
        values::zeros(&mut rows);
        let words = values::words(chart, &rows);
        values::shares(chart, &mut rows);
        let places = values::pile(chart, &mut rows);
        let mut numbers = Vec::new();
        if words.iter().flatten().any(|word| !word.is_empty()) {
            let is_even = chart.y_log_base.is_none();
            let own = is_even.then(|| values::numbers(chart, &rows, &words, &places, size));
            match own.flatten() {
                Some(own) => numbers = own,
                None => self.lacks_numbers.set(true),
            }
        }
        values::sort(&mut rows);
        rows.extend(numbers);
        let trends = |rows: &[Row]| -> usize {
            let trends = rows.iter().map(|row| row.series.trendlines.len());
            trends.sum()
        };
        let before = trends(&rows);
        let rows = values::gaps(rows)?;
        if trends(&rows) != before {
            self.mark(Fit::Less);
        }
        let (mut rows, has_wrong_line) = values::without_lines(rows);
        if has_wrong_line {
            self.mark(Fit::Less);
        }
        if chart.y_log_base.is_some() {
            values::over_zero(&mut rows);
        }
        values::limits(chart, &rows);
        for row in &mut rows {
            if row.kind == ChartType::Line && row.series.marker.is_none() {
                row.kind = ChartType::LineMarkers;
            }
        }
        let first = rows.first()?.kind;
        // DeckCraft has a second axis only for charts of several kinds.
        let has_second = rows.iter().any(|row| row.series.secondary_axis);
        let is_mixed = rows.iter().any(|row| row.kind != first);
        let is_combo = is_mixed || has_second && first != ChartType::Bar;
        chart.kind = match first {
            _ if is_stock => ChartType::Stock,
            _ if is_combo => ChartType::Combo,
            _ => first,
        };
        let extra = rows.iter().enumerate();
        let extra = extra.filter(|(_, row)| row.is_extra || row.is_unlisted);
        chart.legend_entries = extra
            .filter_map(|(at, _)| {
                Some(LegendEntry {
                    idx: u32::try_from(at).ok()?,
                    // Too small for the page, and DeckCraft leaves no space for it.
                    size: Some(0.001),
                    bold: None,
                    color: None,
                })
            })
            .collect();
        let series = rows.into_iter().map(|row| Series {
            kind: is_combo.then_some(row.kind),
            // One line in the legend for each part of a circle.
            fill: row
                .series
                .fill
                .filter(|_| !matches!(row.kind, ChartType::Pie | ChartType::Doughnut)),
            ..row.series
        });
        chart.series = series.collect();
        if chart.y_log_base.is_some() {
            self.logarithmic(chart);
        }
        Some(())
    }

    /// DeckCraft writes the numbers under points with one digit behind the point, and
    /// begins at zero.
    fn points(&self, rows: &[Row]) {
        let xs = rows.iter().flat_map(|row| row.series.x_values.iter());
        let ends = (f64::INFINITY, f64::NEG_INFINITY);
        let (low, high) = xs
            .flatten()
            .fold(ends, |(low, high), x| (low.min(*x), high.max(*x)));
        let mut steps = (2..=12).map(|most| {
            let (_, _, step) = axis_scale(low.min(0.0), high, None, None, None, most, false);
            step * 10.0
        });
        let has_digits = steps.any(|step| (step - step.round()).abs() > 1e-6);
        // Years, for example: all points would be one above the other.
        let is_far = high > low && high - low < high * 0.1;
        let has_form = !matches!(self.form.get(), None | Some(Kind::Number));
        if has_digits || is_far || has_form {
            self.mark(Fit::Wrong);
        }
    }

    /// The numbers at the points of a series. Only those that DeckCraft can write
    /// as the file wants them.
    fn labels(&self, element: &El, look: &Layers<'a>, row: &mut Row) {
        let label = |look: &Layers<'a>| {
            let label = look.get(CHART, "chart:data-label-number");
            label.map(str::to_owned)
        };
        let own = label(look).unwrap_or_else(|| "none".into());
        let is_circle = matches!(row.kind, ChartType::Pie | ChartType::Doughnut);
        let is_column = row.kind.is_bar_like();
        let is_line = matches!(
            row.kind,
            ChartType::Line | ChartType::Radar | ChartType::FilledRadar
        );
        // These get their numbers later, when the place of each part is known.
        let is_part = (is_column || is_line) && row.pile != Pile::No;
        let is_written = match own.as_str() {
            "none" => false,
            "percentage" => is_circle || is_part,
            _ => is_circle || is_column || is_line,
        };
        let form = |name: &str| {
            let mut styles = look.styles().rev();
            let name = styles.find_map(|style| style.attr(name))?;
            self.formats.format_code(name)
        };
        let series = &mut row.series;
        series.data_labels = Some(is_written && !is_part);
        series.number_format = if own == "percentage" {
            let form = form("style:percentage-data-style-name");
            form.filter(|form| is_share(form)).or(Some("0%".into()))
        } else {
            form("style:data-style-name")
        };
        if own == "percentage" && is_circle {
            let parts = series.values.iter().flatten();
            let sum: f64 = parts.filter(|part| **part > 0.0).sum();
            for value in series.values.iter_mut().flatten() {
                *value /= if sum > 0.0 { sum } else { 1.0 };
            }
        }
        row.numbers = match own.as_str() {
            _ if !is_written || !is_part => None,
            "percentage" => Some(Numbers::Shares),
            _ => Some(Numbers::Values),
        };
        let has_text = ["chart:data-label-text", "chart:data-label-series"];
        let has_text =
            has_text.iter().any(|name| is_on(look, name)) || is_on(look, "loext:data-label-series");
        let mut points = element.children("chart:data-point");
        let has_others =
            points.any(|point| label(&self.look(point)).is_some_and(|label| label != own));
        if own != "none" && !is_written || has_others {
            self.lacks_numbers.set(true);
        }
        if has_text || own == "value-and-percentage" {
            self.mark(Fit::Less);
        }
    }

    /// The lines that show where the values of a series go. Gives the names that
    /// have no place in the chart.
    fn trends(&self, element: &El, look: &Layers<'a>, series: &mut Series) -> Vec<String> {
        // DeckCraft draws the first eight of a series.
        const MOST: usize = 8;
        let mut curves: Vec<_> = element
            .children("chart:regression-curve")
            .map(|curve| (self.look(curve), curve.child("chart:equation")))
            .collect();
        let is_own = !curves.is_empty();
        if !is_own {
            // Before version 1.2 it was a property of the series.
            curves.push((look.clone(), None));
        }
        if curves.len() > MOST {
            self.mark(Fit::Less);
        }
        curves.truncate(MOST);
        let xs: Vec<_> = (1..=series.values.len())
            .map(|at| match series.x_values.get(at - 1) {
                Some(x) => x.unwrap_or(f64::NAN),
                None => at as f64,
            })
            .collect();
        let ys: Vec<_> = series
            .values
            .iter()
            .map(|y| y.unwrap_or(f64::NAN))
            .collect();
        let points = xs.iter().zip(&ys);
        let points = points.filter(|(x, y)| (*x + *y).is_finite()).count();
        let mut names = Vec::new();
        for (look, equation) in curves {
            let get = |name: &str| {
                let own = look.get(CHART, &format!("chart:regression-{name}"));
                own.or_else(|| look.get(CHART, &format!("loext:regression-{name}")))
            };
            let count = |name: &str| get(name).and_then(|count| count.parse::<u32>().ok());
            let is_usual = matches!(get("moving-type"), None | Some("prior"));
            let kind = match get("type") {
                Some("none") => continue,
                // LibreOffice writes the line of the mean value like this.
                None if is_own => None,
                None => continue,
                Some("linear") => Some(TrendlineType::Linear),
                Some("logarithmic") => Some(TrendlineType::Log),
                Some("exponential") => Some(TrendlineType::Exp),
                Some("power") => Some(TrendlineType::Power),
                Some("polynomial") => Some(TrendlineType::Poly),
                Some("moving-average") if is_usual => Some(TrendlineType::MovingAvg),
                Some(_) => None,
            };
            names.extend(get("name").map(str::to_owned));
            let shows = |name: &str| equation.is_some_and(|it| it.attr(name) == Some("true"));
            // Through all points, there is no higher one.
            let highest = u32::try_from(points).map_or(u32::MAX, |points| points.saturating_sub(1));
            let mut trend = Trendline {
                kind: kind.unwrap_or_default(),
                name: None,
                order: count("max-degree").map(|order| order.min(highest)),
                period: count("period"),
                forward: get("extrapolate-forward").and_then(number),
                backward: get("extrapolate-backward").and_then(number),
                intercept: get("intercept-value")
                    .and_then(number)
                    .filter(|_| get("force-intercept") == Some("true")),
                disp_eq: shows("chart:display-equation"),
                disp_r_sqr: shows("chart:display-r-square"),
            };
            // LibreOffice calculates with the number of a day, and DeckCraft with 1, 2, 3.
            // These lines have the same way in both, but not the same equation.
            let is_same = trend.intercept.is_none()
                && [trend.forward, trend.backward]
                    .iter()
                    .all(|it| it.unwrap_or(0.0) == 0.0)
                && !matches!(trend.kind, TrendlineType::Log | TrendlineType::Power);
            let has_days = self.has_days.get();
            if has_days && (trend.disp_eq || trend.disp_r_sqr) {
                (trend.disp_eq, trend.disp_r_sqr) = (false, false);
                self.mark(Fit::Less);
            }
            // DeckCraft has limits of its own, and says nothing about them.
            let is_drawn = kind.is_some()
                && (is_same || !has_days)
                && trend.order.is_none_or(|order| (2..=6).contains(&order))
                && trend
                    .period
                    .is_none_or(|period| (2..=255).contains(&period))
                && [trend.forward, trend.backward]
                    .iter()
                    .flatten()
                    .all(|it| *it <= 24.0)
                && trend.fit(&xs, &ys).is_some();
            if is_drawn {
                series.trendlines.push(trend);
            } else {
                self.mark(Fit::Less);
            }
        }
        names
    }

    /// A column begins at the lower end of the axis, so one with this value has no
    /// height, and nobody would see it.
    fn logarithmic(&self, chart: &mut Chart) {
        let has_columns = chart
            .series
            .iter()
            .any(|it| chart.series_kind(it).is_bar_like());
        let values = chart.series.iter().flat_map(|series| &series.values);
        let values = values.flatten().filter(|value| **value > 0.0);
        let Some(least) = values.copied().min_by(f64::total_cmp) else {
            return;
        };
        let power = least.log10();
        if has_columns && chart.y_min.is_none() && (power - power.round()).abs() < 1e-9 {
            chart.y_min = Some(10_f64.powf(power.round() - 1.0));
        }
    }

    fn line(&self, look: &Layers<'a>) -> Option<deckcraft_model::Line> {
        let get = |name: &str| look.get(GRAPHIC, name);
        if get("draw:stroke") == Some("none") {
            return Some(deckcraft_model::Line::none());
        }
        let ink = get("svg:stroke-color").and_then(color)?;
        let width = get("svg:stroke-width")
            .and_then(length)
            .unwrap_or(0.0)
            .max(1.0);
        let opacity = get("svg:stroke-opacity").and_then(|it| percent(it).or_else(|| number(it)));
        let ink = values::seen(&faded(ink, opacity.unwrap_or(1.0)));
        Some(deckcraft_model::Line::solid(ColorRef::rgb(ink), width))
    }
}

/// Whether a form of numbers is one for percentages.
/// Whether an address has several cells in one row, and no other row.
fn is_row(address: &str) -> bool {
    let mut ranges = parts(address, char::is_whitespace).map(range);
    ranges.all(|range| {
        range.is_some_and(|((top, left), (bottom, right))| top == bottom && left < right)
    })
}

/// One name for each point. The names can have several levels, for example a year and
/// its quarters, and an outer one is there only where it begins.
fn joined(cells: Vec<Vec<Cell>>, are_across: bool) -> Vec<Cell> {
    let across = cells.iter().map(Vec::len).max().unwrap_or(0);
    if across < 2 || cells.len() < 2 {
        return cells.into_iter().flatten().collect();
    }
    let (points, levels) = match are_across {
        true => (across, cells.len()),
        false => (cells.len(), across),
    };
    let text = |point: usize, level: usize| {
        let (row, column) = match are_across {
            true => (level, point),
            false => (point, level),
        };
        let cell = cells[row].get(column);
        cell.map_or("", |cell| cell.text.trim())
    };
    let mut last = vec![""; levels];
    let names = (0..points).map(|point| {
        for level in 0..levels {
            let own = text(point, level);
            if !own.is_empty() {
                last[level] = own;
                // What was under the one before has ended.
                last[level + 1..].fill("");
            } else if level + 1 == levels {
                last[level] = "";
            }
        }
        let parts: Vec<_> = last.iter().copied().filter(|it| !it.is_empty()).collect();
        Cell {
            value: None,
            text: parts.join(" "),
        }
    });
    names.collect()
}

fn is_share(form: &str) -> bool {
    form.contains('%')
}

impl Table {
    fn read(table: Option<&El>) -> Self {
        let mut read = Self {
            name: table
                .and_then(|table| table.attr("table:name"))
                .map(str::to_owned),
            rows: Vec::new(),
            is_cut: false,
        };
        let mut count = 0;
        let rows = table.into_iter().flat_map(El::descendants);
        for row in rows.filter(|element| element.name == "table:table-row") {
            let mut cells = Vec::new();
            for cell in row.elements() {
                if !matches!(
                    cell.name.as_str(),
                    "table:table-cell" | "table:covered-table-cell"
                ) {
                    continue;
                }
                let value = cell
                    .attr("office:value")
                    .and_then(|value| value.parse().ok());
                let lines: Vec<_> = cell.children("text:p").map(El::deep_text).collect();
                let own = Cell {
                    value: value.filter(|value: &f64| value.is_finite()),
                    text: lines.join(" "),
                };
                let times = cell.attr("table:number-columns-repeated");
                let times = times
                    .and_then(|times| times.parse().ok())
                    .unwrap_or(1_usize);
                let space = MOST_CELLS.saturating_sub(count);
                read.is_cut |= times > space;
                count += times.min(space);
                cells.extend(std::iter::repeat_n(own, times.min(space)));
            }
            let times = row.attr("table:number-rows-repeated");
            let times = times
                .and_then(|times| times.parse().ok())
                .unwrap_or(1_usize)
                .max(1);
            let space = 1 + MOST_CELLS.saturating_sub(count) / cells.len().max(1);
            // An empty row at the end can be repeated up to the end of a sheet.
            read.is_cut |= times > space && !cells.is_empty();
            count += (times.min(space) - 1) * cells.len();
            read.rows
                .extend(std::iter::repeat_n(cells, times.min(space)));
        }
        read
    }

    /// Whether this column, or one after it, has a number.
    fn has_numbers_from(&self, column: usize) -> bool {
        let cells = self.rows.iter().filter_map(|row| row.get(column..));
        cells.flatten().any(|cell| cell.value.is_some())
    }

    /// The cells of some ranges, for example `local-table.$B$2:.$B$5`. Nothing if
    /// one of them is not in this table.
    fn cells(&self, address: &str, with_other_names: bool) -> Option<Vec<Vec<Cell>>> {
        let (mut cells, mut count) = (Vec::new(), 0);
        for address in parts(address, char::is_whitespace) {
            let ((top, left), (bottom, right)) = range(address)?;
            let first = parts(address, |letter| letter == ':').next();
            let (table, _) = first
                .unwrap_or_default()
                .rsplit_once('.')
                .unwrap_or_default();
            let table = name(table);
            let is_other = !with_other_names
                && !table.is_empty()
                && self.name.as_deref().is_some_and(|own| own != table);
            let rows = self.rows.iter().take(bottom + 1).skip(top);
            if is_other || rows.clone().all(|row| row.len() <= left) {
                return None;
            }
            for row in rows {
                let last = right.min(left + MOST_CELLS);
                let mut own = Vec::new();
                for column in left..=last {
                    if count >= MOST_CELLS || column > row.len() && column > left {
                        break;
                    }
                    own.push(row.get(column).cloned().unwrap_or_default());
                    count += 1;
                }
                cells.push(own);
            }
        }
        Some(cells)
    }
}

fn range(text: &str) -> Option<Range> {
    let mut ends = parts(text, |letter| letter == ':');
    let start = ends.next()?;
    let ((top, left), (bottom, right)) = (cell(start)?, cell(ends.next().unwrap_or(start))?);
    let across = (left.min(right), left.max(right));
    let down = (top.min(bottom), top.max(bottom));
    Some(((down.0, across.0), (down.1, across.1)))
}

/// `local-table.$B$2` is (1, 1).
fn cell(text: &str) -> Option<(usize, usize)> {
    let place = text.rsplit('.').next()?.replace('$', "");
    let digits = place.find(|letter: char| letter.is_ascii_digit())?;
    let (column, row) = place.split_at(digits);
    let row: usize = row.parse().ok()?;
    let mut number = 0_usize;
    for letter in column.bytes() {
        let letter = letter.to_ascii_uppercase();
        if !letter.is_ascii_uppercase() || number > 100_000 {
            return None;
        }
        number = number * 26 + usize::from(letter - b'A') + 1;
    }
    Some((row.checked_sub(1)?, number.checked_sub(1)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(class: &str, plot: &str, series: &str) -> Chart {
        draw(class, plot, series).chart
    }

    fn draw(class: &str, plot: &str, series: &str) -> Drawn {
        part(class, plot, "", series).unwrap()
    }

    /// `look` is for the axis with the values and for the labels.
    fn part(class: &str, plot: &str, look: &str, series: &str) -> Option<Drawn> {
        let text = format!(
            r##"<d><office:automatic-styles>
              <style:style style:name="p" style:family="chart">
                <style:chart-properties {plot}/></style:style>
              <style:style style:name="s" style:family="chart">
                <style:graphic-properties draw:fill="solid" draw:fill-color="#ff0000"/>
              </style:style><style:style style:name="y" style:family="chart">
                <style:chart-properties {look}/></style:style></office:automatic-styles>
              <office:body><office:chart><chart:chart chart:class="chart:{class}">
              <chart:title><text:p>Rain</text:p></chart:title>
              <chart:plot-area chart:style-name="p">
                <chart:axis chart:dimension="x"><chart:categories
                  table:cell-range-address="local-table.$A$2:.$A$3"/></chart:axis>
                <chart:axis chart:dimension="y" chart:style-name="y"><chart:grid chart:class="major"/></chart:axis>
                {series}</chart:plot-area>
              <table:table table:name="local-table"><table:table-header-rows><table:table-row>
                <table:table-cell/><table:table-cell><text:p>North</text:p></table:table-cell>
                <table:table-cell><text:p>South</text:p></table:table-cell>
              </table:table-row></table:table-header-rows><table:table-rows><table:table-row>
                <table:table-cell><text:p>May</text:p></table:table-cell>
                <table:table-cell office:value="4.5"/><table:table-cell office:value="7"/>
              </table:table-row><table:table-row>
                <table:table-cell><text:p>June</text:p></table:table-cell>
                <table:table-cell office:value="NaN"/><table:table-cell office:value="1"/>
              </table:table-row></table:table-rows></table:table>
              </chart:chart></office:chart></office:body></d>"##
        );
        let root = crate::xml::parse(text.as_bytes()).unwrap();
        chart(&root, None, false, None)
    }

    const BOTH: &str = r#"
        <chart:series chart:style-name="s" chart:label-cell-address="local-table.$B$1"
            chart:values-cell-range-address="local-table.$B$2:.$B$3"/>
        <chart:series chart:label-cell-address="local-table.$C$1"
            chart:values-cell-range-address="local-table.$C$2:.$C$3"/>"#;

    #[test]
    fn the_series_have_the_values_of_the_table() {
        let chart = read("bar", r#"chart:vertical="true" chart:stacked="true""#, BOTH);
        assert_eq!(chart.kind, ChartType::Bar);
        assert_eq!(chart.title.as_deref(), Some("Rain"));
        assert_eq!(chart.categories, ["May", "June"]);
        assert!(chart.gridlines);
        let names: Vec<_> = chart
            .series
            .iter()
            .map(|series| series.name.as_str())
            .collect();
        // Each part ends at the sum, and the lower ones are drawn over the higher ones.
        assert_eq!(names, ["South", "North"]);
        assert_eq!(chart.series[0].values, [Some(11.5), Some(1.0)]);
        assert_eq!(chart.series[1].values, [Some(4.5), None]);
        assert_eq!((chart.overlap, chart.gap_width), (1.0, 1.0));
    }

    #[test]
    fn a_line_over_columns_is_a_chart_of_two_types() {
        let series = BOTH.replacen(
            "<chart:series",
            r#"<chart:series chart:class="chart:line""#,
            1,
        );
        let chart = read("bar", "", &series);
        assert_eq!(chart.kind, ChartType::Combo);
        // A line with one point would be nothing without a symbol.
        assert_eq!(chart.series[0].kind, Some(ChartType::LineMarkers));
        assert_eq!(chart.series[1].kind, Some(ChartType::Column));
    }

    fn values(chart: &Chart) -> Vec<Vec<f64>> {
        let series = chart.series.iter();
        let round = |value: &Option<f64>| (value.unwrap() * 1e4).round() / 1e4;
        series
            .map(|series| series.values.iter().map(round).collect())
            .collect()
    }

    #[test]
    fn lines_and_areas_of_shares_end_at_a_hundred_percent() {
        let plot = r#"chart:percentage="true" chart:stacked="true""#;
        let lines = read("line", plot, &BOTH.replace("$B$3", "$B$2"));
        assert_eq!(values(&lines), [vec![0.3913], vec![1.0, 1.0]]);
        assert_eq!((lines.y_min, lines.y_max), (Some(0.0), Some(1.0)));
        assert_eq!(lines.y_format.as_deref(), Some("0%"));
        // The area that is on top of the others is drawn first.
        let areas = read("area", plot, BOTH);
        assert_eq!(areas.kind, ChartType::Area);
        assert_eq!(values(&areas), [[1.0, 1.0], [0.3913, 0.0]]);
        assert_eq!(areas.series[1].name, "North");
    }

    #[test]
    fn a_circle_with_percentages_shows_no_other_numbers() {
        let series = r#"<chart:series chart:style-name="y"
            chart:values-cell-range-address="local-table.$C$2:.$C$3"/>"#;
        let shown = |kind: &str| {
            let look = format!(r#"chart:data-label-number="{kind}""#);
            let drawn = part("circle", "", &look, series).unwrap();
            let labels = drawn.chart.series[0].data_labels == Some(true);
            (labels, values(&drawn.chart).remove(0), drawn.is_simpler)
        };
        assert_eq!(shown("value"), (true, vec![7.0, 1.0], false));
        assert_eq!(shown("percentage"), (true, vec![0.875, 0.125], false));
        assert_eq!(
            shown("value-and-percentage"),
            (true, vec![7.0, 1.0], true),
            "only the values are on the page"
        );
    }

    #[test]
    fn a_chart_that_would_say_something_else_is_not_drawn() {
        assert!(part("ring", "", "", BOTH).is_none(), "only one ring");
        assert!(part("bubble", "", "", BOTH).is_none(), "one size for all");
        let mixed = BOTH.replacen(
            "<chart:series",
            r#"<chart:series chart:class="chart:line""#,
            1,
        );
        assert!(part("bar", r#"chart:percentage="true""#, "", &mixed).is_none());
    }

    #[test]
    fn a_column_on_a_logarithmic_axis_has_a_height() {
        let axis = r#"chart:logarithmic="true""#;
        let chart = part("bar", "", axis, BOTH).unwrap().chart;
        assert_eq!(chart.y_log_base, Some(10.0));
        assert_eq!(chart.y_min, Some(0.1), "the least value is 1");
        let chart = part("line", "", axis, BOTH).unwrap().chart;
        assert_eq!(chart.y_min, None);
    }

    #[test]
    fn a_trend_line_is_drawn() {
        let curve = |look: &str, plot: &str| {
            let series = r#"<chart:series chart:values-cell-range-address="local-table.$C$2:.$C$3">
                <chart:regression-curve chart:style-name="y"><chart:equation
                  chart:display-equation="true"/></chart:regression-curve></chart:series>"#;
            part("bar", plot, look, series).unwrap()
        };
        let mut drawn = curve(
            r#"chart:regression-type="linear" loext:regression-extrapolate-forward="2""#,
            "",
        );
        let trend = drawn.chart.series[0].trendlines.remove(0);
        assert_eq!(
            (trend.kind, trend.forward),
            (TrendlineType::Linear, Some(2.0))
        );
        assert!(trend.disp_eq && !trend.disp_r_sqr && !drawn.is_simpler);
        let stacked = curve(
            r#"chart:regression-type="linear""#,
            r#"chart:stacked="true""#,
        );
        assert!(stacked.is_simpler && stacked.chart.series[0].trendlines.is_empty());
        for other in [
            r#"chart:regression-type="other""#,
            r#"chart:regression-type="polynomial" chart:regression-max-degree="9""#,
            r#"chart:regression-type="moving-average" loext:regression-moving-type="central""#,
            r#"chart:regression-type="linear" loext:regression-extrapolate-forward="1e9""#,
        ] {
            let drawn = curve(other, "");
            assert!(drawn.is_simpler, "{other}");
            assert!(drawn.chart.series[0].trendlines.is_empty(), "{other}");
        }
        let named = curve(
            r#"chart:regression-type="linear" loext:regression-name="Growth""#,
            "",
        );
        assert_eq!(named.others, ["Growth"]);
    }

    #[test]
    fn a_text_without_a_place_in_the_chart_is_kept() {
        assert_eq!(draw("bar", "", BOTH).others, [""; 0]);
        let point = r#"><chart:data-point loext:custom-label-field="Mine"><chart:data-label><text:p>Best <text:span>year</text:span></text:p>
            </chart:data-label></chart:data-point></chart:series>"#;
        let second = r#"<chart:axis chart:dimension="y" chart:name="secondary-y">
            <chart:title><text:p>Sum</text:p></chart:title></chart:axis>"#;
        let first = second
            .replace("secondary", "primary")
            .replace("Sum", "Rain");
        let series = first + second + &BOTH.replacen("/>", point, 1);
        let drawn = draw("bar", "", &series);
        assert_eq!(drawn.chart.axis_titles.1.as_deref(), Some("Rain"));
        assert_eq!(drawn.others, ["Sum", "Mine", "Best year"]);
    }

    #[test]
    fn a_cell_has_a_row_and_a_column() {
        assert_eq!(range("local-table.$B$2:.$AA$5"), Some(((1, 1), (4, 26))));
        assert_eq!(range("$'My sheet.1'.C1"), Some(((0, 2), (0, 2))));
        for wrong in [
            "",
            "B",
            "2",
            "B0",
            "$ZZZZZZZZZZZZZZ$1",
            "B99999999999999999999999",
        ] {
            assert_eq!(range(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_table_does_not_become_endless() {
        let table = |cell: &str, row: &str| {
            let text = format!(
                r#"<t><table:table-row table:number-rows-repeated="{row}">
                <table:table-cell table:number-columns-repeated="{cell}" office:value="1"/>
                </table:table-row></t>"#
            );
            Table::read(crate::xml::parse(text.as_bytes()).as_ref())
        };
        assert!(!table("2", "2").is_cut);
        let large = table("1000000", "1000000");
        assert!(large.is_cut);
        let cells: usize = large.rows.iter().map(Vec::len).sum();
        assert!(cells <= 2 * MOST_CELLS, "{cells}");
        assert!(large.cells("A1:ZZZ9999999", false).unwrap().len() <= MOST_CELLS);
    }
}
