//! What Depaper draws right. A chart must not say something wrong, so this is a list
//! of what is known, and not of what is not. Everything in it was compared with
//! LibreOffice, chart by chart. A chart with anything else is not drawn.

use craft_xml::El;
use deckcraft_model::chart::ChartType;
use deckcraft_model::style::Fill;

use super::values::seen;
use super::{CHART, Pile, Row};
use crate::styles::Layers;

/// How much of a chart is on the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    /// All that it says. It can look different.
    #[default]
    Right,
    /// A part of it is missing, and the others are right.
    Less,
    /// It would say something else, or nobody has compared it.
    Wrong,
}

/// Properties that change only colors, places, distances and the like. A chart with
/// depth is drawn flat, and all steps between the numbers of an axis are free.
const LOOK: &[&str] = &[
    "chart:angle-offset",
    "chart:auto-position",
    "chart:auto-size",
    "chart:axis-label-position",
    "chart:axis-position",
    "chart:connect-bars",
    "chart:data-label-symbol",
    "chart:deep",
    "chart:group-bars-per-axis",
    "chart:hole-size",
    "chart:include-hidden-cells",
    "chart:interval-minor-divisor",
    "chart:label-arrangement",
    "chart:label-position",
    "chart:label-position-negative",
    "chart:link-data-style-to-source",
    "chart:origin",
    "chart:pie-offset",
    "chart:right-angled-axes",
    "chart:scale-text",
    "chart:series-source",
    "chart:solid-type",
    "chart:spline-order",
    "chart:spline-resolution",
    "chart:symbol-height",
    "chart:symbol-name",
    "chart:symbol-width",
    "chart:text-overlap",
    "chart:three-dimensional",
    "chart:tick-mark-position",
    "chart:tick-marks-major-inner",
    "chart:tick-marks-major-outer",
    "chart:tick-marks-minor-inner",
    "chart:tick-marks-minor-outer",
    "chart:visible",
    // Where the values of a chart from another format came from. They are in the table.
    "loext:custom-leader-lines",
    "loext:external-data",
    "loext:label-stroke-color",
    "loext:major-origin",
    "loext:try-staggering-first",
    "style:direction",
    "style:rotation-angle",
    "text:line-break",
];

/// Properties with a rule in the reader for each of their values.
const READ: &[&str] = &[
    "chart:data-label-series",
    "chart:data-label-text",
    "chart:display-label",
    "chart:gap-width",
    "chart:interval-major",
    // The columns with opening values look the same with and without it.
    "chart:japanese-candle-stick",
    "chart:logarithmic",
    "chart:maximum",
    "chart:minimum",
    "chart:overlap",
    "chart:percentage",
    "chart:reverse-direction",
    "chart:stacked",
    "chart:vertical",
    "loext:data-label-series",
];

/// Numbers that belong to another property, and say nothing without it: the limits of
/// a bar for errors, and the bins of a histogram, which LibreOffice writes into every
/// chart.
const PARTS: &[&str] = &[
    "chart:error-",
    "chart:regression-",
    "loext:regression-",
    "chart:std-weight",
    "loext:std-weight",
    "loext:bin-",
    "loext:frequency-type",
    "loext:overflow-bin-",
    "loext:underflow-bin-",
    "loext:use-overflow-bin",
    "loext:use-underflow-bin",
];

fn property(name: &str, value: &str) -> Fit {
    let known: &[&str] = match name {
        "chart:interpolation" => &["none", "cubic-spline", "b-spline"],
        "chart:data-label-number" => &["none", "value", "percentage", "value-and-percentage"],
        "chart:treat-empty-cells" => &["leave-gap", "use-zero", "ignore"],
        // Pictures at the points.
        "chart:symbol-type" if value == "image" => return Fit::Less,
        "chart:symbol-type" => &["none", "automatic", "named-symbol"],
        "chart:lines-used" => &["0"],
        "chart:lines" | "chart:sort-by-x-values" | "chart:stock-with-volume" => &["false"],
        "chart:error-category" if value != "none" => return Fit::Less,
        "chart:mean-value" if value == "true" => return Fit::Less,
        "chart:mean-value" => &["false"],
        _ if LOOK.contains(&name) || READ.contains(&name) => return Fit::Right,
        _ if PARTS.iter().any(|part| name.starts_with(part)) => return Fit::Right,
        _ => return Fit::Wrong,
    };
    if known.contains(&value) {
        Fit::Right
    } else {
        Fit::Wrong
    }
}

fn attribute(name: &str) -> Fit {
    // Places, colors and light have prefixes of their own.
    let is_ours = ["chart:", "chartooo:", "loext:"]
        .iter()
        .any(|prefix| name.starts_with(prefix));
    let known = [
        "chart:attached-axis",
        "chart:automatic-content",
        "chart:axis-type",
        "chart:base-time-unit",
        "chart:class",
        "chart:data-source-has-labels",
        "chart:dimension",
        "chart:display-equation",
        "chart:display-r-square",
        "chart:height",
        "chart:label-cell-address",
        "chart:legend-align",
        "chart:legend-position",
        "chart:major-interval-unit",
        "chart:major-interval-value",
        "chart:minor-interval-unit",
        "chart:minor-interval-value",
        "chart:name",
        "chart:repeated",
        "chart:style-name",
        "chart:table-number-list",
        "chart:values-cell-range-address",
        "chart:width",
        "chartooo:axis-type",
        "chartooo:height",
        "chartooo:width",
        "loext:custom-label-field",
        "loext:custom-label-pos-x",
        "loext:custom-label-pos-y",
        "loext:data-pilot-source",
        "loext:hide-legend",
        "loext:label-string",
        "loext:overlay",
    ];
    if !is_ours || known.contains(&name) {
        Fit::Right
    } else {
        Fit::Wrong
    }
}

fn element(name: &str) -> Fit {
    match name {
        "chart:axis"
        | "chart:categories"
        | "chart:coordinate-region"
        | "chart:data-label"
        | "chart:data-point"
        | "chart:date-scale"
        | "chart:domain"
        | "chart:equation"
        | "chart:floor"
        | "chart:footer"
        | "chart:grid"
        | "chart:label-separator"
        | "chart:legend"
        | "chart:plot-area"
        | "chart:regression-curve"
        | "chart:series"
        | "chart:stock-gain-marker"
        | "chart:stock-loss-marker"
        | "chart:stock-range-line"
        | "chart:subtitle"
        | "chart:title"
        | "chart:wall"
        | "chartooo:coordinate-region"
        | "chartooo:date-scale" => Fit::Right,
        // Colors that depend on a value, and light.
        "loext:propertry-mapping" | "loext:property-mapping" | "dr3d:light" => Fit::Right,
        "chart:error-indicator" | "chart:mean-value" | "loext:data-table" => Fit::Less,
        // A drawing on top of the chart.
        _ if name.starts_with("draw:") => Fit::Less,
        _ => Fit::Wrong,
    }
}

/// The parts of a chart, their attributes and their properties.
pub fn parts<'a>(chart: &El, look: impl Fn(&El) -> Layers<'a>) -> Fit {
    let mut fit = Fit::Right;
    let mut waiting = vec![chart];
    while let Some(part) = waiting.pop() {
        for (name, _) in &part.attrs {
            fit = fit.max(attribute(name));
        }
        for group in look(part).groups(CHART) {
            for (name, value) in &group.attrs {
                fit = fit.max(property(name, value));
            }
        }
        for child in part.elements() {
            // The words and the values have readers of their own.
            if child.name.starts_with("text:") || child.name.starts_with("table:") {
                continue;
            }
            let own = element(&child.name);
            fit = fit.max(own);
            if own == Fit::Right {
                waiting.push(child);
            }
        }
    }
    fit
}

/// Whether an area would be seen behind one that the author hid. Each part of a stack is
/// drawn from zero, and the ones below cover it. DeckCraft shows a little of what is
/// behind an area, so no color hides it.
fn has_open_area(rows: &[Row]) -> bool {
    let is_open = |(at, row): (usize, &Row)| {
        let is_open = row.kind == ChartType::Area && row.series.fill == Some(Fill::None);
        is_open && row.has_others_on_it(&rows[at + 1..])
    };
    rows.iter().enumerate().any(is_open)
}

/// Whether a part of a stack that lets others be seen covers the ones of the first axis.
/// It has the color of the ground in place of what is behind it. DeckCraft draws the
/// second axis over the first one, so the other way round it covers nothing.
fn covers_first_axis(rows: &[Row]) -> bool {
    let is_open = |(at, row): (usize, &Row)| {
        let points = row.series.point_fills.iter().map(|(_, fill)| fill);
        let mut fills = points.chain(&row.series.fill);
        let is_pale = |color| seen(color).a < u8::MAX;
        let is_open = fills.any(|fill| match fill {
            Fill::None => row.has_others_on_it(&rows[at + 1..]),
            Fill::Solid { color } => is_pale(color),
            Fill::Pattern(pattern) => is_pale(&pattern.fg) || is_pale(&pattern.bg),
            _ => false,
        });
        let is_first = |other: &Row| other.is_piled_block() && !other.series.secondary_axis;
        let is_over = row.series.secondary_axis && row.is_piled_block();
        is_open && is_over && rows.iter().any(is_first)
    };
    rows.iter().enumerate().any(is_open)
}

/// Which series can stand together, and on two axes.
pub fn together(rows: &[Row]) -> Fit {
    let kind_of = |row: &Row| (row.kind, row.pile);
    let is_line = |row: &&Row| row.kind == ChartType::Line;
    let is_column = |row: &&Row| row.kind == ChartType::Column && row.pile != Pile::Shares;
    let is_point = |row: &&Row| matches!(row.kind, ChartType::Scatter | ChartType::Bubble);
    let are_same = |rows: &[&Row]| {
        rows.windows(2)
            .all(|pair| kind_of(pair[0]) == kind_of(pair[1]))
    };
    let all: Vec<_> = rows.iter().collect();
    let (lines, others): (Vec<_>, Vec<_>) = rows.iter().partition(is_line);
    let are_lines_over_columns =
        others.iter().all(is_column) && are_same(&others) && are_same(&lines);
    let are_known = are_same(&all) || all.iter().all(is_point) || are_lines_over_columns;
    if !are_known || has_open_area(rows) || covers_first_axis(rows) {
        return Fit::Wrong;
    }
    let is_second = |row: &Row| row.series.secondary_axis;
    if !rows.iter().any(is_second) {
        return Fit::Right;
    }
    if rows.iter().all(is_second) {
        return Fit::Wrong;
    }
    let fits = rows.iter().map(|row| match row.kind {
        // DeckCraft has only the first axis for these. The values are right there.
        ChartType::Bar if row.pile == Pile::No => Fit::Less,
        ChartType::Column | ChartType::Line | ChartType::Area => Fit::Right,
        ChartType::Scatter | ChartType::Bubble => Fit::Right,
        _ => Fit::Wrong,
    });
    fits.max().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_known_is_right() {
        assert_eq!(property("chart:solid-type", "cone"), Fit::Right);
        assert_eq!(property("chart:interpolation", "cubic-spline"), Fit::Right);
        assert_eq!(property("chart:interpolation", "step-start"), Fit::Wrong);
        assert_eq!(property("chart:mean-value", "true"), Fit::Less);
        assert_eq!(property("chart:something-new", "false"), Fit::Wrong);
        assert_eq!(attribute("svg:width"), Fit::Right);
        assert_eq!(attribute("chart:row-mapping"), Fit::Wrong);
        assert_eq!(attribute("loext:sub-pie"), Fit::Wrong);
        assert_eq!(element("loext:data-table"), Fit::Less);
        assert_eq!(element("chart:something-new"), Fit::Wrong);
    }
}
