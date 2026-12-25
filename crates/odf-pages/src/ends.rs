//! Arrows at the ends of a line.

use kurbo::{Affine, BezPath, ParamCurve, ParamCurveArclen, ParamCurveDeriv, PathSeg, Vec2};

use crate::paint::End;

const EXACT: f64 = 0.01;

/// The line, shorter where an arrow covers it, and the outlines of its arrows.
pub fn with_ends(path: &BezPath, start: Option<End>, end: Option<End>) -> (BezPath, BezPath) {
    let mut line = path.clone();
    let mut arrows = BezPath::new();
    if let Some(start) = start {
        line = cut(&line, &start, &mut arrows);
    }
    if let Some(end) = end {
        line = cut(&line.reverse_subpaths(), &end, &mut arrows).reverse_subpaths();
    }
    (line, arrows)
}

/// Puts an arrow at the start of a path.
fn cut(path: &BezPath, arrow: &End, arrows: &mut BezPath) -> BezPath {
    let mut parts: Vec<_> = path.segments().collect();
    let Some(tip) = parts.first().map(|part| part.start()) else {
        return path.clone();
    };
    // An arrow as long as the line would leave nothing of it.
    let all: f64 = parts.iter().map(|part| part.arclen(EXACT)).sum();
    let mut left = arrow.covers.min(all * 0.9);
    let mut direction = Vec2::ZERO;
    let mut gone = 0;
    let last = parts.len() - 1;
    for part in &mut parts {
        let long = part.arclen(EXACT);
        if long <= left && gone < last {
            left -= long;
            gone += 1;
            continue;
        }
        let at = if long > 0.0 {
            part.inv_arclen(left, EXACT)
        } else {
            0.0
        };
        *part = part.subsegment(at..1.0);
        direction = part.start() - tip;
        if direction.hypot() < EXACT {
            direction = tangent(part);
        }
        break;
    }
    // The arrow points up in its own picture, so away from the line.
    let turn = (-direction).atan2() + std::f64::consts::FRAC_PI_2;
    let place = Affine::translate(tip.to_vec2()) * Affine::rotate(turn);
    arrows.extend(place * arrow.path.clone());
    BezPath::from_path_segments(parts.into_iter().skip(gone))
}

fn tangent(part: &PathSeg) -> Vec2 {
    let slope = match part {
        PathSeg::Line(line) => line.p1 - line.p0,
        PathSeg::Quad(curve) => curve.deriv().eval(0.0).to_vec2(),
        PathSeg::Cubic(curve) => curve.deriv().eval(0.0).to_vec2(),
    };
    if slope.hypot() > 0.0 {
        slope
    } else {
        part.end() - part.start()
    }
}

#[cfg(test)]
mod tests {
    use kurbo::{Point, Shape as _};

    use super::*;

    fn arrow() -> End {
        End {
            path: BezPath::from_svg("M0 0L-2 6L2 6Z").unwrap(),
            covers: 5.0,
        }
    }

    #[test]
    fn an_arrow_points_away_from_its_line() {
        let path = BezPath::from_svg("M10 10L110 10").unwrap();
        let (line, arrows) = with_ends(&path, Some(arrow()), Some(arrow()));
        let bounds = line.bounding_box();
        assert!((bounds.x0 - 15.0).abs() < 0.1 && (bounds.x1 - 105.0).abs() < 0.1);
        let bounds = arrows.bounding_box();
        assert!((bounds.x0 - 10.0).abs() < 0.1 && (bounds.x1 - 110.0).abs() < 0.1);
        assert!(arrows.contains(Point::new(12.0, 10.0)));
        assert!(arrows.contains(Point::new(108.0, 10.0)));
    }

    #[test]
    fn a_short_line_keeps_a_piece() {
        for path in ["M0 0L1 0", "M0 0L0 0", "M0 0L0 0L3 0", "M0 0C1 0 1 1 0 1"] {
            let path = BezPath::from_svg(path).unwrap();
            let (line, _) = with_ends(&path, Some(arrow()), Some(arrow()));
            assert!(line.is_finite() && !line.is_empty(), "{line:?}");
        }
        let (line, arrows) = with_ends(&BezPath::new(), Some(arrow()), None);
        assert!(line.is_empty() && arrows.is_empty());
    }
}
