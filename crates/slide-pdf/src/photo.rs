//! Photos and other pictures of a presentation.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::RandomState;
use std::io::Cursor;

use deckcraft_model::{MediaId, Presentation};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{ImageFormat, ImageReader, RgbImage, RgbaImage};
use krilla::image::Image;
use kurbo::{Affine, Rect, Size};

use crate::cover::{Hidden, blank};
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
    rest: Rest,
}

/// What is left of a picture.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Rest {
    media: MediaId,
    /// Left, top, and how many points.
    cut: [u32; 4],
    /// So many points are enough for the page, if the rest is compressed again.
    enough: (u32, u32),
}

impl Photo {
    /// How many points are in a row, and how many rows there are.
    pub fn points(&self) -> (usize, usize) {
        let [_, _, across, down] = self.rest.cut;
        (across as usize, down as usize)
    }

    /// From the points to the place of the whole picture.
    pub fn points_on(&self, place: Rect) -> Affine {
        let [_, _, across, down] = self.rest.cut.map(f64::from);
        let start = (
            place.x0 + self.part.x0 * place.width(),
            place.y0 + self.part.y0 * place.height(),
        );
        let wide = self.part.width() * place.width() / across;
        let high = self.part.height() * place.height() / down;
        Affine::translate(start) * Affine::scale_non_uniform(wide, high)
    }

    /// Nothing if all of them are opaque.
    pub fn opaque_points(&self, presentation: &Presentation) -> Option<Vec<bool>> {
        if self.is_opaque {
            return None;
        }
        let drawn = deckcraft_render::decode_image(&presentation.media(self.rest.media)?.data)?;
        let [left, top, across, down] = self.rest.cut;
        let rest = image::imageops::crop_imm(&drawn, left, top, across, down).to_image();
        Some(rest.pixels().map(|point| point.0[3] == 255).collect())
    }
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
pub struct Photos {
    known: HashMap<Key, Option<Photo>>,
    hasher: RandomState,
}

/// With what is hidden.
type Key = (Rest, Option<u64>);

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
        let [_, _, across, down] = cut;
        let enough = enough((across, down), wanted.most_points);
        if !is_photo(file) && enough != (across, down) {
            return None;
        }
        let whole = Rest {
            media: wanted.media,
            cut,
            enough: (across, down),
        };
        let rest = Rest { enough, ..whole };
        // The whole photo is the same in every size.
        let is_whole = cut == [0, 0, width, height];
        let photo = self.find(
            presentation,
            if is_whole { whole } else { rest },
            None,
            queue,
        )?;
        Some(Photo { rest, ..photo })
    }

    /// The same photo without the points that nobody sees.
    pub fn without(
        &mut self,
        presentation: &Presentation,
        photo: &Photo,
        hidden: &Hidden,
        queue: &mut Queue,
    ) -> Option<Photo> {
        if !hidden.is_there() {
            return Some(photo.clone());
        }
        self.find(presentation, photo.rest, Some(hidden), queue)
    }

    fn find(
        &mut self,
        presentation: &Presentation,
        rest: Rest,
        hidden: Option<&Hidden>,
        queue: &mut Queue,
    ) -> Option<Photo> {
        let key = hidden.map(|hidden| hidden.key(&self.hasher));
        match self.known.entry((rest, key)) {
            Entry::Occupied(known) => known.get().clone(),
            Entry::Vacant(free) => {
                let file = &presentation.media(rest.media)?.data;
                let photo = photo(file, rest, hidden, queue);
                free.insert(photo).clone()
            }
        }
    }
}

pub fn is_photo(file: &[u8]) -> bool {
    image::guess_format(file).is_ok_and(|format| format == ImageFormat::Jpeg)
}

fn photo(file: &[u8], own: Rest, hidden: Option<&Hidden>, queue: &mut Queue) -> Option<Photo> {
    let (width, height) = size(file)?;
    let [left, top, across, down] = own.cut;
    let is_whole = own.cut == [0, 0, width, height] && hidden.is_none();
    let clean = if is_photo(file) {
        Some(jpeg::picture_only(file)?)
    } else {
        None
    };
    // A broken file must not get into the PDF file.
    let drawn = deckcraft_render::decode_image(file)?;
    if drawn.dimensions() != (width, height) {
        return None;
    }
    let rest = || {
        let mut rest = if (across, down) == (width, height) {
            drawn
        } else {
            image::imageops::crop_imm(&drawn, left, top, across, down).to_image()
        };
        if let Some(hidden) = hidden {
            blank(rest.as_chunks_mut::<4>().0, across as usize, hidden.rows());
        }
        rest
    };
    let (image, is_opaque) = match clean {
        Some(file) if is_whole => {
            queue.add(file.len());
            (Image::from_jpeg(file.into(), false).ok()?, true)
        }
        Some(_) => {
            let mut rest = without_alpha(rest())?;
            if own.enough != (across, down) {
                rest = smaller(rest, own.enough);
            }
            let file = compressed(&rest)?;
            queue.add(file.len());
            (Image::from_jpeg(file.into(), false).ok()?, true)
        }
        None => {
            let mut rest = rest();
            let is_opaque = rest.pixels().all(|point| point.0[3] == 255);
            clear(&mut rest);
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
        rest: own,
    })
}

/// DeckCraft does not turn a photo with a note that a viewer has to do it, and the
/// note does not get into the PDF file.
fn size(file: &[u8]) -> Option<(u32, u32)> {
    let reader = ImageReader::new(Cursor::new(file)).with_guessed_format();
    let (width, height) = reader.ok()?.into_dimensions().ok()?;
    (width > 0 && height > 0).then_some((width, height))
}

/// The size with not more points than these.
fn enough((width, height): (u32, u32), most_points: f64) -> (u32, u32) {
    let (across, down) = (f64::from(width), f64::from(height));
    let share = (most_points / (across * down)).sqrt();
    if share >= 1.0 {
        return (width, height);
    }
    let side = |points: f64| (points * share).floor().max(1.0) as u32;
    (side(across), side(down))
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

fn smaller(mut photo: RgbImage, (width, height): (u32, u32)) -> RgbImage {
    // The good way needs 16 bytes for each point of the new rows, and this one nothing.
    if photo.width() > 2 * width && photo.height() > 2 * height {
        photo = image::imageops::thumbnail(&photo, 2 * width, 2 * height);
    }
    image::imageops::resize(&photo, width, height, FilterType::Triangle)
}

/// In the same memory, because a photo can have 100 million points.
fn without_alpha(picture: RgbaImage) -> Option<RgbImage> {
    let (width, height) = picture.dimensions();
    let mut points = picture.into_raw();
    let count = points.len() / 4;
    for at in 0..count {
        points.copy_within(4 * at..4 * at + 3, 3 * at);
    }
    points.truncate(3 * count);
    RgbImage::from_raw(width, height, points)
}

/// A program that takes the background of a picture away often leaves its colors
/// there.
fn clear(picture: &mut RgbaImage) {
    let width = picture.width() as usize;
    let hidden: Vec<_> = picture.pixels().map(|point| point.0[3] == 0).collect();
    if hidden.contains(&true) {
        let row = |y: usize| &hidden[y * width..][..width];
        let points = picture.as_chunks_mut::<4>().0;
        blank(points, width, |y, flags| flags.copy_from_slice(row(y)));
        let points = picture.pixels_mut().zip(hidden);
        for (point, _) in points.filter(|(_, is_hidden)| *is_hidden) {
            point.0[3] = 0;
        }
    }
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
    fn a_photo_needs_no_more_points_than_the_page_shows() {
        assert_eq!(enough((400, 300), 120_000.0), (400, 300));
        assert_eq!(enough((400, 300), 1e9), (400, 300));
        assert_eq!(enough((12_000, 9_000), 12e6), (4_000, 3_000));
        assert_eq!(enough((9_000, 1), 90.0), (900, 1));
        assert_eq!(enough((400, 300), f64::NAN), (1, 1));
    }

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
