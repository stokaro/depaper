//! Pictures of a page or a part of it.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};

use depaper_pdf_pictures::Queue;
use depaper_pdf_pictures::points::{QUALITY, blank, compressed};
use image::RgbImage;
use krilla::geom::{Size, Transform};
use krilla::image::Image;
use krilla::surface::Surface;
use kurbo::{Affine, Rect};

use crate::cover::Covers;

/// Slides with the same layout have the same background, so it is compressed only
/// once.
#[derive(Default)]
pub struct Pictures {
    known: HashMap<(u64, u32, u32), Image>,
    hasher: RandomState,
}

impl Pictures {
    /// Nothing if nobody sees anything of it.
    pub fn get(
        &mut self,
        drawn: deckcraft_render::Image,
        page: Size,
        is_photo: bool,
        covers: Option<(&mut Covers, bool)>,
        queue: &mut Queue,
    ) -> Option<Placed> {
        let across = page.width() / drawn.width as f32;
        let down = page.height() / drawn.height as f32;
        let (mut points, [x, y, width, height]) = drawn_part(drawn)?;
        if let Some(covers) = covers {
            let to_the_page = Affine::scale_non_uniform(across.into(), down.into())
                * Affine::translate((f64::from(x), f64::from(y)));
            let size = (width as usize, height as usize);
            cover(&mut points, size, to_the_page, covers)?;
        }
        let key = (self.hasher.hash_one(&points), width, height);
        let image = self.known.entry(key).or_insert_with(|| {
            let photo = is_photo.then(|| photo(&points, width, height));
            photo.flatten().unwrap_or_else(|| {
                let bytes = points.len();
                let image = Image::from_rgba8(points, width, height);
                queue.add(bytes);
                image
            })
        });
        Some(Placed {
            image: image.clone(),
            place: Transform::from_translate(x as f32 * across, y as f32 * down),
            size: Size::from_wh(width as f32 * across, height as f32 * down)?,
        })
    }
}

/// A picture of a whole page without the space around what is drawn.
pub struct Placed {
    image: Image,
    place: Transform,
    size: Size,
}

impl Placed {
    pub fn draw(self, surface: &mut Surface<'_>) {
        surface.push_transform(&self.place);
        surface.draw_image(self.image, self.size);
        surface.pop();
    }
}

/// Takes away what nobody sees of a picture that belongs to the slide, and adds what
/// the picture hides itself. Nothing is left if the picture is behind something.
fn cover(
    points: &mut [u8],
    (width, height): (usize, usize),
    to_the_page: Affine,
    (covers, is_own): (&mut Covers, bool),
) -> Option<()> {
    let (points, _) = points.as_chunks_mut::<4>();
    let whole = Rect::new(0.0, 0.0, width as f64, height as f64);
    let hidden = is_own.then(|| covers.hidden((width, height), whole, to_the_page));
    if let Some(hidden) = hidden.flatten() {
        if hidden.is_everything {
            return None;
        }
        blank(points, width, hidden.rows());
    }
    if covers.is_needed() {
        let is_opaque: Vec<_> = points.iter().map(|point| point[3] == 255).collect();
        covers.add_picture(width, &is_opaque, to_the_page);
    }
    Some(())
}

/// Nothing if a part is transparent, because the format JPEG has no such points. The
/// points at the edge can be visible in part.
fn photo(points: &[u8], width: u32, height: u32) -> Option<Image> {
    let (points, _) = points.as_chunks::<4>();
    let rows = points.chunks_exact(width as usize);
    let inside = rows.take(height as usize - 1).skip(1);
    let mut inside = inside.flat_map(|row| row.iter().take(row.len() - 1).skip(1));
    if inside.any(|point| point[3] != 255) {
        return None;
    }
    let colors = points
        .iter()
        .flat_map(|[red, green, blue, _]| [*red, *green, *blue]);
    let photo = RgbImage::from_raw(width, height, colors.collect())?;
    Image::from_jpeg(compressed(&photo, QUALITY)?.into(), false).ok()
}

/// The colors of DeckCraft are already darkened by what is transparent, and those
/// of a PDF file are not.
fn drawn_part(drawn: deckcraft_render::Image) -> Option<(Vec<u8>, [u32; 4])> {
    let width = drawn.width as usize;
    let (rows, _) = drawn.pixels.as_chunks::<4>();
    let is_drawn = |point: &[u8; 4]| point[3] != 0;
    let (mut left, mut right) = (width, 0);
    let (mut top, mut bottom) = (usize::MAX, 0);
    for (y, row) in rows.chunks_exact(width.max(1)).enumerate() {
        let Some(first) = row.iter().position(is_drawn) else {
            continue;
        };
        let last = row.iter().rposition(is_drawn).unwrap_or(first);
        left = left.min(first);
        right = right.max(last + 1);
        top = top.min(y);
        bottom = y + 1;
    }
    if right <= left {
        return None;
    }
    let mut points = Vec::with_capacity(4 * (right - left) * (bottom - top));
    for row in rows.chunks_exact(width).take(bottom).skip(top) {
        add_row(&row[left..right], &mut points);
    }
    let place = [left, top, right - left, bottom - top].map(|it| it as u32);
    Some((points, place))
}

/// A viewer mixes the colors of points that stand beside each other, those that
/// nobody sees too. So they get the color of the last visible one, and no dark
/// line is around a form.
fn add_row(row: &[[u8; 4]], points: &mut Vec<u8>) {
    let start = points.len();
    let mut color = None;
    for point in row {
        let [red, green, blue, alpha] = *point;
        let own = match alpha {
            0 => color.unwrap_or_default(),
            255 => [red, green, blue],
            _ => [red, green, blue].map(|part| {
                let alpha = u32::from(alpha);
                ((u32::from(part) * 255 + alpha / 2) / alpha).min(255) as u8
            }),
        };
        if alpha != 0 && color.is_none() {
            for before in points[start..].as_chunks_mut::<4>().0 {
                before[..3].copy_from_slice(&own);
            }
        }
        if alpha != 0 {
            color = Some(own);
        }
        points.extend(own);
        points.push(alpha);
    }
}
