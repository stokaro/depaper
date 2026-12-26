//! Photos and other pictures of a presentation.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io::Cursor;

use deckcraft_model::{MediaId, Presentation};
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage, RgbaImage};
use krilla::image::Image;
use kurbo::{Rect, Size};

use crate::jpeg;
use crate::queue::Queue;

/// For the rest of a photo that somebody cut.
const QUALITY: u8 = 90;

/// The least points of a photo for each point of the page. Some viewers show each
/// point of an enlarged picture as a square, and DeckCraft makes it smooth.
const LEAST_POINTS: f64 = 0.5;

/// A picture, or the part of it that is left.
#[derive(Clone)]
pub struct Photo {
    pub image: Image,
    /// Of the whole picture, which has the sides 1 and 1.
    pub part: Rect,
    /// Something can be behind the others.
    pub is_opaque: bool,
}

pub struct Wanted {
    pub media: MediaId,
    /// What is visible of the picture. Nothing else gets into the file.
    pub part: Rect,
    /// Of the whole picture on the page.
    pub size: Size,
    /// What a picture of the visible part would have.
    pub most_points: f64,
}

/// A photo that is on each slide is only once in the file.
#[derive(Default)]
pub struct Photos(HashMap<(MediaId, [u32; 4]), Option<Photo>>);

impl Photos {
    /// Nothing for a picture that DeckCraft has to draw.
    pub fn get(
        &mut self,
        presentation: &Presentation,
        wanted: Wanted,
        queue: &mut Queue,
    ) -> Option<Photo> {
        let file = &presentation.media(wanted.media)?.data;
        let (width, height) = size(file)?;
        let is_small = |points: u32, size: f64| f64::from(points) < LEAST_POINTS * size;
        if is_small(width, wanted.size.width) || is_small(height, wanted.size.height) {
            return None;
        }
        let cut = cut(wanted.part, width, height)?;
        match self.0.entry((wanted.media, cut)) {
            Entry::Occupied(known) => known.get().clone(),
            Entry::Vacant(free) => {
                let photo = photo(file, (width, height), cut, wanted.most_points, queue);
                free.insert(photo).clone()
            }
        }
    }
}

pub fn is_photo(file: &[u8]) -> bool {
    image::guess_format(file).is_ok_and(|format| format == ImageFormat::Jpeg)
}

fn photo(
    file: &[u8],
    (width, height): (u32, u32),
    cut @ [left, top, across, down]: [u32; 4],
    most_points: f64,
    queue: &mut Queue,
) -> Option<Photo> {
    let is_whole = cut == [0, 0, width, height];
    let is_photo = is_photo(file);
    if !is_photo && f64::from(across) * f64::from(down) > most_points {
        return None;
    }
    let clean = if is_photo {
        Some(jpeg::picture_only(file)?)
    } else {
        None
    };
    // A broken file must not get into the PDF file.
    let drawn = deckcraft_render::decode_image(file)?;
    if drawn.dimensions() != (width, height) {
        return None;
    }
    let (image, is_opaque) = match clean {
        Some(file) if is_whole => {
            queue.add(file.len());
            (Image::from_jpeg(file.into(), false).ok()?, true)
        }
        Some(_) => {
            let file = rest(drawn, cut)?;
            queue.add(file.len());
            (Image::from_jpeg(file.into(), false).ok()?, true)
        }
        None => {
            let rest = image::imageops::crop_imm(&drawn, left, top, across, down).to_image();
            let is_opaque = rest.pixels().all(|point| point.0[3] == 255);
            let points = rest.into_raw();
            let bytes = points.len();
            let image = Image::from_rgba8(points, across, down);
            queue.add(bytes);
            (image, is_opaque)
        }
    };
    let (width, height) = (f64::from(width), f64::from(height));
    let (x, y) = (f64::from(left) / width, f64::from(top) / height);
    let size = (f64::from(across) / width, f64::from(down) / height);
    Some(Photo {
        image,
        part: Rect::from_origin_size((x, y), size),
        is_opaque,
    })
}

/// The size of a picture that is not turned.
fn size(file: &[u8]) -> Option<(u32, u32)> {
    let reader = ImageReader::new(Cursor::new(file)).with_guessed_format();
    let mut decoder = reader.ok()?.into_decoder().ok()?;
    let is_turned = decoder.orientation().ok()? != Orientation::NoTransforms;
    let (width, height) = decoder.dimensions();
    (!is_turned && width > 0 && height > 0).then_some((width, height))
}

/// All points of which a part is visible: left, top, and how many.
fn cut(part: Rect, width: u32, height: u32) -> Option<[u32; 4]> {
    if !part.is_finite() {
        return None;
    }
    let part = part.intersect(Rect::new(0.0, 0.0, 1.0, 1.0));
    let points = |from: f64, to: f64, side: u32| {
        // Not a whole point more because of the last digit of a number.
        let first = (from * f64::from(side) + 1e-6).floor().max(0.0) as u32;
        let last = ((to * f64::from(side) - 1e-6).ceil().max(0.0) as u32).min(side);
        last.checked_sub(first)
            .filter(|count| *count > 0)
            .map(|count| (first, count))
    };
    let (left, across) = points(part.x0, part.x1, width)?;
    let (top, down) = points(part.y0, part.y1, height)?;
    Some([left, top, across, down])
}

fn rest(drawn: RgbaImage, [left, top, across, down]: [u32; 4]) -> Option<Vec<u8>> {
    let rest = DynamicImage::ImageRgba8(drawn).crop_imm(left, top, across, down);
    compressed(&rest.to_rgb8())
}

pub fn compressed(photo: &RgbImage) -> Option<Vec<u8>> {
    let mut file = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut file, QUALITY);
    photo.write_with_encoder(encoder).ok()?;
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_point_that_is_visible_in_part_is_left() {
        let cut = |x0, y0, x1, y1| cut(Rect::new(x0, y0, x1, y1), 100, 50);
        assert_eq!(cut(0.0, 0.0, 1.0, 1.0), Some([0, 0, 100, 50]));
        assert_eq!(cut(0.1, 0.2, 0.3, 0.4), Some([10, 10, 20, 10]));
        assert_eq!(cut(0.105, 0.0, 0.111, 0.01), Some([10, 0, 2, 1]));
        assert_eq!(cut(-3.0, 0.5, 4.0, 9.0), Some([0, 25, 100, 25]));
        assert_eq!(cut(0.5, 0.0, 0.5, 1.0), None);
        assert_eq!(cut(2.0, 0.0, 3.0, 1.0), None);
        assert_eq!(cut(f64::NAN, 0.0, 1.0, 1.0), None);
    }
}
