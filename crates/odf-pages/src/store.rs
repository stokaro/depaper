//! The other files in the archive, and what the reader could not take from it.

use std::collections::HashMap;
use std::sync::Arc;

use craft_xml::El;
use deckcraft_model::{MediaId, MediaItem, Rgba, ShapeId};

use crate::fit::Sides;
use crate::paint::Picture;

/// The process has 1 GB, and an object needs about 4 KB.
const MOST_OBJECTS: usize = 150_000;
/// DeckCraft draws only the first 100,000 shapes of a page and says nothing about
/// the others. An object is one or two shapes.
const MOST_ON_PAGE: usize = 40_000;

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

fn base64(text: &str) -> Vec<u8> {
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
}
