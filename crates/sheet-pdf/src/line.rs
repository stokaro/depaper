//! One line of text: the order of its letters, their fonts and their places.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use krilla::text::{GlyphId, KrillaGlyph};
use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};
use wordcraft_fonts::{Feature, FontFace, ShapedGlyph, feature, shape_run};

use crate::font::Font;

/// In which direction a line starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextDirection {
    /// The first letter with a direction decides.
    #[default]
    Auto,
    /// The first sign that is no space decides. This is the rule of tables.
    Context,
    LeftToRight,
    RightToLeft,
}

impl TextDirection {
    /// The direction of a paragraph, before it becomes several lines.
    pub fn resolve(self, text: &str) -> Self {
        let is_right_to_left = match self {
            Self::Auto => {
                let paragraphs = BidiInfo::new(text, None).paragraphs;
                paragraphs.first().is_some_and(|it| it.level.is_rtl())
            }
            Self::Context => text
                .chars()
                .find(|letter| !letter.is_whitespace())
                .is_some_and(is_right_to_left),
            direction => return direction,
        };
        if is_right_to_left {
            Self::RightToLeft
        } else {
            Self::LeftToRight
        }
    }
}

fn is_right_to_left(letter: char) -> bool {
    matches!(bidi_class(letter), BidiClass::R | BidiClass::AL)
}

/// In points, as the line is drawn.
pub fn text_width(font: Font, size: f32, text: &str) -> f32 {
    text_width_with_direction(font, size, text, TextDirection::Auto)
}

pub fn text_width_with_direction(
    font: Font,
    size: f32,
    text: &str,
    direction: TextDirection,
) -> f32 {
    Line::new(font, text, direction).width() * size
}

/// Whether the width of the text is the sum of [`Font::char_width`]. GridCraft
/// breaks such lines faster.
pub fn width_is_char_sum(_: Font, text: &str, direction: TextDirection) -> bool {
    direction.resolve(text) == TextDirection::LeftToRight && text.chars().all(stands_alone)
}

/// Letters that never change their form or their place beside others.
fn stands_alone(letter: char) -> bool {
    matches!(letter,
        ' '..='\u{7e}'
        | '\u{a0}'..='\u{ac}'
        | '\u{ae}'..='\u{2ff}'
        // Greek and Cyrillic.
        | '\u{370}'..='\u{482}'
        | '\u{48a}'..='\u{52f}'
        // Dashes, quotes and signs of currencies.
        | '\u{2010}'..='\u{2027}'
        | '\u{20a0}'..='\u{20cf}'
        // Chinese, Japanese and Korean.
        | '\u{3000}'..='\u{3029}'
        | '\u{3030}'..='\u{3098}'
        | '\u{309b}'..='\u{9fff}'
        | '\u{ac00}'..='\u{d7a3}'
        | '\u{f900}'..='\u{faff}'
        | '\u{ff00}'..='\u{ffef}')
}

/// Needs more room above and below than a Latin letter.
fn is_tall(letter: char) -> bool {
    letter >= '\u{590}' && !stands_alone(letter) && !matches!(letter, '\u{2000}'..='\u{2bff}')
}

/// The letters that no installed font has, and how many of each there are.
/// The page has an empty box in the place of each.
pub fn letters_without_font(text: &str) -> BTreeMap<char, u64> {
    let mut missing = BTreeMap::new();
    for letter in text.chars().filter(|letter| !is_silent(*letter)) {
        *missing.entry(letter).or_default() += 1;
    }
    missing.retain(|letter, _| !Font::Helvetica.can_encode(*letter));
    missing
}

/// It has an effect on others, or none, and nobody sees it.
fn is_silent(letter: char) -> bool {
    letter.is_control()
        || matches!(letter,
            '\u{ad}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e0fff}')
}

/// Letters beside each other with the same font and the same direction.
pub(crate) struct Piece {
    pub face: Arc<FontFace>,
    pub text: String,
    /// From left to right.
    pub glyphs: Vec<KrillaGlyph>,
    /// The size of the font is one.
    pub width: f32,
}

/// Its pieces go from left to right.
pub(crate) struct Line {
    pub pieces: Vec<Piece>,
}

impl Line {
    pub fn new(font: Font, text: &str, direction: TextDirection) -> Self {
        let level = match direction.resolve(text) {
            TextDirection::RightToLeft => Level::rtl(),
            _ => Level::ltr(),
        };
        // The end of a line and a tab have no picture of their own.
        let is_end = |letter: char| letter.is_control() || letter == '\u{2029}';
        let text: String = text
            .chars()
            .map(|letter| if is_end(letter) { ' ' } else { letter })
            .collect();
        // Most texts do not need the rules for two directions.
        if level.is_ltr() && !text.chars().any(needs_order) {
            return Self {
                pieces: pieces(font, &text, false),
            };
        }
        let order = BidiInfo::new(&text, Some(level));
        let mut found = Vec::new();
        for paragraph in &order.paragraphs {
            let (levels, runs) = order.visual_runs(paragraph, paragraph.range.clone());
            for run in runs {
                let is_rtl = levels.get(run.start).is_some_and(|level| level.is_rtl());
                found.extend(pieces(font, &text[run], is_rtl));
            }
        }
        Self { pieces: found }
    }

    pub fn width(&self) -> f32 {
        self.pieces.iter().map(|piece| piece.width).sum()
    }
}

fn needs_order(letter: char) -> bool {
    is_right_to_left(letter)
        || matches!(letter, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        || bidi_class(letter) == BidiClass::AN
}

/// Cuts letters of one direction where the font changes.
fn pieces(font: Font, text: &str, is_rtl: bool) -> Vec<Piece> {
    let mut parts: Vec<(Arc<FontFace>, Range<usize>)> = Vec::new();
    for (start, letter) in text.char_indices() {
        let end = start + letter.len_utf8();
        // An accent belongs to the letter before it, if its font has both.
        let stays = |face: &FontFace| {
            is_silent(letter) || bidi_class(letter) == BidiClass::NSM && face.covers(letter)
        };
        if let Some((face, range)) = parts.last_mut()
            && stays(face)
        {
            range.end = end;
            continue;
        }
        let face = font.face_with(letter).unwrap_or_else(|| font.face());
        match parts.last_mut() {
            Some((last, range)) if last.id() == face.id() => range.end = end,
            _ => parts.push((face, start..end)),
        }
    }
    let mut pieces: Vec<_> = parts
        .into_iter()
        .map(|(face, range)| piece(face, &text[range], is_rtl))
        .collect();
    if is_rtl {
        pieces.reverse();
    }
    pieces
}

fn piece(face: Arc<FontFace>, text: &str, is_rtl: bool) -> Piece {
    // Tables draw each letter with its own width, so a line has the same width
    // here and where GridCraft adds up the letters.
    let features: Vec<Feature> = ["-kern", "-liga", "-clig"]
        .into_iter()
        .filter_map(feature)
        .collect();
    let shaped = shape_run(&face, text, &features, |letter| letter, is_rtl);
    let mut starts: Vec<_> = shaped.iter().map(|glyph| glyph.cluster).collect();
    starts.sort_unstable();
    starts.dedup();
    let end = |start: usize| {
        let next = starts.partition_point(|other| *other <= start);
        starts.get(next).copied().unwrap_or(text.len())
    };
    let scale = 1.0 / face.units_per_em().max(1.0) as f32;
    let glyph = |glyph: &ShapedGlyph| {
        KrillaGlyph::new(
            GlyphId::new(glyph.gid),
            glyph.x_advance as f32 * scale,
            glyph.x_offset as f32 * scale,
            glyph.y_offset as f32 * scale,
            0.0,
            glyph.cluster..end(glyph.cluster),
            None,
        )
    };
    // The letters come in the order of the text.
    let mut groups: Vec<_> = shaped.chunk_by(|a, b| a.cluster == b.cluster).collect();
    if is_rtl {
        groups.reverse();
    }
    Piece {
        text: text.into(),
        glyphs: groups.into_iter().flatten().map(glyph).collect(),
        width: shaped
            .iter()
            .map(|glyph| glyph.x_advance as f32)
            .sum::<f32>()
            * scale,
        face,
    }
}

/// How much room the letters need above and below their line, for a font with
/// the size one. Nothing for the usual room.
pub(crate) fn room(text: &str) -> Option<(f32, f32)> {
    text.chars().any(is_tall).then_some((0.95, 0.35))
}
