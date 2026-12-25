//! The pictures of tables.
//!
//! GridCraft leaves an empty place where it cannot draw a picture, and says nothing.
//! It also draws the parts that the author of the table cut away, and these can be
//! the ones that nobody should see.

use std::io::Cursor;
use std::sync::Arc;

use gridcraft_engine::io::image_size;
use image::{DynamicImage, ImageFormat};

/// GridCraft draws no larger picture.
const MOST_POINTS: u64 = 60_000_000;

/// The parts that are cut away at the left, at the top, at the right and at the
/// bottom, from 0 to 1.
pub type Cut = [f64; 4];

/// The picture as the pages can show it. Nothing if nobody can draw it.
pub fn shown(content: Arc<Vec<u8>>, cut: Cut) -> Option<Arc<Vec<u8>>> {
    is_small(image_size(&content)?).then_some(())?;
    // The same call as in GridCraft.
    let picture = image::load_from_memory(&content).ok()?;
    if cut == Cut::default() {
        return Some(content);
    }
    png(&picture, cut)
}

/// The rest of the picture in a form that GridCraft knows.
pub fn png(picture: &DynamicImage, [left, top, right, bottom]: Cut) -> Option<Arc<Vec<u8>>> {
    let rest = |size: u32, start: f64, end: f64| {
        let size = f64::from(size);
        let start = (size * start).floor() as u32;
        let end = (size * (1.0 - end)).ceil() as u32;
        end.checked_sub(start)
            .filter(|size| *size > 0)
            .map(|size| (start, size))
    };
    let (left, width) = rest(picture.width(), left, right)?;
    let (top, height) = rest(picture.height(), top, bottom)?;
    let mut png = Cursor::new(Vec::new());
    let rest = picture.crop_imm(left, top, width, height);
    rest.write_to(&mut png, ImageFormat::Png).ok()?;
    Some(Arc::new(png.into_inner()))
}

pub fn is_small((width, height): (u32, u32)) -> bool {
    u64::from(width) * u64::from(height) <= MOST_POINTS
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage};

    use super::*;

    /// Red at the left and blue at the right, 10 points wide and 4 high.
    fn picture() -> DynamicImage {
        let color = |x, _| Rgb(if x < 5 { [255, 0, 0] } else { [0, 0, 255] });
        RgbImage::from_fn(10, 4, color).into()
    }

    #[test]
    fn what_the_author_cut_away_is_not_in_the_picture() {
        let whole = png(&picture(), Cut::default()).unwrap();
        assert_eq!(shown(whole.clone(), Cut::default()), Some(whole.clone()));
        let rest = shown(whole.clone(), [0.5, 0.25, 0.1, 0.5]).unwrap();
        let rest = image::load_from_memory(&rest).unwrap().to_rgb8();
        assert_eq!(rest.dimensions(), (4, 1));
        assert!(rest.pixels().all(|point| *point == Rgb([0, 0, 255])));
        assert_eq!(shown(whole, [0.5, 0.0, 0.5, 0.0]), None);
    }

    #[test]
    fn half_a_picture_is_none() {
        let mut half = png(&picture(), Cut::default()).unwrap().to_vec();
        half.truncate(half.len() / 2);
        assert_eq!(image_size(&half), Some((10, 4)));
        assert_eq!(shown(half.into(), Cut::default()), None);
    }
}
