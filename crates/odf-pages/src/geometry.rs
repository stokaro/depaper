//! Drawn objects with an outline that the file calculates:
//! `draw:enhanced-geometry`.

use std::cell::RefCell;
use std::collections::HashMap;

use craft_xml::El;
use deckcraft_geom::preset::FillMode;
use deckcraft_model::CustomPath;
use kurbo::{Affine, Arc, BezPath, PathEl, Point, Rect, Shape as _, Vec2};

use crate::path::{custom, view_box, words};
use crate::values::{end_of_number, number, numbers};

/// One hundredth of a millimeter in points.
const HUNDREDTH: f64 = 72.0 / 2540.0;
/// A hostile file can name a formula in itself many times, or nest it.
const DEEPEST: usize = 256;
const MOST_FORMULAS: usize = 2_000;
const MOST_WORDS: usize = 100_000;
const LONGEST_FORMULA: usize = 10_000;

/// The outline of an object, in points from its corner.
pub struct Outline {
    pub paths: Vec<CustomPath>,
    /// Where its text goes.
    pub text: Option<Rect>,
    /// The path or the formulas go on, but nobody reads more of them.
    pub is_cut: bool,
}

/// Nothing if the object has no path of its own, or none that can be read.
pub fn outline(geometry: &El, width: f64, height: f64) -> Option<Outline> {
    let own = geometry.attr("drawooo:enhanced-path");
    let path = own.or_else(|| geometry.attr("draw:enhanced-path"))?;
    let view = match view_box(geometry) {
        Some(view) if view.width() > 0.0 && view.height() > 0.0 => view,
        // An empty box: the path has hundredths of a millimeter.
        Some(_) if width > 0.0 && height > 0.0 => {
            Rect::new(0.0, 0.0, width / HUNDREDTH, height / HUNDREDTH)
        }
        _ => Rect::new(0.0, 0.0, 21_600.0, 21_600.0),
    };
    let values = Values::new(geometry, view, width, height);
    let is_turned = |name: &str| geometry.attr(name) == Some("true");
    let stretch = |name: &str| geometry.attr(name).and_then(number);
    let place = Placed {
        view,
        size: (width, height),
        is_mirrored: (
            is_turned("draw:mirror-horizontal"),
            is_turned("draw:mirror-vertical"),
        ),
        stretch: (
            stretch("draw:path-stretchpoint-x"),
            stretch("draw:path-stretchpoint-y"),
        ),
    };

    let path = words(path);
    let count = geometry.children("draw:equation").count();
    let is_cut = path.len() > MOST_WORDS || count > MOST_FORMULAS;
    // LibreOffice can write a box of its own for each part of the path.
    let boxes = geometry
        .attr("drawooo:sub-view-size")
        .filter(|_| own.is_some());
    let boxes = boxes.map(numbers).unwrap_or_default();

    let mut pen = Pen::new(&values);
    pen.draw(&path);
    let paths: Vec<_> = pen
        .done
        .into_iter()
        .map(|mut part| {
            if let Some(&[across, down]) = boxes.as_chunks::<2>().0.get(part.number)
                && across > 0.0
                && down > 0.0
            {
                let (across, down) = (view.width() / across, view.height() / down);
                part.path
                    .apply_affine(Affine::scale_non_uniform(across, down));
            }
            part.path = place.path(&part.path);
            CustomPath {
                fill: part.fill,
                stroke: part.has_line,
                ..custom(&part.path, width, height)
            }
        })
        .collect();
    let text = geometry.attr("draw:text-areas").and_then(|areas| {
        let sides: Vec<_> = words(areas)
            .into_iter()
            .take(4)
            .map(|word| values.word(word, 0))
            .collect();
        let &[Some(left), Some(top), Some(right), Some(bottom)] = sides.as_slice() else {
            return None;
        };
        let start = place.point(Point::new(left, top));
        let end = place.point(Point::new(right, bottom));
        Some(Rect::from_points(start, end)).filter(Rect::is_finite)
    });
    (!paths.is_empty()).then_some(Outline {
        paths,
        text,
        is_cut,
    })
}

/// Moves the points of a path into the box of the object.
struct Placed {
    view: Rect,
    size: (f64, f64),
    is_mirrored: (bool, bool),
    /// A wide or a high box is only longer behind these places, so round corners
    /// stay round.
    stretch: (Option<f64>, Option<f64>),
}

impl Placed {
    fn point(&self, point: Point) -> Point {
        let (width, height) = self.size;
        let (across, down) = (width / self.view.width(), height / self.view.height());
        let place = |at: f64, start: f64, own: f64, other: f64, size: f64, stretch: Option<f64>| {
            match stretch.filter(|_| own > other && other > 0.0) {
                Some(from) if at > from => size - (size / own - (at - start)) * other,
                Some(_) => (at - start) * other,
                None => (at - start) * own,
            }
        };
        let x = place(point.x, self.view.x0, across, down, width, self.stretch.0);
        let y = place(point.y, self.view.y0, down, across, height, self.stretch.1);
        Point::new(
            if self.is_mirrored.0 { width - x } else { x },
            if self.is_mirrored.1 { height - y } else { y },
        )
    }

    fn path(&self, path: &BezPath) -> BezPath {
        let steps = path.elements().iter().map(|step| match *step {
            PathEl::MoveTo(to) => PathEl::MoveTo(self.point(to)),
            PathEl::LineTo(to) => PathEl::LineTo(self.point(to)),
            PathEl::QuadTo(by, to) => PathEl::QuadTo(self.point(by), self.point(to)),
            PathEl::CurveTo(by, and, to) => {
                PathEl::CurveTo(self.point(by), self.point(and), self.point(to))
            }
            PathEl::ClosePath => PathEl::ClosePath,
        });
        steps.collect()
    }
}

/// The numbers that a path can name.
struct Values<'a> {
    view: Rect,
    /// The size of the object in hundredths of a millimeter.
    size: (f64, f64),
    changes: Vec<f64>,
    formulas: HashMap<&'a str, &'a str>,
    /// A formula that is still being calculated has no value, so one that names
    /// itself has an end.
    known: RefCell<HashMap<&'a str, Option<f64>>>,
}

impl<'a> Values<'a> {
    fn new(geometry: &'a El, view: Rect, width: f64, height: f64) -> Self {
        let formulas = geometry.children("draw:equation").take(MOST_FORMULAS);
        let formulas = formulas.filter_map(|formula| {
            let text = formula.attr("draw:formula")?;
            (text.len() <= LONGEST_FORMULA).then_some((formula.attr("draw:name")?, text))
        });
        Self {
            view,
            size: (width / HUNDREDTH, height / HUNDREDTH),
            changes: numbers(geometry.attr("draw:modifiers").unwrap_or_default()),
            formulas: formulas.collect(),
            known: RefCell::default(),
        }
    }

    fn word(&self, word: &str, depth: usize) -> Option<f64> {
        if let Some(name) = word.strip_prefix('?') {
            return self.formula(name, depth);
        }
        if let Some(place) = word.strip_prefix('$') {
            return self.changes.get(place.parse::<usize>().ok()?).copied();
        }
        Some(match word {
            "left" => self.view.x0,
            "top" => self.view.y0,
            "right" => self.view.x1,
            "bottom" => self.view.y1,
            "width" => self.view.width(),
            "height" => self.view.height(),
            "logwidth" => self.size.0,
            "logheight" => self.size.1,
            "xstretch" | "ystretch" => 0.0,
            "hasstroke" | "hasfill" => 1.0,
            "pi" => std::f64::consts::PI,
            _ => return number(word),
        })
    }

    fn formula(&self, name: &str, depth: usize) -> Option<f64> {
        if depth > DEEPEST {
            return None;
        }
        let (&name, &text) = self.formulas.get_key_value(name)?;
        let known = self.known.borrow().get(name).copied();
        if let Some(value) = known {
            return value;
        }
        self.known.borrow_mut().insert(name, None);
        let mut formula = Formula {
            values: self,
            rest: text,
            depth: depth + 1,
        };
        let value = formula.sum().filter(|value| value.is_finite());
        self.known.borrow_mut().insert(name, value);
        value
    }
}

/// What is left of a formula.
struct Formula<'a, 'r> {
    values: &'r Values<'a>,
    rest: &'a str,
    depth: usize,
}

impl Formula<'_, '_> {
    fn next(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start();
        self.rest.chars().next()
    }

    /// Whether the next letter is this one. Then it is gone.
    fn takes(&mut self, letter: char) -> bool {
        let is_it = self.next() == Some(letter);
        if is_it {
            self.rest = &self.rest[letter.len_utf8()..];
        }
        is_it
    }

    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        loop {
            if self.takes('+') {
                value += self.product()?;
            } else if self.takes('-') {
                value -= self.product()?;
            } else {
                return Some(value);
            }
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.part()?;
        loop {
            if self.takes('*') {
                value *= self.part()?;
            } else if self.takes('/') {
                let by = self.part()?;
                value = if by == 0.0 { 0.0 } else { value / by };
            } else {
                return Some(value);
            }
        }
    }

    fn part(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let value = self.inner_part();
        self.depth -= 1;
        value
    }

    fn inner_part(&mut self) -> Option<f64> {
        let first = self.next()?;
        if self.takes('-') {
            return Some(-self.part()?);
        }
        if self.takes('+') {
            return self.part();
        }
        if self.takes('(') {
            let value = self.sum()?;
            self.takes(')');
            return Some(value);
        }
        if first.is_ascii_digit() || first == '.' {
            let (number_text, rest) = self.rest.split_at(end_of_number(self.rest).max(1));
            self.rest = rest;
            return number(number_text);
        }
        let is_sign = first == '?' || first == '$';
        let start = usize::from(is_sign);
        let is_name = |letter: char| letter.is_alphanumeric() || letter == '_';
        let name = self.rest.get(start..)?;
        let end = start + name.find(|letter| !is_name(letter)).unwrap_or(name.len());
        if end == start {
            return None;
        }
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        if !is_sign && self.takes('(') {
            let mut values = [0.0; 3];
            for (at, value) in values.iter_mut().enumerate() {
                if at > 0 && !self.takes(',') {
                    break;
                }
                *value = self.sum()?;
            }
            self.takes(')');
            return function(word, values);
        }
        self.values.word(word, self.depth)
    }
}

fn function(name: &str, [a, b, c]: [f64; 3]) -> Option<f64> {
    Some(match name {
        "abs" => a.abs(),
        "sqrt" => a.max(0.0).sqrt(),
        "sin" => a.sin(),
        "cos" => a.cos(),
        "tan" => a.tan(),
        "atan" => a.atan(),
        "atan2" => a.atan2(b),
        "min" => a.min(b),
        "max" => a.max(b),
        "if" => {
            if a > 0.0 {
                b
            } else {
                c
            }
        }
        _ => return None,
    })
}

/// Paths with the same line and filling.
struct Part {
    /// Its place among all parts, also those without a line.
    number: usize,
    path: BezPath,
    fill: FillMode,
    has_line: bool,
}

struct Pen<'a, 'r> {
    values: &'r Values<'a>,
    path: BezPath,
    at: Point,
    fill: FillMode,
    has_line: bool,
    number: usize,
    done: Vec<Part>,
}

impl<'a, 'r> Pen<'a, 'r> {
    fn new(values: &'r Values<'a>) -> Self {
        Self {
            values,
            path: BezPath::new(),
            at: Point::ORIGIN,
            fill: FillMode::Norm,
            has_line: true,
            number: 0,
            done: Vec::new(),
        }
    }

    fn draw(&mut self, words: &[&str]) {
        let mut words = words.iter().take(MOST_WORDS).copied().peekable();
        let mut command = 'M';
        while let Some(&word) = words.peek() {
            let mut letters = word.chars();
            if let (Some(letter @ 'A'..='Z'), None) = (letters.next(), letters.next()) {
                words.next();
                command = letter;
                self.command(letter);
                continue;
            }
            let count = match command {
                'M' | 'L' | 'X' | 'Y' => 2,
                'Q' | 'G' => 4,
                'C' | 'T' | 'U' => 6,
                'A' | 'B' | 'V' | 'W' => 8,
                _ => {
                    words.next();
                    continue;
                }
            };
            let mut numbers = [0.0; 8];
            for number in &mut numbers[..count] {
                // A value that nobody can calculate is no reason to lose the
                // rest of the outline.
                let word = words.next().unwrap_or_default();
                *number = self.values.word(word, 0).unwrap_or(0.0).clamp(-1e9, 1e9);
            }
            self.step(&mut command, numbers);
        }
        self.finish();
    }

    /// The commands without numbers.
    fn command(&mut self, letter: char) {
        match letter {
            'Z' if self.has_start() => self.path.close_path(),
            'N' => self.finish(),
            'F' => self.fill = FillMode::None,
            'S' => self.has_line = false,
            // These four are not in the standard, and LibreOffice writes them. A
            // gray of 128 becomes 76, 102, 178 and 153 on its pages.
            'H' => self.fill = FillMode::Darken,
            'I' => self.fill = FillMode::DarkenLess,
            'J' => self.fill = FillMode::Lighten,
            'K' => self.fill = FillMode::LightenLess,
            _ => {}
        }
    }

    fn finish(&mut self) {
        let path = std::mem::take(&mut self.path);
        if path.elements().len() > 1 {
            self.done.push(Part {
                number: self.number,
                path,
                fill: self.fill,
                has_line: self.has_line,
            });
        }
        self.fill = FillMode::Norm;
        self.has_line = true;
        self.number += 1;
    }

    /// For the library, a path with only a start is empty.
    fn has_start(&self) -> bool {
        !self.path.elements().is_empty()
    }

    fn move_to(&mut self, point: Point) {
        self.path.move_to(point);
        self.at = point;
    }

    fn line_to(&mut self, point: Point) {
        if !self.has_start() {
            self.path.move_to(point);
        } else {
            self.path.line_to(point);
        }
        self.at = point;
    }

    fn step(&mut self, command: &mut char, n: [f64; 8]) {
        let point = |at: usize| Point::new(n[at], n[at + 1]);
        match *command {
            'M' => {
                self.move_to(point(0));
                // More points after the first one are lines.
                *command = 'L';
            }
            'L' => self.line_to(point(0)),
            'C' | 'Q' if !self.has_start() => self.line_to(point(0)),
            'C' => {
                self.path.curve_to(point(0), point(2), point(4));
                self.at = point(4);
            }
            'Q' => {
                self.path.quad_to(point(0), point(2));
                self.at = point(2);
            }
            // A quarter of an ellipse that starts along one axis, and the next
            // one along the other.
            'X' | 'Y' => {
                let (from, to) = (self.at, point(0));
                let is_across = *command == 'X';
                let corner = if is_across {
                    Point::new(to.x, from.y)
                } else {
                    Point::new(from.x, to.y)
                };
                // How far the handles of a curve go for a quarter of a circle.
                let far = 0.552_284_75;
                if !self.has_start() {
                    self.path.move_to(from);
                }
                self.path
                    .curve_to(from.lerp(corner, far), to.lerp(corner, far), to);
                self.at = to;
                *command = if is_across { 'Y' } else { 'X' };
            }
            // From one angle of an ellipse to another.
            'T' | 'U' => {
                let (start, end) = (n[4], n[5]);
                let turn = if (end - start).abs() >= 360.0 {
                    360.0_f64.copysign(end - start)
                } else {
                    (end - start).rem_euclid(360.0)
                };
                self.arc(
                    point(0),
                    Vec2::new(n[2], n[3]),
                    start,
                    turn,
                    *command == 'U',
                );
            }
            // The ellipse in a box, from one direction to another.
            'A' | 'B' | 'V' | 'W' => {
                let bounds = Rect::from_points(point(0), point(2));
                let radii = Vec2::new(bounds.width() / 2.0, bounds.height() / 2.0);
                let middle = bounds.center();
                let angle = |to: Point| {
                    let to = to - middle;
                    let part =
                        |length: f64, radius: f64| if radius > 0.0 { length / radius } else { 0.0 };
                    part(to.y, radii.y).atan2(part(to.x, radii.x)).to_degrees()
                };
                let (start, end) = (angle(point(4)), angle(point(6)));
                let turn = if matches!(*command, 'V' | 'W') {
                    (end - start).rem_euclid(360.0)
                } else {
                    -(start - end).rem_euclid(360.0)
                };
                let turn = if turn == 0.0 { 360.0 } else { turn };
                self.arc(middle, radii, start, turn, matches!(*command, 'B' | 'V'));
            }
            // Not in the standard: an arc from here, with its angles as the
            // eye sees them, and not on the ellipse.
            'G' => {
                let radii = Vec2::new(n[0], n[1]);
                let on_ellipse = |angle: f64| {
                    let angle = angle.to_radians();
                    let seen = (radii.x * angle.sin()).atan2(radii.y * angle.cos());
                    // `atan2` forgets whole turns.
                    let turns = ((angle - seen) / std::f64::consts::TAU).round();
                    (seen + turns * std::f64::consts::TAU).to_degrees()
                };
                let (start, end) = (on_ellipse(n[2]), on_ellipse(n[2] + n[3]));
                let from = start.to_radians();
                let middle = self.at - Vec2::new(radii.x * from.cos(), radii.y * from.sin());
                self.arc(middle, radii, start, end - start, false);
            }
            _ => {}
        }
    }

    /// The angles are in degrees, to the right.
    fn arc(&mut self, middle: Point, radii: Vec2, start: f64, turn: f64, is_new: bool) {
        let radii = Vec2::new(radii.x.abs(), radii.y.abs());
        let arc = Arc::new(middle, radii, start.to_radians(), turn.to_radians(), 0.0);
        let first = middle
            + Vec2::new(
                radii.x * arc.start_angle.cos(),
                radii.y * arc.start_angle.sin(),
            );
        if is_new {
            self.move_to(first);
        } else {
            self.line_to(first);
        }
        // Exact enough for the largest view boxes, which have many thousand
        // units for a few centimeters.
        let exact = (radii.x.max(radii.y) * 1e-4).max(1e-6);
        for step in arc.path_elements(exact).skip(1) {
            self.path.push(step);
        }
        self.at = middle
            + Vec2::new(
                radii.x * (arc.start_angle + arc.sweep_angle).cos(),
                radii.y * (arc.start_angle + arc.sweep_angle).sin(),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;

    fn read(attributes: &str, formulas: &[&str]) -> Option<Outline> {
        let formulas = formulas.iter().enumerate().map(|(at, formula)| {
            format!(r#"<draw:equation draw:name="f{at}" draw:formula="{formula}"/>"#)
        });
        let formulas: String = formulas.collect();
        let text = format!(r#"<x svg:viewBox="0 0 100 100" {attributes}>{formulas}</x>"#);
        outline(&parse(text.as_bytes()).unwrap(), 50.0, 200.0)
    }

    #[track_caller]
    fn first_path(attributes: &str, formulas: &[&str]) -> String {
        read(attributes, formulas).unwrap().paths[0]
            .d
            .replace(".000", "")
    }

    #[test]
    fn formulas_give_the_corners() {
        let path = r#"draw:modifiers="20 7" draw:enhanced-path="M ?f0 0 L ?f1 ?f2 $0 bottom Z N""#;
        let formulas = [
            "$0 *2",
            "if(?f0 -30, max(1,right), 0)",
            "sqrt(abs(-(2+7)))*10/ 3",
        ];
        assert_eq!(first_path(path, &formulas), "M 20 0 L 50 20 L 10 200 Z ");
    }

    #[test]
    fn a_formula_that_names_itself_has_no_value() {
        let path = r#"draw:enhanced-path="M 0 0 L ?f0 100 ?f2 ?f3""#;
        assert_eq!(
            first_path(path, &["?f1", "?f0+1", "?f2", "1/0"]),
            "M 0 0 L 0 200 L 0 0 "
        );
    }

    /// The value of the first formula, as the place where a line ends.
    #[track_caller]
    fn value(formulas: &[&str]) -> String {
        let path = first_path(r#"draw:enhanced-path="M 0 0 L ?f0 0""#, formulas);
        path.trim_start_matches("M 0 0 L ")
            .trim_end_matches(" 0 ")
            .to_owned()
    }

    #[test]
    fn a_file_can_have_only_some_formulas() {
        let mut formulas = vec!["40"; MOST_FORMULAS + 1];
        let last = format!("?f{}", MOST_FORMULAS - 1);
        formulas[0] = &last;
        assert_eq!(value(&formulas), "20");
        let next = format!("?f{MOST_FORMULAS}");
        formulas[0] = &next;
        assert_eq!(value(&formulas), "0");
        let long = format!("40{}", " ".repeat(LONGEST_FORMULA));
        assert_eq!(value(&[&long]), "0");
    }

    #[test]
    fn formulas_inside_of_each_other_have_an_end() {
        let chain = |length: usize| {
            let mut formulas: Vec<_> = (1..length).map(|next| format!("?f{next}")).collect();
            formulas.push("40".into());
            formulas
        };
        let value_of =
            |formulas: Vec<String>| value(&formulas.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(value_of(chain(100)), "20");
        assert_eq!(value_of(chain(1_000)), "0");
        for (open, close) in [("(", ")"), ("-", ""), ("abs(", ")"), ("if(1,", ")")] {
            let deep = |depth| format!("{}40{}", open.repeat(depth), close.repeat(depth));
            assert_eq!(value(&[&deep(50)]), "20", "{open}");
            assert_eq!(value(&[&deep(1_500)]), "0", "{open}");
        }
    }

    /// Without the values that are already known, this needs 2^69 steps.
    #[test]
    fn a_formula_is_calculated_only_once() {
        let formulas: Vec<_> = (1..70)
            .map(|next| format!("(?f{next}+?f{next})/2"))
            .chain(["40".into()])
            .collect();
        let formulas: Vec<_> = formulas.iter().map(String::as_str).collect();
        assert_eq!(value(&formulas), "20");
    }

    #[test]
    fn formulas_in_a_circle_have_an_end() {
        assert_eq!(value(&["?f0"]), "0");
        assert_eq!(value(&["?f1+40", "?f2", "?f0"]), "0");
        assert_eq!(value(&["if(1, ?f1, 0)", "max(?f0, 40)"]), "0");
    }

    #[test]
    fn a_division_by_zero_is_zero() {
        for formula in ["1/0", "0/0", "1/(2-2)", "-1/-0", "1/sin(0)"] {
            assert_eq!(value(&[&format!("40+{formula}")]), "20", "{formula}");
        }
    }

    #[test]
    fn a_value_that_is_no_number_does_not_get_into_a_path() {
        let large = "1000000000000*".repeat(40);
        for formula in [
            "NaN",
            "inf",
            "infinity",
            "sqrt(-1)",
            "1e999",
            &format!("{large}1"),
            &format!("({large}1)-({large}1)"),
            &format!("sin({large}1)"),
        ] {
            let found = value(&[formula]);
            assert!(
                found.parse::<f64>().is_ok_and(f64::is_finite),
                "{formula}: {found}"
            );
        }
        for changes in ["NaN 1", "1e999", "- . +"] {
            let path = format!(r#"draw:modifiers="{changes}" draw:enhanced-path="M 0 0 L $0 $1""#);
            let found = first_path(&path, &[]);
            assert!(
                !found.contains("NaN") && !found.contains("inf"),
                "{changes}: {found}"
            );
        }
    }

    #[test]
    fn a_circle_is_closed_and_touches_its_box() {
        for path in [
            "U 50 50 50 50 0 360 Z N",
            "V 0 0 100 100 0 50 0 50 Z N",
            "M 0 50 G 50 50 180 360 Z N",
        ] {
            let found = read(&format!(r#"draw:enhanced-path="{path}""#), &[]).unwrap();
            let bounds = crate::path::svg(&found.paths[0].d).bounding_box();
            let is_same = |a: f64, b: f64| (a - b).abs() < 0.1;
            assert!(
                is_same(bounds.x0, 0.0) && is_same(bounds.x1, 50.0),
                "{path} {bounds:?}"
            );
            assert!(
                is_same(bounds.y0, 0.0) && is_same(bounds.y1, 200.0),
                "{path} {bounds:?}"
            );
        }
    }

    #[test]
    fn quarters_go_along_one_axis_and_then_the_other() {
        let quarters = first_path(r#"draw:enhanced-path="M 0 50 Y 50 0 X 100 50""#, &[]);
        let bounds = crate::path::svg(&quarters).bounding_box();
        assert_eq!(bounds, Rect::new(0.0, 0.0, 50.0, 100.0));
    }

    #[test]
    fn each_part_has_its_own_line_and_filling() {
        let found = read(
            r#"draw:mirror-horizontal="true" draw:text-areas="0 0 50 ?f0"
               draw:enhanced-path="M 0 0 L 100 100 F N M 0 0 L 9 9 S N M 5 5 N""#,
            &["height / 4"],
        )
        .unwrap();
        let parts: Vec<_> = found
            .paths
            .iter()
            .map(|part| (part.fill, part.stroke))
            .collect();
        assert_eq!(parts, [(FillMode::None, true), (FillMode::Norm, false)]);
        assert_eq!(found.paths[0].d.replace(".000", ""), "M 50 0 L 0 200 ");
        assert_eq!(found.text, Some(Rect::new(25.0, 0.0, 50.0, 50.0)));
    }

    #[test]
    fn an_empty_view_has_hundredths_of_a_millimeter() {
        let path = r#"svg:viewBox="0 0 0 0" draw:enhanced-path="M 0 0 L logwidth logheight N""#;
        let geometry = parse(format!("<x {path}/>").as_bytes()).unwrap();
        let found = outline(&geometry, 72.0, 36.0).unwrap();
        assert_eq!(found.paths[0].d, "M 0.000 0.000 L 72.000 36.000 ");
    }

    #[test]
    fn a_part_of_a_path_can_have_a_box_of_its_own() {
        let path = r#"svg:viewBox="0 0 0 0" drawooo:sub-view-size="100 200 0 0"
            draw:enhanced-path="M 0 0 N" drawooo:enhanced-path="M 0 0 L 50 50 N M 0 0 L logwidth 0 N""#;
        let geometry = parse(format!("<x {path}/>").as_bytes()).unwrap();
        let found = outline(&geometry, 72.0, 72.0).unwrap();
        let lines: Vec<_> = found.paths.iter().map(|path| path.d.as_str()).collect();
        assert_eq!(
            lines,
            [
                "M 0.000 0.000 L 36.000 18.000 ",
                "M 0.000 0.000 L 72.000 0.000 "
            ]
        );
    }

    #[test]
    fn a_wide_box_keeps_its_round_corners() {
        // The box is 50 wide and 200 high.
        let path = r#"draw:path-stretchpoint-y="50" draw:path-stretchpoint-x="50"
            draw:enhanced-path="M 0 10 L 10 0 90 0 100 90 90 100 N""#;
        assert_eq!(
            first_path(path, &[]),
            "M 0 5 L 5 0 L 45 0 L 50 195 L 45 200 "
        );
    }

    #[test]
    fn nonsense_gives_nothing() {
        for path in [
            "",
            "Z",
            "nonsense",
            "M",
            "L 1",
            "?",
            "9 9",
            "\u{e4}\u{20ac}",
        ] {
            let found = read(
                &format!(r#"draw:enhanced-path="{path}""#),
                &["(", "1+", "sin(", "f0()"],
            );
            assert!(found.is_none_or(|found| found.paths.len() == 1), "{path}");
        }
    }
}
