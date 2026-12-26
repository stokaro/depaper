//! The other files in the archive, and what the reader could not take from it.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use craft_xml::El;
use deckcraft_model::{MediaId, MediaItem, Rgba, ShapeId};
use image::RgbaImage;
use kurbo::{Affine, Point};

use crate::fit::Sides;
use crate::paint::Picture;

/// The process has 1 GB, and an object needs about 4 KB.
const MOST_OBJECTS: usize = 150_000;
/// DeckCraft draws only the first 100,000 shapes of a page and says nothing about
/// the others. An object is one or two shapes.
const MOST_ON_PAGE: usize = 40_000;

/// The points of all pictures that are drawn again. A page can have the same one
/// very many times, and each one is bent in another way.
const MOST_BENT: u64 = 60_000_000;
/// The points that are read for this.
const MOST_READ: u64 = 300_000_000;

/// The bytes of all inserted objects. Many frames can name the same large one.
const MOST_INSIDE: usize = 100_000_000;

/// Gives the parts of a file. A hostile one names parts that do not exist.
pub trait Files {
    fn read(&mut self, name: &str) -> Option<Vec<u8>>;
}

/// What the pages do not show, or show in a simpler way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lost {
    /// The names of pictures that are missing, stand outside of the file or have
    /// a format that nobody here can draw.
    pub pictures: Vec<String>,
    /// Inserted documents, 3D scenes, form fields, videos and others.
    pub objects: u64,
    /// Formulas that stand on the page as one line of text.
    pub equations: u64,
    /// Fields and formulas without a saved result.
    pub fields: u64,
    /// List items have numbers in a script that nobody here knows.
    pub has_other_numbers: bool,
    /// The file goes on, but it is too large to read more of it.
    pub is_cut: bool,
}

pub struct Store<'f> {
    files: &'f mut dyn Files,
    pub media: Vec<MediaItem>,
    /// The same pictures in the same order.
    pictures: Vec<Picture>,
    known: HashMap<String, Option<Picture>>,
    pub lost: Lost,
    /// Where the lines of a text stand in their box.
    pub sides: Sides,
    last_id: u32,
    objects: usize,
    on_page: usize,
    bent: HashMap<String, Option<Picture>>,
    hidden: HashSet<*const El>,
    bent_points: u64,
    read_points: u64,
    inside: usize,
}

impl<'f> Store<'f> {
    pub fn new(files: &'f mut dyn Files) -> Self {
        Self {
            files,
            media: Vec::new(),
            pictures: Vec::new(),
            known: HashMap::new(),
            lost: Lost::default(),
            sides: Sides::new(),
            // The slides, the layouts and the master have the numbers below.
            last_id: 1_000_000,
            objects: 0,
            on_page: 0,
            bent: HashMap::new(),
            hidden: HashSet::new(),
            bent_points: 0,
            read_points: 0,
            inside: 0,
        }
    }

    pub fn start_page(&mut self) {
        self.on_page = 0;
    }

    /// Whether one more object can be drawn. A master page is drawn again for
    /// each page, so a small file can have very many.
    pub fn has_space(&mut self) -> bool {
        self.objects += 1;
        self.on_page += 1;
        self.objects <= MOST_OBJECTS && self.on_page <= MOST_ON_PAGE
    }

    /// Counts an object that the author hid. One of a master page counts once, and
    /// not for each page.
    pub fn hide(&mut self, object: &El) {
        let is_new = self.hidden.insert(std::ptr::from_ref(object));
        self.lost.objects += u64::from(is_new);
    }

    pub fn id(&mut self) -> ShapeId {
        self.last_id = self.last_id.saturating_add(1);
        ShapeId(self.last_id)
    }

    pub fn color(&self, media: MediaId) -> Option<Rgba> {
        let mut pictures = self.pictures.iter();
        pictures
            .find(|picture| picture.media == media)
            .map(|picture| picture.color)
    }

    pub fn part(&mut self, name: &str) -> Option<Vec<u8>> {
        self.files.read(name)
    }

    /// A part of an inserted object.
    pub fn inside(&mut self, name: &str) -> Option<Vec<u8>> {
        if self.inside >= MOST_INSIDE {
            self.lost.is_cut = true;
            return None;
        }
        let part = self.files.read(name)?;
        self.inside += part.len();
        Some(part)
    }

    /// The picture of an element with a link or with the bytes themselves.
    /// Nothing if nobody can draw it.
    pub fn picture(&mut self, image: &El) -> Option<Picture> {
        if let Some(bytes) = image.child("office:binary-data") {
            let bytes = base64(&bytes.deep_text());
            // The same picture stands in the file again for each use.
            let known = self.media.iter().position(|known| *known.data == bytes);
            return match known {
                Some(at) => self.pictures.get(at).copied(),
                None => self.add("", bytes),
            };
        }
        let name = local(image.attr("xlink:href")?)?;
        if let Some(known) = self.known.get(name) {
            return *known;
        }
        let bytes = self.files.read(name);
        let picture = bytes.and_then(|bytes| self.add(name, bytes));
        self.known.insert(name.to_owned(), picture);
        picture
    }

    fn add(&mut self, name: &str, bytes: Vec<u8>) -> Option<Picture> {
        let drawn = deckcraft_render::decode_image(&bytes)?;
        let (width, height) = (f64::from(drawn.width()), f64::from(drawn.height()));
        let (across, down) = deckcraft_render::image_dpi(&bytes).unwrap_or((96.0, 96.0));
        let media = MediaId(u32::try_from(self.media.len()).ok()? + 1);
        self.media.push(MediaItem {
            id: media,
            name: name.to_owned(),
            content_type: String::new(),
            data: Arc::new(bytes),
            link: None,
        });
        let picture = Picture {
            media,
            color: average(drawn.as_raw()),
            width: width * 72.0 / across,
            height: height * 72.0 / down,
        };
        self.pictures.push(picture);
        Some(picture)
    }

    /// Draws a picture again as it looks after `bent` in a box of this size, in
    /// points. `crop` has the parts that are cut away on the left, at the top, on
    /// the right and at the bottom, and `bent` starts from the box of the picture
    /// with the size 1. Nothing if that would take too long.
    pub fn bend(
        &mut self,
        picture: &Picture,
        bent: Affine,
        (width, height): (f64, f64),
        crop: [f64; 4],
    ) -> Option<Picture> {
        // A master page draws it again for each page.
        let key = format!("{:?} {bent:?} {width} {height} {crop:?}", picture.media);
        if let Some(known) = self.bent.get(&key) {
            return *known;
        }
        let drawn = self.drawn(picture, bent, (width, height), crop);
        self.bent.insert(key, drawn);
        drawn
    }

    fn drawn(
        &mut self,
        picture: &Picture,
        bent: Affine,
        (width, height): (f64, f64),
        crop: [f64; 4],
    ) -> Option<Picture> {
        if self.bent_points > MOST_BENT || self.read_points > MOST_READ {
            return None;
        }
        let item = self.media.iter().find(|item| item.id == picture.media)?;
        let source = deckcraft_render::decode_image(&item.data)?;
        let name = item.name.clone();
        self.read_points += u64::from(source.width()) * u64::from(source.height());
        // Not much finer than the picture itself, and good enough for a printer.
        let points = f64::from(source.width()) * f64::from(source.height());
        let fine = (points * 2.0 / (width * height)).sqrt().min(200.0 / 72.0);
        let size = |length: f64| (length * fine).ceil().clamp(1.0, 4_000.0) as u32;
        let (across, down) = (size(width), size(height));
        self.bent_points += u64::from(across) * u64::from(down);
        if bent.determinant().abs() < 1e-9 {
            return None;
        }
        let (step_x, step_y) = (width / f64::from(across), height / f64::from(down));
        let back = bent.inverse();
        let [left, top, right, bottom] = crop;
        let last = |length: u32| f64::from(length.saturating_sub(1));
        // Outside of the box, the points at its sides go on. The outline of the
        // shape cuts them away.
        let drawn = RgbaImage::from_fn(across, down, |x, y| {
            let at = Point::new((f64::from(x) + 0.5) * step_x, (f64::from(y) + 0.5) * step_y);
            let from = back * at;
            let part = |at: f64, start: f64, end: f64, length: u32| {
                let at = start + at.clamp(0.0, 1.0) * (1.0 - start - end);
                (at * f64::from(length)).clamp(0.0, last(length)) as u32
            };
            *source.get_pixel(
                part(from.x, left, right, source.width()),
                part(from.y, top, bottom, source.height()),
            )
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        drawn.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
        self.add(&name, bytes.into_inner())
    }

    /// The same, with a line in the report if there is none.
    pub fn picture_or_line(&mut self, image: &El) -> Option<Picture> {
        let picture = self.picture(image);
        if picture.is_none() {
            self.lose_picture(image);
        }
        picture
    }

    /// The same for a picture that could be drawn, but stands at a place that
    /// no page shows.
    pub fn lose_drawn(&mut self, media: MediaId) {
        let mut all = self.media.iter();
        let name = all.find(|known| known.id == media);
        let name = name.map_or("", |known| last_part(&known.name));
        self.lost.pictures.push(name.to_owned());
    }

    /// Remembers a picture that is not on a page.
    pub fn lose_picture(&mut self, image: &El) {
        let name = image.attr("xlink:href").unwrap_or_default();
        // LibreOffice writes a frame for a picture that is not there yet.
        if name.is_empty() && image.child("office:binary-data").is_none() {
            return;
        }
        self.lost.pictures.push(last_part(name).to_owned());
    }
}

fn last_part(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// Each point has a red, a green and a blue part and an opacity.
fn average(points: &[u8]) -> Rgba {
    let (points, _) = points.as_chunks::<4>();
    // A hundred thousand points are enough for a large picture.
    let step = (points.len() / 100_000).max(1);
    let (mut sum, mut count) = ([0_u64; 3], 0_u64);
    for point in points.iter().step_by(step) {
        let [red, green, blue, opacity] = point.map(u64::from);
        // What is below counts as white.
        let seen = |part: u64| (part * opacity + 255 * (255 - opacity)) / 255;
        for (sum, part) in sum.iter_mut().zip([red, green, blue]) {
            *sum += seen(part);
        }
        count += 1;
    }
    let [red, green, blue] = sum.map(|sum| (sum / count.max(1)).min(255) as u8);
    Rgba::rgb(red, green, blue)
}

/// The name of a part of this file. A link to another file or to an address is
/// never opened.
pub fn local(link: &str) -> Option<&str> {
    let name = link.strip_prefix("./").unwrap_or(link);
    let is_outside = name.is_empty()
        || name.starts_with(['/', '\\', '#'])
        || name.split('/').any(|step| step == "..")
        || name.contains(':');
    (!is_outside).then_some(name)
}

pub fn base64(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0_u32, 0);
    for letter in text.bytes() {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count & 0xff) as u8);
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_part_of_the_file_itself_is_local() {
        assert_eq!(local("Pictures/1.png"), Some("Pictures/1.png"));
        assert_eq!(local("./Object 1"), Some("Object 1"));
        for link in [
            "",
            "#Object",
            "/etc/passwd",
            "../1.png",
            "Pictures/../../1.png",
            "https://example.com/1.png",
            "file:///etc/passwd",
            "\\\\server\\1.png",
        ] {
            assert_eq!(local(link), None, "{link}");
        }
    }

    #[test]
    fn base64_can_have_line_ends() {
        assert_eq!(base64("aGVs\n bG8="), b"hello");
        assert_eq!(base64("aGk"), b"hi");
        assert_eq!(base64(""), b"");
    }

    #[test]
    fn the_same_large_object_is_not_read_without_an_end() {
        struct Large;
        impl Files for Large {
            fn read(&mut self, _name: &str) -> Option<Vec<u8>> {
                Some(vec![b' '; MOST_INSIDE / 4])
            }
        }
        let mut large = Large;
        let mut store = Store::new(&mut large);
        let read = (0..1_000).filter(|_| store.inside("Object 1/content.xml").is_some());
        assert_eq!(read.count(), 4);
        assert!(store.lost.is_cut);
    }
}
