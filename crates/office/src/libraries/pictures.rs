//! The pictures of tables, and those that somebody cut.
//!
//! GridCraft leaves an empty place where it cannot draw a picture, and says nothing.
//! It also draws the parts that the author of the table cut away, and these can be
//! the ones that nobody should see.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

use depaper_pdf_pictures::points::QUALITY;
use gridcraft_core::CellRef;
use gridcraft_engine::io::image_size;
use gridcraft_model::{Anchor, CellPicture, PrintSettings, Workbook};
use gridcraft_pdf::Pictures as Pages;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, GenericImageView, ImageFormat, guess_format, imageops};

/// GridCraft draws no larger picture.
const MOST_POINTS: u64 = 60_000_000;
/// The pages show 150 points on each inch of paper, and 96 points of a screen are
/// an inch.
const POINTS: f32 = 150.0 / 96.0;
/// GridCraft shows no more of them in a line or a column of a picture.
const MOST_IN_A_LINE: f32 = 4_000.0;
/// The new pictures of a file. The pages themselves take most of the memory.
const MOST_BYTES: usize = 128 << 20;

/// The parts that are cut away at the left, at the top, at the right and at the
/// bottom, from 0 to 1.
pub type Cut = [f64; 4];

/// Makes the pictures of one file ready for its pages.
pub struct Pictures {
    /// How much wider the columns become, see `sheet::widen`.
    widening: f32,
    /// The bytes that new pictures can still take.
    room: usize,
}

impl Pictures {
    pub fn new(widening: f32) -> Self {
        Self {
            widening,
            room: MOST_BYTES,
        }
    }

    /// The most points that the pages show of a picture at this place.
    pub fn size(&self, anchor: &Anchor, print: &PrintSettings) -> [u32; 2] {
        let scale = f32::from(print.scale.clamp(100, 400)) / 100.0;
        size([anchor.width * self.widening, anchor.height], scale)
    }

    /// The picture as the pages can show it. Nothing if nobody can draw it.
    pub fn shown(
        &mut self,
        content: Arc<Vec<u8>>,
        cut: Cut,
        most: [u32; 2],
    ) -> Option<Arc<Vec<u8>>> {
        is_small(image_size(&content)?).then_some(())?;
        // The same call as in GridCraft.
        let picture = image::load_from_memory(&content).ok()?;
        if cut == Cut::default() {
            return Some(content);
        }
        let form = guess_format(&content).ok()?;
        drop(content);
        self.rest(&picture, form, cut, most)
    }

    /// The rest of the picture in a form that GridCraft knows, and without points
    /// that no page shows. A photo stays a JPEG, because it is several times as large
    /// in another form. Nothing if no memory is left for it.
    pub fn rest(
        &mut self,
        picture: &DynamicImage,
        form: ImageFormat,
        [left, top, right, bottom]: Cut,
        most: [u32; 2],
    ) -> Option<Arc<Vec<u8>>> {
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
        let rest = picture.view(left, top, width, height);
        // The whole picture can be large, so it has no second copy.
        let rest = if width > most[0] || height > most[1] {
            imageops::thumbnail(&*rest, width.min(most[0]), height.min(most[1]))
        } else {
            rest.to_image()
        };
        let mut rest = DynamicImage::from(rest);
        if !picture.color().has_alpha() {
            rest = rest.to_rgb8().into();
        }
        let mut content = Cursor::new(Vec::new());
        let result = if form == ImageFormat::Jpeg {
            rest.write_with_encoder(JpegEncoder::new_with_quality(&mut content, QUALITY))
        } else {
            rest.write_to(&mut content, ImageFormat::Png)
        };
        result.ok()?;
        let mut content = content.into_inner();
        self.room = self.room.checked_sub(content.len())?;
        content.shrink_to_fit();
        Some(Arc::new(content))
    }
}

fn size(lengths: [f32; 2], scale: f32) -> [u32; 2] {
    lengths.map(|length| (length * scale * POINTS).ceil().clamp(1.0, MOST_IN_A_LINE) as u32)
}

/// Takes the pictures out of a workbook, and leaves small stand-ins there for GridCraft.
/// The second part has the places of pictures for which there is no stand-in left.
pub fn put_aside(workbook: &mut Workbook) -> (Pages, Vec<String>) {
    let mut aside = Pages::default();
    // With the old ones, so that no other picture gets their address.
    let mut cells = HashMap::new();
    let mut places = Vec::new();
    for number in 0..workbook.sheets.len() {
        let Some(sheet) = workbook.sheet_mut(number) else {
            continue;
        };
        let name = sheet.name.clone();
        let mut stand_in = |content: Arc<Vec<u8>>, place: CellRef, is_in_cell: bool| {
            // GridCraft cannot draw a file without a size, and says so.
            let Some((width, height)) = image_size(&content) else {
                return Some(content);
            };
            let small = aside.put_aside(content, is_in_cell.then_some([width, height]));
            if small.is_none() {
                places.push(format!("{name}!{}", place.a1()));
            }
            small.map(Arc::new)
        };
        sheet.images.retain_mut(|image| {
            let small = stand_in(std::mem::take(&mut image.data), image.anchor.cell, false);
            small.map(|small| image.data = small).is_some()
        });
        sheet.cell_pictures.retain(|place, picture| {
            // Many cells can share one picture, and each copy of it needs memory.
            let (_, small) = cells.entry(Arc::as_ptr(picture)).or_insert_with(|| {
                let small = stand_in(Arc::new(picture.data.clone()), *place, true);
                let small = small.map(|small| CellPicture {
                    data: Arc::unwrap_or_clone(small),
                    mime: String::new(),
                    alt: String::new(),
                });
                (picture.clone(), small.map(Arc::new))
            });
            small.clone().map(|small| *picture = small).is_some()
        });
    }
    (aside, places)
}

pub fn is_small((width, height): (u32, u32)) -> bool {
    u64::from(width) * u64::from(height) <= MOST_POINTS
}

#[cfg(test)]
mod tests {
    use gridcraft_model::Image;
    use image::{Rgb, RgbImage};

    use super::*;

    const MOST: [u32; 2] = [100; 2];

    /// Red at the left and blue at the right, 10 points wide and 4 high.
    fn picture() -> DynamicImage {
        let color = |x, _| Rgb(if x < 5 { [255, 0, 0] } else { [0, 0, 255] });
        RgbImage::from_fn(10, 4, color).into()
    }

    fn whole(form: ImageFormat) -> Arc<Vec<u8>> {
        let mut pictures = Pictures::new(1.0);
        let whole = pictures.rest(&picture(), form, Cut::default(), MOST);
        whole.unwrap()
    }

    #[test]
    fn what_the_author_cut_away_is_not_in_the_picture() {
        let whole = whole(ImageFormat::Png);
        let mut pictures = Pictures::new(1.0);
        let shown = pictures.shown(whole.clone(), Cut::default(), MOST);
        assert_eq!(shown, Some(whole.clone()));
        let cut = [0.5, 0.25, 0.1, 0.5];
        for (most, size) in [(MOST, (4, 1)), ([2, 100], (2, 1))] {
            let rest = pictures.shown(whole.clone(), cut, most).unwrap();
            let rest = image::load_from_memory(&rest).unwrap().to_rgb8();
            assert_eq!(rest.dimensions(), size);
            assert!(rest.pixels().all(|point| *point == Rgb([0, 0, 255])));
        }
        assert_eq!(pictures.shown(whole, [0.5, 0.0, 0.5, 0.0], MOST), None);
    }

    #[test]
    fn the_rest_of_a_photo_is_a_photo() {
        let photo = whole(ImageFormat::Jpeg);
        let mut pictures = Pictures::new(1.0);
        let rest = pictures.shown(photo, [0.1; 4], MOST).unwrap();
        assert_eq!(guess_format(&rest).unwrap(), ImageFormat::Jpeg);
    }

    /// GridCraft keeps the points of all stand-ins until the end.
    #[test]
    fn only_a_picture_in_a_cell_keeps_its_form() {
        let content = whole(ImageFormat::Png);
        let mut workbook = Workbook::default();
        let sheet = workbook.sheet_mut(0).unwrap();
        sheet.images.push(Image {
            id: 1,
            anchor: Anchor::default(),
            data: content.clone(),
            mime: String::new(),
            alt: String::new(),
        });
        let in_cell = CellPicture {
            data: content.to_vec(),
            mime: String::new(),
            alt: String::new(),
        };
        sheet
            .cell_pictures
            .insert(CellRef::new(3, 1), Arc::new(in_cell));
        put_aside(&mut workbook);
        let sheet = &workbook.sheets[0];
        assert_eq!(image_size(&sheet.images[0].data), Some((1, 1)));
        let in_cell = sheet.cell_pictures.values();
        assert!(in_cell.map(|it| image_size(&it.data)).eq([Some((5, 2))]));
    }

    #[test]
    fn a_picture_without_memory_for_its_rest_is_none() {
        let whole = whole(ImageFormat::Png);
        let cut = [0.1; 4];
        let mut pictures = Pictures::new(1.0);
        let rest = pictures.shown(whole.clone(), cut, MOST).unwrap();
        pictures.room = rest.len() * 2 - 1;
        assert!(pictures.shown(whole.clone(), cut, MOST).is_some());
        assert_eq!(pictures.shown(whole.clone(), cut, MOST), None);
        // It needs no new memory.
        let shown = pictures.shown(whole.clone(), Cut::default(), MOST);
        assert_eq!(shown, Some(whole));
    }

    #[test]
    fn a_picture_has_the_points_that_its_place_shows() {
        let place = |width, height| Anchor {
            width,
            height,
            ..Anchor::default()
        };
        let print = |scale| PrintSettings {
            scale,
            ..PrintSettings::default()
        };
        let pictures = Pictures::new(2.0);
        // An inch of a screen has 96 points.
        assert_eq!(pictures.size(&place(96.0, 96.0), &print(100)), [300, 150]);
        assert_eq!(pictures.size(&place(96.0, 96.0), &print(200)), [600, 300]);
        assert_eq!(pictures.size(&place(1e6, 0.0), &print(50)), [4_000, 1]);
    }

    #[test]
    fn half_a_picture_is_none() {
        let mut half = whole(ImageFormat::Png).to_vec();
        half.truncate(half.len() / 2);
        assert_eq!(image_size(&half), Some((10, 4)));
        let shown = Pictures::new(1.0).shown(half.into(), Cut::default(), MOST);
        assert_eq!(shown, None);
    }
}
