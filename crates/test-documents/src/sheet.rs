//! The content of one page: where each text stands. The same sheet becomes a
//! page with real text or the picture of a page, so the expected words and
//! their places are known in both cases.

use ab_glyph::{Font, FontRef};
use serde::Serialize;

use crate::text::{Language, letter};

/// A4 in points.
pub(crate) const A4: (f32, f32) = (595.276, 841.89);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Typeface {
    Sans,
    Serif,
}

impl Typeface {
    pub fn data(self) -> &'static [u8] {
        match self {
            Self::Sans => include_bytes!("../fonts/LiberationSans-Regular.ttf"),
            Self::Serif => include_bytes!("../fonts/LiberationSerif-Regular.ttf"),
        }
    }

    pub fn font(self) -> FontRef<'static> {
        FontRef::try_from_slice(self.data()).expect("the font file of this crate is valid")
    }
}

/// A text in one line.
#[derive(Clone, Debug)]
pub(crate) struct Run {
    pub typeface: Typeface,
    pub size: f32,
    pub left: f32,
    /// Distance from the top of the page.
    pub baseline: f32,
    pub text: String,
}

/// A word and its box in points, measured from the top left corner of the
/// upright page.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Word {
    pub text: String,
    #[serde(serialize_with = "crate::hundredths")]
    pub left: f32,
    #[serde(serialize_with = "crate::hundredths")]
    pub top: f32,
    #[serde(serialize_with = "crate::hundredths")]
    pub right: f32,
    #[serde(serialize_with = "crate::hundredths")]
    pub bottom: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct Sheet {
    pub width: f32,
    pub height: f32,
    pub runs: Vec<Run>,
    /// Filled boxes: left, top, width, height.
    pub bars: Vec<[f32; 4]>,
}

impl Sheet {
    pub fn blank((width, height): (f32, f32)) -> Self {
        Self {
            width,
            height,
            runs: Vec::new(),
            bars: Vec::new(),
        }
    }

    /// A letter with a head, a subject and paragraphs.
    pub fn letter(language: Language, size: (f32, f32)) -> Self {
        let letter = letter(language);
        let mut sheet = Self::blank(size);
        let margin = size.0 * 0.105;
        let width = size.0 - 2.0 * margin;
        sheet.add(Typeface::Sans, 16.0, margin, margin + 10.0, letter.sender);
        sheet.bars.push([margin, margin + 20.0, width, 1.2]);
        sheet.add(Typeface::Sans, 12.0, margin, margin + 52.0, letter.subject);
        let mut baseline = margin + 84.0;
        for paragraph in letter.paragraphs {
            for line in wrap(paragraph, Typeface::Serif, 11.5, width) {
                sheet.add(Typeface::Serif, 11.5, margin, baseline, &line);
                baseline += 16.0;
            }
            baseline += 10.0;
        }
        assert!(baseline < size.1, "the letter does not fit on the page");
        sheet
    }

    pub fn with_footer(mut self, text: &str) -> Self {
        let baseline = self.height - 40.0;
        self.add(Typeface::Sans, 10.0, self.width * 0.45, baseline, text);
        self
    }

    pub fn add(&mut self, typeface: Typeface, size: f32, left: f32, baseline: f32, text: &str) {
        self.runs.push(Run {
            typeface,
            size,
            left,
            baseline,
            text: text.to_owned(),
        });
    }

    /// Moves everything down.
    pub fn lowered(mut self, distance: f32) -> Self {
        for run in &mut self.runs {
            run.baseline += distance;
        }
        for [_, top, _, _] in &mut self.bars {
            *top += distance;
        }
        self
    }

    pub fn words(&self) -> Vec<Word> {
        let mut words = Vec::new();
        for run in &self.runs {
            let mut left = run.left;
            for (index, text) in run.text.split(' ').enumerate() {
                if index > 0 {
                    left += width_of(" ", run.typeface, run.size);
                }
                let right = left + width_of(text, run.typeface, run.size);
                words.push(Word {
                    text: text.to_owned(),
                    left,
                    top: run.baseline - 0.72 * run.size,
                    right,
                    bottom: run.baseline + 0.21 * run.size,
                });
                left = right;
            }
        }
        words
    }
}

pub(crate) fn width_of(text: &str, typeface: Typeface, size: f32) -> f32 {
    let font = typeface.font();
    let units: f32 = text
        .chars()
        .map(|letter| font.h_advance_unscaled(font.glyph_id(letter)))
        .sum();
    units * size / font.units_per_em().expect("the font has a size")
}

pub(crate) fn wrap(text: &str, typeface: Typeface, size: f32, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("there is always a line");
        let longer = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if width_of(&longer, typeface, size) <= width {
            *line = longer;
        } else {
            lines.push(word.to_owned());
        }
    }
    lines
}
