//! Lines as forms, because a line can hide a part of a photo.

use deckcraft_model::style::{LineCap, LineJoin};
use kurbo::{
    BezPath, Cap, CubicBez, Join, Line, ParamCurve as _, ParamCurveArclen as _, PathEl, PathSeg,
    Point, QuadBez, Stroke, StrokeOpts,
};

/// The usual one of PowerPoint.
pub const MITER_LIMIT: f64 = 8.0;

/// A line with more parts has several outlines.
const MOST_PARTS: usize = 64;

pub fn style(width: f64, cap: LineCap, join: LineJoin) -> Stroke {
    Stroke::new(width)
        .with_caps(match cap {
            LineCap::Flat => Cap::Butt,
            LineCap::Round => Cap::Round,
            LineCap::Square => Cap::Square,
        })
        .with_join(match join {
            LineJoin::Round => Join::Round,
            LineJoin::Bevel => Join::Bevel,
            LineJoin::Miter => Join::Miter,
        })
        .with_miter_limit(MITER_LIMIT)
}

pub fn outline(path: &BezPath, style: &Stroke, tolerance: f64) -> BezPath {
    kurbo::stroke(path.iter(), style, &StrokeOpts::default(), tolerance)
}

/// Together they are the line, and none is larger than it. Somebody can go over the same
/// place hundreds of times with a pen, and the work for one outline of all that grows
/// with the square of its parts. Each outline has the last part of the one before it, so
/// that the corner between them is complete.
pub fn outlines(path: &BezPath, style: &Stroke, tolerance: f64) -> Vec<BezPath> {
    let ways = ways(path);
    if ways.iter().map(|way| way.parts.len()).sum::<usize>() <= MOST_PARTS {
        return vec![outline(path, style, tolerance)];
    }
    let mut outlines = Vec::new();
    for mut way in ways {
        // Without corners it is only its two ends.
        way.is_closed &= !way.is_dot();
        if way.is_closed {
            way.parts.extend(way.parts.first().copied());
        }
        let last = way.parts.len().saturating_sub(1);
        for start in (0..last.max(1)).step_by(MOST_PARTS - 1) {
            let end = (start + MOST_PARTS).min(way.parts.len());
            // The end of a piece in the middle must not be longer than the line.
            let cap = |is_end: bool, cap| {
                if is_end && !way.is_closed {
                    cap
                } else {
                    Cap::Butt
                }
            };
            let style = style
                .clone()
                .with_start_cap(cap(start == 0, style.start_cap))
                .with_end_cap(cap(end == way.parts.len(), style.end_cap));
            let piece = BezPath::from_path_segments(way.parts[start..end].iter().copied());
            outlines.push(outline(&piece, &style, tolerance));
        }
    }
    outlines
}

/// A line without length is a dot if its ends are not flat. No viewer shows it.
pub fn has_dot(path: &BezPath, cap: LineCap) -> bool {
    cap != LineCap::Flat && ways(path).iter().any(Way::is_dot)
}

/// At the corners of a wide line with short parts, DeckCraft fills more than a viewer.
pub fn has_short_parts(path: &BezPath, width: f64) -> bool {
    let is_short =
        |way: &Way| way.parts.len() > 1 && way.parts.iter().any(|part| length(part) < width);
    ways(path).iter().any(is_short)
}

fn length(part: &PathSeg) -> f64 {
    part.arclen(0.01)
}

/// A line that goes on without a gap.
#[derive(Default)]
struct Way {
    parts: Vec<PathSeg>,
    is_closed: bool,
}

impl Way {
    fn is_dot(&self) -> bool {
        !self.parts.is_empty() && self.parts.iter().all(|part| length(part) == 0.0)
    }
}

fn ways(path: &BezPath) -> Vec<Way> {
    let mut ways: Vec<Way> = Vec::new();
    let mut way = Way::default();
    let (mut start, mut last) = (Point::ZERO, Point::ZERO);
    for part in path.iter() {
        let part = match part {
            PathEl::MoveTo(to) => {
                ways.push(std::mem::take(&mut way));
                (start, last) = (to, to);
                continue;
            }
            PathEl::ClosePath => {
                if last != start || way.parts.is_empty() {
                    way.parts.push(Line::new(last, start).into());
                }
                way.is_closed = true;
                ways.push(std::mem::take(&mut way));
                last = start;
                continue;
            }
            PathEl::LineTo(to) => Line::new(last, to).into(),
            PathEl::QuadTo(by, to) => QuadBez::new(last, by, to).into(),
            PathEl::CurveTo(by, near, to) => CubicBez::new(last, by, near, to).into(),
        };
        last = PathSeg::end(&part);
        way.parts.push(part);
    }
    ways.push(way);
    ways.retain(|way| !way.parts.is_empty());
    ways
}

#[cfg(test)]
mod tests {
    use kurbo::Shape as _;

    use super::*;

    fn path(points: &[(f64, f64)]) -> BezPath {
        let mut path = BezPath::new();
        path.move_to(points[0]);
        for point in &points[1..] {
            path.line_to(*point);
        }
        path
    }

    /// Up and down, as somebody makes a number black.
    fn strokes(count: usize) -> BezPath {
        let points = |at: usize| {
            (
                at as f64 * 1.5,
                if at.is_multiple_of(2) { 10.0 } else { 60.0 },
            )
        };
        path(&(0..=count).map(points).collect::<Vec<_>>())
    }

    #[test]
    fn the_pieces_of_a_long_line_are_the_whole_line() {
        let mut round = strokes(300);
        round.close_path();
        for (path, count) in [(strokes(MOST_PARTS), 1), (strokes(300), 5), (round, 5)] {
            for (cap, join) in [
                (LineCap::Flat, LineJoin::Miter),
                (LineCap::Round, LineJoin::Round),
                (LineCap::Square, LineJoin::Bevel),
            ] {
                let style = style(6.0, cap, join);
                let whole = outline(&path, &style, 0.01);
                let pieces = outlines(&path, &style, 0.01);
                assert_eq!(pieces.len(), count);
                for at in 0..1_000 {
                    let (x, y) = (at % 97, at % 71);
                    let point = Point::new(f64::from(x) * 5.0 - 9.0, f64::from(y));
                    let is_seen = pieces.iter().any(|it| it.winding(point) != 0);
                    let is_whole = whole.winding(point) != 0;
                    assert_eq!(is_seen, is_whole, "{cap:?} {join:?} {point}");
                }
            }
        }
    }

    #[test]
    fn a_line_without_length_is_a_dot() {
        let dot = path(&[(5.0, 5.0), (5.0, 5.0)]);
        assert!(has_dot(&dot, LineCap::Round) && has_dot(&dot, LineCap::Square));
        assert!(!has_dot(&dot, LineCap::Flat));
        let mut closed = path(&[(5.0, 5.0)]);
        assert!(!has_dot(&closed, LineCap::Round));
        closed.close_path();
        assert!(has_dot(&closed, LineCap::Round));
        let mut both = path(&[(5.0, 5.0), (9.0, 5.0)]);
        assert!(!has_dot(&both, LineCap::Round));
        both.extend(dot.iter());
        assert!(has_dot(&both, LineCap::Round));
        assert!(!has_dot(&BezPath::new(), LineCap::Round));
    }

    #[test]
    fn a_short_part_beside_others_is_found() {
        let line = path(&[(0.0, 0.0), (9.0, 0.0), (9.0, 30.0)]);
        assert!(has_short_parts(&line, 10.0) && !has_short_parts(&line, 8.0));
        assert!(!has_short_parts(&path(&[(0.0, 0.0), (9.0, 0.0)]), 10.0));
    }
}
