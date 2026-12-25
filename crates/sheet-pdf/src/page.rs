//! What GridCraft draws on a page. It is only noted down here, because
//! GridCraft goes back to earlier pages, and a PDF file is written page by page.

use std::collections::HashSet;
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
    /// A sheet can show the same picture on each page.
    known: HashSet<Image>,
    /// How many bytes more they may have.
    pub room: u64,
    /// GridCraft asks for the room before each picture that it draws.
    asked: u64,
    drawn: u64,
}

impl Images {
    pub fn new(room: u64) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            known: HashSet::new(),
            room,
            asked: 0,
            drawn: 0,
        }))
    }

    pub fn has_left_out(&self) -> bool {
        self.asked > self.drawn
    }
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

    /// How many bytes of pictures the file may still get.
    pub fn image_room(&self) -> u64 {
        let mut images = self.images.lock().unwrap_or_else(PoisonError::into_inner);
        images.asked += 1;
        images.room
    }

    /// Each point of the picture has four bytes, the last one for how much of
    /// it can be seen.
    pub fn image_rgba(&mut self, place: Rect, points: &[u8], [width, height]: [u32; 2]) {
        let bytes = u64::from(width) * u64::from(height) * 4;
        if bytes == 0 || points.len() as u64 != bytes {
            return;
        }
        let image = Image::from_rgba8(points.to_vec(), width, height);
        let mut images = self.images.lock().unwrap_or_else(PoisonError::into_inner);
        let image = match images.known.get(&image) {
            Some(known) => known.clone(),
            None if images.room < bytes => return,
            None => {
                images.room -= bytes;
                images.known.insert(image.clone());
                image
            }
        };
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
