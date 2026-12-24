//! The small picture that stands for a document in a list.

use std::path::{Path, PathBuf};

use image::codecs::webp::WebPEncoder;
use image::{GrayImage, Luma};

use crate::error::SettingsError;
use crate::job;
use crate::processing::PagePicture;

/// The width of a thumbnail, and the largest height of one, in pixels.
pub const SIZE: (u32, u32) = (500, 5000);

/// What a thumbnail needs to know beside the document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThumbnailSettings {
    /// The limit for a file that is itself a picture, see
    /// [`Preview::pixels`](crate::Preview::pixels).
    pub pixels: Option<u64>,
    /// A TrueType or OpenType font for text files. Without it, a font is built
    /// in that has Latin, Greek and Cyrillic letters. Chinese, Japanese and
    /// Korean come from the fonts in [`Programs::fonts`](crate::Programs::fonts).
    pub font: Option<PathBuf>,
}

impl ThumbnailSettings {
    /// Checks that Depaper can read the font. The start of the server does it.
    pub fn check_font(font: &Path) -> Result<(), SettingsError> {
        job::read_font(font).map(|_| ())
    }
}

/// The thumbnail of a document whose first page nobody can draw: a sheet with
/// some gray lines.
pub fn neutral_thumbnail() -> PagePicture {
    const WHITE: Luma<u8> = Luma([255]);
    const LIGHT: Luma<u8> = Luma([244]);
    const GRAY: Luma<u8> = Luma([176]);
    const CORNER: u32 = 70;

    let (width, height) = (500, 707);
    let (left, top, right, bottom) = (110, 150, 390, 557);
    let is_line = |x: u32, y: u32| {
        let row = (y - top) / 40;
        let is_dark = (y - top) % 40 < 12 && (3..=8).contains(&row);
        let end = if row == 8 { right - 120 } else { right - 45 };
        is_dark && (left + 45..end).contains(&x)
    };
    let picture = GrayImage::from_fn(width, height, |x, y| {
        if !(left..right).contains(&x) || !(top..bottom).contains(&y) {
            return LIGHT;
        }
        // How far the point is from the diagonal of the folded corner.
        let (across, down) = ((x + CORNER).saturating_sub(right), y - top);
        if across > down {
            return LIGHT;
        }
        let is_fold =
            across > 0 && down < CORNER && (across + 5 > down || across < 5 || down + 5 > CORNER);
        let is_edge = x < left + 5 || x + 5 >= right || y < top + 5 || y + 5 >= bottom;
        if is_fold || is_edge || is_line(x, y) {
            GRAY
        } else {
            WHITE
        }
    });
    let mut webp = Vec::new();
    // Writing into the memory cannot fail, and the size is one of the format.
    let _ = picture.write_with_encoder(WebPEncoder::new_lossless(&mut webp));
    PagePicture {
        width,
        height,
        webp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_neutral_picture_is_a_picture() {
        let PagePicture {
            width,
            height,
            webp,
        } = neutral_thumbnail();
        let picture = image::load_from_memory(&webp).unwrap().into_luma8();
        assert_eq!(picture.dimensions(), (width, height));
        let dark = picture.pixels().filter(|pixel| pixel.0[0] < 200).count();
        assert!((5_000..60_000).contains(&dark), "{dark}");
    }
}
