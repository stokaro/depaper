//! Which points of a picture are in a form as a whole, or in part.

use kurbo::{BezPath, PathEl, Point};

/// How exact a curve is, in points of the picture. Straight lines are exact, so a box
/// that ends where the page ends covers everything there.
pub const TOLERANCE: f64 = 0.1;
const EXACT: f64 = -1e-6;

/// How many steps the search can have. One step looks at one line of a form in one row of
/// points, so a file has the same result on each computer, also on a slow one.
pub struct Work {
    left: u64,
    is_enough: bool,
}

impl Work {
    pub const fn new(left: u64) -> Self {
        Self {
            left,
            is_enough: true,
        }
    }

    /// At most a quarter of what is left, so that a very wild form leaves enough for a
    /// box behind it.
    pub fn share(&mut self, most: u64) -> Self {
        let share = most.min(self.left / 4);
        self.left -= share;
        Self::new(share)
    }

    /// What nobody used of a share.
    pub fn give_back(&mut self, share: Self) {
        self.left += share.left;
        self.is_enough &= share.is_enough;
    }

    pub fn is_enough(&self) -> bool {
        self.is_enough
    }

    fn take(&mut self, steps: usize) -> bool {
        let left = self.left.checked_sub(steps as u64);
        self.left = left.unwrap_or(self.left);
        self.is_enough &= left.is_some();
        left.is_some()
    }
}

/// A line that is not level, from the top to the bottom.
struct Edge {
    above: Point,
    below: Point,
    /// Whether the form draws it down or up.
    way: i32,
}

impl Edge {
    fn at(&self, y: f64) -> f64 {
        let share = (y - self.above.y) / (self.below.y - self.above.y);
        self.above.lerp(self.below, share.clamp(0.0, 1.0)).x
    }

    /// The height where two lines cross.
    fn crossing(&self, other: &Self) -> Option<f64> {
        let top = self.above.y.max(other.above.y);
        let bottom = self.below.y.min(other.below.y);
        let [above, below] = [top, bottom].map(|y| self.at(y) - other.at(y));
        let is_crossing = top < bottom && above * below < 0.0;
        is_crossing.then(|| top + (bottom - top) * above / (above - below))
    }
}

/// An edge in one row, and where it is there.
struct Near<'a> {
    edge: &'a Edge,
    /// At the top and at the bottom of the row, or where the edge begins and ends.
    top: f64,
    bottom: f64,
    is_whole: bool,
}

impl<'a> Near<'a> {
    fn new(edge: &'a Edge, top: f64, bottom: f64) -> Self {
        Self {
            edge,
            top: edge.at(top),
            bottom: edge.at(bottom),
            is_whole: edge.above.y <= top && bottom <= edge.below.y,
        }
    }

    fn left(&self) -> f64 {
        self.top.min(self.bottom)
    }

    fn right(&self) -> f64 {
        self.top.max(self.bottom)
    }

    fn crossing(&self, other: &Self) -> Option<f64> {
        // This is much faster, and nearly all pairs of a wild form end here.
        let is_apart = (self.top - other.top) * (self.bottom - other.bottom) > 0.0;
        if is_apart && self.is_whole && other.is_whole {
            return None;
        }
        self.edge.crossing(other.edge)
    }
}

/// The lines of a form. The one that begins first is the first.
pub struct Edges {
    edges: Vec<Edge>,
    even_odd: bool,
    margin: f64,
    /// The row of the last question.
    row: usize,
    /// The first line that begins below it.
    next: usize,
    /// The lines that go through it.
    open: Vec<usize>,
}

impl Edges {
    pub fn of(form: &BezPath, even_odd: bool) -> Self {
        let margin = if has_curves(form) { TOLERANCE } else { EXACT };
        Self::with_margin(form, even_odd, margin)
    }

    pub fn with_margin(form: &BezPath, even_odd: bool, margin: f64) -> Self {
        let lines = lines(form).into_iter().filter(|(from, to)| from.y != to.y);
        let edges = lines.map(|(from, to)| {
            let (above, below, way) = if from.y < to.y {
                (from, to, 1)
            } else {
                (to, from, -1)
            };
            Edge { above, below, way }
        });
        let mut edges: Vec<_> = edges.collect();
        edges.sort_by(|a, b| a.above.y.total_cmp(&b.above.y));
        Self {
            edges,
            even_odd,
            margin,
            row: 0,
            next: 0,
            open: Vec::new(),
        }
    }

    /// The points that are inside as a whole, or those of which any part is inside. If it
    /// is too much work, the answer is the careful one: no point, or all of them.
    pub fn row(&mut self, y: usize, width: usize, any_part: bool, work: &mut Work) -> Vec<bool> {
        let (top, bottom) = (y as f64 - self.margin, y as f64 + 1.0 + self.margin);
        self.go_to(y, top, bottom);
        if !work.take(self.open.len()) {
            return vec![any_part; width];
        }
        let edges = self.open.iter().map(|number| &self.edges[*number]);
        let near = edges.map(|edge| Near::new(edge, top, bottom));
        let mut near: Vec<_> = near.collect();
        near.sort_by(|a, b| a.left().total_cmp(&b.left()));
        let Some(heights) = heights(&near, top, bottom, work) else {
            return vec![any_part; width];
        };
        // No line begins, ends or crosses another one in a layer. So a line in the middle
        // of the form, with the form on both of its sides, is no border.
        let layers = heights.windows(2).filter(|it| it[1] - it[0] > 1e-9);
        let mut layers = layers.map(|it| self.layer(&near, it[0], it[1], any_part, width));
        let mut points = vec![false; width];
        if any_part {
            for (from, to) in layers.flatten() {
                points[from..to].fill(true);
            }
            return points;
        }
        let mut inside = layers.next().unwrap_or_default();
        for layer in layers {
            if inside.is_empty() {
                break;
            }
            inside = in_both(&inside, &layer);
        }
        for (from, to) in inside {
            points[from..to].fill(true);
        }
        points
    }

    /// Finds the lines that go through a row. The rows come from the top to the bottom.
    fn go_to(&mut self, y: usize, top: f64, bottom: f64) {
        if y < self.row {
            self.next = 0;
            self.open.clear();
        }
        self.row = y;
        let begun = self.edges[self.next..].partition_point(|edge| edge.above.y < bottom);
        self.open.extend(self.next..self.next + begun);
        self.next += begun;
        let edges = &self.edges;
        self.open.retain(|number| edges[*number].below.y > top);
    }

    /// From where to where the layer is inside, from the left to the right.
    fn layer(
        &self,
        near: &[Near<'_>],
        top: f64,
        bottom: f64,
        any_part: bool,
        width: usize,
    ) -> Vec<(usize, usize)> {
        let middle = top.midpoint(bottom);
        let edges = near.iter().map(|it| it.edge);
        let through = edges.filter(|edge| edge.above.y <= top && bottom <= edge.below.y);
        let mut edges: Vec<_> = through.map(|edge| (edge.at(middle), edge)).collect();
        edges.sort_by(|a, b| a.0.total_cmp(&b.0));
        let is_inside = |level: i32| level != 0 && (!self.even_odd || level % 2 != 0);
        let point = |x: f64| (x.max(0.0) as usize).min(width);
        let mut parts = Vec::new();
        let (mut level, mut start) = (0, 0);
        for (_, edge) in edges {
            let was_inside = is_inside(level);
            level += edge.way;
            let (a, b) = (edge.at(top), edge.at(bottom));
            let (left, right) = (a.min(b) - self.margin, a.max(b) + self.margin);
            match (was_inside, is_inside(level)) {
                (false, true) if any_part => start = point(left.floor()),
                (false, true) => start = point(right.ceil()),
                (true, false) => {
                    let end = if any_part { right.ceil() } else { left.floor() };
                    if start < point(end) {
                        parts.push((start, point(end)));
                    }
                }
                _ => {}
            }
        }
        parts
    }
}

/// Where the layers of a row begin and end. Nothing if there are too many.
fn heights(near: &[Near<'_>], top: f64, bottom: f64, work: &mut Work) -> Option<Vec<f64>> {
    // Each height is one more layer, and that looks at each line again.
    let steps = near.len();
    let mut heights = vec![top, bottom];
    let mut add = |height: f64, work: &mut Work| {
        if top < height && height < bottom {
            heights.push(height);
            return work.take(steps);
        }
        true
    };
    let mut is_enough = true;
    for (at, it) in near.iter().enumerate() {
        is_enough = is_enough && add(it.edge.above.y, work) && add(it.edge.below.y, work);
        let right = it.right();
        let others = near[at + 1..].iter();
        for other in others.take_while(|other| other.left() <= right) {
            let crossing = it.crossing(other);
            is_enough = is_enough && work.take(1) && crossing.is_none_or(|it| add(it, work));
            if !is_enough {
                return None;
            }
        }
    }
    heights.sort_by(f64::total_cmp);
    is_enough.then_some(heights)
}

/// What two lists of places have together. Both go from the left to the right.
fn in_both(one: &[(usize, usize)], other: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let (mut a, mut b) = (0, 0);
    let mut both = Vec::new();
    while let (Some(first), Some(second)) = (one.get(a), other.get(b)) {
        let (from, to) = (first.0.max(second.0), first.1.min(second.1));
        if from < to {
            both.push((from, to));
        }
        if first.1 < second.1 {
            a += 1;
        } else {
            b += 1;
        }
    }
    both
}

/// The lines around a form, with those that close a part of it.
fn lines(form: &BezPath) -> Vec<(Point, Point)> {
    let mut lines = Vec::new();
    let (mut start, mut last) = (Point::ZERO, Point::ZERO);
    kurbo::flatten(form.iter(), TOLERANCE, |part| match part {
        PathEl::MoveTo(to) => {
            lines.push((last, start));
            (start, last) = (to, to);
        }
        PathEl::LineTo(to) => {
            lines.push((last, to));
            last = to;
        }
        _ => {
            lines.push((last, start));
            last = start;
        }
    });
    lines.push((last, start));
    lines.retain(|(from, to)| from != to);
    lines
}

pub fn has_curves(form: &BezPath) -> bool {
    let mut parts = form.elements().iter();
    parts.any(|part| matches!(part, PathEl::QuadTo(..) | PathEl::CurveTo(..)))
}

#[cfg(test)]
mod tests {
    use kurbo::{Cap, Join, Rect, Stroke, StrokeOpts};

    use super::*;

    struct Random(u64);

    impl Random {
        fn below(&mut self, end: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % end
        }

        /// Often a whole number, as in boxes that touch each other.
        fn point(&mut self) -> Point {
            let is_whole = self.below(3) == 0;
            let [x, y] = [(); 2].map(|()| self.below(SIDE as u64 * 100) as f64 / 100.0);
            if is_whole {
                Point::new(x.round(), y.round())
            } else {
                Point::new(x, y)
            }
        }

        fn form(&mut self) -> BezPath {
            let mut form = BezPath::new();
            for _ in 0..=self.below(2) {
                form.move_to(self.point());
                let has_curves = self.below(4) == 0;
                for _ in 0..self.below(6) + 2 {
                    match self.below(2) {
                        0 if has_curves => form.quad_to(self.point(), self.point()),
                        _ => form.line_to(self.point()),
                    }
                }
                if self.below(2) == 0 {
                    form.close_path();
                }
            }
            if self.below(2) == 0 {
                return form;
            }
            let caps = [Cap::Butt, Cap::Round, Cap::Square];
            let joins = [Join::Bevel, Join::Round, Join::Miter];
            let style = Stroke::new(self.below(120) as f64 / 10.0 + 0.5)
                .with_caps(caps[self.below(3) as usize])
                .with_join(joins[self.below(3) as usize]);
            kurbo::stroke(form.iter(), &style, &StrokeOpts::default(), TOLERANCE)
        }
    }

    const SIDE: usize = 32;

    /// As slow and as simple as possible.
    fn is_inside(lines: &[(Point, Point)], even_odd: bool, point: Point) -> bool {
        let mut level = 0;
        for (from, to) in lines {
            if (from.y <= point.y) != (to.y <= point.y) {
                let share = (point.y - from.y) / (to.y - from.y);
                if from.lerp(*to, share).x < point.x {
                    level += if from.y < to.y { 1 } else { -1 };
                }
            }
        }
        if even_odd { level % 2 != 0 } else { level != 0 }
    }

    /// Whether the border of the form goes through a box.
    fn has_border(lines: &[(Point, Point)], even_odd: bool, place: Rect) -> bool {
        let near = lines.iter().filter(|(from, to)| {
            let line = Rect::from_points(*from, *to);
            line.x0 <= place.x1 && line.x1 >= place.x0 && line.y0 <= place.y1 && line.y1 >= place.y0
        });
        near.into_iter().any(|(from, to)| {
            let beside = (*to - *from).normalize() * 1e-7;
            let beside = kurbo::Vec2::new(-beside.y, beside.x);
            let steps = ((*to - *from).hypot() * 16.0).ceil();
            let mut places = (0..=steps as usize).map(|step| {
                let share = (step as f64 + 0.37) / (steps + 1.0);
                from.lerp(*to, share)
            });
            places.any(|it| {
                let is_inside = |it| is_inside(lines, even_odd, it);
                place.contains(it) && is_inside(it + beside) != is_inside(it - beside)
            })
        })
    }

    /// Compares each point with the slow check. Returns how many are inside as a whole,
    /// and how many in part.
    fn compare(form: &BezPath, even_odd: bool) -> [usize; 2] {
        let lines = lines(form);
        let mut edges = Edges::of(form, even_odd);
        let mut work = Work::new(u64::MAX);
        let mut rows = |any_part| -> Vec<bool> {
            let rows = (0..SIDE).map(|y| edges.row(y, SIDE, any_part, &mut work));
            rows.flatten().collect()
        };
        let (whole, touched) = (rows(false), rows(true));
        let mut count = [0; 2];
        for (at, (is_covered, is_touched)) in whole.into_iter().zip(touched).enumerate() {
            let (x, y) = (at % SIDE, at / SIDE);
            let place = Rect::from_origin_size((x as f64, y as f64), (1.0, 1.0));
            let inside = place.inflate(-0.01, -0.01);
            let corners = [
                place.center(),
                inside.origin(),
                Point::new(inside.x1, inside.y0),
                Point::new(inside.x0, inside.y1),
                Point::new(inside.x1, inside.y1),
            ];
            let seen = corners.map(|it| is_inside(&lines, even_odd, it));
            let name = || format!("point {x} {y}: {}", form.to_svg());
            assert!(
                !is_covered || !seen.contains(&false),
                "{} is too much",
                name()
            );
            assert!(
                is_touched || !seen.contains(&true),
                "{} is not touched",
                name()
            );
            if is_covered != is_touched || is_covered != seen[0] {
                let around = place.inflate(0.25, 0.25);
                let has_border = has_border(&lines, even_odd, around);
                assert!(has_border, "{} has no border", name());
            }
            count[0] += usize::from(is_covered);
            count[1] += usize::from(is_touched && !is_covered);
        }
        count
    }

    #[test]
    fn random_forms_cover_what_a_slow_check_finds() {
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        let (mut whole, mut parts) = (0, 0);
        for _ in 0..300 {
            let form = random.form();
            let count = compare(&form, random.below(2) == 0);
            whole += count[0];
            parts += count[1];
        }
        assert!(whole > 20_000 && parts > 20_000, "{whole} and {parts}");
    }

    #[test]
    fn a_line_that_begins_in_a_row_can_cross_another_one_there() {
        let edge = |above: (f64, f64), below: (f64, f64)| Edge {
            above: above.into(),
            below: below.into(),
            way: 1,
        };
        // At the top and at the bottom, the second one is on the right.
        let (long, short) = (edge((0.0, 0.0), (10.0, 1.0)), edge((4.9, 0.5), (11.0, 1.0)));
        let [long, short] = [&long, &short].map(|edge| Near::new(edge, 0.0, 1.0));
        let crossing = long.crossing(&short).unwrap();
        assert!((0.5..0.6).contains(&crossing), "{crossing}");
    }

    /// Teeth at the top, and below them everything is inside.
    fn comb(teeth: usize) -> BezPath {
        let mut comb = BezPath::new();
        comb.move_to((1.0, 30.0));
        for tooth in 0..=2 * teeth {
            let y = if tooth % 2 == 0 { 12.0 } else { 4.0 };
            comb.line_to((1.0 + 30.0 * tooth as f64 / (2 * teeth) as f64, y));
        }
        comb.line_to((31.0, 30.0));
        comb.close_path();
        comb
    }

    #[test]
    fn a_form_can_have_many_lines() {
        for even_odd in [false, true] {
            assert_eq!(compare(&comb(300), even_odd), [18 * 30, 8 * 30]);
        }
    }

    #[test]
    fn too_much_work_covers_nothing_and_says_so() {
        for any_part in [false, true] {
            let mut edges = Edges::of(&comb(300), false);
            let mut all = Work::new(2_000);
            let mut work = all.share(u64::MAX);
            assert_eq!(edges.row(5, 32, any_part, &mut work), [any_part; 32]);
            assert!(!work.is_enough());
            // A simple row still has enough.
            let row = edges.row(20, 32, any_part, &mut work);
            assert_eq!(row.iter().filter(|it| **it).count(), 30);
            all.give_back(work);
            assert!(!all.is_enough() && (1_900..2_000).contains(&all.left));
        }
    }
}
