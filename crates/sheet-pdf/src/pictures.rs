//! The pictures of a table, which GridCraft never sees.
//!
//! GridCraft makes the points of each picture and keeps them until the end, so a table
//! with 60 photos needed more than 1 GB. It gets a small stand-in for each picture now,
//! in one color that says which one it is. So GridCraft still decides the place, the size
//! and the order of all pictures, and this crate puts the real ones there.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

use depaper_pdf_pictures::points::{QUALITY, clear, compressed};
use depaper_pdf_pictures::{Known, Queue, jpeg};
use image::{ImageFormat, Rgb as Color, RgbImage, guess_format};
use krilla::image::Image;

use crate::Rect;

/// A color has 32 steps in each of its three parts. GridCraft can mix the points of a
/// stand-in, so the steps are far away from each other.
const MOST_PICTURES: usize = 32 * 32 * 32;
const STEP: u8 = 8;

/// The points of a stand-in. GridCraft reads it again for each cell, so they are few. It
/// makes the stand-in as large as the cell, and keeps up to 256 MB of these points.
const MOST_POINTS: f64 = 65_536.0;
/// GridCraft draws no longer picture in a cell.
const LONGEST: f64 = 8_192.0;
/// How far the form of a stand-in can be from that of its picture. In a cell of 3 inches,
/// this is less than one point of paper.
const OFF: f64 = 0.001;

/// Points for an inch, as in GridCraft. A photo in the format JPEG keeps all of its own.
const POINTS: f32 = 150.0;
const MOST_IN_A_LINE: f32 = 4_000.0;

thread_local! {
    static CURRENT: RefCell<Option<Current>> = const { RefCell::new(None) };
}

/// The pictures of the file that this thread writes.
pub(crate) struct Current {
    files: Vec<File>,
    queue: Queue,
    known: Known<(usize, [u32; 2]), Option<Image>>,
}

struct File {
    /// It goes with the last place that needs it.
    content: Option<Arc<Vec<u8>>>,
    places: usize,
}

/// The pictures of one workbook.
#[derive(Default)]
pub struct Pictures {
    files: Vec<File>,
    /// The same picture can be in a workbook many times.
    numbers: HashMap<Arc<Vec<u8>>, usize>,
}

impl Pictures {
    /// The file that GridCraft gets in place of this one. A picture in a cell has the
    /// largest size that fits there, so `form` has its width and its height. All others
    /// have the form of their place. Nothing if there are too many pictures.
    pub fn put_aside(&mut self, content: Arc<Vec<u8>>, form: Option<[u32; 2]>) -> Option<Vec<u8>> {
        let next = self.files.len();
        let number = *self.numbers.entry(content).or_insert_with_key(|content| {
            self.files.push(File {
                content: Some(content.clone()),
                places: 0,
            });
            next
        });
        (number < MOST_PICTURES).then(|| stand_in(number, form.map_or([1, 1], small_form)))?
    }

    /// Runs `work`, in which GridCraft writes the file. The second part of the answer says
    /// whether the file lacks a picture, because nobody could read it.
    pub fn draw<T: Send>(self, work: impl FnOnce() -> T + Send) -> (T, bool) {
        let files = self.files;
        drop(self.numbers);
        Queue::run(|queue| {
            CURRENT.set(Some(Current {
                files,
                queue,
                known: Known::default(),
            }));
            let result = work();
            CURRENT.set(None);
            (result, crate::document::has_left_out_pictures())
        })
    }
}

impl Current {
    pub(crate) fn take() -> Option<Self> {
        CURRENT.take()
    }

    /// Call it for each place before the first [`get`](Self::get).
    pub(crate) fn count(&mut self, number: usize) {
        if let Some(file) = self.files.get_mut(number) {
            file.places += 1;
        }
    }

    /// Nothing for a picture that nobody can read.
    pub(crate) fn get(&mut self, number: usize, place: Rect) -> Option<Image> {
        let most = [place.width, place.height];
        let most = most.map(|side| (side / 72.0 * POINTS).ceil().clamp(1.0, MOST_IN_A_LINE) as u32);
        let file = self.files.get_mut(number)?;
        let known = self.known.get(&(number, most));
        let image = known.unwrap_or_else(|| {
            let read = file
                .content
                .as_deref()
                .and_then(|content| read(content, most));
            let (image, bytes) = read.unzip();
            let bytes = bytes.unwrap_or(0);
            self.queue.add(bytes);
            self.known.add((number, most), image.clone(), bytes);
            image
        });
        file.places = file.places.saturating_sub(1);
        if file.places == 0 {
            file.content = None;
        }
        image
    }
}

/// The picture for the PDF file, and how many bytes it needs.
fn read(content: &[u8], [width, height]: [u32; 2]) -> Option<(Image, usize)> {
    // A broken file must not get into the PDF file.
    let picture = image::load_from_memory(content).ok()?;
    let is_photo = guess_format(content).ok()? == ImageFormat::Jpeg;
    let photo = |content: Vec<u8>| {
        let bytes = content.len();
        Some((Image::from_jpeg(content.into(), false).ok()?, bytes))
    };
    if is_photo && let Some(same) = jpeg::picture_only(content) {
        return photo(same);
    }
    let picture = if picture.width() > width || picture.height() > height {
        picture.thumbnail(width, height)
    } else {
        picture
    };
    if is_photo {
        return photo(compressed(&picture.into_rgb8(), QUALITY)?);
    }
    let mut points = picture.into_rgba8();
    let (width, height) = points.dimensions();
    clear(&mut points);
    let points = points.into_raw();
    let bytes = points.len();
    Some((Image::from_rgba8(points, width, height), bytes))
}

fn stand_in(number: usize, [width, height]: [u32; 2]) -> Option<Vec<u8>> {
    let part = |step: usize| (number / step % 32) as u8 * STEP + STEP / 2;
    let picture = RgbImage::from_pixel(width, height, Color([32 * 32, 32, 1].map(part)));
    let mut file = Cursor::new(Vec::new());
    picture.write_to(&mut file, ImageFormat::Png).ok()?;
    Some(file.into_inner())
}

/// Which picture the points of a stand-in mean.
pub(crate) fn number(points: &[u8]) -> Option<usize> {
    let [red, green, blue, ..] = points else {
        return None;
    };
    let number = [red, green, blue]
        .iter()
        .fold(0, |number, part| 32 * number + usize::from(**part / STEP));
    Some(number)
}

/// The smallest picture with nearly the same form.
fn small_form(size: [u32; 2]) -> [u32; 2] {
    let [width, height] = size.map(|side| f64::from(side.max(1)));
    let wanted = width.max(height) / width.min(height);
    let forms = (1..).map(|short| {
        let short = f64::from(short);
        let long = (short * wanted).round().min(LONGEST);
        ((long / short / wanted - 1.0).abs(), long, short)
    });
    let mut forms = forms.take_while(|(_, long, short)| long * short <= MOST_POINTS);
    let mut best = (f64::MAX, 1.0, 1.0);
    while best.0 > OFF
        && let Some(form) = forms.next()
    {
        best = if form.0 < best.0 { form } else { best };
    }
    let (_, long, short) = best;
    let (width, height) = if width > height {
        (long, short)
    } else {
        (short, long)
    };
    [width as u32, height as u32]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stand_in_says_which_picture_it_means() {
        for wanted in [0, 1, 31, 32, 1_023, 1_024, MOST_PICTURES - 1] {
            let file = stand_in(wanted, [4, 3]).unwrap();
            let picture = image::load_from_memory(&file).unwrap();
            assert_eq!((picture.width(), picture.height()), (4, 3));
            // GridCraft makes it as large or as small as the cell.
            for (width, height) in [(4, 3), (1, 1), (300, 200)] {
                let points = picture.thumbnail(width, height).to_rgba8();
                assert_eq!(number(&points), Some(wanted), "{width} x {height}");
            }
        }
    }

    #[test]
    fn a_stand_in_is_small_and_has_the_form_of_its_picture() {
        assert_eq!(small_form([1_240, 930]), [4, 3]);
        assert_eq!(small_form([938, 1_328]), [12, 17]);
        assert_eq!(small_form([5_000, 5_000]), [1, 1]);
        assert_eq!(small_form([8_000, 1]), [8_000, 1]);
        assert_eq!(small_form([1, 60_000]), [1, 8_192]);
        assert_eq!(small_form([0, 0]), [1, 1]);
        // Nearly a square needs the most points.
        for size in (1_000..1_100).flat_map(|side| [[side, 1_000], [1_000, side]]) {
            let [width, height] = small_form(size);
            assert!(width * height <= 65_536, "{size:?}: {width} x {height}");
            let share = |[width, height]: [u32; 2]| f64::from(width) / f64::from(height);
            let off = share([width, height]) / share(size) - 1.0;
            assert!(off.abs() < 0.002, "{size:?}: {width} x {height}");
        }
    }

    /// Only a picture in a cell needs its form.
    #[test]
    fn a_picture_with_a_place_of_its_own_has_one_point() {
        let mut pictures = Pictures::default();
        for (form, size) in [(None, (1, 1)), (Some([1_001, 700]), (10, 7))] {
            let stand_in = pictures.put_aside(Arc::new(vec![1; 9]), form).unwrap();
            let stand_in = image::load_from_memory(&stand_in).unwrap();
            assert_eq!((stand_in.width(), stand_in.height()), size);
        }
    }

    /// A picture without a photo in it, which has too many points for a place of an inch.
    #[test]
    fn the_file_of_a_picture_goes_with_its_last_place() {
        let mut content = Cursor::new(Vec::new());
        let picture = RgbImage::new(400, 200);
        picture.write_to(&mut content, ImageFormat::Png).unwrap();
        let content = Some(Arc::new(content.into_inner()));
        Queue::run(|queue| {
            let mut current = Current {
                files: vec![File { content, places: 0 }],
                queue,
                known: Known::default(),
            };
            current.count(0);
            current.count(0);
            let mut size = |width, height| {
                let image = current.get(0, Rect::new(0.0, 0.0, width, height));
                (
                    image.map(|it| it.size()),
                    current.files[0].content.is_some(),
                )
            };
            assert_eq!(size(72.0, 36.0), (Some((150, 75)), true));
            assert_eq!(size(720.0, 360.0), (Some((400, 200)), false));
            // Each point has 4 bytes, and waits until it is compressed.
            assert_eq!(current.queue.waiting(), (150 * 75 + 400 * 200) * 4);
        });
    }

    #[test]
    fn the_same_picture_has_one_number() {
        let mut pictures = Pictures::default();
        let mut put = |byte: u8| pictures.put_aside(Arc::new(vec![byte; 9]), None).unwrap();
        assert_eq!(put(1), put(1));
        assert_ne!(put(1), put(2));
        assert_eq!(pictures.files.len(), 2);
    }
}
