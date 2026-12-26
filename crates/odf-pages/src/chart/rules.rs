//! Tests for charts as LibreOffice writes them. What they expect was compared with the
//! pages of LibreOffice.

use std::fmt::Write as _;

use deckcraft_model::chart::{ChartType, Series};
use deckcraft_model::style::{ColorRef, Fill};
use deckcraft_model::{Rgba, numfmt};

use super::{Cell, Drawn, Sheets, chart, values};

/// A series: the attributes, the properties, the parts and the values.
type Line<'a> = (&'a str, &'a str, &'a str, &'a [f64]);

/// No value in the cell.
const NO: f64 = f64::NAN;

#[derive(Default)]
struct File<'a> {
    class: &'a str,
    plot: &'a str,
    /// The properties of the axis with the values.
    axis: &'a str,
    /// The attributes of the axis with the names, its parts, and the values under it.
    names: (&'a str, &'a str, Vec<String>),
    /// The look of the ground behind everything, and of the one behind the values.
    ground: &'a str,
    wall: &'a str,
    lines: &'a [Line<'a>],
}

impl File<'_> {
    fn read(&self) -> Option<Drawn> {
        let [mut styles, mut series, mut table, mut head] = [const { String::new() }; 4];
        for (at, (attributes, look, inside, _)) in self.lines.iter().enumerate() {
            let column = char::from(b'B' + u8::try_from(at).unwrap());
            write!(
                styles,
                r#"<style:style style:name="s{at}" style:family="chart">
                <style:chart-properties {look}/></style:style>"#
            )
            .unwrap();
            write!(
                series,
                r#"<chart:series chart:style-name="s{at}" {attributes}
                chart:label-cell-address="local-table.${column}$1"
                chart:values-cell-range-address="local-table.${column}$2:.${column}$999"
                >{inside}</chart:series>"#
            )
            .unwrap();
            write!(
                head,
                "<table:table-cell><text:p>Line {at}</text:p></table:table-cell>"
            )
            .unwrap();
        }
        let count = self.lines.iter().map(|line| line.3.len()).max().unwrap();
        for at in 0..count {
            let own = self.names.2.get(at).cloned();
            let name = own.unwrap_or_else(|| {
                format!("<table:table-cell><text:p>Day {at}</text:p></table:table-cell>")
            });
            write!(table, "<table:table-row>{name}").unwrap();
            for (_, _, _, values) in self.lines {
                let value = values.get(at).copied().unwrap_or(NO);
                write!(table, r#"<table:table-cell office:value="{value}"/>"#).unwrap();
            }
            table.push_str("</table:table-row>");
        }
        let (class, plot, axis) = (self.class, self.plot, self.axis);
        let (ground, wall) = (self.ground, self.wall);
        let (attributes, inside, _) = &self.names;
        let last = count + 1;
        let text = format!(
            r#"<d><office:automatic-styles>
              <number:date-style style:name="N1"><number:year number:style="long"/>
                <number:text>-</number:text><number:month number:style="long"/>
                <number:text>-</number:text><number:day number:style="long"/></number:date-style>
              <style:style style:name="p" style:family="chart"><style:chart-properties {plot}/></style:style>
              <style:style style:name="y" style:family="chart"><style:chart-properties {axis}/></style:style>
              <style:style style:name="ground" style:family="chart">
                <style:graphic-properties {ground}/></style:style>
              <style:style style:name="wall" style:family="chart">
                <style:graphic-properties {wall}/></style:style>
              <style:style style:name="day" style:family="chart" style:data-style-name="N1"/>
              <style:style style:name="back" style:family="chart">
                <style:chart-properties chart:reverse-direction="true"/></style:style>
              <style:style style:name="line" style:family="chart">
                <style:chart-properties chart:regression-type="linear"/></style:style>
              <style:style style:name="mean" style:family="chart">
                <style:chart-properties chart:mean-value="true"/></style:style>
              {styles}</office:automatic-styles>
              <office:body><office:chart><chart:chart chart:class="chart:{class}" chart:style-name="ground"
                svg:width="16cm" svg:height="9cm">
              <chart:plot-area chart:style-name="p">
                <chart:axis chart:dimension="x" chart:name="primary-x" {attributes}><chart:categories
                  table:cell-range-address="local-table.$A$2:.$A${last}"/>{inside}</chart:axis>
                <chart:axis chart:dimension="y" chart:name="primary-y" chart:style-name="y"/>
                {series}<chart:wall chart:style-name="wall"/></chart:plot-area>
              <table:table table:name="local-table"><table:table-row><table:table-cell/>{head}
                </table:table-row>{table}</table:table>
              </chart:chart></office:chart></office:body></d>"#
        );
        let root = crate::xml::parse(text.as_bytes()).unwrap();
        chart(&root, None, false, None)
    }
}

fn draw(class: &str, plot: &str, lines: &[Line<'_>]) -> Option<Drawn> {
    let file = File {
        class,
        plot,
        lines,
        ..File::default()
    };
    file.read()
}

const NUMBERS: &str = r#"chart:data-label-number="value""#;
const STACKED: &str = r#"chart:stacked="true""#;
const SHARES: &str = r#"chart:stacked="true" chart:percentage="true""#;
const SECOND: &str = r#"chart:attached-axis="secondary-y""#;

/// The series with a name, with the values rounded.
fn named(drawn: &Drawn) -> Vec<(&str, Vec<Option<f64>>)> {
    let series = drawn.chart.series.iter().filter(|it| !it.name.is_empty());
    let round = |value: &Option<f64>| value.map(|value| (value * 1e4).round() / 1e4);
    series
        .map(|it| {
            let last = it.values.iter().rposition(Option::is_some);
            let own = &it.values[..last.map_or(0, |last| last + 1)];
            (it.name.as_str(), own.iter().map(round).collect())
        })
        .collect()
}

/// The numbers that stand on their own: the word, the place in the row, and the height.
fn numbers(drawn: &Drawn) -> Vec<(String, usize, f64)> {
    let own = |it: &&Series| it.data_labels == Some(true) && it.name.is_empty();
    let number = |series: &Series| {
        let at = series.values.iter().position(Option::is_some).unwrap();
        let value = series.values[at].unwrap();
        let word = numfmt::format(series.number_format.as_deref().unwrap(), value, None);
        (word, at, value)
    };
    drawn.chart.series.iter().filter(own).map(number).collect()
}

#[test]
fn a_ring_is_a_ring_if_its_series_are_circles() {
    let circle = r#"chart:class="chart:circle""#;
    let one: Line<'_> = (circle, "", "", &[10.0, 30.0]);
    let drawn = draw("ring", "", &[one]).unwrap();
    assert_eq!(drawn.chart.kind, ChartType::Doughnut);
    assert!(!drawn.is_simpler);
    assert!(
        draw("ring", "", &[one, one]).is_none(),
        "one circle for two rings"
    );
}

#[test]
fn the_text_has_what_a_circle_does_not_show() {
    let lines: [Line<'_>; 2] = [("", "", "", &[10.0, 30.0]), ("", "", "", &[5.0, 7.0])];
    let drawn = draw("circle", "", &lines).unwrap();
    assert_eq!(named(&drawn), [("Line 0", vec![Some(10.0), Some(30.0)])]);
    assert_eq!(drawn.others, ["Line 1 5 7"]);
    assert!(!drawn.is_simpler, "LibreOffice shows the first one too");
}

#[test]
fn each_part_of_a_column_has_its_number() {
    let lines: [Line<'_>; 2] = [
        ("", NUMBERS, "", &[10.0, 30.0]),
        ("", NUMBERS, "", &[20.0, -15.0]),
    ];
    let drawn = draw("bar", STACKED, &lines).unwrap();
    assert!(!drawn.is_simpler);
    assert_eq!(
        named(&drawn),
        [
            ("Line 1", vec![Some(30.0), Some(-15.0)]),
            ("Line 0", vec![Some(10.0), Some(30.0)])
        ]
    );
    let numbers = numbers(&drawn);
    let words: Vec<_> = numbers
        .iter()
        .map(|(word, at, _)| (word.as_str(), *at))
        .collect();
    assert_eq!(words, [("10", 0), ("30", 1), ("20", 0), ("-15", 1)]);
    // DeckCraft writes them above the place.
    for ((_, _, place), (low, high)) in
        numbers
            .iter()
            .zip([(0.0, 5.0), (0.0, 15.0), (10.0, 20.0), (-15.0, -7.5)])
    {
        assert!(
            (low..high).contains(place),
            "{place} between {low} and {high}"
        );
    }
    // They have no line in the legend, and the columns stand in one place.
    let hidden: Vec<_> = drawn.chart.legend_entries.iter().map(|it| it.idx).collect();
    assert_eq!(hidden, [2, 3, 4, 5]);
    assert_eq!(
        (drawn.chart.kind, drawn.chart.overlap),
        (ChartType::Combo, 1.0)
    );
}

#[test]
fn a_part_of_a_hundred_percent_has_its_number() {
    let look = r#"chart:data-label-number="percentage""#;
    let lines: [Line<'_>; 2] = [("", look, "", &[10.0]), ("", NUMBERS, "", &[-30.0])];
    let drawn = draw("bar", SHARES, &lines).unwrap();
    // As in LibreOffice, the part of a negative value has the same height.
    assert_eq!(
        named(&drawn),
        [("Line 1", vec![Some(1.0)]), ("Line 0", vec![Some(0.25)])]
    );
    let numbers = numbers(&drawn);
    let words: Vec<_> = numbers.iter().map(|it| it.0.as_str()).collect();
    assert_eq!(words, ["25%", "-30"]);
    assert_eq!(drawn.chart.y_max, Some(1.0));
    // The whole line of an area has no place for a number in DeckCraft.
    let area = draw("area", SHARES, &lines).unwrap();
    assert!(area.is_simpler);
    assert_eq!(area.others, ["Line 0 10", "Line 1 -30"]);
}

#[test]
fn a_number_without_a_place_is_in_the_text() {
    let lines: [Line<'_>; 2] = [("", NUMBERS, "", &[10.0, 5.0]), ("", NUMBERS, "", &[-20.0])];
    let lying = format!(r#"{STACKED} chart:vertical="true""#);
    let drawn = draw("bar", &lying, &lines).unwrap();
    assert!(drawn.is_simpler && numbers(&drawn).is_empty());
    assert_eq!(drawn.others, ["Line 0 10 5", "Line 1 -20"]);
    let many = vec![1.0; 600];
    let drawn = draw("bar", STACKED, &[("", NUMBERS, "", &many)]).unwrap();
    assert!(drawn.is_simpler && numbers(&drawn).is_empty());
}

#[test]
fn each_axis_has_sums_of_its_own() {
    let lines: [Line<'_>; 3] = [
        ("", "", "", &[10.0]),
        (SECOND, "", "", &[20.0]),
        ("", "", "", &[30.0]),
    ];
    for class in ["bar", "line", "area"] {
        let drawn = draw(class, STACKED, &lines).unwrap();
        let mut sums = named(&drawn);
        sums.sort_by_key(|it| it.0);
        assert_eq!(
            sums,
            [
                ("Line 0", vec![Some(10.0)]),
                ("Line 1", vec![Some(20.0)]),
                ("Line 2", vec![Some(40.0)])
            ],
            "{class}"
        );
        assert!(!drawn.is_simpler, "{class}");
        let second = drawn.chart.series.iter().filter(|it| it.secondary_axis);
        assert_eq!(second.count(), 1, "{class}");
    }
    assert!(
        draw("bar", "", &[lines[1], lines[1]]).is_none(),
        "nothing is on the first axis"
    );
    let lying = draw("bar", r#"chart:vertical="true""#, &lines).unwrap();
    assert!(lying.is_simpler, "DeckCraft has one axis for these");
}

#[test]
fn a_missing_value_is_what_the_file_wants() {
    let read = |class: &str, look: &str, values: &[f64]| {
        let drawn = draw(class, "", &[("", look, "", values)]).unwrap();
        let series = drawn.chart.series.iter();
        let ends = series.map(|it| it.values.iter().flatten().copied().collect::<Vec<_>>());
        ends.collect::<Vec<_>>()
    };
    let values = [1.0, 2.0, NO, 4.0];
    assert_eq!(read("line", "", &values), [vec![1.0, 2.0], vec![4.0]]);
    let zero = r#"chart:treat-empty-cells="use-zero""#;
    let across = r#"chart:treat-empty-cells="ignore""#;
    assert_eq!(read("line", zero, &values), [[1.0, 2.0, 0.0, 4.0]]);
    assert_eq!(read("line", across, &values), [[1.0, 2.0, 4.0]]);
    assert_eq!(read("area", "", &values), [[1.0, 2.0, 0.0, 4.0]]);
    assert_eq!(read("area", across, &values), [[1.0, 2.0, 4.0]]);
    // The last point stands alone. A line without symbols would not show it.
    let drawn = draw("line", "", &[("", "", "", &values)]).unwrap();
    let kinds: Vec<_> = drawn.chart.series.iter().map(|it| it.kind).collect();
    assert_eq!(kinds, [Some(ChartType::Line), Some(ChartType::LineMarkers)]);
    assert_eq!(
        drawn.chart.legend_entries.len(),
        1,
        "one line in the legend"
    );
    // DeckCraft would draw a line to the middle of the net.
    assert!(draw("radar", "", &[("", "", "", &values)]).is_none());
    assert!(draw("radar", zero, &[("", "", "", &values)]).is_some());
}

#[test]
fn no_point_stands_at_another_value() {
    let read = |class: &str, axis: &str| {
        let lines: [Line<'_>; 1] = [("", "", "", &[10.0, 0.0, 30.0])];
        let file = File {
            class,
            axis,
            lines: &lines,
            ..File::default()
        };
        file.read().unwrap().chart
    };
    let limits = r#"chart:minimum="5" chart:maximum="20""#;
    let line = read("line", limits);
    assert_eq!((line.y_min, line.y_max), (None, None));
    let wide = read("line", r#"chart:minimum="-5" chart:maximum="50""#);
    assert_eq!((wide.y_min, wide.y_max), (Some(-5.0), Some(50.0)));
    // A column is cut at the edge, as in LibreOffice.
    let bar = read("bar", limits);
    assert_eq!((bar.y_min, bar.y_max), (Some(5.0), Some(20.0)));
    // There is no zero on this axis, and the line goes on to the next point.
    let line = read("line", r#"chart:logarithmic="true""#);
    assert_eq!(line.series[0].values, [Some(10.0), None, Some(30.0)]);
}

#[test]
fn a_day_under_an_axis_is_a_date() {
    let day = |number: u32| {
        format!(
            r#"<table:table-cell office:value="{number}"><text:p>{number}</text:p></table:table-cell>"#
        )
    };
    let read = |attributes: &str, days: [u32; 3]| {
        let lines: [Line<'_>; 1] = [("", "", "", &[1.0, 2.0, 3.0])];
        let file = File {
            class: "line",
            names: (attributes, "<chartooo:date-scale/>", days.map(day).to_vec()),
            lines: &lines,
            ..File::default()
        };
        let drawn = file.read().unwrap();
        (drawn.chart.categories, drawn.is_simpler)
    };
    let date = r#"chart:style-name="day" chartooo:axis-type="date""#;
    let months = ["2020-01-01", "2020-02-01", "2020-03-01"].map(str::to_owned);
    assert_eq!(read(date, [43831, 43862, 43891]), (months.to_vec(), false));
    let found = r#"chart:style-name="day" chartooo:axis-type="auto""#;
    assert!(
        read(found, [43831, 43832, 43891]).1,
        "not the same time between them"
    );
    assert!(read(found, [43891, 43862, 43831]).1, "in another order");
    // Without the form of a date, these are only names.
    let years = read(r#"chartooo:axis-type="auto""#, [1990, 2000, 2020]);
    assert_eq!(
        years,
        (["1990", "2000", "2020"].map(str::to_owned).to_vec(), false)
    );
}

#[test]
fn points_need_an_axis_that_shows_their_numbers() {
    let read = |xs: &[f64], inside: &str| {
        let domain = r#"<chart:domain table:cell-range-address="local-table.$B$2:.$B$9"/>"#;
        let inside = if xs.is_empty() {
            inside.to_owned()
        } else {
            format!("{domain}{inside}")
        };
        let lines: [Line<'_>; 2] = [
            ("", "", &inside, xs),
            ("", "", &inside, &[10.0, 20.0, 40.0]),
        ];
        draw("scatter", "", &lines)
    };
    let trend = r#"<chart:regression-curve chart:style-name="line"/>"#;
    let drawn = read(&[], trend).unwrap();
    let last = drawn.chart.series.last().unwrap();
    assert_eq!(last.x_values, [Some(1.0), Some(2.0), Some(3.0)]);
    assert_eq!(last.trendlines.len(), 1, "a line through 1, 2 and 3");
    assert!(read(&[1.0, 2.0, 7.0], "").is_some());
    assert!(
        read(&[2016.0, 2018.0, 2020.0], "").is_none(),
        "one above the other"
    );
    assert!(read(&[0.01, 0.02, 0.05], "").is_none(), "0.0, 0.0 and 0.1");
}

#[test]
fn what_is_missing_has_a_line() {
    let read = |inside: &str| draw("bar", "", &[("", "", inside, &[1.0, 2.0])]).unwrap();
    assert!(!read("").is_simpler);
    for inside in [
        r#"<chart:regression-curve chart:style-name="mean"/>"#,
        r#"<chart:mean-value/>"#,
        r#"<chart:error-indicator chart:dimension="y"/>"#,
        r#"<chart:data-point loext:custom-label-field="Best"/>"#,
    ] {
        assert!(read(inside).is_simpler, "{inside}");
    }
}

#[test]
fn a_chart_with_opening_values_shows_them() {
    fn line(values: &[f64]) -> Line<'_> {
        ("", "", "", values)
    }
    let all: [Line<'_>; 5] = [
        line(&[10.0]),
        line(&[5.0]),
        line(&[20.0]),
        line(&[15.0]),
        line(&[1.0]),
    ];
    let read = |lines: &[Line<'_>]| {
        let chart = draw("stock", "", lines)?.chart;
        let values: Vec<_> = chart
            .series
            .iter()
            .map(|it| it.values[0].unwrap())
            .collect();
        Some((values, chart.up_down_bars))
    };
    // DeckCraft takes the high values before the low ones.
    assert_eq!(read(&all[1..4]), Some((vec![20.0, 5.0, 15.0], false)));
    assert_eq!(read(&all[..4]), Some((vec![10.0, 20.0, 5.0, 15.0], true)));
    assert_eq!(read(&all), None);
}

#[test]
fn only_known_things_are_drawn() {
    let one: Line<'_> = ("", "", "", &[1.0, 2.0]);
    assert!(draw("circle", "", &[("", "", "", &[1.0, -2.0])]).is_none());
    let look = r#"chart:tick-mark-position="at-axis" chart:angle-offset="30""#;
    assert!(!draw("circle", look, &[one]).unwrap().is_simpler);
    for plot in [
        r#"chart:something-new="1""#,
        r#"chart:interpolation="step-start""#,
        r#"chart:sort-by-x-values="true""#,
        r#"chart:vertical="true""#,
    ] {
        assert!(draw("line", plot, &[one]).is_none(), "{plot}");
    }
    assert!(
        draw(
            "line",
            "",
            &[(r#"chart:something-new="1""#, "", "", &[1.0])]
        )
        .is_none()
    );
    assert!(draw("line", "", &[("", "", "<chart:something-new/>", &[1.0])]).is_none());
    // Shares have another axis than the lines over them.
    let over: Line<'_> = (r#"chart:class="chart:line""#, "", "", &[1.0, 2.0]);
    assert!(draw("bar", SHARES, &[one, over]).is_none());
    assert!(draw("bar", STACKED, &[one, over]).is_some());
}

#[test]
fn a_series_has_the_color_of_its_place_in_the_file() {
    let one: Line<'_> = ("", "", "", &[1.0]);
    let drawn = draw("bar", STACKED, &[one, one]).unwrap();
    let color = |red, green, blue| Some(Fill::solid(ColorRef::rgb(Rgba::rgb(red, green, blue))));
    let first = drawn.chart.series.iter().find(|it| it.name == "Line 0");
    assert_eq!(first.unwrap().fill, color(0x00, 0x45, 0x86));
    let second = drawn.chart.series.iter().find(|it| it.name == "Line 1");
    assert_eq!(second.unwrap().fill, color(0xff, 0x42, 0x0e));
}

#[test]
fn a_chart_with_too_many_columns_is_only_in_the_text() {
    let read = |class: &str, count: usize| {
        // 21 series, because a series of these tests has 998 values at most.
        let values = vec![1.0; count];
        let lines: Vec<Line<'_>> = (0..21).map(|_| ("", "", "", &values[..])).collect();
        draw(class, "", &lines)
    };
    assert!(read("bar", 990).is_none());
    assert!(read("bar", 900).is_some());
    assert!(read("line", 990).is_some());
}

#[test]
fn a_fill_without_a_definition_hides_no_column() {
    let color = |red, green, blue| Some(Fill::solid(ColorRef::rgb(Rgba::rgb(red, green, blue))));
    let first = color(0x00, 0x45, 0x86);
    let read = |fill: &str| {
        let inside = format!(r#"/><style:graphic-properties {fill}"#);
        let drawn = draw("bar", "", &[("", &inside, "", &[1.0])]).unwrap();
        drawn.chart.series[0].fill.clone()
    };
    for fill in ["solid", "gradient", "hatch"] {
        let own = format!(r#"draw:fill="{fill}""#);
        assert_eq!(read(&own), first, "{fill}");
        let own = format!(r##"{own} draw:fill-color="#00aa00""##);
        assert_eq!(read(&own), color(0, 0xaa, 0), "{fill}");
    }
    assert_eq!(read(r#"draw:fill="none""#), Some(Fill::None));
}

#[test]
fn names_do_not_stand_on_each_other() {
    let read = |count: usize| draw("bar", "", &[("", "", "", &vec![1.0; count])]).unwrap();
    let few = read(9);
    assert!(few.chart.categories.iter().all(|name| !name.is_empty()));
    let many = read(90);
    let shown = many.chart.categories.iter().filter(|name| !name.is_empty());
    let shown = shown.count();
    assert!((5..45).contains(&shown), "{shown}");
    assert_eq!(many.others.len(), 90 - shown, "the text has the others");
    assert!(!many.is_simpler);
}

/// Behind the properties of a series, for its look.
const CLEAR: &str = r#"/><style:graphic-properties draw:fill="none""#;
/// LibreOffice does not write the word "solid".
const FAINT: &str = r##"/><style:graphic-properties draw:fill-color="#ff0000" draw:opacity="20%""##;

#[test]
fn a_hidden_part_of_a_stack_has_the_color_of_the_ground() {
    let gone = FAINT.replace("20%", "0%");
    let read = |class: &str, plot: &str, looks: [&str; 3], ground: &str| {
        let values: &[f64] = &[1.0, 2.0];
        let lines = looks.map(|look| ("", look, "", values));
        let file = File {
            class,
            plot,
            ground: r#"draw:fill="none""#,
            wall: ground,
            lines: &lines,
            ..File::default()
        };
        let drawn = file.read()?;
        let first = drawn.chart.series.iter().find(|it| it.name == "Line 0");
        Some((first?.fill.clone()?, drawn.is_simpler))
    };
    let solid = |color| Fill::solid(ColorRef::rgb(color));
    let gray = r##"draw:fill="solid" draw:fill-color="#808080""##;
    for hidden in [CLEAR, &gone] {
        for plot in [STACKED, SHARES] {
            let looks = [hidden, "", ""];
            let on_gray = Some((solid(Rgba::rgb(128, 128, 128)), false));
            assert_eq!(read("bar", plot, looks, gray), on_gray);
            // The file does not say what is behind the columns.
            let white = Some((solid(Rgba::WHITE), true));
            assert_eq!(read("bar", plot, looks, r#"draw:fill="none""#), white);
            let usual = Some((solid(Rgba::rgb(0xd9, 0xd9, 0xd9)), false));
            assert_eq!(read("bar", plot, looks, ""), usual);
            // An area shows a little of what is behind it.
            assert_eq!(read("area", plot, looks, gray), None);
        }
        // Nothing stands on it, and DeckCraft would give an area a color.
        let looks = ["", "", hidden];
        assert!(matches!(read("bar", STACKED, looks, ""), Some((_, false))));
        let seen = read("area", "", [hidden, "", ""], "").unwrap();
        assert!(matches!(seen, (Fill::Solid { color }, false) if values::seen(&color).a == 0));
    }
    let pale = Some((solid(Rgba::rgb(153, 102, 102)), false));
    let mixed = read("bar", STACKED, [FAINT, "", ""], gray);
    assert_eq!(mixed, pale);
    let (own, _) = read("bar", "", [FAINT, "", ""], gray).unwrap();
    let see_through = Rgba {
        a: 51,
        ..Rgba::rgb(255, 0, 0)
    };
    assert_eq!(own, solid(see_through));
}

#[test]
fn a_hidden_part_covers_the_columns_of_the_first_axis() {
    let read = |hidden: &str, other: &str| {
        let lines: [Line<'_>; 3] = [
            (hidden, CLEAR, "", &[1.0, 2.0]),
            (hidden, "", "", &[1.0, 2.0]),
            (other, "", "", &[5.0, 6.0]),
        ];
        draw("bar", STACKED, &lines).map(|drawn| drawn.is_simpler)
    };
    assert_eq!(read(SECOND, ""), None);
    // The second axis comes over the first one.
    assert_eq!(read("", SECOND), Some(false));
    let line = format!(r#"chart:class="chart:line" {SECOND}"#);
    assert_eq!(read("", &line), Some(false));
}

#[test]
fn a_ground_that_the_file_does_not_name_is_the_one_of_libreoffice() {
    let read = |class: &str, ground: &str, wall: &str| {
        let file = File {
            class,
            ground,
            wall,
            lines: &[("", "", "", &[1.0, 2.0])],
            ..File::default()
        };
        let chart = file.read().unwrap().chart;
        (chart.chart_fill.unwrap(), chart.plot_fill.unwrap())
    };
    let solid = |color| Fill::solid(ColorRef::rgb(color));
    let gray = solid(Rgba::rgb(0xd9, 0xd9, 0xd9));
    let (none, stroke) = (r#"draw:fill="none""#, r#"draw:stroke="none""#);
    let white = solid(Rgba::WHITE);
    assert_eq!(read("bar", stroke, stroke), (white.clone(), gray));
    assert_eq!(read("bar", none, none), (Fill::None, Fill::None));
    // The color goes with every fill, also with none.
    let off = r##"draw:fill="none" draw:fill-color="#112233""##;
    assert_eq!(read("bar", off, off), (Fill::None, Fill::None));
    let blue = r##"draw:fill-color="#112233""##;
    let own = solid(Rgba::rgb(0x11, 0x22, 0x33));
    assert_eq!(read("bar", blue, blue), (own.clone(), own));
    let faint = r#"draw:opacity="20%""#;
    let pale = Fill::solid(crate::values::faded(Rgba::WHITE, 0.2));
    assert_eq!(read("bar", faint, none), (pale, Fill::None));
    // Nothing is behind a circle or a net.
    for class in ["circle", "ring", "radar", "filled-radar"] {
        assert_eq!(read(class, "", blue), (white.clone(), Fill::None));
    }
}

#[test]
fn a_hidden_part_of_a_circle_has_no_color() {
    let points = r#"<chart:data-point/><chart:data-point chart:style-name="s0"/>"#;
    let lines: [Line<'_>; 1] = [("", CLEAR, points, &[1.0, 2.0, 3.0])];
    let chart = draw("circle", "", &lines).unwrap().chart;
    let colors = &chart.series[0].point_fills;
    let opacity = |at: usize| match colors.iter().find(|(own, _)| *own == at) {
        Some((_, Fill::Solid { color })) => Some(values::seen(color).a),
        _ => None,
    };
    assert_eq!(
        [opacity(0), opacity(1), opacity(2)],
        [Some(255), Some(0), Some(255)]
    );
}

#[test]
fn a_point_can_have_the_color_of_its_series_with_another_opacity() {
    let point = r#"<chart:data-point/><chart:data-point chart:style-name="s1"/>"#;
    let red = r##"/><style:graphic-properties draw:fill-color="#ff0000""##;
    let pale = r#"/><style:graphic-properties draw:opacity="40%""#;
    let lines: [Line<'_>; 2] = [("", red, point, &[1.0, 2.0]), ("", pale, "", &[3.0, 4.0])];
    let chart = draw("bar", "", &lines).unwrap().chart;
    let color = Rgba {
        a: 102,
        ..Rgba::rgb(255, 0, 0)
    };
    let color = Fill::solid(ColorRef::rgb(color));
    assert_eq!(chart.series[0].point_fills, [(1, color)]);
}

#[test]
fn points_without_a_line_stay_points() {
    const NO_LINE: &str = r#"/><style:graphic-properties draw:stroke="none""#;
    let read = |properties: &str, inside: &str| {
        let look = format!("{properties}{NO_LINE}");
        let drawn = draw("line", "", &[("", &look, inside, &[1.0, NO, 3.0, 4.0])]).unwrap();
        (drawn.chart, drawn.is_simpler)
    };
    // For example the numbers above a stack.
    let (chart, is_simpler) = read(NUMBERS, "");
    assert_eq!((chart.series.len(), is_simpler), (2, false));
    for series in &chart.series {
        let line = series.line.as_ref().and_then(|line| line.fill.clone());
        assert!(matches!(line, Some(Fill::Solid { color }) if values::seen(&color).a == 0));
        assert_eq!(series.marker.as_deref(), Some("none"));
        assert_eq!(series.data_labels, Some(true));
    }
    let symbols = r#"chart:symbol-type="automatic""#;
    let (chart, is_simpler) = read(symbols, "");
    assert_eq!((chart.series.len(), is_simpler), (3, false));
    let values = chart
        .series
        .iter()
        .map(|it| it.values.iter().flatten().count());
    assert!(values.eq([1, 1, 1]));
    assert_eq!(chart.legend_entries.len(), 2);
    // The trend line needs all points.
    let trend = r#"<chart:regression-curve chart:style-name="line"/>"#;
    let look = format!("{symbols}{NO_LINE}");
    let drawn = draw("line", "", &[("", &look, trend, &[1.0, 3.0, 4.0])]).unwrap();
    assert_eq!((drawn.chart.series.len(), drawn.is_simpler), (1, true));
}

#[test]
fn a_number_outside_of_the_axis_is_in_no_other_part() {
    let read = |axis: &str| {
        let lines: &[Line<'_>] = &[
            ("", NUMBERS, "", &[10.0, 20.0]),
            ("", NUMBERS, "", &[30.0, 5.0]),
        ];
        let (class, plot) = ("bar", STACKED);
        let file = File {
            class,
            plot,
            axis,
            lines,
            ..File::default()
        };
        file.read().unwrap()
    };
    assert_eq!(numbers(&read("")).len(), 4);
    let cut = read(r#"chart:minimum="15" chart:maximum="45""#);
    assert!(cut.is_simpler && numbers(&cut).is_empty());
    assert_eq!(cut.others, ["Line 0 10 20", "Line 1 30 5"]);
    assert_eq!(numbers(&read(r#"chart:minimum="0""#)).len(), 4);
}

#[test]
fn a_trend_over_days_has_no_equation() {
    let read = |kind: &str, trend: &str| {
        let day = |day: u32| {
            format!(
                r#"<table:table-cell office:value="{day}"><text:p>{day}</text:p></table:table-cell>"#
            )
        };
        let look = format!(r#"chart:regression-type="{trend}""#);
        let curve = r#"<chart:regression-curve chart:style-name="s1"><chart:equation
            chart:display-equation="true" chart:display-r-square="true"/></chart:regression-curve>"#;
        let lines: &[Line<'_>] = &[
            ("", "", curve, &[10.0, 30.0, 40.0]),
            ("", &look, "", &[1.0, 2.0, 3.0]),
        ];
        let names = format!(r#"chart:style-name="day" chartooo:axis-type="{kind}""#);
        let days = [45000, 45001, 45002].map(day).to_vec();
        let file = File {
            class: "bar",
            names: (&names, "", days),
            lines,
            ..File::default()
        };
        let mut drawn = file.read().unwrap();
        let trends = std::mem::take(&mut drawn.chart.series[0].trendlines);
        let shown = trends.iter().map(|it| it.disp_eq || it.disp_r_sqr);
        (shown.collect::<Vec<_>>(), drawn.is_simpler)
    };
    assert_eq!(read("text", "linear"), (vec![true], false));
    assert_eq!(read("date", "linear"), (vec![false], true));
    // The line has another way over 45000 than over 1.
    assert_eq!(read("text", "logarithmic"), (vec![true], false));
    assert_eq!(read("date", "logarithmic"), (vec![], true));
}

#[test]
fn a_series_without_an_address_is_not_an_empty_chart() {
    let lines: &[Line<'_>] = &[("", "", "", &[1.0, 2.0]), ("", "", "", &[3.0, 4.0])];
    assert!(draw("bar", "", lines).is_some());
    let text = r#"<d><office:body><office:chart><chart:chart chart:class="chart:bar"><chart:plot-area>
        <chart:series/></chart:plot-area><table:table table:name="local-table"><table:table-row>
        <table:table-cell/><table:table-cell office:value="1"/></table:table-row></table:table>
        </chart:chart></office:chart></office:body></d>"#;
    let read = |text: &str| {
        let root = crate::xml::parse(text.as_bytes()).unwrap();
        chart(&root, None, false, None).is_some()
    };
    assert!(!read(text));
    // LibreOffice writes a series without values like this.
    assert!(read(
        &text.replace(r#"office:value="1""#, r#"office:value="NaN""#)
    ));
    let own = r#"<chart:series chart:values-cell-range-address="local-table.B1"/>"#;
    assert!(read(&text.replace("<chart:series/>", own)));
}

#[test]
fn a_stock_chart_has_all_prices_under_their_names() {
    let read = |look: &str, values: &[[f64; 3]]| {
        let lines: Vec<Line<'_>> = values.iter().map(|own| ("", "", "", &own[..])).collect();
        let file = File {
            class: "stock",
            names: (look, "", Vec::new()),
            lines: &lines,
            ..File::default()
        };
        file.read().is_some()
    };
    let whole = [
        [5.0, 6.0, 7.0],
        [2.0, 3.0, 4.0],
        [9.0, 8.0, 9.0],
        [4.0, 5.0, 6.0],
    ];
    assert!(read("", &whole) && read("", &whole[1..]));
    let back = r#"chart:style-name="back""#;
    assert!(!read(back, &whole) && !read(back, &whole[1..]));
    // A day without any price is a holiday.
    assert!(read("", &whole.map(|[first, _, last]| [first, NO, last])));
    let mut open = whole;
    open[0][1] = NO;
    assert!(!read("", &open));
    // Only the low and the high ones.
    let two = [whole[1], whole[2], [NO; 3]];
    assert!(read("", &two));
    assert!(!read("", &[two[0], two[2], two[1]]));
}

#[test]
fn a_series_can_be_left_out_of_the_legend() {
    let lines: &[Line<'_>] = &[
        ("", "", "", &[1.0]),
        (r#"loext:hide-legend="true""#, "", "", &[3.0]),
    ];
    for class in ["bar", "line"] {
        let chart = draw(class, "", lines).unwrap().chart;
        let hidden: Vec<_> = chart.legend_entries.iter().map(|entry| entry.idx).collect();
        assert_eq!(hidden, [1], "{class}");
        assert_eq!(chart.series[1].name, "Line 1");
        // One point is seen only with its symbol.
        assert_eq!(chart.series[1].marker.is_none(), class == "line");
    }
}

#[test]
fn an_address_finds_its_cells_with_every_name() {
    let text = r#"<d><office:body><office:chart><chart:chart chart:class="chart:bar"><chart:plot-area>
        <chart:series chart:values-cell-range-address="ADDRESS"/></chart:plot-area>
        <table:table table:name="NAME"><table:table-row><table:table-cell/>
          <table:table-cell office:value="1"/><table:table-cell office:value="2"/>
        </table:table-row></table:table></chart:chart></office:chart></office:body></d>"#;
    let sheets = |address: &str, _: bool| {
        let value = (address == "'My data'.B1:.C1").then_some(9.0)?;
        let text = String::new();
        Some(vec![vec![Cell {
            value: Some(value),
            text,
        }]])
    };
    let values = |name: &str, address: &str, sheets: Option<&Sheets<'_>>| {
        let text = text.replace("NAME", name).replace("ADDRESS", address);
        let root = crate::xml::parse(text.as_bytes()).unwrap();
        let drawn = chart(&root, None, false, sheets)?;
        Some(drawn.chart.series[0].values.clone())
    };
    let own = Some(vec![Some(1.0), Some(2.0)]);
    assert_eq!(values("local-table", "local-table.B1:.C1", None), own);
    assert_eq!(values("It's mine", "$'It''s mine'.B1:.C1", None), own);
    // On a slide there is no other table.
    let other = "'My data'.B1:.C1";
    assert_eq!(values("local-table", other, None), own);
    let sheets: Option<&Sheets<'_>> = Some(&sheets);
    assert_eq!(values("local-table", other, sheets), Some(vec![Some(9.0)]));
    assert_eq!(values("local-table", "local-table.B1:.C1", sheets), own);
    assert_eq!(values("local-table", "Gone.B1:.C1", sheets), None);
}

#[test]
fn a_chart_that_reads_the_same_cells_too_often_is_not_drawn() {
    let read = |count: usize| {
        let series = r#"<chart:series chart:values-cell-range-address="Data.A1"/>"#;
        let text = format!(
            r#"<d><office:body><office:chart><chart:chart chart:class="chart:line"><chart:plot-area>{}
            </chart:plot-area></chart:chart></office:chart></office:body></d>"#,
            series.repeat(count)
        );
        let root = crate::xml::parse(text.as_bytes()).unwrap();
        let sheets = |_: &str, _: bool| {
            let cell = Cell {
                value: Some(1.0),
                text: String::new(),
            };
            Some(vec![vec![cell]; 150_000])
        };
        chart(&root, None, false, Some(&sheets)).is_some()
    };
    assert!(read(3));
    assert!(!read(4));
}
