//! Outlines: the paths and points of drawn objects, and where they stand.

use craft_xml::El;
use deckcraft_geom::preset::FillMode;
use deckcraft_model::CustomPath;
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape as _, Vec2};

use crate::values::{end_of_number, length, number, numbers};

/// More steps of a `draw:transform` are a mistake.
const MOST_STEPS: usize = 100;

/// The points of `draw:points`.
pub fn polygon(points: &str, is_closed: bool) -> BezPath {
    let points = numbers(points);
    let mut path = BezPath::new();
    for (at, &[x, y]) in points.as_chunks::<2>().0.iter().enumerate() {
        let point = Point::new(x, y);
        if at == 0 {
            path.move_to(point);
        } else {
            path.line_to(point);
        }
    }
    if is_closed && !path.is_empty() {
        path.close_path();
    }
    path
}

/// A polygon with equal sides, or a star, in a box with the sides 1.
pub fn regular(corners: usize, sharpness: Option<f64>) -> BezPath {
    let corners = corners.clamp(3, 1000);
    let inside = sharpness.map(|sharpness| 1.0 - sharpness.clamp(0.0, 1.0));
    let count = if inside.is_some() {
        corners * 2
    } else {
        corners
    };
    let mut path = BezPath::new();
    for at in 0..count {
        let turn = std::f64::consts::TAU * at as f64 / count as f64;
        let radius = 0.5 * inside.filter(|_| at % 2 == 1).unwrap_or(1.0);
        let point = Point::new(0.5 + radius * turn.sin(), 0.5 - radius * turn.cos());
        if at == 0 {
            path.move_to(point);
        } else {
            path.line_to(point);
        }
    }
    path.close_path();
    path
}

/// The box that `svg:viewBox` names.
pub fn view_box(element: &El) -> Option<Rect> {
    let sides = numbers(element.attr("svg:viewBox")?);
    let &[x, y, width, height] = sides.as_slice() else {
        return None;
    };
    (width >= 0.0 && height >= 0.0).then(|| Rect::new(x, y, x + width, y + height))
}

/// Moves what stands in `from` into a box of this size. A line has a box without
/// a width or without a height.
pub fn fit(from: Rect, width: f64, height: f64) -> Affine {
    let factor = |to: f64, from: f64| if from > 0.0 { to / from } else { 1.0 };
    let (x, y) = (factor(width, from.width()), factor(height, from.height()));
    Affine::scale_non_uniform(x, y) * Affine::translate(-from.origin().to_vec2())
}

/// `draw:transform`. The steps happen one after the other, from the left.
pub fn transform(text: &str) -> Affine {
    let mut all = Affine::IDENTITY;
    let steps = text.split(')').take(MOST_STEPS);
    for (name, values) in steps.filter_map(|step| step.split_once('(')) {
        let name = name.trim_matches(|letter: char| letter.is_whitespace() || letter == ',');
        let values: Vec<_> = values
            .split(|letter: char| letter.is_whitespace() || letter == ',')
            .filter(|value| !value.is_empty())
            .collect();
        let plain = |at: usize| values.get(at).and_then(|value| number(value));
        let long = |at: usize| values.get(at).and_then(|value| length(value));
        let step = match name {
            // OpenDocument turns to the left, and the axis of kurbo goes down.
            "rotate" => plain(0).map(|angle| Affine::rotate(-angle)),
            "translate" => long(0).map(|x| Affine::translate((x, long(1).unwrap_or(0.0)))),
            "scale" => plain(0).map(|x| Affine::scale_non_uniform(x, plain(1).unwrap_or(x))),
            "skewX" => plain(0).map(|angle| Affine::new([1.0, 0.0, -angle.tan(), 1.0, 0.0, 0.0])),
            "skewY" => plain(0).map(|angle| Affine::new([1.0, -angle.tan(), 0.0, 1.0, 0.0, 0.0])),
            "matrix" => (|| {
                let part = |at| plain(at);
                let parts = [part(0)?, part(1)?, part(2)?, part(3)?, long(4)?, long(5)?];
                Some(Affine::new(parts))
            })(),
            _ => None,
        };
        all = step.unwrap_or(Affine::IDENTITY) * all;
    }
    if all.is_finite() {
        all
    } else {
        Affine::IDENTITY
    }
}

/// `svg:d`. A mistake ends the path.
pub fn svg(text: &str) -> BezPath {
    if let Ok(path) = BezPath::from_svg(text) {
        return path;
    }
    // The reader of kurbo gives nothing for a path with a mistake, so look for
    // the longest start that it accepts, at the start of a command.
    let starts = text
        .match_indices(|letter: char| letter.is_ascii_alphabetic() && !matches!(letter, 'e' | 'E'));
    let starts: Vec<usize> = starts.map(|(at, _)| at).collect();
    let good = starts.partition_point(|&at| BezPath::from_svg(&text[..at]).is_ok());
    let end = good.checked_sub(1).map_or(0, |last| starts[last]);
    BezPath::from_svg(&text[..end]).unwrap_or_default()
}

/// The path in the form of DeckCraft, in a box of this size.
pub fn custom(path: &BezPath, width: f64, height: f64) -> CustomPath {
    use std::fmt::Write as _;

    let mut text = String::new();
    let mut add = |letter: char, points: &[Point]| {
        text.push(letter);
        for point in points {
            // Writing into a text cannot fail.
            let _ = write!(text, " {:.3} {:.3}", point.x, point.y);
        }
        text.push(' ');
    };
    for step in path.elements() {
        match *step {
            PathEl::MoveTo(to) => add('M', &[to]),
            PathEl::LineTo(to) => add('L', &[to]),
            PathEl::QuadTo(by, to) => add('Q', &[by, to]),
            PathEl::CurveTo(by, and, to) => add('C', &[by, and, to]),
            PathEl::ClosePath => add('Z', &[]),
        }
    }
    CustomPath {
        w: width,
        h: height,
        d: text,
        fill: FillMode::Norm,
        stroke: true,
    }
}

/// The box around a path. A path without a length has a box too.
pub fn bounds(path: &BezPath) -> Option<Rect> {
    let bounds = path.bounding_box();
    (!path.is_empty() && bounds.is_finite()).then_some(bounds)
}

pub fn is_closed(path: &BezPath) -> bool {
    path.elements().contains(&PathEl::ClosePath)
}

/// How a transformed box stands on the page: its place without the turn, and
/// the turn to the right in degrees. Nothing if the transformation also bends it.
pub fn turned(transform: Affine, width: f64, height: f64) -> Option<(Rect, f64)> {
    let [a, b, c, d, _, _] = transform.as_coeffs();
    let (across, down) = (Vec2::new(a, b), Vec2::new(c, d));
    let (x, y) = (across.hypot(), down.hypot());
    let is_square = across.dot(down).abs() <= 1e-4 * x * y;
    if !is_square || transform.determinant() <= 0.0 {
        return None;
    }
    let middle = transform * Point::new(width / 2.0, height / 2.0);
    let size = kurbo::Size::new(width * x, height * y);
    let place = Rect::from_center_size(middle, size);
    Some((place, across.angle().to_degrees()))
}

/// The commands of an enhanced path, and the words between them. A letter can
/// stand directly before a number.
pub fn words(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let end = match first {
            '0'..='9' | '+' | '-' | '.' => end_of_number(rest).max(1),
            // `?f3` and `$0`.
            '?' | '$' => {
                let is_name = |letter: char| letter.is_alphanumeric() || letter == '_';
                let name = &rest[1..];
                1 + name.find(|letter| !is_name(letter)).unwrap_or(name.len())
            }
            _ if first.is_ascii_uppercase() => 1,
            _ if first.is_alphabetic() => rest
                .find(|letter: char| !letter.is_alphabetic())
                .unwrap_or(rest.len()),
            _ => {
                rest = &rest[first.len_utf8()..];
                continue;
            }
        };
        words.push(&rest[..end]);
        rest = &rest[end..];
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn same(point: Point, x: f64, y: f64) {
        assert!(point.distance(Point::new(x, y)) < 0.01, "{point:?}");
    }

    #[test]
    fn a_transformation_goes_step_by_step() {
        // A quarter to the left around the corner, and then to its place.
        let quarter = transform("rotate (1.5707963) translate (1in 2in)");
        same(quarter * Point::new(0.0, 0.0), 72.0, 144.0);
        same(quarter * Point::new(10.0, 0.0), 72.0, 134.0);
        let (place, turn) = turned(quarter, 20.0, 10.0).unwrap();
        assert!((turn + 90.0).abs() < 0.01, "{turn}");
        same(place.center(), 77.0, 134.0);
        assert!(turned(transform("skewX (0.5)"), 20.0, 10.0).is_none());
        assert!(turned(transform("scale (-1 1)"), 20.0, 10.0).is_none());
        assert_eq!(
            transform("rotate(nan) nonsense(1) translate"),
            Affine::IDENTITY
        );
    }

    #[test]
    fn a_path_ends_at_its_mistake() {
        let whole = svg("M0 0l10 10z");
        assert_eq!(whole.elements().len(), 3);
        assert_eq!(svg("M0 0L10 10L20 20L nonsense").elements().len(), 3);
        assert!(svg("nonsense").is_empty());
    }

    #[test]
    fn letters_and_numbers_of_a_path_need_no_space() {
        assert_eq!(
            words("M10-5L ?f0 $1 left Z N"),
            ["M", "10", "-5", "L", "?f0", "$1", "left", "Z", "N"]
        );
        assert_eq!(words("\u{e4}!?\u{20ac}"), ["\u{e4}", "?"]);
    }

    #[test]
    fn a_star_has_twice_as_many_corners() {
        assert_eq!(regular(5, None).elements().len(), 6);
        assert_eq!(regular(5, Some(0.5)).elements().len(), 11);
        assert_eq!(regular(usize::MAX, None).elements().len(), 1001);
    }
}
