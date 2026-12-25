//! Lengths, colors and lists of numbers, as OpenDocument writes them.

use craft_odf::units;
use craft_xml::El;
use deckcraft_model::{ColorRef, ColorTransform, Rgba};

/// Nothing on a page is farther away than this, in points. It keeps the numbers
/// of a hostile file small enough to calculate with.
const FARTHEST: f64 = 1e6;

/// A length in points.
pub fn length(text: &str) -> Option<f64> {
    let text = text.trim();
    // Old programs write a zero without a unit.
    let points = units::length_pt(text).or_else(|| (text == "0").then_some(0.0))?;
    Some(points.clamp(-FARTHEST, FARTHEST))
}

/// `50%` is 0.5.
pub fn percent(text: &str) -> Option<f64> {
    units::percent(text).map(|value| value.clamp(-1e4, 1e4))
}

pub fn color(text: &str) -> Option<Rgba> {
    let rgb = units::rgb(text)?;
    let part = |shift: u32| u8::try_from(rgb >> shift & 0xff).unwrap_or_default();
    Some(Rgba::rgb(part(16), part(8), part(0)))
}

/// A color that lets a part of the ground through. 1 is a solid one.
pub fn faded(color: Rgba, opacity: f64) -> ColorRef {
    let color = ColorRef::rgb(color);
    if opacity >= 1.0 {
        return color;
    }
    color.with(ColorTransform::Alpha(
        (opacity.max(0.0) * 100_000.0).round() as i32,
    ))
}

/// Numbers with spaces or commas between them. `1-2` are two numbers, and so are
/// `.5.5`, as in the paths of SVG.
pub fn numbers(text: &str) -> Vec<f64> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) =
        rest.find(|letter: char| letter.is_ascii_digit() || "+-.".contains(letter))
    {
        rest = &rest[start..];
        let end = end_of_number(rest);
        found.extend(number(&rest[..end]));
        rest = &rest[end.max(1)..];
    }
    found
}

pub fn number(text: &str) -> Option<f64> {
    let value: f64 = text.trim().parse().ok()?;
    value.is_finite().then(|| value.clamp(-1e12, 1e12))
}

/// The text of a cell or a field that has only its value. Programs that write one
/// count on the reader to make the text.
pub fn saved(element: &El) -> Option<String> {
    let get = |names: [&str; 2]| names.iter().find_map(|name| element.attr(name));
    let text = if let Some(text) = get(["office:string-value", "text:string-value"]) {
        text.to_owned()
    } else if let Some(date) = get(["office:date-value", "text:date-value"]) {
        let (day, _) = date.split_once('T').unwrap_or((date, ""));
        let is_day = element.name == "text:date";
        if is_day {
            day.to_owned()
        } else {
            date.replacen('T', " ", 1)
        }
    } else if let Some(time) = get(["office:time-value", "text:time-value"]) {
        let time = time.trim();
        duration(time).unwrap_or_else(|| {
            time.split_once('T')
                .map_or(time, |(_, time)| time)
                .to_owned()
        })
    } else if let Some(value) = element.attr("office:boolean-value") {
        value.to_owned()
    } else {
        let value = element.attr("office:value")?;
        match element.attr("office:value-type") {
            Some("percentage") => {
                // The product can have a small error at its end.
                let value = format!("{:.11e}", number(value)? * 100.0);
                format!("{}%", value.parse::<f64>().ok()?)
            }
            Some("currency") => {
                let currency = element.attr("office:currency").unwrap_or_default();
                format!("{value} {currency}")
            }
            _ => value.to_owned(),
        }
    };
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// An hour and five minutes are `PT1H5M`, or `PT01H05M00S`. A part that is 0 can
/// be missing.
fn duration(text: &str) -> Option<String> {
    let (sign, text) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (days, time) = text.strip_prefix('P')?.split_once('T')?;
    let days = match days.strip_suffix('D') {
        Some(days) => days.parse::<u32>().ok()?,
        None if days.is_empty() => 0,
        None => return None,
    };
    let mut rest = time;
    let mut part = |unit: char| {
        let Some((part, after)) = rest.split_once(unit) else {
            return Some("0");
        };
        rest = after;
        let is_number = |letter: char| letter.is_ascii_digit() || matches!(letter, '.' | ',');
        (!part.is_empty() && part.chars().all(is_number)).then_some(part)
    };
    let (hours, minutes, seconds) = (part('H')?, part('M')?, part('S')?);
    let hours = u64::from(days) * 24 + u64::from(hours.parse::<u32>().ok()?);
    let gap = if seconds.starts_with(|it: char| it.is_ascii_digit())
        && seconds.split(['.', ',']).next()?.len() < 2
    {
        "0"
    } else {
        ""
    };
    rest.is_empty()
        .then(|| format!("{sign}{hours:02}:{minutes:0>2}:{gap}{seconds}"))
}

/// How many bytes at the start belong to one number.
pub fn end_of_number(text: &str) -> usize {
    let bytes = text.as_bytes();
    let digits = |mut at: usize| {
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        at
    };
    let sign = |at: usize| at + usize::from(matches!(bytes.get(at), Some(b'+' | b'-')));
    let mut end = digits(sign(0));
    if bytes.get(end) == Some(&b'.') {
        end = digits(end + 1);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let start = sign(end + 1);
        let last = digits(start);
        if last > start {
            end = last;
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_may_touch_each_other() {
        assert_eq!(numbers("1 2,3"), [1.0, 2.0, 3.0]);
        assert_eq!(numbers("1-2.5.5e1-"), [1.0, -2.5, 5.0]);
        assert_eq!(numbers(" -, x + 7"), [7.0]);
        assert_eq!(numbers("1e999"), Vec::<f64>::new());
    }

    #[test]
    fn a_saved_percentage_has_no_error_at_its_end() {
        let shown = |value: &str| {
            let cell = format!(
                r#"<table:table-cell office:value-type="percentage" office:value="{value}"/>"#
            );
            saved(&crate::xml::parse(cell.as_bytes()).unwrap()).unwrap()
        };
        assert_eq!(shown("0.07"), "7%");
        assert_eq!(shown("0.0725"), "7.25%");
        assert_eq!(shown("-1"), "-100%");
        assert_eq!(shown("0.333333333333333"), "33.3333333333%");
    }

    #[test]
    fn a_saved_time_has_all_of_its_parts() {
        let shown = |value: &str| {
            let cell = format!(r#"<table:table-cell office:time-value="{value}"/>"#);
            saved(&crate::xml::parse(cell.as_bytes()).unwrap()).unwrap()
        };
        assert_eq!(shown("PT01H05M00S"), "01:05:00");
        assert_eq!(shown("PT30M"), "00:30:00");
        assert_eq!(shown("PT5S"), "00:00:05");
        assert_eq!(shown("PT1H2.5S"), "01:00:02.5");
        assert_eq!(shown("-P2DT3H"), "-51:00:00");
        // Of a field. What nobody can read stays as it is.
        assert_eq!(shown("2013-12-23T10:20:00"), "10:20:00");
        assert_eq!(shown("10:20:00"), "10:20:00");
        assert_eq!(shown("PxTyH"), "yH");
    }

    #[test]
    fn a_length_is_never_endless() {
        assert_eq!(length("1in"), Some(72.0));
        assert_eq!(length("0"), Some(0.0));
        assert_eq!(length("99999999999cm"), Some(FARTHEST));
        assert_eq!(length("infcm"), None);
        assert_eq!(length("12"), None);
    }

    #[test]
    fn a_color_can_let_the_ground_through() {
        let red = color("#ff0000").unwrap();
        assert_eq!(faded(red, 1.0).mods, []);
        assert_eq!(faded(red, 0.25).mods, [ColorTransform::Alpha(25_000)]);
        assert_eq!(color("transparent"), None);
    }
}
