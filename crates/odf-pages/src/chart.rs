//! Charts. The values stand in a table inside of the chart, and the series name
//! its cells.

use craft_odf::number::DataStyles;
use craft_xml::El;
use deckcraft_model::Rgba;
use deckcraft_model::chart::{Chart, ChartType, Series, Trendline, TrendlineType};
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
    /// Set if DeckCraft draws less than the chart has.
    is_simpler: std::cell::Cell<bool>,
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

/// Nothing for a part without a chart, and for one that DeckCraft does not draw,
/// or in a way that says something else. The picture in the file is better then.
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
        is_simpler: false.into(),
    };
    let class = element.attr("chart:class")?;
    let look = reader.look(area);
    let kind = kind(class, class, &look)?;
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
    let left_out = reader.series(area, &look, class, &mut chart)?;
    let is_simpler = !left_out.is_empty() || !others.is_empty();
    others.extend(left_out);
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
        is_simpler: is_simpler || reader.lacks_parts.get() || reader.is_simpler.get(),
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

fn is_on(look: &Layers<'_>, name: &str) -> bool {
    look.get(CHART, name) == Some("true")
}

/// `chart` is the class of the whole chart, and `class` the one of a series.
fn kind(chart: &str, class: &str, look: &Layers<'_>) -> Option<ChartType> {
    let is_on = |name: &str| is_on(look, name);
    let (mut stacked, percentage) = (is_on("chart:stacked"), is_on("chart:percentage"));
    // Lines over columns do not stand on each other.
    stacked &= class != "chart:line" || chart == class;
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
        // DeckCraft joins the points only in charts of bubbles, and these have
        // the size of points there.
        "scatter" if look.get(GRAPHIC, "draw:stroke") == Some("none") => ChartType::Scatter,
        "scatter" => ChartType::Bubble,
        "radar" | "filled-radar" if stacked || percentage => return None,
        "radar" => ChartType::Radar,
        "filled-radar" => ChartType::FilledRadar,
        "stock" => ChartType::Stock,
        // The sizes of real bubbles would be lost.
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
        let is_value = axis.attr("chart:dimension") == Some("y")
            || matches!(chart.kind, ChartType::Scatter | ChartType::Bubble);
        let is_across = axis.attr("chart:dimension") == Some("x");
        let is_other_way = is_on(&look, "chart:reverse-direction");
        let is_logarithmic = is_on(&look, "chart:logarithmic") && (is_across || is_second);
        // DeckCraft draws only one axis like this, the first one for values. A
        // circle has axes in the file, but not on the page.
        let is_circle = matches!(chart.kind, ChartType::Pie | ChartType::Doughnut);
        if is_value && !is_circle && (is_other_way || is_logarithmic) {
            self.is_simpler.set(true);
        }
        match axis.attr("chart:dimension") {
            Some("x") if !is_second => {
                chart.axis_titles.0 = title;
                chart.cat_reversed = is_other_way;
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

    /// Gives the names of those that DeckCraft cannot draw. Nothing if the others
    /// would be wrong without them.
    fn series(
        &self,
        area: &El,
        look: &Layers<'a>,
        class: &str,
        chart: &mut Chart,
    ) -> Option<Vec<String>> {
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
            let Some(kind) = kind(class, own_class, &layers) else {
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
                secondary_axis: element
                    .attr("chart:attached-axis")
                    .is_some_and(|axis| axis.starts_with("secondary")),
                ..Series::default()
            };
            match kind {
                ChartType::Scatter | ChartType::Bubble => {
                    series.x_values = shared.first().cloned().unwrap_or_default();
                    series.values = values;
                }
                _ => series.values = values,
            }
            self.labels(element, &layers, kind, &mut series);
            left_out.extend(self.trends(element, &layers, &mut series));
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
        let is_mixed = kinds.iter().any(|kind| Some(*kind) != first);
        let is_percent = is_on(look, "chart:percentage");
        if chart.kind == ChartType::Stock {
            // Low, high and close, or open and these. Another one is the volume.
            // DeckCraft wants the high ones before the low ones.
            if is_mixed || !matches!(kinds.len(), 3 | 4) {
                return None;
            }
            let low = usize::from(chart.series.len() > 3);
            chart.series.swap(low, low + 1);
        } else if is_mixed && is_percent {
            return None;
        } else {
            chart.kind = first.unwrap_or(chart.kind);
            let is_flat = matches!(chart.kind, ChartType::Bar | ChartType::StackedBar);
            if chart.series.iter().any(|series| series.secondary_axis) {
                // DeckCraft has a second axis only for charts of several types.
                self.is_simpler
                    .set(self.is_simpler.get() || is_flat || is_percent);
                if !is_flat && !is_percent {
                    chart.kind = ChartType::Combo;
                }
            }
            if is_mixed {
                chart.kind = ChartType::Combo;
            }
        }
        for series in &mut chart.series {
            // DeckCraft would draw it at the height of the values alone.
            let is_piled = series
                .kind
                .is_some_and(|kind| kind.stacked() || kind.percent());
            if is_piled && !series.trendlines.is_empty() {
                series.trendlines.clear();
                self.is_simpler.set(true);
            }
        }
        if is_percent {
            shares(chart);
        }
        pile(chart);
        if chart.kind != ChartType::Combo {
            for series in &mut chart.series {
                series.kind = None;
            }
        }
        if chart.y_log_base.is_some() {
            self.logarithmic(chart);
        }
        if chart.kind == ChartType::Line && chart.series.iter().any(|it| it.marker.is_none()) {
            chart.kind = ChartType::LineMarkers;
        }
        if matches!(chart.kind, ChartType::Pie | ChartType::Doughnut) {
            // Only the first one is drawn. For a circle, LibreOffice does the same.
            if chart.series.len() > 1 && chart.kind == ChartType::Doughnut {
                return None;
            }
            for series in &mut chart.series {
                // One line in the legend for each part.
                series.fill = None;
            }
        }
        Some(left_out)
    }

    /// The numbers at the points of a series. Only those that DeckCraft can write
    /// as the file wants them.
    fn labels(&self, element: &El, look: &Layers<'a>, kind: ChartType, series: &mut Series) {
        let label = |look: &Layers<'a>| {
            let label = look.get(CHART, "chart:data-label-number");
            label.map(str::to_owned)
        };
        let own = label(look).unwrap_or_else(|| "none".into());
        let is_percent = is_on(look, "chart:percentage");
        let is_circle = matches!(kind, ChartType::Pie | ChartType::Doughnut);
        let has_place = !matches!(
            kind,
            ChartType::Area
                | ChartType::StackedArea
                | ChartType::Scatter
                | ChartType::Bubble
                | ChartType::Stock
        );
        let form = |name: &str| {
            let mut styles = look.styles().rev();
            let name = styles.find_map(|style| style.attr(name))?;
            self.formats.format_code(name)
        };
        // The values of these charts are shares already, except those of columns.
        let is_column = matches!(kind, ChartType::PercentBar | ChartType::PercentColumn);
        let is_written = match own.as_str() {
            "none" => false,
            "percentage" => is_circle || is_percent && !is_column,
            _ => !is_percent || is_column,
        };
        series.data_labels = Some(is_written && has_place);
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
        let has_text = ["chart:data-label-text", "loext:data-label-series"];
        let has_text = has_text.iter().any(|name| is_on(look, name));
        let is_lost = own != "none" && !(is_written && has_place);
        let mut points = element.children("chart:data-point");
        let has_others =
            points.any(|point| label(&self.look(point)).is_some_and(|label| label != own));
        if has_text || is_lost || has_others || own == "value-and-percentage" {
            self.is_simpler.set(true);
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
        if curves.is_empty() {
            // Before version 1.2 it was a property of the series.
            curves.push((look.clone(), None));
        }
        let others = ["chart:error-indicator", "chart:mean-value"];
        let has_others = others.iter().any(|name| element.child(*name).is_some());
        if has_others || curves.len() > MOST {
            self.is_simpler.set(true);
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
                None | Some("none") => continue,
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
            let trend = Trendline {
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
            // DeckCraft has limits of its own, and says nothing about them.
            let is_drawn = kind.is_some()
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
                self.is_simpler.set(true);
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

/// Whether a form of numbers is one for percentages.
fn is_share(form: &str) -> bool {
    form.contains('%')
}

/// Lines and areas of shares. DeckCraft can do this itself only for columns.
fn shares(chart: &mut Chart) {
    if !chart.y_format.as_deref().is_some_and(is_share) {
        chart.y_format = Some("0%".into());
    }
    if !matches!(chart.kind, ChartType::StackedLine | ChartType::StackedArea) {
        return;
    }
    chart.y_min = chart.y_min.or(Some(0.0));
    chart.y_max = chart.y_max.or(Some(1.0));
    let longest = chart.series.iter().map(|series| series.values.len());
    for at in 0..longest.max().unwrap_or(0) {
        let values = chart.series.iter_mut();
        let mut values: Vec<_> = values
            .filter_map(|series| series.values.get_mut(at)?.as_mut())
            .collect();
        let sum: f64 = values.iter().map(|value| value.abs()).sum();
        for value in &mut values {
            **value = if sum > 0.0 { value.abs() / sum } else { 0.0 };
        }
    }
}

/// Areas that stand on each other. DeckCraft draws each one down to the axis and
/// over the ones before it. So they get their sums, and the highest one is first.
fn pile(chart: &mut Chart) {
    let is_piled = |series: &Series| {
        series.kind == Some(ChartType::StackedArea) && chart.kind != ChartType::Stock
    };
    let places: Vec<_> = (0..chart.series.len())
        .filter(|at| is_piled(&chart.series[*at]))
        .collect();
    let mut sums: Vec<f64> = Vec::new();
    for at in &places {
        let series = &mut chart.series[*at];
        series.kind = Some(ChartType::Area);
        let length = series.values.len().max(sums.len());
        sums.resize(length, 0.0);
        series.values.resize(length, None);
        for (value, sum) in series.values.iter_mut().zip(&mut sums) {
            *sum += value.unwrap_or(0.0);
            *value = Some(*sum);
        }
    }
    for (first, last) in places.iter().zip(places.iter().rev()) {
        if first < last {
            chart.series.swap(*first, *last);
        }
    }
    if chart.kind == ChartType::StackedArea {
        chart.kind = ChartType::Area;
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
        chart(&root, None, false)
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
        assert_eq!(lines.kind, ChartType::StackedLine);
        assert_eq!(values(&lines)[0], [0.3913]);
        assert_eq!(values(&lines)[1], [0.6087, 1.0]);
        assert_eq!((lines.y_min, lines.y_max), (Some(0.0), Some(1.0)));
        assert_eq!(lines.y_format.as_deref(), Some("0%"));
        // The area that is on top of the others is drawn first.
        let areas = read("area", plot, BOTH);
        assert_eq!(areas.kind, ChartType::Area);
        assert_eq!(values(&areas), [[1.0, 1.0], [0.3913, 0.0]]);
        assert_eq!(areas.series[1].name, "North");
        // The numbers at the points would be the shares, and not those of the file.
        let labels = r#"chart:data-label-number="value""#;
        let series = BOTH.replace("<chart:series ", r#"<chart:series chart:style-name="y" "#);
        let series = series.replace(r#" chart:style-name="s""#, "");
        let drawn = part("line", plot, labels, &series).unwrap();
        assert!(drawn.is_simpler);
        assert_eq!(drawn.chart.series[0].data_labels, Some(false));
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
        assert!(large.cells("A1:ZZZ9999999").unwrap().len() <= MOST_CELLS);
    }
}
