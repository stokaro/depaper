//! What nobody sees on a slide, because something opaque is in front of it.
//!
//! Every program can take the pictures out of a PDF file, so a part of a photo that
//! somebody has covered must not be in it.

use std::hash::{BuildHasher, RandomState};
use std::ops::Range;
use std::rc::Rc;

use deckcraft_model::style::{LineCap, LineJoin};
use kurbo::{
    Affine, BezPath, Cap, Join, PathEl, Point, Rect, Shape as _, Size, Stroke, StrokeOpts,
};

use crate::draw::MITER_LIMIT;
use crate::plain::Step;

/// How exact a curve is, in points of the page as a picture. Straight lines are exact,
/// so a box that ends where the page ends covers everything there.
const TOLERANCE: f64 = 0.1;
const EXACT: f64 = -1e-6;

/// Lines and layers in a row of points. A form with more of them covers nothing there.
const MOST_LINES: usize = 300;

/// The page as a picture. A point counts only if it is covered completely.
pub struct Covers {
    /// From the page to the picture.
    by: Affine,
    width: usize,
    height: usize,
    points: Vec<bool>,
    is_empty: bool,
    /// Boxes that stand straight, for a photo with the same place.
    boxes: Vec<Rect>,
    /// How many pictures are behind that somebody could cover.
    behind: usize,
}

impl Covers {
    /// `scale` says how many points the picture has for each point of the page, and
    /// `behind` how often [`hidden`](Self::hidden) is called.
    pub fn new(page: Size, scale: f64, behind: usize) -> Self {
        let width = (page.width * scale).ceil().max(1.0) as usize;
        let height = (page.height * scale).ceil().max(1.0) as usize;
        let (across, down) = (width as f64 / page.width, height as f64 / page.height);
        Self {
            by: Affine::scale_non_uniform(across, down),
            width,
            height,
            points: vec![false; width * height],
            is_empty: true,
            boxes: Vec::new(),
            behind,
        }
    }

    /// Whether there is still a picture behind.
    pub fn is_needed(&self) -> bool {
        self.behind > 0
    }

    /// A picture with transparent points needs [`add_picture`](Self::add_picture).
    pub fn add(&mut self, step: &Step) {
        if !self.is_needed() {
            return;
        }
        match step {
            Step::Area {
                path,
                color,
                even_odd,
            } if color.a == 255 => self.add_form(path, *even_odd),
            Step::Line {
                path,
                color,
                width,
                cap,
                join,
                outside,
            } if color.a == 255 => {
                let style = Stroke::new(*width)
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
                    .with_miter_limit(MITER_LIMIT.into());
                let tolerance = TOLERANCE / self.by.determinant().sqrt();
                let form = kurbo::stroke(path.iter(), &style, &StrokeOpts::default(), tolerance);
                self.add_around(&form, false, outside.as_ref());
            }
            Step::Photo {
                photo,
                place,
                visible,
                by,
                opacity,
                ..
            } if photo.is_opaque && *opacity >= 1.0 => {
                let (outline, even_odd) = photo.outline(*place, *visible);
                self.add_form(&(*by * outline), even_odd);
            }
            _ => {}
        }
    }

    fn add_form(&mut self, form: &BezPath, even_odd: bool) {
        self.add_around(form, even_odd, None);
    }

    /// The form is not visible in the inner one.
    fn add_around(&mut self, form: &BezPath, even_odd: bool, inner: Option<&BezPath>) {
        let form = self.by * form.clone();
        let place = form.bounding_box();
        let [left, top, right, bottom] = self.window(place);
        if left == right || top == bottom {
            return;
        }
        self.is_empty = false;
        if inner.is_none() && is_box(&form, place) {
            self.boxes.push(place);
        }
        let to_window = Affine::translate((-(left as f64), -(top as f64)));
        let outer = Edges::of(&(to_window * form), even_odd, bottom - top);
        let inner = inner.map(|inner| to_window * self.by * inner.clone());
        let inner = inner.map(|inner| Edges::of(&inner, true, bottom - top));
        let rows = self.points.chunks_exact_mut(self.width).skip(top);
        for (y, row) in rows.take(bottom - top).enumerate() {
            let row = &mut row[left..right];
            let mut is_covered = outer.row(y, row.len(), false);
            if let Some(inner) = &inner {
                let is_inner = inner.row(y, row.len(), true);
                and_not(&mut is_covered, &is_inner);
            }
            for (point, is_covered) in row.iter_mut().zip(is_covered) {
                *point |= is_covered;
            }
        }
    }

    /// `by` leads from the points of the picture to the page.
    pub fn add_picture(&mut self, width: usize, is_opaque: &[bool], by: Affine) {
        let by = self.by * by;
        let back = by.inverse();
        let height = is_opaque.len() / width.max(1);
        let place = by.transform_rect_bbox(Rect::new(0.0, 0.0, width as f64, height as f64));
        let [left, top, right, bottom] = self.window(place);
        if left == right || top == bottom || !back.is_finite() {
            return;
        }
        self.is_empty = false;
        let sums = Sums::of(is_opaque.chunks_exact(width));
        let look = Look {
            sums: &sums,
            by: back,
            // A viewer mixes the colors of points that stand beside each other.
            around: [0.0, 1.0],
            most: [EVERYTHING; 2],
        };
        let mut look = look.rows(left..right);
        let mut row = vec![false; right - left];
        let points = self.points.chunks_exact_mut(self.width).enumerate();
        for (y, points) in points.take(bottom).skip(top) {
            look(y, &mut row);
            for (point, is_covered) in points[left..right].iter_mut().zip(&row) {
                *point |= is_covered;
            }
        }
    }

    /// The points of which a part is in this place: left, top, right and bottom.
    fn window(&self, place: Rect) -> [usize; 4] {
        if !place.is_finite() {
            return [0; 4];
        }
        // A number below zero becomes zero.
        let right = (place.x1.ceil() as usize).min(self.width);
        let bottom = (place.y1.ceil() as usize).min(self.height);
        let left = (place.x0.floor() as usize).min(right);
        let top = (place.y0.floor() as usize).min(bottom);
        [left, top, right, bottom]
    }

    /// What nobody sees of a picture, if there can be something. `by` leads from its
    /// points to the page, and only `visible` is there.
    pub fn hidden(
        &mut self,
        (width, height): (usize, usize),
        visible: Rect,
        by: Affine,
    ) -> Option<Hidden> {
        self.behind = self.behind.saturating_sub(1);
        if self.is_empty {
            return None;
        }
        let by = self.by * by;
        let place = by.transform_rect_bbox(visible);
        let [left, top, right, bottom] = self.window(place);
        let rows = self.points.chunks_exact(self.width);
        let rows = rows.take(bottom).skip(top).map(|row| &row[left..right]);
        let sums = Sums::of(rows);
        let around_all = |it: &Rect| it.inflate(1e-3, 1e-3).contains_rect(place);
        let covered = sums.sums.last().map_or(0, |all| *all as usize);
        (covered > 0).then(|| Hidden {
            is_everything: covered == (right - left) * (bottom - top)
                || self.boxes.iter().any(around_all),
            window: Rect::new(0.0, 0.0, (right - left) as f64, (bottom - top) as f64),
            sums,
            by: Affine::translate((-(left as f64), -(top as f64))) * by,
            width,
            height,
            visible,
        })
    }
}

/// The points of a picture that nobody sees.
pub struct Hidden {
    pub is_everything: bool,
    /// The part of the page where the picture is.
    sums: Sums,
    window: Rect,
    by: Affine,
    width: usize,
    height: usize,
    visible: Rect,
}

impl Hidden {
    /// Whether there is at least one.
    pub fn is_there(&self) -> bool {
        let mut rows = self.rows();
        let mut row = vec![false; self.width];
        (0..self.height).any(|y| {
            rows(y, &mut row);
            row.contains(&true)
        })
    }

    /// Changes the flags for a row into those for another one. The points at the edge
    /// of a cover stay, so that no line is there.
    pub fn rows(&self) -> impl FnMut(usize, &mut [bool]) {
        let look = Look {
            sums: &self.sums,
            by: self.by,
            around: [1.0, 0.0],
            most: [self.visible, self.window],
        };
        look.rows(0..self.width)
    }

    /// The same for the same picture behind the same cover.
    pub fn key(&self, hasher: &RandomState) -> u64 {
        let place = self.by.as_coeffs().map(f64::to_bits);
        let Rect { x0, y0, x1, y1 } = self.visible;
        let visible = [x0, y0, x1, y1].map(f64::to_bits);
        hasher.hash_one((&self.sums.sums, self.sums.width, place, visible))
    }
}

/// What is outside of a form. One point beside it stays, because a viewer mixes the
/// colors of points that stand beside each other.
pub struct Outside(Edges);

impl Outside {
    /// The form is in points of the picture.
    pub fn of(form: &BezPath, even_odd: bool, height: usize) -> Self {
        let margin = 1.0 + TOLERANCE;
        Self(Edges::with_margin(form, even_odd, height, margin))
    }

    /// Adds the points of a row to those that are hidden already.
    pub fn add_to(&self, y: usize, points: &mut [bool]) {
        let is_seen = self.0.row(y, points.len(), true);
        for (point, is_seen) in points.iter_mut().zip(is_seen) {
            *point |= !is_seen;
        }
    }
}

/// Whether a form has a hole that the other rule would fill.
pub fn has_holes(form: &BezPath) -> bool {
    const SIDE: usize = 200;
    let place = form.bounding_box();
    let scale = SIDE as f64 / place.width().max(place.height()).max(1e-9);
    let small = Affine::scale(scale) * Affine::translate(-place.origin().to_vec2());
    let form = small * form.clone();
    let [open, filled] = [true, false].map(|rule| Edges::of(&form, rule, SIDE));
    (0..SIDE).any(|y| open.row(y, SIDE, false) != filled.row(y, SIDE, false))
}

/// Gives each hidden point the color of one beside them, so that a JPEG file has no
/// hard edge there. `find` changes the flags for a row into those for the next one.
pub fn blank(points: &mut [[u8; 4]], width: usize, mut find: impl FnMut(usize, &mut [bool])) {
    let mut hidden = vec![false; width];
    let mut last = None;
    for y in 0..points.len() / width.max(1) {
        let row = y * width..(y + 1) * width;
        find(y, &mut hidden);
        let Some(first) = hidden.iter().position(|it| !it) else {
            if let Some(color) = last {
                points[row].fill(color);
            }
            continue;
        };
        if last.is_none() {
            let color = points[row.start + first];
            points[..row.start].fill(color);
        }
        last = Some(blank_row(&mut points[row], &hidden, first));
    }
    if last.is_none() {
        points.fill([128, 128, 128, 255]);
    }
}

/// Returns the last color of the row.
fn blank_row(row: &mut [[u8; 4]], hidden: &[bool], first: usize) -> [u8; 4] {
    let mut last = row[first];
    let mut x = 0;
    while let Some(start) = hidden[x..].iter().position(|it| *it) {
        let start = x + start;
        let end = hidden[start..].iter().position(|it| !it);
        let end = end.map_or(row.len(), |end| start + end);
        if start > 0 {
            last = row[start - 1];
        }
        let after = row.get(end).copied().unwrap_or(last);
        let middle = start.midpoint(end);
        row[start..middle].fill(last);
        row[middle..end].fill(after);
        x = end;
    }
    row[row.len() - 1]
}

/// For each point of one picture, whether those of another one at the same place are
/// all set.
struct Look<'a> {
    sums: &'a Sums,
    /// From the points of the one to those of the other.
    by: Affine,
    /// How much around a point has to be set too, in points of the one and of the
    /// other, and where nobody looks.
    around: [f64; 2],
    most: [Rect; 2],
}

const EVERYTHING: Rect = Rect::new(-1e12, -1e12, 1e12, 1e12);

impl<'a> Look<'a> {
    fn place(&self, x: usize, y: usize) -> [Range<i64>; 2] {
        let point = Rect::from_origin_size((x as f64, y as f64), (1.0, 1.0));
        let [own, others] = self.around;
        let own = point.inflate(own, own).intersect(self.most[0]);
        let place = self.by.transform_rect_bbox(own).inflate(others, others);
        let place = place.intersect(self.most[1]);
        [touched(place.x0, place.x1), touched(place.y0, place.y1)]
    }

    fn rows(self, columns: Range<usize>) -> impl FnMut(usize, &mut [bool]) + use<'a> {
        let [_, b, c, _, _, _] = self.by.as_coeffs();
        let is_upright = b == 0.0 && c == 0.0;
        let start = columns.start;
        let across: Vec<_> = if is_upright {
            columns.map(|x| self.place(x, 0)[0].clone()).collect()
        } else {
            Vec::new()
        };
        let mut before = None;
        move |y, row| {
            if !is_upright {
                for (x, is_set) in row.iter_mut().enumerate() {
                    let [across, down] = self.place(start + x, y);
                    *is_set = self.sums.are_set(&across, &down);
                }
                return;
            }
            // A photo has many rows for one row of the page.
            let [_, down] = self.place(start, y);
            if before.as_ref() != Some(&down) {
                for (is_set, across) in row.iter_mut().zip(&across) {
                    *is_set = self.sums.are_set(across, &down);
                }
                before = Some(down);
            }
        }
    }
}

/// All points of which a part is between these places, and not a whole one more
/// because of the last digit of a number.
fn touched(from: f64, to: f64) -> Range<i64> {
    let first = (from + 1e-6).floor() as i64;
    first..((to - 1e-6).ceil() as i64).max(first + 1)
}

/// How many points are set above and left of each one.
struct Sums {
    width: usize,
    height: usize,
    sums: Vec<u32>,
}

impl Sums {
    fn of<'a>(rows: impl ExactSizeIterator<Item = &'a [bool]>) -> Self {
        let mut rows = rows.peekable();
        let height = rows.len();
        let width = rows.peek().map_or(0, |row| row.len());
        let mut sums = Vec::with_capacity((width + 1) * (height + 1));
        sums.resize(width + 1, 0);
        for (y, row) in rows.enumerate() {
            let mut of_the_row = 0;
            sums.push(0);
            for (x, is_set) in row.iter().enumerate() {
                of_the_row += u32::from(*is_set);
                sums.push(sums[y * (width + 1) + x + 1] + of_the_row);
            }
        }
        Self {
            width,
            height,
            sums,
        }
    }

    /// Whether all these points are set. Nothing is set outside.
    fn are_set(&self, across: &Range<i64>, down: &Range<i64>) -> bool {
        let is_inside = |it: &Range<i64>, side: usize| it.start >= 0 && it.end <= side as i64;
        if !is_inside(across, self.width) || !is_inside(down, self.height) {
            return false;
        }
        let sum = |x: i64, y: i64| i64::from(self.sums[y as usize * (self.width + 1) + x as usize]);
        let set = sum(across.end, down.end) + sum(across.start, down.start)
            - sum(across.start, down.end)
            - sum(across.end, down.start);
        set == (across.end - across.start) * (down.end - down.start)
    }
}

fn and_not(points: &mut [bool], others: &[bool]) {
    for (point, other) in points.iter_mut().zip(others) {
        *point &= !other;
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

/// The lines of a form that touch each row of points.
struct Edges {
    rows: Vec<Vec<Rc<Edge>>>,
    even_odd: bool,
    margin: f64,
}

impl Edges {
    fn of(form: &BezPath, even_odd: bool, height: usize) -> Self {
        let margin = if has_curves(form) { TOLERANCE } else { EXACT };
        Self::with_margin(form, even_odd, height, margin)
    }

    fn with_margin(form: &BezPath, even_odd: bool, height: usize, margin: f64) -> Self {
        let mut rows = vec![Vec::new(); height];
        for (from, to) in lines(form) {
            let (above, below, way) = if from.y < to.y {
                (from, to, 1)
            } else {
                (to, from, -1)
            };
            if above.y == below.y {
                continue;
            }
            let first = (above.y - margin).floor().max(0.0) as usize;
            let last = ((below.y + margin).floor() + 1.0).max(0.0) as usize;
            let edge = Rc::new(Edge { above, below, way });
            for row in rows.iter_mut().take(last).skip(first) {
                row.push(Rc::clone(&edge));
            }
        }
        Self {
            rows,
            even_odd,
            margin,
        }
    }

    /// The points that are inside as a whole, or those of which any part is inside.
    fn row(&self, y: usize, width: usize, any_part: bool) -> Vec<bool> {
        let edges = &self.rows[y];
        if edges.len() > MOST_LINES {
            return vec![any_part; width];
        }
        let (top, bottom) = (y as f64 - self.margin, y as f64 + 1.0 + self.margin);
        let ends = edges.iter().flat_map(|edge| [edge.above.y, edge.below.y]);
        let pairs = (1..edges.len()).flat_map(|next| {
            let edge = &edges[next - 1];
            edges[next..].iter().map(|other| edge.crossing(other))
        });
        let ends = ends.chain(pairs.flatten());
        let ends = ends.filter(|end| top < *end && *end < bottom);
        let mut heights: Vec<_> = ends.chain([top, bottom]).collect();
        if heights.len() > MOST_LINES {
            return vec![any_part; width];
        }
        heights.sort_by(f64::total_cmp);
        let mut points = vec![!any_part; width];
        // No line begins, ends or crosses another one in a layer. So a line in the middle
        // of the form, with the form on both of its sides, is no border.
        for layer in heights.windows(2).filter(|it| it[1] - it[0] > 1e-9) {
            let mut is_inside = vec![false; width];
            for (from, to) in self.layer(edges, layer[0], layer[1], any_part) {
                let from = (from.max(0.0) as usize).min(width);
                let to = (to.max(0.0) as usize).min(width);
                is_inside[from..to.max(from)].fill(true);
            }
            for (point, is_inside) in points.iter_mut().zip(is_inside) {
                *point = if any_part {
                    *point || is_inside
                } else {
                    *point && is_inside
                };
            }
        }
        points
    }

    /// From where to where the layer is inside.
    fn layer(&self, edges: &[Rc<Edge>], top: f64, bottom: f64, any_part: bool) -> Vec<(f64, f64)> {
        let middle = top.midpoint(bottom);
        let through = |edge: &&Rc<Edge>| edge.above.y <= top && bottom <= edge.below.y;
        let mut edges: Vec<_> = edges.iter().filter(through).collect();
        edges.sort_by(|a, b| a.at(middle).total_cmp(&b.at(middle)));
        let is_inside = |level: i32| level != 0 && (!self.even_odd || level % 2 != 0);
        let mut parts = Vec::new();
        let (mut level, mut start) = (0, 0.0);
        for edge in edges {
            let was_inside = is_inside(level);
            level += edge.way;
            let (a, b) = (edge.at(top), edge.at(bottom));
            let (left, right) = (a.min(b) - self.margin, a.max(b) + self.margin);
            match (was_inside, is_inside(level)) {
                (false, true) if any_part => start = left.floor(),
                (false, true) => start = right.ceil(),
                (true, false) if any_part => parts.push((start, right.ceil())),
                (true, false) => parts.push((start, left.floor())),
                _ => {}
            }
        }
        parts
    }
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

fn has_curves(form: &BezPath) -> bool {
    let mut parts = form.elements().iter();
    parts.any(|part| matches!(part, PathEl::QuadTo(..) | PathEl::CurveTo(..)))
}

/// Whether a form is a box that stands straight.
fn is_box(form: &BezPath, place: Rect) -> bool {
    let is_one = form.elements().len() <= 6 && !has_curves(form);
    is_one && (form.area().abs() - place.area()).abs() <= 1e-6 * place.area()
}

#[cfg(test)]
mod tests {
    use kurbo::{Circle, Ellipse, ParamCurveNearest as _};

    use super::*;

    const PAGE: Size = Size::new(100.0, 80.0);

    fn covers(forms: &[(BezPath, bool)]) -> Covers {
        let mut covers = Covers::new(PAGE, 2.0, 1);
        for (form, even_odd) in forms {
            covers.add_form(form, *even_odd);
        }
        covers
    }

    /// A photo of 90 x 60 points that is 45 x 30 points large.
    fn hidden(covers: &mut Covers, by: Affine) -> Option<Vec<bool>> {
        let whole = Rect::new(0.0, 0.0, 90.0, 60.0);
        let hidden = covers.hidden((90, 60), whole, by * Affine::scale(0.5))?;
        let mut points = vec![hidden.is_everything; 90 * 60];
        if !hidden.is_everything {
            let mut look = hidden.rows();
            let mut row = [false; 90];
            for (y, points) in points.as_chunks_mut::<90>().0.iter_mut().enumerate() {
                look(y, &mut row);
                *points = row;
            }
            assert_eq!(hidden.is_there(), points.contains(&true));
        }
        points.contains(&true).then_some(points)
    }

    /// Everything that is far inside goes, and nothing that a person can see.
    fn assert_right(covers: &mut Covers, by: Affine, is_covered: impl Fn(Point) -> bool) {
        let hidden = hidden(covers, by).unwrap();
        assert!(hidden.contains(&true) && hidden.contains(&false));
        for (number, is_hidden) in hidden.into_iter().enumerate() {
            let (x, y) = ((number % 90) as f64 + 0.5, (number / 90) as f64 + 0.5);
            let around = |far: f64, beside: f64| {
                let steps = [-far, 0.0, far];
                let mut places = steps.iter().flat_map(|a| steps.map(|b| (x + a, y + b)));
                places.all(|(x, y)| {
                    let x = x.clamp(-beside, 90.0 + beside);
                    let y = y.clamp(-beside, 60.0 + beside);
                    is_covered(by * Affine::scale(0.5) * Point::new(x, y))
                })
            };
            // A point needs no cover beside the photo.
            assert!(!is_hidden || around(1.0, 0.0), "{x} {y} is gone");
            assert!(is_hidden || !around(4.0, 9.0), "{x} {y} is there");
        }
    }

    #[test]
    fn forms_hide_what_is_behind_them() {
        let place = Affine::translate((30.0, 20.0));
        let turned = place * Affine::rotate(0.4);
        let tall = Rect::new(40.0, 25.0, 60.0, 48.0);
        let round = Ellipse::new((52.0, 36.0), (18.0, 9.0), 0.3);
        let circle = Circle::new((45.0, 40.0), 12.0);
        for by in [
            place,
            turned,
            turned * Affine::FLIP_X * Affine::translate((-45.0, 0.0)),
        ] {
            let covers = |form: BezPath| covers(&[(form, false)]);
            assert_right(&mut covers(tall.to_path(0.01)), by, |it| tall.contains(it));
            assert_right(&mut covers(round.to_path(0.01)), by, |it| {
                round.contains(it)
            });
            let circle_back = circle.to_path(0.01).reverse_subpaths();
            assert_right(&mut covers(circle_back), by, |it| circle.contains(it));
        }
    }

    /// `kurbo` leads the outline of a line back to its middle at each corner.
    #[test]
    fn a_thick_line_covers_all_that_it_hides() {
        let frame = Rect::new(30.0, 30.0, 70.0, 55.0);
        let outer = frame.inflate(10.0, 10.0);
        let inner = frame.inflate(-10.0, -10.0);
        let bent: BezPath = [(20.0, 40.0), (45.0, 25.0), (70.0, 40.0)]
            .iter()
            .enumerate()
            .map(|(number, to)| match number {
                0 => PathEl::MoveTo((*to).into()),
                _ => PathEl::LineTo((*to).into()),
            })
            .collect();
        let far = |path: &BezPath, it: Point| {
            let far = path.segments().map(|part| part.nearest(it, 1e-6));
            far.map(|near| near.distance_sq).fold(f64::MAX, f64::min) <= 100.0
        };
        let add = |path: &BezPath, cap, join, outside: Option<Rect>| {
            let mut covers = covers(&[]);
            covers.add(&Step::Line {
                path: path.clone(),
                color: deckcraft_model::Rgba::BLACK,
                width: 20.0,
                cap,
                join,
                outside: outside.map(|it| it.to_path(0.1)),
            });
            covers
        };
        let by = Affine::translate((15.0, 15.0));
        let path = frame.to_path(0.1);
        let is_in_frame = |it| outer.contains(it) && !inner.contains(it);
        let mut covers = add(&path, LineCap::Flat, LineJoin::Miter, None);
        assert_right(&mut covers, by, is_in_frame);
        // The line around a photo is not in front of it.
        let mut covers = add(&path, LineCap::Flat, LineJoin::Miter, Some(frame));
        assert_right(&mut covers, by, |it| {
            outer.contains(it) && !frame.contains(it)
        });
        for path in [&path, &bent] {
            let mut covers = add(path, LineCap::Round, LineJoin::Round, None);
            assert_right(&mut covers, by, |it| far(path, it));
        }
    }

    #[test]
    fn a_form_with_a_hole_is_known() {
        let ring = |inside: BezPath| {
            let mut ring = Circle::new((50.0, 40.0), 30.0).to_path(0.01);
            ring.extend(inside.iter());
            ring
        };
        let small = Circle::new((50.0, 40.0), 15.0).to_path(0.01);
        assert!(has_holes(&ring(small.clone())));
        // Both rules leave this one open.
        assert!(!has_holes(&ring(small.reverse_subpaths())));
        assert!(!has_holes(&ring(BezPath::new())));
        assert!(!has_holes(&BezPath::new()));
    }

    #[test]
    fn what_is_outside_of_a_form_is_hidden() {
        let mut ring = Circle::new((20.0, 15.0), 12.0).to_path(0.01);
        ring.extend(Circle::new((20.0, 15.0), 6.0).to_path(0.01).iter());
        for even_odd in [false, true] {
            let outside = Outside::of(&ring, even_odd, 30);
            for y in 0..30 {
                let mut row = [false; 40];
                outside.add_to(y, &mut row);
                for (x, is_hidden) in row.into_iter().enumerate() {
                    let far = (x as f64 + 0.5 - 20.0).hypot(y as f64 + 0.5 - 15.0);
                    let is_seen = far < 12.8 && (far > 5.2 || !even_odd);
                    assert!(!is_seen || !is_hidden, "{x} {y} is gone");
                    let is_far = far > 16.0 || (far < 2.0 && even_odd);
                    assert!(!is_far || is_hidden, "{x} {y} is there");
                }
            }
        }
    }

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

    #[test]
    fn random_forms_cover_what_a_slow_check_finds() {
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        let (mut whole, mut parts) = (0, 0);
        for number in 0..300 {
            let form = random.form();
            let even_odd = random.below(2) == 0;
            let lines = lines(&form);
            let edges = &Edges::of(&form, even_odd, SIDE);
            let rows = |any_part| (0..SIDE).flat_map(move |y| edges.row(y, SIDE, any_part));
            for (at, (is_covered, is_touched)) in rows(false).zip(rows(true)).enumerate() {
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
                let name = format!("form {number}, point {x} {y}: {}", form.to_svg());
                assert!(!is_covered || !seen.contains(&false), "{name} is too much");
                assert!(is_touched || !seen.contains(&true), "{name} is not touched");
                if is_covered != is_touched || is_covered != seen[0] {
                    let around = place.inflate(0.25, 0.25);
                    assert!(has_border(&lines, even_odd, around), "{name} has no border");
                }
                whole += usize::from(is_covered);
                parts += usize::from(is_touched && !is_covered);
            }
        }
        assert!(whole > 20_000 && parts > 20_000, "{whole} and {parts}");
    }

    #[test]
    fn a_hole_covers_nothing() {
        let mut frame = Rect::new(0.0, 0.0, 100.0, 80.0).to_path(0.1);
        frame.extend(Rect::new(25.0, 15.0, 80.0, 55.0).to_path(0.1).iter());
        let place = Affine::translate((30.0, 20.0));
        assert_eq!(hidden(&mut covers(&[(frame.clone(), true)]), place), None);
        // With the other rule it has no hole.
        let all = hidden(&mut covers(&[(frame, false)]), place).unwrap();
        assert!(all[45 * 90 + 45]);
    }

    #[test]
    fn a_photo_goes_completely() {
        let place = Rect::new(30.3, 20.3, 75.3, 50.3);
        let by = Affine::translate(place.origin().to_vec2());
        // One box with the same place, and two that are larger together.
        let same = [(place.to_path(0.1), false)];
        let two = [
            (Rect::new(10.0, 10.0, 50.0, 70.0).to_path(0.1), false),
            (Rect::new(45.0, 10.0, 90.0, 70.0).to_path(0.1), false),
        ];
        for forms in [&same[..], &two[..]] {
            assert_eq!(hidden(&mut covers(forms), by), Some(vec![true; 90 * 60]));
        }
        // Two that end with the page, for a photo on the whole page.
        let page = Affine::scale_non_uniform(100.0 / 45.0, 80.0 / 30.0);
        let halves = [
            (Rect::new(0.0, 0.0, 50.0, 80.0).to_path(0.1), false),
            (Rect::new(50.0, 0.0, 100.0, 80.0).to_path(0.1), false),
        ];
        assert_eq!(
            hidden(&mut covers(&halves), page),
            Some(vec![true; 90 * 60])
        );
        let smaller = [(place.inset(-0.5).to_path(0.1), false)];
        assert!(hidden(&mut covers(&smaller), by).unwrap().contains(&false));
    }

    #[test]
    fn only_the_opaque_points_of_a_picture_cover() {
        let is_opaque: Vec<_> = (0..40 * 40).map(|it| it % 40 >= 20).collect();
        let mut covers = Covers::new(PAGE, 2.0, 1);
        covers.add_picture(40, &is_opaque, Affine::scale(2.0));
        let hidden = hidden(&mut covers, Affine::translate((20.0, 20.0))).unwrap();
        // The picture is opaque from 40 to 80 points, and the photo starts at 20.
        let row = &hidden[30 * 90..31 * 90];
        assert!(
            !row[..42].contains(&true) && row[50..85].iter().all(|it| *it),
            "{row:?}"
        );
    }

    #[test]
    fn forms_beside_the_page_and_broken_ones_do_nothing() {
        let far = Rect::new(-90.0, -90.0, -10.0, -10.0).to_path(0.1);
        let mut broken = BezPath::new();
        broken.move_to((f64::NAN, 0.0));
        broken.line_to((90.0, f64::INFINITY));
        broken.line_to((0.0, 90.0));
        let mut covers = covers(&[(far, false), (broken, false), (BezPath::new(), true)]);
        assert_eq!(hidden(&mut covers, Affine::IDENTITY), None);
        covers.add_picture(0, &[], Affine::IDENTITY);
        covers.add_picture(1, &[], Affine::IDENTITY);
        covers.add_picture(1, &[true], Affine::scale(0.0));
        assert_eq!(hidden(&mut covers, Affine::IDENTITY), None);
    }

    #[test]
    fn hidden_points_get_the_color_beside_them() {
        let color = |it: u8| [it, it, it, 255];
        let mut points = [1, 9, 9, 9, 9, 2, 9, 9, 3, 9, 9, 9].map(color);
        let hidden = points.map(|it| it[0] == 9);
        blank(&mut points, 6, |y, row| {
            row.copy_from_slice(&hidden[6 * y..][..6])
        });
        assert_eq!(points, [1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3].map(color));
        // The first row has none.
        let mut points = [9, 9, 9, 4].map(color);
        let hidden = points.map(|it| it[0] == 9);
        blank(&mut points, 2, |y, row| {
            row.copy_from_slice(&hidden[2 * y..][..2])
        });
        assert_eq!(points, [4; 4].map(color));
        let mut points = [9; 4].map(color);
        blank(&mut points, 2, |_, row| row.fill(true));
        assert!(!points.contains(&color(9)));
    }
}
