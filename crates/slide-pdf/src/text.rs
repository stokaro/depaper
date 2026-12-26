//! The text of a slide with the fonts in the file.
//!
//! The way from the letters of DeckCraft to those of `krilla` goes back to the
//! crate `deckcraft-pdf`, and visible text to a proposal of zest.hogun for it, see
//! `licenses/deckcraft-MIT.txt`.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use deckcraft_fonts::{FontDb, FontFace};
use deckcraft_model::text::Paragraph;
use deckcraft_render::PlacedText;
use deckcraft_text::{Deco, GlyphRun};
use krilla::geom::Point;
use krilla::num::NormalizedF32;
use krilla::paint::{Fill, FillRule};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph};
use kurbo::{Affine, BezPath, Rect, Shape as _};
use skrifa::raw::TableProvider;

use crate::draw::{area, fill, line, stroke, transform};
use crate::{Error, Result};

/// The fonts in the file.
#[derive(Default)]
pub struct Fonts(HashMap<u32, Option<Font>>);

impl Fonts {
    /// Nothing for a font that must not be in the file.
    fn get(&mut self, face: &FontFace) -> Result<Option<Font>> {
        if let Some(font) = self.0.get(&face.id()) {
            return Ok(font.clone());
        }
        let font = if may_be_in_a_file(face) {
            let font = Font::new(face.data().to_vec().into(), face.index());
            Some(font.ok_or_else(|| Error::Font(face.family.clone()))?)
        } else {
            None
        };
        self.0.insert(face.id(), font.clone());
        Ok(font)
    }
}

/// The maker of a font can forbid to put it into other files, or only a part of
/// it. Then its letters are drawn as forms.
fn may_be_in_a_file(face: &FontFace) -> bool {
    let table = face.skrifa().and_then(|font| font.os2().ok());
    let rights = table.map_or(0, |table| table.fs_type());
    rights & 0x000f != 0x0002 && rights & 0x0300 == 0
}

/// Without the kinds of text that only DeckCraft can draw.
pub fn is_plain(text: &PlacedText) -> bool {
    let is_plain = |run: &GlyphRun| {
        let is_colored = run.face.is_color() && run.outline.is_none();
        run.gradient.is_none() && run.effects.is_none() && !is_colored
    };
    text.layout.picture_bullets.is_empty() && text.layout.runs.iter().all(is_plain)
}

/// Text that nobody sees. A reader finds it, and can copy it.
pub fn hidden(surface: &mut Surface<'_>, text: &PlacedText, fonts: &mut Fonts) -> Result<()> {
    let mut letters = Letters::new(text);
    for run in &text.layout.runs {
        if let Some(line) = Line::new(run, letters.of(run)) {
            hide(surface, run, &line, text.transform, fonts)?;
        }
    }
    Ok(())
}

pub fn shown(surface: &mut Surface<'_>, text: &PlacedText, fonts: &mut Fonts) -> Result<()> {
    let decorations = &text.layout.decos;
    for decoration in decorations.iter().filter(|it| it.behind) {
        decorate(surface, decoration, text.transform);
    }
    let mut letters = Letters::new(text);
    for run in &text.layout.runs {
        let line = Line::new(run, letters.of(run));
        // The other kinds of a font that has several in one file, and letters that
        // stand upright in a line from the top to the bottom.
        let axes = run.face.location().coords();
        let is_other = run.upright || axes.iter().any(|axis| axis.to_f32() != 0.0);
        let font = fonts.get(&run.face)?.filter(|_| !is_other);
        match (line, font) {
            (Some(line), Some(font)) => show(surface, run, &line, text.transform, font),
            (line, _) => {
                outlines(surface, run, text.transform);
                if let Some(line) = line {
                    hide(surface, run, &line, text.transform, fonts)?;
                }
            }
        }
    }
    for decoration in decorations.iter().filter(|it| !it.behind) {
        decorate(surface, decoration, text.transform);
    }
    Ok(())
}

fn hide(
    surface: &mut Surface<'_>,
    run: &GlyphRun,
    line: &Line,
    by: Affine,
    fonts: &mut Fonts,
) -> Result<()> {
    surface.push_transform(&transform(by * line.start));
    surface.set_stroke(None);
    surface.set_fill(Some(Fill {
        opacity: NormalizedF32::ZERO,
        ..Fill::default()
    }));
    let size = run.size as f32;
    if let Some(font) = fonts.get(&run.face)? {
        let start = Point::from_xy(0.0, 0.0);
        surface.draw_glyphs(start, &line.glyphs, font, &line.text, size, false);
    } else {
        for word in words(line, &run.face) {
            let Some(font) = fonts.get(&word.face)? else {
                continue;
            };
            let place = Affine::translate((f64::from(word.left * size), 0.0));
            surface.push_transform(&transform(
                place * Affine::scale_non_uniform(word.scale, 1.0),
            ));
            let start = Point::from_xy(0.0, 0.0);
            surface.draw_glyphs(start, &word.glyphs, font, &word.text, size, false);
            surface.pop();
        }
    }
    surface.pop();
    Ok(())
}

fn show(surface: &mut Surface<'_>, run: &GlyphRun, line: &Line, by: Affine, font: Font) {
    let opacity = run.alpha * f64::from(run.color.a) / 255.0;
    surface.push_transform(&transform(by * line.start * slant(run)));
    surface.set_fill(Some(fill(run.color, opacity, FillRule::NonZero)));
    surface.set_stroke(edge(run, run.size));
    let start = Point::from_xy(0.0, 0.0);
    let size = run.size as f32;
    surface.draw_glyphs(start, &line.glyphs, font, &line.text, size, false);
    surface.pop();
}

/// The edge of the letters, or a second line around them if a font has no bold
/// ones. The letters are `size` large.
fn edge(run: &GlyphRun, size: f64) -> Option<krilla::paint::Stroke> {
    if let Some((color, width)) = run.outline {
        return Some(stroke(color, width * size / run.size, 1.0));
    }
    run.fake_bold
        .then(|| stroke(run.color, size * 0.025, run.alpha))
}

/// For a font without slanted letters.
fn slant(run: &GlyphRun) -> Affine {
    let slant = if run.fake_italic { -0.2 } else { 0.0 };
    Affine::new([1.0, 0.0, slant, 1.0, 0.0, 0.0])
}

/// The letters as forms, and not as text.
fn outlines(surface: &mut Surface<'_>, run: &GlyphRun, by: Affine) {
    let size = run.face.upem.max(1.0);
    for (glyph, x, y) in &run.glyphs {
        let form = FontDb::global().outline(&run.face, *glyph);
        let place = Affine::translate((*x, *y));
        let place = match run.upright_centre(*glyph, *x, *y) {
            Some(center) => Affine::rotate_about(-std::f64::consts::FRAC_PI_2, center) * place,
            None => place,
        };
        let by = by * place * slant(run) * Affine::scale(run.size / size);
        surface.push_transform(&transform(by));
        area(surface, &form, run.color, run.alpha, FillRule::NonZero);
        if let Some(edge) = edge(run, size) {
            line(surface, &form, edge);
        }
        surface.pop();
    }
}

/// A line under, through or behind the text.
fn decorate(surface: &mut Surface<'_>, decoration: &Deco, by: Affine) {
    surface.push_transform(&transform(by));
    if let Some((points, width)) = decoration.wave() {
        let mut form = BezPath::new();
        for (number, point) in points.into_iter().enumerate() {
            if number == 0 {
                form.move_to(point);
            } else {
                form.line_to(point);
            }
        }
        let stroke = krilla::paint::Stroke {
            line_join: krilla::paint::LineJoin::Miter,
            ..stroke(decoration.color, width.max(0.01), 1.0)
        };
        line(surface, &form, stroke);
    } else {
        let mut form = BezPath::new();
        for piece in decoration.pieces() {
            form.extend(Rect::to_path(&piece, 0.1));
        }
        area(surface, &form, decoration.color, 1.0, FillRule::NonZero);
    }
    surface.pop();
}

/// The letters of each paragraph.
struct Letters<'a> {
    text: &'a PlacedText,
    known: HashMap<usize, Vec<char>>,
}

impl<'a> Letters<'a> {
    fn new(text: &'a PlacedText) -> Self {
        Self {
            text,
            known: HashMap::new(),
        }
    }

    fn of(&mut self, run: &GlyphRun) -> &[char] {
        self.known.entry(run.para).or_insert_with(|| {
            let paragraph = self.text.body.paragraphs.get(run.para);
            paragraph.map(letters).unwrap_or_default()
        })
    }
}

fn letters(paragraph: &Paragraph) -> Vec<char> {
    let runs = paragraph.runs.iter();
    runs.flat_map(|run| run.content().chars()).collect()
}

/// Letters in one font that stand beside each other.
struct Line {
    /// The place of the first letter.
    start: Affine,
    glyphs: Vec<KrillaGlyph>,
    text: String,
}

/// A word in another font. All sizes are parts of the size of the font.
struct Word {
    face: Arc<FontFace>,
    left: f32,
    /// How much wider the letters have to be. With spaces between them in place of
    /// this, a reader would see more than one word.
    scale: f64,
    glyphs: Vec<KrillaGlyph>,
    text: String,
}

/// The same words in fonts that can be in a file. A letter that none of them has is
/// missing.
fn words(line: &Line, own: &FontFace) -> Vec<Word> {
    let is_free = |face: &FontFace| !face.is_color() && may_be_in_a_file(face);
    let mut words: Vec<(Word, f32)> = Vec::new();
    let mut is_new = true;
    for (letter, left, width) in line.letters() {
        let other = FontDb::global().fallback_for_filtered(letter, own.id(), is_free);
        let Some(face) = other else {
            is_new = true;
            continue;
        };
        if is_new
            || words
                .last()
                .is_none_or(|(word, _)| word.face.id() != face.id())
        {
            let word = Word {
                face: face.clone(),
                left,
                scale: 1.0,
                glyphs: Vec::new(),
                text: String::new(),
            };
            words.push((word, 0.0));
        }
        if let Some((word, wanted)) = words.last_mut() {
            let glyph = face.glyph_for(letter);
            let own = (face.advance(glyph) / face.upem.max(1.0)) as f32;
            let start = word.text.len();
            word.text.push(letter);
            let place = start..word.text.len();
            let glyph = KrillaGlyph::new(GlyphId::new(glyph), own, 0.0, 0.0, 0.0, place, None);
            word.glyphs.push(glyph);
            *wanted += width;
        }
        is_new = letter.is_whitespace();
    }
    let words = words.into_iter().map(|(mut word, wanted)| {
        let own: f32 = word.glyphs.iter().map(|glyph| glyph.x_advance).sum();
        let scale = f64::from(wanted / own);
        if scale.is_finite() && scale > 0.0 {
            word.scale = scale;
        }
        word
    });
    words.collect()
}

impl Line {
    /// Nothing for bullets and spaces, which are no text for a reader.
    fn new(run: &GlyphRun, paragraph: &[char]) -> Option<Self> {
        let (_, left, baseline) = *run.glyphs.first()?;
        let end = run.chars.1.min(paragraph.len());
        let text: String = paragraph.get(run.chars.0..end)?.iter().collect();
        let is_text = run.cells.len() == run.glyphs.len() && !text.trim().is_empty();
        if !is_text || !run.size.is_finite() || run.size <= 0.0 {
            return None;
        }
        let places = places(run, &text);
        let glyphs = run.glyphs.iter().zip(places).enumerate();
        let glyphs = glyphs.map(|(index, ((glyph, x, y), place))| {
            let width = match run.glyphs.get(index + 1) {
                Some((_, next, _)) => (next - x) / run.size,
                None => run.face.advance(*glyph) / run.face.upem.max(1.0),
            };
            // Down is more for DeckCraft, and less for `krilla`.
            let up = ((baseline - y) / run.size) as f32;
            KrillaGlyph::new(
                GlyphId::new(*glyph),
                width as f32,
                0.0,
                up,
                0.0,
                place,
                None,
            )
        });
        Some(Self {
            start: Affine::translate((left, baseline)),
            glyphs: glyphs.collect(),
            text,
        })
    }

    /// Each letter with its place and its width, from the left to the right. A form
    /// can stand for more than one letter, and they get the same width then.
    fn letters(&self) -> Vec<(char, f32, f32)> {
        let mut letters = Vec::new();
        let mut left = 0.0;
        for glyph in &self.glyphs {
            let text = &self.text[glyph.text_range.clone()];
            let mut inside: Vec<_> = text.chars().collect();
            if inside.iter().copied().all(is_from_the_right) {
                inside.reverse();
            }
            let width = glyph.x_advance / inside.len().max(1) as f32;
            let inside = inside.into_iter().enumerate();
            letters.extend(inside.map(|(at, letter)| (letter, left + at as f32 * width, width)));
            left += glyph.x_advance;
        }
        letters
    }
}

/// The blocks of Unicode for Hebrew, Arabic, Syriac and other scripts that are written
/// from the right to the left.
fn is_from_the_right(letter: char) -> bool {
    matches!(letter,
        '\u{590}'..='\u{8ff}'
        | '\u{fb1d}'..='\u{fdff}'
        | '\u{fe70}'..='\u{fefe}'
        | '\u{10800}'..='\u{10fff}'
        | '\u{1e800}'..='\u{1efff}')
}

/// The part of the text for each glyph. Several glyphs can stand for one letter,
/// and one glyph for several letters.
fn places(run: &GlyphRun, text: &str) -> Vec<Range<usize>> {
    let bytes: Vec<_> = text.char_indices().map(|(byte, _)| byte).collect();
    let byte = |letter: usize| {
        let inside = letter.checked_sub(run.chars.0);
        let byte = inside.and_then(|letter| bytes.get(letter));
        byte.copied().unwrap_or(text.len())
    };
    let mut starts: Vec<_> = run.cells.iter().map(|(letter, _)| *letter).collect();
    starts.sort_unstable();
    let places = (0..run.glyphs.len()).map(|glyph| {
        let Some((letter, _)) = run.cells.get(glyph) else {
            return text.len()..text.len();
        };
        let next = starts.partition_point(|start| start <= letter);
        let end = starts.get(next).map_or(text.len(), |next| byte(*next));
        byte(*letter)..end
    });
    places.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The letters of a line whose forms have these texts, from the left to the right.
    fn letters(text: &str, forms: &[&str]) -> String {
        let glyphs = forms.iter().map(|form| {
            let start = text.find(form).unwrap();
            let place = start..start + form.len();
            KrillaGlyph::new(GlyphId::new(1), 1.0, 0.0, 0.0, 0.0, place, None)
        });
        let line = Line {
            start: Affine::IDENTITY,
            glyphs: glyphs.collect(),
            text: text.to_owned(),
        };
        let letters = line.letters();
        assert!(letters.is_sorted_by_key(|(_, left, _)| *left));
        letters.into_iter().map(|(letter, ..)| letter).collect()
    }

    /// Lam and alef have one form together.
    #[test]
    fn letters_of_one_form_keep_the_order_of_their_script() {
        let word = "السلام";
        let seen = letters(word, &["م", "لا", "س", "ل", "ا"]);
        assert_eq!(seen.chars().rev().collect::<String>(), word);
        assert_eq!(letters("office", &["o", "ffi", "c", "e"]), "office");
    }
}
