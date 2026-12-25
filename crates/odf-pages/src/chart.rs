//! Charts. The values stand in a table inside of the chart, and the series name
//! its cells.

use craft_odf::number::DataStyles;
use craft_xml::El;
use deckcraft_model::Rgba;
use deckcraft_model::chart::{Chart, ChartType, Series};
use deckcraft_model::style::{ColorRef, Fill};

use crate::paint::Paint;
use crate::styles::{Layers, Styles};
use crate::values::{color, length, number, percent};

const CHART: &str = "style:chart-properties";
const GRAPHIC: &str = "style:graphic-properties";
const TEXT: &str = "style:text-properties";
/// Cells in the table of a chart, and points of all its series together.
const MOST_CELLS: usize = 200_000;
const MOST_SERIES: usize = 500;

#[derive(Clone, Default)]
struct Cell {
    value: Option<f64>,
    text: String,
}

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
    has_tenths: bool,
    /// Set if the chart names values or a picture that are not in it.
    lacks_parts: std::cell::Cell<bool>,
}

pub struct Drawn {
    pub chart: Chart,
    /// Texts that the chart of DeckCraft has no place for, for example labels of
    /// single points.
    pub others: Vec<String>,
    /// There are more values than anybody reads.
    pub is_cut: bool,
    /// Some values stand in another file, or a picture does.
    pub lacks_parts: bool,
    pub size: (f64, f64),
}

/// Nothing for a part without a chart, or for one of a type that DeckCraft does
/// not draw.
pub fn chart(root: &El, common: Option<&El>, has_tenths: bool) -> Option<Drawn> {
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
    let reader = Reader {
        styles: Styles::new(common, Some(root)),
        formats,
        table: Table::read(element.child("table:table")),
        has_tenths,
        lacks_parts: false.into(),
    };
    let class = element.attr("chart:class")?;
    let look = reader.look(area);
    let kind = kind(class, &look)?;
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
        chart_fill: Some(reader.fill(&own).unwrap_or(Fill::None)),
        plot_fill: area
            .child("chart:wall")
            .and_then(|wall| reader.fill(&reader.look(wall))),
        vary_colors: matches!(class, "chart:circle" | "chart:ring"),
        text_size: element
            .child("chart:legend")
            .and_then(|legend| reader.size(legend)),
        title_size: element
            .child("chart:title")
            .and_then(|title| reader.size(title)),
        text_color: Some(ColorRef::rgb(Rgba::BLACK)),
        style: 2,
        ..Chart::default()
    };
    if let Some(gap) = look.get(CHART, "chart:gap-width").and_then(value) {
        chart.gap_width = (gap / 100.0).clamp(0.0, 5.0);
    }
    if let Some(overlap) = look.get(CHART, "chart:overlap").and_then(value) {
        chart.overlap = (overlap / 100.0).clamp(-1.0, 1.0);
    }
    for axis in area.children("chart:axis") {
        reader.axis(axis, &mut chart);
    }
    let mut others = others(element, &chart);
    others.extend(reader.series(area, &look, class, &mut chart));
    let has_values = |series: &Series| series.values.iter().any(Option::is_some);
    let is_empty = !chart.series.iter().any(has_values);
    // A chart without its numbers says something wrong. Its picture is better.
    if chart.series.is_empty() || is_empty && reader.lacks_parts.get() {
        return None;
    }
    if chart.categories.is_empty() {
        let longest = chart.series.iter().map(|series| series.values.len()).max();
        chart.categories = (1..=longest.unwrap_or(0))
            .map(|number| number.to_string())
            .collect();
    }
    Some(Drawn {
        chart,
        others,
        is_cut: reader.table.is_cut || area.children("chart:series").nth(MOST_SERIES).is_some(),
        lacks_parts: reader.lacks_parts.get(),
        size: {
            let side = |name: &str| element.attr(name).and_then(length).unwrap_or(0.0);
            (side("svg:width"), side("svg:height"))
        },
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

fn kind(class: &str, look: &Layers<'_>) -> Option<ChartType> {
    let is_on = |name: &str| look.get(CHART, name) == Some("true");
    let (stacked, percentage) = (is_on("chart:stacked"), is_on("chart:percentage"));
    Some(match class.strip_prefix("chart:")? {
        "bar" if is_on("chart:vertical") => match (percentage, stacked) {
            (true, _) => ChartType::PercentBar,
            (_, true) => ChartType::StackedBar,
            _ => ChartType::Bar,
        },
        "bar" => match (percentage, stacked) {
            (true, _) => ChartType::PercentColumn,
            (_, true) => ChartType::StackedColumn,
            _ => ChartType::Column,
        },
        "line" if stacked || percentage => ChartType::StackedLine,
        "line" => ChartType::Line,
        "area" if stacked || percentage => ChartType::StackedArea,
        "area" => ChartType::Area,
        "circle" => ChartType::Pie,
        "ring" => ChartType::Doughnut,
        "scatter" => ChartType::Scatter,
        "bubble" => ChartType::Bubble,
        "radar" => ChartType::Radar,
        "filled-radar" => ChartType::FilledRadar,
        "stock" => ChartType::Stock,
        _ => return None,
    })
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

    /// Pictures in a chart are rare, and a plain color stands for them.
    fn fill(&self, look: &Layers<'a>) -> Option<Fill> {
        let paint = Paint {
            styles: &self.styles,
            has_tenths: self.has_tenths,
        };
        let get = |name: &str| look.get(GRAPHIC, name);
        // A part of a chart is solid if the file has only a color for it.
        let is_plain = get("draw:fill").is_none();
        if let Some(rgb) = get("draw:fill-color").and_then(color).filter(|_| is_plain) {
            return Some(Fill::solid(ColorRef::rgb(rgb)));
        }
        let mut picture = |_: &El| {
            self.lacks_parts.set(true);
            None
        };
        paint.fill(&get, &mut picture, (100.0, 100.0))
    }

    fn cells(&self, address: &str) -> Vec<Cell> {
        let cells = self.table.cells(address);
        if cells.is_none() {
            self.lacks_parts.set(true);
        }
        cells.unwrap_or_default()
    }

    fn axis(&self, axis: &El, chart: &mut Chart) {
        let look = self.look(axis);
        let get = |name: &str| look.get(CHART, name);
        let is_second = axis
            .attr("chart:name")
            .is_some_and(|name| name.starts_with("secondary"));
        let is_hidden = get("chart:display-label") == Some("false");
        let format = axis.attr("chart:style-name").and_then(|_| {
            let mut styles = look.styles().rev();
            let name = styles.find_map(|style| style.attr("style:data-style-name"))?;
            self.formats.format_code(name)
        });
        let title = text(axis.child("chart:title"));
        match axis.attr("chart:dimension") {
            Some("x") if !is_second => {
                chart.axis_titles.0 = title;
                chart.cat_reversed = get("chart:reverse-direction") == Some("true");
                let range = axis.child("chart:categories");
                let range = range.and_then(|range| range.attr("table:cell-range-address"));
                if let Some(range) = range {
                    let cells = self.cells(range);
                    chart.categories = cells.into_iter().map(|cell| cell.text).collect();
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
                chart.y_min = get("chart:minimum").and_then(number);
                chart.y_max = get("chart:maximum").and_then(number);
                chart.y_major = get("chart:interval-major").and_then(number);
                chart.y_major = chart.y_major.filter(|step| *step > 0.0);
                chart.y_format = format;
                chart.y_hidden = is_hidden;
                if get("chart:logarithmic") == Some("true") {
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

    /// Gives the names of those that DeckCraft cannot draw.
    fn series(&self, area: &El, look: &Layers<'a>, class: &str, chart: &mut Chart) -> Vec<String> {
        let mut left_out = Vec::new();
        let mut shared: Vec<Vec<Option<f64>>> = Vec::new();
        let mut kinds = Vec::new();
        for element in area.children("chart:series").take(MOST_SERIES) {
            let mut layers = look.clone();
            layers.join(&self.look(element));
            let numbers = |address: Option<&str>| -> Vec<Option<f64>> {
                let cells = address.map(|address| self.cells(address));
                cells
                    .unwrap_or_default()
                    .into_iter()
                    .map(|cell| cell.value)
                    .collect()
            };
            let values = numbers(element.attr("chart:values-cell-range-address"));
            let name = element.attr("chart:label-cell-address").map(|label| {
                let cells = self.cells(label).into_iter().map(|cell| cell.text);
                cells.collect::<Vec<_>>().join(" ").trim().to_owned()
            });
            let domains = element.children("chart:domain");
            let domains = domains.map(|it| numbers(it.attr("table:cell-range-address")));
            let domains: Vec<_> = domains.take(2).collect();
            if !domains.is_empty() {
                shared.clone_from(&domains);
            }
            let own_class = element.attr("chart:class").unwrap_or(class);
            let Some(kind) = kind(own_class, &layers) else {
                left_out.push(name.unwrap_or_default());
                continue;
            };
            kinds.push(kind);
            let get = |name: &str| layers.get(CHART, name);
            let mut series = Series {
                name: name.unwrap_or_default(),
                fill: self.fill(&self.look(element)),
                line: self.line(&layers),
                kind: Some(kind),
                smooth: get("chart:interpolation").is_some_and(|it| it.contains("spline")),
                marker: match get("chart:symbol-type") {
                    Some("none") | None => Some("none".into()),
                    Some(_) => None,
                },
                data_labels: Some(
                    get("chart:data-label-number").is_some_and(|label| label != "none")
                        || get("chart:data-label-text") == Some("true"),
                ),
                secondary_axis: element
                    .attr("chart:attached-axis")
                    .is_some_and(|axis| axis.starts_with("secondary")),
                ..Series::default()
            };
            match kind {
                ChartType::Scatter => {
                    series.x_values = shared.first().cloned().unwrap_or_default();
                    series.values = values;
                }
                // The values are the sizes, and the two others give the place.
                ChartType::Bubble => {
                    series.sizes = values;
                    series.values = shared.first().cloned().unwrap_or_default();
                    series.x_values = shared.get(1).cloned().unwrap_or_default();
                }
                _ => series.values = values,
            }
            let mut at = 0_usize;
            for point in element.children("chart:data-point") {
                let count = point.attr("chart:repeated").and_then(|it| it.parse().ok());
                let count: usize = count.unwrap_or(1);
                if let Some(fill) = self.fill(&self.look(point)) {
                    let last = at.saturating_add(count).min(series.values.len());
                    series
                        .point_fills
                        .extend((at..last).map(|at| (at, fill.clone())));
                }
                at = at.saturating_add(count);
            }
            chart.series.push(series);
        }
        let first = kinds.first().copied();
        if kinds.iter().any(|kind| Some(*kind) != first) && chart.kind != ChartType::Stock {
            chart.kind = ChartType::Combo;
        } else if chart.kind != ChartType::Stock {
            chart.kind = first.unwrap_or(chart.kind);
            for series in &mut chart.series {
                series.kind = None;
            }
        } else {
            // Low, high and close, or open and these. DeckCraft wants the high
            // ones before the low ones.
            let low = usize::from(chart.series.len() > 3);
            if chart.series.len() > low + 1 {
                chart.series.swap(low, low + 1);
            }
            for series in &mut chart.series {
                series.kind = None;
            }
        }
        if chart.kind == ChartType::Line && chart.series.iter().any(|it| it.marker.is_none()) {
            chart.kind = ChartType::LineMarkers;
        }
        // One line in the legend for each part of a circle.
        if matches!(chart.kind, ChartType::Pie | ChartType::Doughnut) {
            for series in &mut chart.series {
                series.fill = None;
            }
        }
        left_out
    }

    fn line(&self, look: &Layers<'a>) -> Option<deckcraft_model::Line> {
        let get = |name: &str| look.get(GRAPHIC, name);
        let ink = get("svg:stroke-color").and_then(color)?;
        let width = get("svg:stroke-width")
            .and_then(length)
            .unwrap_or(0.0)
            .max(1.0);
        if get("draw:stroke") == Some("none") {
            return Some(deckcraft_model::Line::none());
        }
        Some(deckcraft_model::Line::solid(ColorRef::rgb(ink), width))
    }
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

    /// The cells of some ranges, for example `local-table.$B$2:.$B$5`. Nothing if
    /// one of them is not in this table.
    fn cells(&self, address: &str) -> Option<Vec<Cell>> {
        let mut cells = Vec::new();
        for address in address.split_whitespace() {
            let ((top, left), (bottom, right)) = range(address)?;
            let first = address.split(':').next().unwrap_or_default();
            let (table, _) = first.rsplit_once('.').unwrap_or_default();
            let table = table.trim_matches(['$', '\'']);
            let is_other =
                !table.is_empty() && self.name.as_deref().is_some_and(|own| own != table);
            let rows = self.rows.iter().take(bottom + 1).skip(top);
            if is_other || rows.clone().all(|row| row.len() <= left) {
                return None;
            }
            for row in rows {
                let last = right.min(left + MOST_CELLS);
                for column in left..=last {
                    if cells.len() >= MOST_CELLS || column > row.len() && column > left {
                        break;
                    }
                    cells.push(row.get(column).cloned().unwrap_or_default());
                }
            }
        }
        Some(cells)
    }
}

fn range(text: &str) -> Option<Range> {
    let (start, end) = text.split_once(':').unwrap_or((text, text));
    let ((top, left), (bottom, right)) = (cell(start)?, cell(end)?);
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
        let text = format!(
            r##"<d><office:automatic-styles>
              <style:style style:name="p" style:family="chart">
                <style:chart-properties {plot}/></style:style>
              <style:style style:name="s" style:family="chart">
                <style:graphic-properties draw:fill="solid" draw:fill-color="#ff0000"/>
              </style:style></office:automatic-styles>
              <office:body><office:chart><chart:chart chart:class="chart:{class}">
              <chart:title><text:p>Rain</text:p></chart:title>
              <chart:plot-area chart:style-name="p">
                <chart:axis chart:dimension="x"><chart:categories
                  table:cell-range-address="local-table.$A$2:.$A$3"/></chart:axis>
                <chart:axis chart:dimension="y"><chart:grid chart:class="major"/></chart:axis>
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
        chart(&root, None, false).unwrap()
    }

    const BOTH: &str = r#"
        <chart:series chart:style-name="s" chart:label-cell-address="local-table.$B$1"
            chart:values-cell-range-address="local-table.$B$2:.$B$3"/>
        <chart:series chart:label-cell-address="local-table.$C$1"
            chart:values-cell-range-address="local-table.$C$2:.$C$3"/>"#;

    #[test]
    fn the_series_have_the_values_of_the_table() {
        let chart = read("bar", r#"chart:vertical="true" chart:stacked="true""#, BOTH);
        assert_eq!(chart.kind, ChartType::StackedBar);
        assert_eq!(chart.title.as_deref(), Some("Rain"));
        assert_eq!(chart.categories, ["May", "June"]);
        assert!(chart.gridlines);
        let names: Vec<_> = chart
            .series
            .iter()
            .map(|series| series.name.as_str())
            .collect();
        assert_eq!(names, ["North", "South"]);
        assert_eq!(chart.series[0].values, [Some(4.5), None]);
        assert_eq!(chart.series[1].values, [Some(7.0), Some(1.0)]);
        assert!(chart.series[0].fill.is_some() && chart.series[1].fill.is_none());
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
        assert_eq!(chart.series[0].kind, Some(ChartType::Line));
        assert_eq!(chart.series[1].kind, Some(ChartType::Column));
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
        assert!(large.cells("A1:ZZZ9999999").unwrap().len() <= MOST_CELLS);
    }
}
