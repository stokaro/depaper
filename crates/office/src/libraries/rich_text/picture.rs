//! Pictures of which the author cut a part away. The file still has it, and WordCraft
//! shows the whole picture. The hidden part can be the one that nobody should see.

use std::ops::Range;
use std::sync::Arc;

use craft_rtf::{Token, Tokens};
use gridcraft_engine::io::image_size;
use image::{ImageFormat, guess_format};

use super::lists::NOTHING;
use super::{Change, escaped_bytes};
use crate::libraries::pictures::{Cut, Pictures};

/// The unit of all sizes in a file, a twentieth of a point, on each inch of paper and
/// for each point of a screen.
const INCH: f64 = 1440.0;
const POINT: f64 = 15.0;
/// The pages show so many points on each inch.
const POINTS: f64 = 150.0;
const MOST_IN_A_LINE: f64 = 4_000.0;

#[derive(Debug, Default, PartialEq)]
pub struct Picture {
    /// From its name to the end of its group.
    pub place: Range<usize>,
    /// The width and the height of the whole picture, and both in percent.
    size: [Option<i32>; 2],
    scale: [Option<i32>; 2],
    /// What is cut away at the left, at the top, at the right and at the bottom.
    cut: [i32; 4],
    /// The same as parts of the picture, and the size of the rest, if a shape has them.
    pub cut_of_shape: Cut,
    pub size_of_shape: Option<[f64; 2]>,
}

impl Picture {
    pub fn word(&mut self, name: &str, number: Option<i32>) {
        match name {
            "picwgoal" => self.size[0] = number,
            "pichgoal" => self.size[1] = number,
            "picscalex" => self.scale[0] = number,
            "picscaley" => self.scale[1] = number,
            "piccropl" => self.cut[0] = number.unwrap_or_default(),
            "piccropt" => self.cut[1] = number.unwrap_or_default(),
            "piccropr" => self.cut[2] = number.unwrap_or_default(),
            "piccropb" => self.cut[3] = number.unwrap_or_default(),
            _ => {}
        }
    }

    /// What WordCraft gets in its place. If nobody can cut the picture, it gets none.
    pub fn change(&self, content: &[u8], pictures: &mut Pictures) -> Option<Change> {
        let is_cut =
            self.cut.iter().any(|cut| *cut > 0) || self.cut_of_shape.iter().any(|cut| *cut > 0.0);
        is_cut.then(|| {
            let rest = self.rest(content.get(self.place.clone())?, pictures);
            let place = self.place.clone();
            Some(Change::new(place, rest.as_deref().unwrap_or(NOTHING)))
        })?
    }

    fn rest(&self, group: &[u8], pictures: &mut Pictures) -> Option<String> {
        let content = data(group);
        let points = <[u32; 2]>::from(image_size(&content)?);
        let size: [f64; 2] = std::array::from_fn(|side| {
            let size = self.size[side].filter(|size| *size > 0);
            size.map_or(f64::from(points[side]) * POINT, f64::from)
        });
        // Below 0, the program adds an empty edge.
        let part = |edge: usize| (f64::from(self.cut[edge]) / size[edge % 2]).max(0.0);
        let own: Cut = std::array::from_fn(part);
        let left = |side: usize| size[side] * (1.0 - own[side] - own[side + 2]);
        let scale = self.scale.map(|scale| scale.filter(|scale| *scale > 0));
        let scale = scale.map(|scale| scale.unwrap_or(100));
        let drawn = [0, 1].map(|side| left(side) * f64::from(scale[side]) / 100.0);
        let drawn = self.size_of_shape.unwrap_or(drawn);
        let is_cut_by_shape = self.cut_of_shape.iter().any(|cut| *cut > 0.0);
        let cut = if is_cut_by_shape {
            self.cut_of_shape
        } else {
            own
        };
        let cut = cut.map(|cut| cut.max(0.0));
        let most = drawn.map(|size| (size / INCH * POINTS).ceil().clamp(1.0, MOST_IN_A_LINE));
        let rest = pictures.shown(Arc::new(content), cut, most.map(|points| points as u32))?;
        let kind = match guess_format(&rest).ok()? {
            ImageFormat::Jpeg => "jpegblip",
            _ => "pngblip",
        };
        let [width, height] = [left(0), left(1)].map(|size| size.round().max(1.0));
        let [wide, high] = scale;
        let start = format!(
            "\\pict\\picwgoal{width}\\pichgoal{height}\\picscalex{wide}\\picscaley{high}\\{kind} "
        );
        Some(start + &escaped_bytes(&rest))
    }
}

/// The bytes of a picture, which are numbers in most files.
fn data(group: &[u8]) -> Vec<u8> {
    let mut content = Vec::with_capacity(group.len() / 2);
    let mut depth = 0_usize;
    let mut first = None;
    for token in Tokens::new(group) {
        match token {
            Token::Open => depth += 1,
            Token::Close => depth = depth.saturating_sub(1),
            Token::Bin(bytes) if depth == 0 => content.extend(bytes),
            Token::Text(letters) if depth == 0 => {
                let digits = letters
                    .iter()
                    .filter_map(|letter| (*letter as char).to_digit(16));
                for digit in digits {
                    match first.take() {
                        Some(first) => content.push((first << 4 | digit) as u8),
                        None => first = Some(digit),
                    }
                }
            }
            _ => {}
        }
    }
    content
}
