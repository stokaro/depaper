//! What GridCraft draws on a page. It is only noted down here, because
//! GridCraft goes back to earlier pages, and a PDF file is written page by page.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};

use krilla::image::Image;

use crate::line::{TextDirection, room};
use crate::{Baseline, Font, Point, Rect, Rgb};

pub(crate) enum Step {
    Save,
    Restore,
    Clip(Rect),
    Shape {
        shape: Shape,
        fill: Option<Rgb>,
        line: Option<Stroke>,
    },
    Text {
        baseline: Baseline,
        size: f32,
        font: Font,
        color: Rgb,
        text: String,
        direction: TextDirection,
    },
    Image(Rect, Image),
}

pub(crate) enum Shape {
    Rect(Rect),
    Lines { points: Vec<[f32; 2]>, closed: bool },
    Circle { center: Point, radius: f32 },
}

pub(crate) struct Stroke {
    pub color: Rgb,
    pub width: f32,
    pub dash: Vec<f32>,
}

pub(crate) enum Target {
    Address(String),
    Page(usize, Point),
}

/// The pictures of all pages.
pub(crate) struct Images {
    /// A sheet can show the same picture on each page. The keys are checksums of the
    /// pictures as they came.
    known: HashMap<u64, Image>,
    /// How many bytes more they may have.
    pub room: u64,
    /// GridCraft asks for the room before each picture that it draws.
    asked: u64,
    drawn: u64,
}

/// A picture takes at most this part of the room that is left. So there is always
/// some, and the last pictures are only coarser than the first ones.
const PART: u64 = 16;

impl Images {
    pub fn new(room: u64) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            known: HashMap::new(),
            room,
            asked: 0,
            drawn: 0,
        }))
    }

    pub fn has_left_out(&self) -> bool {
        self.asked > self.drawn
    }

    fn add(&mut self, points: &[u8], [width, height]: [u32; 2]) -> Image {
        // krilla prepares each new picture in the background and keeps its points until
        // then, so the ones that are there already must not become a new one.
        let mut key = DefaultHasher::new();
        ([width, height], points).hash(&mut key);
        let key = key.finish();
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let most = (self.room / PART).max(4);
        let bytes = |[width, height]: [u32; 2]| u64::from(width) * u64::from(height) * 4;
        let mut step = 1;
        let mut size = [width, height];
        while bytes(size) > most {
            step += 1;
            size = [width.div_ceil(step), height.div_ceil(step)];
        }
        let points = if step == 1 {
            points.to_vec()
        } else {
            coarser(points, [width, height], step)
        };
        let image = Image::from_rgba8(points, size[0], size[1]);
        self.room -= bytes(size).min(self.room);
        self.known.insert(key, image.clone());
        image
    }
}

/// One point for each square of `step` times `step` points.
fn coarser(points: &[u8], [width, height]: [u32; 2], step: u32) -> Vec<u8> {
    let at = |x: u32, y: u32| {
        let start = (y as usize * width as usize + x as usize) * 4;
        [0, 1, 2, 3].map(|part| u64::from(points[start + part]))
    };
    let mut new = Vec::new();
    for top in (0..height).step_by(step as usize) {
        for left in (0..width).step_by(step as usize) {
            let (mut colors, mut seen, mut count) = ([0; 3], 0, 0);
            for y in top..(top + step).min(height) {
                for x in left..(left + step).min(width) {
                    let [red, green, blue, opacity] = at(x, y);
                    // A point that nobody can see has no color to give.
                    for (sum, color) in colors.iter_mut().zip([red, green, blue]) {
                        *sum += color * opacity;
                    }
                    seen += opacity;
                    count += 1;
                }
            }
            new.extend(colors.map(|sum| (sum / seen.max(1)) as u8));
            new.push((seen / count) as u8);
        }
    }
    new
}

pub struct Page {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) steps: Vec<Step>,
    pub(crate) links: Vec<(Rect, Target)>,
    images: Arc<Mutex<Images>>,
}

impl Page {
    pub(crate) fn new(width: f32, height: f32, images: Arc<Mutex<Images>>) -> Self {
        Self {
            width,
            height,
            steps: Vec::new(),
            links: Vec::new(),
            images,
        }
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    pub fn save(&mut self) {
        self.steps.push(Step::Save);
    }

    pub fn restore(&mut self) {
        self.steps.push(Step::Restore);
    }

    pub fn clip_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.steps.push(Step::Clip(Rect::new(x, y, w, h)));
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgb) {
        self.steps.push(Step::Shape {
            shape: Shape::Rect(Rect::new(x, y, w, h)),
            fill: Some(color),
            line: None,
        });
    }

    pub fn rect_stroke(&mut self, x: f32, y: f32, w: f32, h: f32, width: f32, color: Rgb) {
        self.steps.push(Step::Shape {
            shape: Shape::Rect(Rect::new(x, y, w, h)),
            fill: None,
            line: stroke(color, width, &[]),
        });
    }

    pub fn stroke_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Rgb) {
        self.polyline(&[[x0, y0], [x1, y1]], width, color, &[]);
    }

    pub fn stroke_line_dashed(
        &mut self,
        start: Point,
        end: Point,
        width: f32,
        color: Rgb,
        dash: &[f32],
    ) {
        let points = [[start.x, start.y], [end.x, end.y]];
        self.polyline(&points, width, color, dash);
    }

    pub fn polyline(&mut self, points: &[[f32; 2]], width: f32, color: Rgb, dash: &[f32]) {
        self.steps.push(Step::Shape {
            shape: Shape::Lines {
                points: points.to_vec(),
                closed: false,
            },
            fill: None,
            line: stroke(color, width, dash),
        });
    }

    pub fn polygon(&mut self, points: &[[f32; 2]], fill: Option<Rgb>, line: Option<(Rgb, f32)>) {
        self.steps.push(Step::Shape {
            shape: Shape::Lines {
                points: points.to_vec(),
                closed: true,
            },
            fill,
            line: line.and_then(|(color, width)| stroke(color, width, &[])),
        });
    }

    pub fn circle(
        &mut self,
        x: f32,
        y: f32,
        radius: f32,
        fill: Option<Rgb>,
        line: Option<(Rgb, f32)>,
    ) {
        let center = Point::new(x, y);
        self.steps.push(Step::Shape {
            shape: Shape::Circle { center, radius },
            fill,
            line: line.and_then(|(color, width)| stroke(color, width, &[])),
        });
    }

    pub fn text(&mut self, x: f32, y: f32, size: f32, font: Font, color: Rgb, text: &str) {
        let origin = Point::new(x, y);
        self.text_with_direction(origin, size, font, color, text, TextDirection::Auto);
    }

    pub fn text_with_direction(
        &mut self,
        origin: Point,
        size: f32,
        font: Font,
        color: Rgb,
        text: &str,
        direction: TextDirection,
    ) {
        let baseline = Baseline { origin, angle: 0.0 };
        self.text_rotated_with_direction(baseline, size, font, color, text, direction);
    }

    pub fn text_rotated(
        &mut self,
        origin: Point,
        size: f32,
        font: Font,
        color: Rgb,
        text: &str,
        angle: f32,
    ) {
        let baseline = Baseline { origin, angle };
        self.text_rotated_with_direction(baseline, size, font, color, text, TextDirection::Auto);
    }

    pub fn text_rotated_with_direction(
        &mut self,
        baseline: Baseline,
        size: f32,
        font: Font,
        color: Rgb,
        text: &str,
        direction: TextDirection,
    ) {
        self.steps.push(Step::Text {
            baseline,
            size,
            font,
            color,
            text: text.into(),
            direction,
        });
    }

    /// The room above and below the line, if it is not the usual one.
    pub fn text_vertical_extents_with_direction(
        &mut self,
        _: Font,
        size: f32,
        text: &str,
        _: TextDirection,
    ) -> Option<(f32, f32)> {
        room(text).map(|(above, below)| (above * size, below * size))
    }

    /// GridCraft leaves a picture out, without a word, if there is no room for it.
    /// There always is: see [`Self::image_rgba`].
    pub fn image_room(&self) -> u64 {
        let mut images = self.images.lock().unwrap_or_else(PoisonError::into_inner);
        images.asked += 1;
        u64::MAX
    }

    /// Each point of the picture has four bytes, the last one for how much of
    /// it can be seen. With many pictures, the later ones get fewer points.
    pub fn image_rgba(&mut self, place: Rect, points: &[u8], [width, height]: [u32; 2]) {
        let bytes = u64::from(width) * u64::from(height) * 4;
        if bytes == 0 || points.len() as u64 != bytes {
            return;
        }
        let mut images = self.images.lock().unwrap_or_else(PoisonError::into_inner);
        let image = images.add(points, [width, height]);
        images.drawn += 1;
        drop(images);
        self.steps.push(Step::Image(place, image));
    }

    /// Only addresses of pages and mails become a link. Others can start a
    /// program on the machine of the reader.
    pub fn link_uri(&mut self, x: f32, y: f32, w: f32, h: f32, address: &str) {
        let is_allowed = address.split_once(':').is_some_and(|(scheme, rest)| {
            let allowed = ["http", "https", "mailto"];
            let is_known = allowed.iter().any(|it| it.eq_ignore_ascii_case(scheme));
            is_known && !rest.is_empty()
        });
        if is_allowed && !address.contains(char::is_control) {
            let place = Rect::new(x, y, w, h);
            self.links.push((place, Target::Address(address.into())));
        }
    }

    pub fn link_page(&mut self, place: Rect, page: usize, target: Point) {
        self.links.push((place, Target::Page(page, target)));
    }
}

fn stroke(color: Rgb, width: f32, dash: &[f32]) -> Option<Stroke> {
    let is_usable =
        dash.iter().all(|part| part.is_finite() && *part >= 0.0) && dash.iter().sum::<f32>() > 0.0;
    (width.is_finite() && width >= 0.0).then(|| Stroke {
        color,
        // A thinner line can be invisible.
        width: width.max(0.1),
        dash: if is_usable { dash.to_vec() } else { Vec::new() },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coarser_picture_keeps_its_colors() {
        let (red, blue, none) = ([255, 0, 0, 255], [0, 0, 255, 255], [0, 255, 0, 0]);
        let points = [red, red, blue, red, red, blue, none, red, none].concat();
        let coarser = coarser(&points, [3, 3], 2);
        let expected = [red, blue, [255, 0, 0, 127], none].concat();
        // Of the point without a color, only the opacity counts.
        assert_eq!(coarser[..12], expected[..12]);
        assert_eq!(coarser[15], 0);
    }

    #[test]
    fn many_pictures_all_have_a_place() {
        let images = Images::new(16 * 400);
        let mut page = Page::new(100.0, 100.0, images.clone());
        let place = Rect::new(0.0, 0.0, 10.0, 10.0);
        for color in 0..100 {
            let points = [color, 0, 0, 255].repeat(100);
            page.image_rgba(place, &points, [10, 10]);
            // A picture that is there already needs no more room.
            page.image_rgba(place, &points, [10, 10]);
        }
        assert_eq!(page.steps.len(), 200);
        let images = images.lock().unwrap();
        assert_eq!(images.known.len(), 100);
        let sizes = page.steps.iter().map(|step| match step {
            Step::Image(_, image) => image.size(),
            _ => (0, 0),
        });
        let sizes = sizes.collect::<Vec<_>>();
        assert_eq!((sizes[0], sizes[1]), ((10, 10), (10, 10)));
        assert!(sizes[199].0 < 10 && sizes[199].0 > 0);
    }
}
