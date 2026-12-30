//! Letters that PDFium leaves out of its text.
//!
//! PDFium makes a list of the letters of a page, and Depaper takes the text
//! from it. An operation without ink is not in this list. Most of them show a
//! space. But for PDFium a single letter has no ink either if the replacement
//! of a missing font does not have it. This is the "1" of "page 1" in a Chinese
//! font, although the picture has it from another font.
//!
//! So Depaper compares the operations of a page with the pieces of text that
//! PDFium has for them, and puts these letters back into their lines.

use std::collections::BTreeSet;

use pdfium_render::prelude::*;

use super::geometry::Frame;
use super::named_fonts::UNKNOWN;
use super::order::{Letter, SPACE};
use super::pieces::Piece;

/// PDFium has the same limit for a text without ink.
const NOTHING: f32 = 0.01;

/// The way from a drawing to the page.
type Matrix = [f32; 6];

pub struct Lost {
    /// `UNKNOWN` if nobody knows it.
    pub unicode: char,
    matrix: Matrix,
    size: f32,
    width: f32,
    pub hidden: bool,
}

/// Lost letters of which nobody can say where they are.
#[derive(Default)]
pub struct Unclear {
    pub count: usize,
    pub fonts: BTreeSet<String>,
}

/// Calls `found` for each lost letter of a page. `pieces` is what the content
/// of the page says. If PDFium has other operations than the content, the
/// result has only the number of the letters.
pub fn lost_letters(
    page: &PdfPage<'_>,
    pieces: &[Piece],
    found: &mut dyn FnMut(&PdfFont<'_>, Lost),
) -> Unclear {
    let letters = pieces.iter();
    let letters = letters.filter(|piece| matches!(piece, Piece::Letter { .. }));
    let letters = letters.count();
    let mut unclear = Unclear::default();
    if letters == 0 {
        return unclear;
    }
    let mut is_same = true;
    let mut count = 0;
    for_each_text(page.objects().iter(), IDENTITY, &mut |text, is_empty, _| {
        let piece = pieces.get(count);
        count += 1;
        is_same &= piece.is_some_and(|piece| !is_empty || *piece != Piece::Several);
        let font = text.font();
        if is_empty && !font.is_embedded().unwrap_or(true) {
            unclear.count += 1;
            unclear.fonts.insert(font.name());
        }
    });
    if !is_same || count != pieces.len() {
        // Some of them are only spaces.
        unclear.count = unclear.count.min(letters);
        return unclear;
    }
    let mut pieces = pieces.iter();
    for_each_text(
        page.objects().iter(),
        IDENTITY,
        &mut |text, is_empty, matrix| {
            if let (Some(Piece::Letter { unicode, width }), true) = (pieces.next(), is_empty) {
                let lost = Lost {
                    unicode: unicode.unwrap_or(UNKNOWN),
                    matrix,
                    size: text.unscaled_font_size().value,
                    width: *width,
                    hidden: text.render_mode() == PdfPageTextRenderMode::Invisible,
                };
                found(&text.font(), lost);
            }
        },
    );
    Unclear::default()
}

const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// PDFium can draw and read characters in the previous font after a gs.
/// Finding an object's characters scans the page. If there are many
/// affected objects, identify the unaffected ones instead. Never treat
/// the remaining characters as reliable when the budget runs out.
pub fn indirect_letters(
    page: &PdfPage<'_>,
    text: &PdfPageText<'_>,
    pieces: &[Piece],
) -> BTreeSet<usize> {
    let mut indices = BTreeSet::new();
    if !pieces.contains(&Piece::Indirect) {
        return indices;
    }
    let indirect = pieces.iter().filter(|p| **p == Piece::Indirect).count();
    let mut remaining = (1_000_000 / text.chars().len().max(1)).max(32);
    let ordinary = indirect > remaining || indirect > pieces.len() - indirect;
    let mut count = 0;
    let mut failed = false;
    for_each_text(page.objects().iter(), IDENTITY, &mut |object, _, _| {
        let selected = pieces.get(count) == Some(&Piece::Indirect);
        if remaining > 0 && selected != ordinary {
            remaining -= 1;
            if let Ok(chars) = text.chars_for_object(object) {
                indices.extend(chars.iter().map(|letter| letter.index()));
            } else {
                failed = true;
            }
        }
        count += 1;
    });
    if count != pieces.len() || failed {
        return text.chars().iter().map(|letter| letter.index()).collect();
    }
    if ordinary {
        return text
            .chars()
            .iter()
            .map(|letter| letter.index())
            .filter(|index| !indices.contains(index))
            .collect();
    }
    indices
}

/// Calls `found` for each text in the order of the content, also inside of
/// drawings: whether it has no ink, and its way to the page.
fn for_each_text<'a>(
    objects: impl Iterator<Item = PdfPageObject<'a>>,
    outer: Matrix,
    found: &mut dyn FnMut(&PdfPageTextObject<'_>, bool, Matrix),
) {
    let inside = |matrix: std::result::Result<PdfMatrix, PdfiumError>| {
        let matrix = matrix.unwrap_or(PdfMatrix::IDENTITY);
        let [a, b, c, d, e, f] = [
            matrix.a(),
            matrix.b(),
            matrix.c(),
            matrix.d(),
            matrix.e(),
            matrix.f(),
        ];
        let (x, y) = through(outer, e, f);
        let [ax, bx, cx, dx, ..] = outer;
        [
            a * ax + b * cx,
            a * bx + b * dx,
            c * ax + d * cx,
            c * bx + d * dx,
            x,
            y,
        ]
    };
    for object in objects {
        if let Some(text) = object.as_text_object() {
            let is_empty = object
                .width()
                .is_ok_and(|width| width.value.abs() < NOTHING);
            found(text, is_empty, inside(text.matrix()));
        } else if let Some(form) = object.as_x_object_form_object() {
            for_each_text(form.iter(), inside(form.matrix()), found);
        }
    }
}

fn through([a, b, c, d, e, f]: Matrix, x: f32, y: f32) -> (f32, f32) {
    (a * x + c * y + e, b * x + d * y + f)
}

impl Lost {
    /// The letter with its place on the upright page.
    fn placed(&self, frame: Frame) -> Letter {
        /// The usual height of a line above and below the letters.
        const HIGH: f32 = 0.9;
        const DEEP: f32 = -0.2;
        let at = |x: f32, y: f32| {
            let (x, y) = through(self.matrix, x * self.size, y * self.size);
            frame.to_upright(x, y)
        };
        let corners = [
            at(0.0, HIGH),
            at(self.width, HIGH),
            at(0.0, DEEP),
            at(self.width, DEEP),
        ];
        let least =
            |value: fn(&(f32, f32)) -> f32| corners.iter().map(value).fold(f32::INFINITY, f32::min);
        let [_, _, c, d, ..] = self.matrix;
        let (origin, baseline) = at(0.0, 0.0);
        let (left, right) = (least(|corner| corner.0), -least(|corner| -corner.0));
        Letter {
            unicode: self.unicode,
            left,
            top: least(|corner| corner.1),
            right,
            bottom: -least(|corner| -corner.1),
            origin,
            baseline,
            size: self.size * c.hypot(d),
            middle: (left + right) / 2.0,
            hidden: self.hidden,
        }
    }

    /// Puts the letter into the line where it stands.
    pub fn insert(&self, lines: &mut Vec<Vec<Letter>>, frame: Frame) {
        insert(lines, self.placed(frame));
    }
}

fn insert(lines: &mut Vec<Vec<Letter>>, new: Letter) {
    /// Programs draw a letter again beside itself to make it bold, or for a
    /// shadow. No letter is so narrow that two of them can be this near.
    const SAME_PLACE: f32 = 0.125;
    let is_same = |letter: &Letter| {
        let far = SAME_PLACE * new.size;
        letter.unicode == new.unicode
            && letter.hidden == new.hidden
            && (letter.origin - new.origin).abs() < far
            && (letter.baseline - new.baseline).abs() < far
    };
    if lines.iter().flatten().any(is_same) {
        return;
    }
    // An exponent stands above its line.
    let is_near = |letter: &Letter| {
        let far = letter.size.max(new.size) / 2.0;
        !letter.unicode.is_whitespace() && (letter.baseline - new.baseline).abs() < far
    };
    let distance = |letter: &Letter| (letter.left - new.right).max(new.left - letter.right);
    let distances = lines.iter().enumerate().filter_map(|(index, line)| {
        let distances = line.iter().filter(|letter| is_near(letter)).map(distance);
        let least = distances.min_by(f32::total_cmp)?;
        Some((index, least.max(0.0)))
    });
    let nearest = distances.min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((index, _)) = nearest else {
        // It has a line of its own.
        let is_below = |line: &Vec<Letter>| {
            let first = line.iter().find(|letter| !letter.unicode.is_whitespace());
            first.is_some_and(|first| first.baseline > new.baseline)
        };
        let place = lines.iter().position(is_below).unwrap_or(lines.len());
        lines.insert(place, vec![new]);
        return;
    };
    let line = &mut lines[index];
    let middle = |letter: &Letter| letter.left + letter.right;
    let end = line
        .iter()
        .position(|letter| is_near(letter) && middle(letter) > middle(&new));
    let end = end.unwrap_or(line.len());
    let is_letter = |letter: &Letter| !letter.unicode.is_whitespace();
    let start = line[..end]
        .iter()
        .rposition(is_letter)
        .map_or(0, |last| last + 1);
    // For PDFium there was only a gap, so the spaces come from the places.
    let space = Letter {
        unicode: ' ',
        ..new
    };
    let is_far = |gap: f32| gap > SPACE * new.size;
    let mut part = Vec::new();
    let before = start.checked_sub(1).map(|last| line[last]);
    if before.is_some_and(|before| is_far(new.left - before.right)) {
        part.push(space);
    }
    part.push(new);
    if line
        .get(end)
        .is_some_and(|after| is_far(after.left - new.right))
    {
        part.push(space);
    }
    line.splice(start..end, part);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters with a width of 5 for the text of a line.
    fn line(text: &str, left: f32, baseline: f32) -> Vec<Letter> {
        let letters = text.chars().enumerate();
        letters
            .filter(|(_, unicode)| *unicode != '_')
            .map(|(index, unicode)| Letter {
                unicode,
                left: left + 5.0 * index as f32,
                right: left + 5.0 * (index + 1) as f32,
                baseline,
                size: 10.0,
                ..Letter::default()
            })
            .collect()
    }

    fn text(lines: &[Vec<Letter>]) -> Vec<String> {
        let text = |line: &Vec<Letter>| line.iter().map(|letter| letter.unicode).collect();
        lines.iter().map(text).collect()
    }

    #[test]
    fn a_lost_letter_comes_back_to_its_place() {
        let page = || vec![line("5 _g a", 10.0, 100.0), line("b", 10.0, 130.0)];
        let with = |letter: Vec<Letter>| {
            let mut page = page();
            insert(&mut page, letter[0]);
            text(&page)
        };
        assert_eq!(with(line("µ", 20.0, 100.0)), ["5 µg a", "b"]);
        assert_eq!(with(line("x", 5.0, 100.5)), ["x5 g a", "b"]);
        assert_eq!(with(line("x", 50.0, 100.0)), ["5 g a x", "b"]);
        assert_eq!(with(line("x", 10.0, 115.0)), ["5 g a", "x", "b"]);
        assert_eq!(with(line("x", 10.0, 160.0)), ["5 g a", "b", "x"]);
    }

    #[test]
    fn two_columns_stay_apart() {
        let mut page = vec![line("left", 10.0, 100.0), line("_ight", 200.0, 100.0)];
        insert(&mut page, line("r", 200.0, 100.0)[0]);
        assert_eq!(text(&page), ["left", "right"]);
    }
}
