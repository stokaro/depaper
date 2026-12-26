//! The values of a chart in the form that DeckCraft draws right.

use std::collections::HashSet;

use deckcraft_model::chart::{Chart, ChartType, Series, axis_scale};
use deckcraft_model::style::{ColorBase, ColorRef, Fill, Line};
use deckcraft_model::{Rgba, numfmt};

/// How the series of a chart stand on each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pile {
    #[default]
    No,
    Sums,
    /// Each one is a part of a hundred percent.
    Shares,
}

/// What a chart shows for a point without a value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Empty {
    /// The line ends, and begins again behind it.
    Gap,
    Zero,
    /// The line goes on to the next point.
    #[default]
    Across,
}

/// The numbers at values that stand on others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Numbers {
    Values,
    Shares,
}

/// A series that is not in the chart yet.
#[derive(Clone, Default)]
pub struct Row {
    pub series: Series,
    pub kind: ChartType,
    pub pile: Pile,
    pub empty: Empty,
    pub numbers: Option<Numbers>,
    /// It is there only for a number or for a part of a line.
    pub is_extra: bool,
    /// The author took it out of the legend.
    pub is_unlisted: bool,
}

impl Row {
    pub fn is_line(&self) -> bool {
        matches!(self.kind, ChartType::Line | ChartType::Bubble)
    }

    /// The file wants none. Its points can still have a symbol or a number.
    fn has_no_line(&self) -> bool {
        let line = self.series.line.as_ref();
        line.is_some_and(|line| line.fill == Some(Fill::None))
    }

    /// A column or an area on others, which can cover them.
    pub fn is_piled_block(&self) -> bool {
        self.pile != Pile::No && self.kind != ChartType::Line
    }

    /// Whether one of the later series stands on this one.
    pub fn has_others_on_it(&self, later: &[Self]) -> bool {
        let is_second = self.series.secondary_axis;
        let is_on_it =
            |other: &Self| other.is_piled_block() && other.series.secondary_axis == is_second;
        self.is_piled_block() && later.iter().any(is_on_it)
    }
}

/// Numbers at stacked values that are drawn at most. Nobody reads more of them.
const MOST_NUMBERS: usize = 500;
/// Parts that a line with gaps can have, together with those of the others.
const MOST_PIECES: usize = 500;
/// Parts of a circle with the color that they have in LibreOffice.
const MOST_COLORS: usize = 500;
/// Places in all series that are there only for a number or for a part of a line. Each
/// one begins at the first place of the chart.
const MOST_PLACES: usize = 1_000_000;

/// A color that nobody sees.
const NOTHING: Rgba = Rgba {
    a: 0,
    ..Rgba::WHITE
};

pub fn longest(rows: &[Row]) -> usize {
    let lengths = rows.iter().map(|row| row.series.values.len());
    lengths.max().unwrap_or(0)
}

/// Puts a zero where the file wants one.
pub fn zeros(rows: &mut [Row]) {
    let longest = longest(rows);
    for row in rows.iter_mut().filter(|row| row.empty == Empty::Zero) {
        row.series.values.resize(longest, None);
        for value in &mut row.series.values {
            *value = value.or(Some(0.0));
        }
    }
}

/// The part that each value has of its category, for the series of one axis.
fn parts(rows: &[Row], is_second: bool) -> Vec<Vec<Option<f64>>> {
    let own = |row: &&Row| row.pile != Pile::No && row.series.secondary_axis == is_second;
    let mut sums = vec![0.0; longest(rows)];
    for row in rows.iter().filter(own) {
        for (sum, value) in sums.iter_mut().zip(&row.series.values) {
            *sum += value.unwrap_or(0.0).abs();
        }
    }
    let part = |(value, sum): (&Option<f64>, &f64)| {
        value.map(|value| if *sum > 0.0 { value.abs() / sum } else { 0.0 })
    };
    let rows = rows
        .iter()
        .map(|row| row.series.values.iter().zip(&sums).map(part).collect());
    rows.collect()
}

/// The words for the numbers at stacked values, as long as the values are there.
pub fn words(chart: &Chart, rows: &[Row]) -> Vec<Vec<String>> {
    let sides = [parts(rows, false), parts(rows, true)];
    let words = rows.iter().enumerate().map(|(at, row)| {
        let shares = &sides[usize::from(row.series.secondary_axis)][at];
        let values = row.series.values.iter().zip(shares);
        let word = |(value, share): (&Option<f64>, &Option<f64>)| match (row.numbers, value) {
            (None, _) | (_, None) => String::new(),
            (Some(Numbers::Values), Some(value)) => chart.data_label(&row.series, *value),
            (Some(Numbers::Shares), _) => {
                let form = row.series.number_format.as_deref().unwrap_or("0%");
                numfmt::format(form, share.unwrap_or(0.0), None)
            }
        };
        values.map(word).collect()
    });
    words.collect()
}

/// Values of a hundred percent become shares, for each axis alone.
pub fn shares(chart: &mut Chart, rows: &mut [Row]) {
    for is_second in [false, true] {
        let own = |row: &Row| row.pile == Pile::Shares && row.series.secondary_axis == is_second;
        if !rows.iter().any(own) {
            continue;
        }
        let parts = parts(rows, is_second);
        for (row, parts) in rows.iter_mut().zip(parts) {
            if own(row) {
                row.series.values = parts;
            }
        }
        let (least, most, form) = if is_second {
            (&mut chart.y2_min, &mut chart.y2_max, &mut chart.y2_format)
        } else {
            (&mut chart.y_min, &mut chart.y_max, &mut chart.y_format)
        };
        *least = least.or(Some(0.0));
        *most = most.or(Some(1.0));
        if !form.as_deref().is_some_and(super::is_share) {
            *form = Some("0%".into());
        }
    }
}

/// Series that stand on each other. DeckCraft covers the numbers of a column with the
/// next part, adds up both axes, has no points on such lines, and draws each area down
/// to the axis. So each part gets the sum up to its end. Gives the places for the
/// numbers: the middle of a column, and the point of a line.
pub fn pile(chart: &mut Chart, rows: &mut [Row]) -> Vec<Vec<f64>> {
    let mut places = vec![Vec::new(); rows.len()];
    let count = longest(rows);
    for is_second in [false, true] {
        let (mut above, mut below) = (vec![0.0; count], vec![0.0; count]);
        for (row, places) in rows.iter_mut().zip(&mut places) {
            if row.pile == Pile::No || row.series.secondary_axis != is_second {
                continue;
            }
            let is_area = row.kind == ChartType::Area;
            let is_column = row.kind.is_bar_like();
            if is_area {
                row.series.values.resize(count, None);
            }
            for (at, value) in row.series.values.iter_mut().enumerate() {
                let own = value.unwrap_or(0.0);
                let is_below = own < 0.0 && is_column;
                let sum = if is_below {
                    &mut below[at]
                } else {
                    &mut above[at]
                };
                places.push(*sum + if is_column { own / 2.0 } else { own });
                *sum += own;
                if is_area || value.is_some() {
                    *value = Some(*sum);
                }
            }
            if is_column {
                chart.overlap = 1.0;
            }
        }
    }
    places
}

/// The highest part first, because the others stand before it, and those of the second
/// axis over those of the first one. LibreOffice has the same order in the legend.
pub fn sort(rows: &mut [Row]) {
    let is_piled = |at: &usize| rows[*at].is_piled_block();
    let places: Vec<_> = (0..rows.len()).filter(is_piled).collect();
    let mut order = places.clone();
    order.sort_by_key(|at| (rows[*at].series.secondary_axis, usize::MAX - at));
    let sorted: Vec<_> = order
        .iter()
        .map(|at| std::mem::take(&mut rows[*at]))
        .collect();
    for (at, row) in places.into_iter().zip(sorted) {
        rows[at] = row;
    }
}

/// The size of the letters that DeckCraft takes.
fn letter(chart: &Chart, (width, height): (f64, f64)) -> f64 {
    let own = || (height.min(width) / 22.0).clamp(7.0, 18.0);
    chart.text_size.unwrap_or_else(own)
}

/// Leaves out names under the axis if they would stand on each other, as LibreOffice
/// does. Gives those that are not on the page.
pub fn names(chart: &mut Chart, (width, height): (f64, f64)) -> Vec<String> {
    let is_known = matches!(
        chart.kind,
        ChartType::Column | ChartType::Bar | ChartType::Line | ChartType::LineMarkers
    ) || matches!(
        chart.kind,
        ChartType::Area | ChartType::Stock | ChartType::Combo
    );
    let has_numbers = chart.series.iter().any(|it| !it.x_values.is_empty());
    // Each of a few names is needed.
    let is_short = chart.categories.len() < 10;
    if !is_known || has_numbers || is_short || width <= 0.0 || height <= 0.0 {
        return Vec::new();
    }
    let letter = letter(chart, (width, height));
    let count = chart.categories.len() as f64;
    let (space, need) = if chart.kind == ChartType::Bar {
        (height * 0.8 / count, letter * 1.1)
    } else {
        let length = |name: &String| {
            let words = name.split_whitespace().map(|word| word.chars().count());
            // DeckCraft writes a long name on two lines.
            let half = name.chars().count().div_ceil(2);
            words.max().unwrap_or(0).max(half)
        };
        let longest = chart.categories.iter().map(length).max().unwrap_or(0);
        (width * 0.8 / count, longest as f64 * letter * 0.5)
    };
    let step = (need / space).ceil();
    if !step.is_finite() || step <= 1.0 {
        return Vec::new();
    }
    let step = step as usize;
    let names = chart.categories.iter_mut().enumerate();
    let names = names.filter(|(at, name)| at % step != 0 && !name.is_empty());
    names.map(|(_, name)| std::mem::take(name)).collect()
}

/// The numbers at stacked values. DeckCraft writes the number of a line above the
/// point, and the one of a lying column behind its end. So each number gets a line
/// with one point, or a column without a color, and nobody sees more than the number.
/// Nothing if there are too many, or one that does not find its place.
pub fn numbers(
    chart: &Chart,
    rows: &[Row],
    words: &[Vec<String>],
    places: &[Vec<f64>],
    (width, height): (f64, f64),
) -> Option<Vec<Row>> {
    let letter = letter(chart, (width, height));
    let mut places_left = MOST_PLACES;
    let mut numbers = Vec::new();
    for ((row, words), places) in rows.iter().zip(words).zip(places) {
        let is_second = row.series.secondary_axis;
        let own = rows
            .iter()
            .filter(|it| it.series.secondary_axis == is_second);
        let values = own.flat_map(|row| row.series.values.iter().flatten());
        let (low, high) = values.fold((0.0_f64, 0.0_f64), |(low, high), value| {
            (low.min(*value), high.max(*value))
        });
        let (least, most, step) = if is_second {
            (chart.y2_min, chart.y2_max, chart.y2_major)
        } else {
            (chart.y_min, chart.y_max, chart.y_major)
        };
        let (low, high, _) = axis_scale(low, high, least, most, step, 10, true);
        for (at, (word, place)) in words.iter().zip(places).enumerate() {
            if word.is_empty() {
                continue;
            }
            // From the point to the middle of the number, as a part of the axis. The number
            // of a line stays above it.
            let is_lying = row.kind == ChartType::Bar;
            let way = if row.kind == ChartType::Line {
                0.0
            } else if is_lying {
                (2.0 + word.chars().count() as f64 * letter * 0.25) / (width * 0.7)
            } else {
                (3.5 + letter * 0.84) / (height * 0.75)
            };
            let way = if way.is_finite() { way } else { 0.0 };
            // The axis of the file ends before this part, so the number would stand in
            // another one.
            let space = (high - low) * 1e-9;
            if *place < low - space || *place > high + space {
                return None;
            }
            // Behind the ends, the point would make the axis longer.
            let place = (place - way * (high - low)).clamp(low, high);
            if is_lying && place < 0.0 {
                return None;
            }
            places_left = places_left.checked_sub(at)?;
            let mut values = vec![None; at];
            values.push(Some(place));
            let word = word.replace('"', "");
            numbers.push(Row {
                series: Series {
                    values,
                    // The same words for numbers over, under and at zero.
                    number_format: Some(format!(r#""{word}";"{word}";"{word}""#)),
                    data_labels: Some(true),
                    fill: Some(Fill::None),
                    marker: Some("none".into()),
                    secondary_axis: is_second,
                    ..Series::default()
                },
                kind: if is_lying { row.kind } else { ChartType::Line },
                is_extra: true,
                ..Row::default()
            });
            if numbers.len() > MOST_NUMBERS {
                return None;
            }
        }
    }
    Some(numbers)
}

/// The color behind the values, if the file has one.
pub fn ground(chart: &Chart) -> Option<Rgba> {
    for fill in [&chart.plot_fill, &chart.chart_fill] {
        match fill {
            Some(Fill::Solid { color }) if color.alpha() > 0.95 => return Some(seen(color)),
            None | Some(Fill::None) => {}
            _ => return None,
        }
    }
    None
}

/// DeckCraft draws the opacity in a chart only if it is a part of the color itself.
pub fn seen(color: &ColorRef) -> Rgba {
    let base = match color.base {
        ColorBase::Rgb { rgb } => rgb,
        _ => Rgba::BLACK,
    };
    let opacity = (color.alpha() * f64::from(base.a)).round() as u8;
    Rgba { a: opacity, ..base }
}

/// Gives each color its opacity. A part of a stack is drawn from zero, and the ones below
/// cover it, so a pale or a hidden one gets the color that it has on the ground. Says
/// whether the file does not name the ground of a hidden part. It is white then.
pub fn opacity(rows: &mut [Row], ground: Option<Rgba>) -> bool {
    let mut is_guessed = false;
    for at in 0..rows.len() {
        let has_others = rows[at].has_others_on_it(&rows[at + 1..]);
        let row = &mut rows[at];
        let is_piled = row.is_piled_block();
        // These get a color of DeckCraft if they have none.
        let needs_color = !row.kind.is_bar_like();
        let paint = |color: &ColorRef| {
            let color = seen(color);
            ColorRef::rgb(if is_piled {
                on_ground(color, ground.unwrap_or(Rgba::WHITE))
            } else {
                color
            })
        };
        let points = row.series.point_fills.iter_mut().map(|(_, fill)| fill);
        for fill in points.chain(&mut row.series.fill) {
            match fill {
                Fill::None if has_others => {
                    is_guessed |= ground.is_none();
                    *fill = Fill::solid(ColorRef::rgb(ground.unwrap_or(Rgba::WHITE)));
                }
                Fill::None if needs_color => *fill = Fill::solid(ColorRef::rgb(NOTHING)),
                Fill::Solid { color } => *color = paint(color),
                Fill::Pattern(pattern) => {
                    pattern.fg = paint(&pattern.fg);
                    pattern.bg = paint(&pattern.bg);
                }
                _ => {}
            }
        }
    }
    is_guessed
}

/// The same color without its opacity, as it looks before `ground`.
fn on_ground(color: Rgba, ground: Rgba) -> Rgba {
    let part = f64::from(color.a) / 255.0;
    let mix = |own: u8, ground: u8| {
        (f64::from(own) * part + f64::from(ground) * (1.0 - part)).round() as u8
    };
    Rgba::rgb(
        mix(color.r, ground.r),
        mix(color.g, ground.g),
        mix(color.b, ground.b),
    )
}

/// Points without a line between them, for which DeckCraft has no form over names. Each
/// one becomes a line with one point. Says whether a line is left that is not in the file.
pub fn without_lines(rows: Vec<Row>) -> (Vec<Row>, bool) {
    let mut parts = Vec::new();
    let mut is_left = false;
    let mut more = MOST_PIECES.saturating_sub(rows.len());
    let mut places_left = MOST_PLACES;
    for mut row in rows {
        let is_known = matches!(row.kind, ChartType::Line | ChartType::Radar);
        if !row.has_no_line() || !is_known {
            parts.push(row);
            continue;
        }
        let points = row.series.values.iter().copied().enumerate();
        let points: Vec<_> = points.filter(|(_, value)| value.is_some()).collect();
        let places = points.len().saturating_mul(row.series.values.len());
        // DeckCraft gives a trend line the color of the line.
        let has_trends = !row.series.trendlines.is_empty();
        if row.series.marker.is_some() && !has_trends {
            // Nobody sees more than its numbers.
            row.series.line = Some(Line::solid(ColorRef::rgb(NOTHING), 1.0));
            parts.push(row);
        } else if has_trends
            || row.kind == ChartType::Radar
            || points.len() > more
            || places > places_left
        {
            is_left = true;
            parts.push(row);
        } else {
            more -= points.len();
            places_left -= places;
            for (number, (at, value)) in points.into_iter().enumerate() {
                let mut part = row.clone();
                part.series.values = vec![None; at];
                part.series.values.push(value);
                if number > 0 {
                    part.series.name.clear();
                    part.is_extra = true;
                }
                parts.push(part);
            }
        }
    }
    (parts, is_left)
}

/// Lines with a gap become a line for each part. Nothing if there are too many.
pub fn gaps(rows: Vec<Row>) -> Option<Vec<Row>> {
    let mut parts = Vec::new();
    let mut places_left = MOST_PLACES;
    for mut row in rows {
        let values = &row.series.values;
        let first = values.iter().position(Option::is_some).unwrap_or(0);
        let last = values.iter().rposition(Option::is_some).unwrap_or(0);
        let has_gap = values.get(first..last).is_some_and(|it| it.contains(&None));
        if !has_gap || !row.is_line() || row.empty != Empty::Gap {
            if first == last && row.is_line() && !row.is_extra && !row.has_no_line() {
                row.series.marker = None;
            }
            parts.push(row);
            continue;
        }
        // It would be a line through one part.
        row.series.trendlines.clear();
        let mut start = 0;
        for piece in row.series.values.split(Option::is_none) {
            let ends = start..start + piece.len();
            start = ends.end + 1;
            if piece.is_empty() {
                continue;
            }
            places_left = places_left.checked_sub(row.series.values.len())?;
            let mut part = row.clone();
            for (at, value) in part.series.values.iter_mut().enumerate() {
                *value = value.filter(|_| ends.contains(&at));
            }
            if ends.len() == 1 && !row.has_no_line() {
                // A line with one point is nothing. The value would be lost.
                part.series.marker = None;
            }
            if ends.start > first {
                part.series.name.clear();
                part.is_extra = true;
            }
            parts.push(part);
            if parts.len() > MOST_PIECES {
                return None;
            }
        }
    }
    Some(parts)
}

/// A logarithmic axis has no place for zero and what is under it. LibreOffice draws a
/// line on to the next point.
pub fn over_zero(rows: &mut [Row]) {
    let rows = rows.iter_mut().filter(|row| !row.series.secondary_axis);
    for row in rows.filter(|row| !row.kind.is_bar_like()) {
        for value in &mut row.series.values {
            *value = value.filter(|value| *value > 0.0);
        }
    }
}

/// DeckCraft draws a point behind the end of an axis at its end, where it says
/// something else. So the axis goes on to the last point.
pub fn limits(chart: &mut Chart, rows: &[Row]) {
    for is_second in [false, true] {
        let rows = rows
            .iter()
            .filter(|row| row.series.secondary_axis == is_second && !row.kind.is_bar_like());
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for row in rows {
            for value in row.series.values.iter().flatten() {
                (low, high) = (low.min(*value), high.max(*value));
            }
        }
        let (least, most) = if is_second {
            (&mut chart.y2_min, &mut chart.y2_max)
        } else {
            (&mut chart.y_min, &mut chart.y_max)
        };
        // The sum of all shares is not exactly one.
        *least = least.filter(|least| *least <= low + 1e-9);
        *most = most.filter(|most| *most >= high - 1e-9);
    }
}

/// LibreOffice gives these colors to series without one.
const COLORS: [(u8, u8, u8); 12] = [
    (0x00, 0x45, 0x86),
    (0xff, 0x42, 0x0e),
    (0xff, 0xd3, 0x20),
    (0x57, 0x9d, 0x1c),
    (0x7e, 0x00, 0x21),
    (0x83, 0xca, 0xff),
    (0x31, 0x40, 0x04),
    (0xae, 0xcf, 0x00),
    (0x4b, 0x1f, 0x6f),
    (0xff, 0x95, 0x0e),
    (0xc5, 0x00, 0x0b),
    (0x00, 0x84, 0xd1),
];

fn color(at: usize) -> Fill {
    let (red, green, blue) = COLORS[at % COLORS.len()];
    Fill::solid(ColorRef::rgb(Rgba::rgb(red, green, blue)))
}

/// The order of the series changes, and there are others between them, so each one
/// needs a color of its own before.
pub fn colors(rows: &mut [Row]) {
    for (at, row) in rows.iter_mut().enumerate() {
        let series = &mut row.series;
        if matches!(row.kind, ChartType::Pie | ChartType::Doughnut) {
            let own: HashSet<_> = series.point_fills.iter().map(|(at, _)| *at).collect();
            // DeckCraft looks for the color of each part in the list. It has others for
            // the parts that are not there.
            let count = series.values.len().min(MOST_COLORS);
            let others = (0..count).filter(|at| !own.contains(at));
            series.point_fills.extend(others.map(|at| (at, color(at))));
            continue;
        }
        let has_line = series.line.as_ref().is_some_and(|line| line.fill.is_some());
        let is_drawn_with_line = !row.kind.is_bar_like() && row.kind != ChartType::Area;
        if series.fill.is_none() && !(is_drawn_with_line && has_line) {
            series.fill = Some(color(at));
        }
    }
}
