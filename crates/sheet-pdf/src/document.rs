//! Writes the noted pages as a PDF file.

use std::cell::Cell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target as KrillaTarget};
use krilla::color::rgb;
use krilla::destination::{Destination, XyzDestination};
use krilla::geom::{Path, PathBuilder, Point as KrillaPoint, Rect as KrillaRect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, Stroke as KrillaStroke, StrokeDash};
use krilla::surface::Surface;
use krilla::text::{Font as KrillaFont, Tag};
use krilla::{Document, SerializeSettings};
use wordcraft_fonts::FontFace;

use crate::line::Line;
use crate::page::{Page, Shape, Step, Stroke, Target};
use crate::pictures::Current;
use crate::{Error, Rect, Rgb};

/// GridCraft has a limit for the points of pictures, and this crate gets none of them.
pub const MAX_DOC_IMAGE_BYTES: u64 = u64::MAX;

/// The smallest and the largest side of a page that readers must support.
const SIDES: (f32, f32) = (3.0, 14_400.0);

thread_local! {
    static LEFT_OUT: Cell<bool> = const { Cell::new(false) };
}

/// Whether the last file of this thread lacks a picture, because nobody could read it.
/// GridCraft makes the file, and does not say it.
pub(crate) fn has_left_out_pictures() -> bool {
    LEFT_OUT.get()
}

#[derive(Clone, Debug, Default)]
pub struct Info {
    pub title: String,
    pub author: String,
    pub creator: String,
}

#[derive(Default)]
pub struct PdfDoc {
    pub info: Info,
    pages: Vec<Page>,
}

impl PdfDoc {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_page(&mut self, width: f32, height: f32) -> &mut Page {
        let side = |points: f32, usual| {
            let points = if points.is_finite() { points } else { usual };
            points.clamp(SIDES.0, SIDES.1)
        };
        let (width, height) = (side(width, 595.0), side(height, 842.0));
        let page = Page::new(width, height);
        self.pages.push(page);
        self.pages.last_mut().expect("it was just added")
    }

    /// Not needed, because no page keeps the points of a picture.
    pub fn set_image_budget(&mut self, _: u64) {}

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn page_mut(&mut self, page: usize) -> Option<&mut Page> {
        self.pages.get_mut(page)
    }

    /// Always false. [`crate::letters_without_font`] knows more.
    pub fn missing_arabic_font(&self) -> bool {
        false
    }

    pub fn finish(mut self) -> Result<Vec<u8>, Error> {
        let mut pictures = Shown::of(&self.pages);
        if self.pages.is_empty() {
            self.add_page(595.0, 842.0);
        }
        let mut document = Document::new_with(SerializeSettings {
            enable_tagging: false,
            ..SerializeSettings::default()
        });
        document.set_metadata(metadata(self.info));
        let sizes: Vec<_> = self.pages.iter().map(|it| (it.width, it.height)).collect();
        let mut fonts = Fonts::default();
        for page in self.pages {
            let settings = PageSettings::from_wh(page.width, page.height)
                .ok_or_else(|| Error("a page has no size".into()))?;
            let mut target = document.start_page_with(settings);
            let mut surface = target.surface();
            draw(&mut surface, page.steps, &mut fonts, &mut pictures);
            surface.finish();
            for (place, link) in page.links {
                let link = link_target(link, &sizes);
                if let (Some(place), Some(link)) = (rect(place), link) {
                    let link = LinkAnnotation::new(place, link);
                    target.add_annotation(Annotation::new_link(link, None));
                }
            }
            target.finish();
        }
        LEFT_OUT.set(pictures.has_left_out);
        drop(pictures);
        document
            .finish()
            .map_err(|error| Error(format!("the PDF file could not be written: {error:?}")))
    }
}

/// The pictures of all pages.
struct Shown {
    current: Option<Current>,
    has_left_out: bool,
}

impl Shown {
    fn of(pages: &[Page]) -> Self {
        let mut current = Current::take();
        let mut has_left_out = false;
        for page in pages {
            let numbers = page.steps.iter().filter_map(|step| match step {
                Step::Picture(_, number) => Some(*number),
                _ => None,
            });
            let mut drawn = 0;
            for number in numbers {
                drawn += 1;
                if let Some(current) = &mut current {
                    current.count(number);
                }
            }
            has_left_out |= page.asked.get() > drawn;
        }
        Self {
            current,
            has_left_out,
        }
    }

    fn get(&mut self, number: usize, place: Rect) -> Option<Image> {
        let current = self.current.as_mut();
        let image = current.and_then(|current| current.get(number, place));
        self.has_left_out |= image.is_none();
        image
    }
}

fn metadata(info: Info) -> Metadata {
    let mut metadata = Metadata::new();
    if !info.title.is_empty() {
        metadata = metadata.title(info.title);
    }
    if !info.author.is_empty() {
        metadata = metadata.authors(vec![info.author]);
    }
    if !info.creator.is_empty() {
        metadata = metadata.creator(info.creator);
    }
    metadata
}

fn link_target(link: Target, sizes: &[(f32, f32)]) -> Option<KrillaTarget> {
    Some(match link {
        Target::Address(address) => KrillaTarget::Action(Action::Link(LinkAction::new(address))),
        Target::Page(page, point) => {
            let (width, height) = *sizes.get(page)?;
            let inside = |value: f32, most: f32| {
                if value.is_finite() {
                    value.clamp(0.0, most)
                } else {
                    0.0
                }
            };
            let point = KrillaPoint::from_xy(inside(point.x, width), inside(point.y, height));
            KrillaTarget::Destination(Destination::Xyz(XyzDestination::new(page, point)))
        }
    })
}

/// The fonts of all pages. Nothing for a file that `krilla` cannot read.
#[derive(Default)]
struct Fonts(HashMap<u32, Option<KrillaFont>>);

impl Fonts {
    fn get(&mut self, face: &FontFace) -> Option<KrillaFont> {
        let font = match self.0.entry(face.id()) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(free) => {
                let axes = face
                    .coords
                    .iter()
                    .map(|(name, value)| (Tag::new(name), *value));
                let axes: Vec<_> = axes.collect();
                let data = face.data().to_vec().into();
                free.insert(KrillaFont::new_variable(data, face.index(), &axes))
            }
        };
        font.clone()
    }
}

fn draw(surface: &mut Surface<'_>, steps: Vec<Step>, fonts: &mut Fonts, pictures: &mut Shown) {
    // How many clips each level has.
    let mut levels = vec![0_usize];
    for step in steps {
        match step {
            Step::Save => levels.push(0),
            Step::Restore if levels.len() > 1 => {
                for _ in 0..levels.pop().unwrap_or_default() {
                    surface.pop();
                }
            }
            Step::Restore => {}
            Step::Clip(area) => {
                // Nothing is visible in an empty area, and a path cannot say that.
                let outside = || KrillaRect::from_xywh(-20.0, -20.0, 1.0, 1.0);
                let Some(path) = rect(area).or_else(outside).and_then(rect_path) else {
                    continue;
                };
                surface.push_clip_path(&path, &FillRule::NonZero);
                if let Some(clips) = levels.last_mut() {
                    *clips += 1;
                }
            }
            // `krilla` fills a form in black if it has neither.
            Step::Shape {
                fill: None,
                line: None,
                ..
            } => {}
            Step::Shape { shape, fill, line } => {
                if let Some(path) = path(shape) {
                    surface.set_fill(fill.map(self::fill));
                    surface.set_stroke(line.map(stroke));
                    surface.draw_path(&path);
                }
            }
            Step::Text {
                baseline,
                size,
                font,
                color,
                text,
                direction,
            } => {
                let (x, y) = (baseline.origin.x, baseline.origin.y);
                let is_drawable = [x, y, size, baseline.angle].iter().all(|it| it.is_finite());
                if !is_drawable || size <= 0.0 {
                    continue;
                }
                let (sin, cos) = baseline.angle.sin_cos();
                surface.push_transform(&Transform::from_row(cos, sin, -sin, cos, x, y));
                surface.set_fill(Some(self::fill(color)));
                surface.set_stroke(None);
                let mut left = 0.0;
                for piece in Line::new(font, &text, direction).pieces {
                    if let Some(font) = fonts.get(&piece.face) {
                        let start = KrillaPoint::from_xy(left, 0.0);
                        surface.draw_glyphs(start, &piece.glyphs, font, &piece.text, size, false);
                    }
                    left += piece.width * size;
                }
                surface.pop();
            }
            Step::Picture(place, number) => {
                let image = pictures.get(number, place);
                let size = Size::from_wh(place.width, place.height);
                let (Some(image), Some(place), Some(size)) = (image, rect(place), size) else {
                    continue;
                };
                let move_there = Transform::from_translate(place.left(), place.top());
                surface.push_transform(&move_there);
                surface.draw_image(image, size);
                surface.pop();
            }
        }
    }
    for _ in 0..levels.into_iter().sum() {
        surface.pop();
    }
}

fn rect(rect: Rect) -> Option<KrillaRect> {
    KrillaRect::from_xywh(rect.x, rect.y, rect.width, rect.height)
}

fn rect_path(rect: KrillaRect) -> Option<Path> {
    let mut path = PathBuilder::new();
    path.push_rect(rect);
    path.finish()
}

fn path(shape: Shape) -> Option<Path> {
    let mut path = PathBuilder::new();
    match shape {
        Shape::Rect(area) => return rect_path(rect(area)?),
        Shape::Lines { points, closed } => {
            let mut points = points
                .into_iter()
                .filter(|[x, y]| x.is_finite() && y.is_finite());
            let [x, y] = points.next()?;
            path.move_to(x, y);
            for [x, y] in points {
                path.line_to(x, y);
            }
            if closed {
                path.close();
            }
        }
        Shape::Circle { center, radius } => {
            let (x, y, r) = (center.x, center.y, radius);
            if ![x, y, r].iter().all(|it| it.is_finite()) || r <= 0.0 {
                return None;
            }
            // The four curves that come closest to a circle.
            let k = r * 0.552_284_8;
            path.move_to(x + r, y);
            path.cubic_to(x + r, y + k, x + k, y + r, x, y + r);
            path.cubic_to(x - k, y + r, x - r, y + k, x - r, y);
            path.cubic_to(x - r, y - k, x - k, y - r, x, y - r);
            path.cubic_to(x + k, y - r, x + r, y - k, x + r, y);
            path.close();
        }
    }
    path.finish()
}

fn fill([red, green, blue]: Rgb) -> Fill {
    Fill {
        paint: rgb::Color::new(red, green, blue).into(),
        opacity: NormalizedF32::ONE,
        rule: FillRule::NonZero,
    }
}

fn stroke(line: Stroke) -> KrillaStroke {
    let [red, green, blue] = line.color;
    KrillaStroke {
        paint: rgb::Color::new(red, green, blue).into(),
        width: line.width,
        dash: (!line.dash.is_empty()).then_some(StrokeDash {
            array: line.dash,
            offset: 0.0,
        }),
        ..KrillaStroke::default()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::sync::Arc;

    use image::{ImageFormat, RgbImage};

    use super::*;
    use crate::Pictures;

    fn picture(form: ImageFormat) -> Vec<u8> {
        let mut file = Cursor::new(Vec::new());
        RgbImage::new(20, 10).write_to(&mut file, form).unwrap();
        file.into_inner()
    }

    /// Writes a file with these pictures, each on a page of its own, as GridCraft does it.
    fn written(contents: &[Vec<u8>]) -> (Vec<u8>, bool) {
        let mut pictures = Pictures::default();
        let stand_ins = contents.iter().map(|content| {
            let content = Arc::new(content.clone());
            pictures.put_aside(content, None).unwrap()
        });
        let stand_ins: Vec<_> = stand_ins.collect();
        let (file, has_left_out) = pictures.draw(|| {
            let mut file = PdfDoc::new();
            for stand_in in stand_ins {
                let page = file.add_page(100.0, 100.0);
                if page.image_room() > 0
                    && let Ok(picture) = image::load_from_memory(&stand_in)
                {
                    let points = picture.into_rgba8();
                    let place = Rect::new(10.0, 10.0, 50.0, 25.0);
                    page.image_rgba(place, &points, [points.width(), points.height()]);
                }
            }
            file.finish().unwrap()
        });
        (file, has_left_out)
    }

    fn count(file: &[u8], words: &[u8]) -> usize {
        file.windows(words.len()).filter(|it| *it == words).count()
    }

    #[test]
    fn a_photo_is_the_same_and_there_once() {
        let photo = picture(ImageFormat::Jpeg);
        let same = depaper_pdf_pictures::jpeg::picture_only(&photo).unwrap();
        let (file, has_left_out) = written(&[photo.clone(), picture(ImageFormat::Png), photo]);
        assert!(!has_left_out);
        assert_eq!(count(&file, &same), 1);
        assert_eq!(
            count(&file, b"/Subtype /Image") + count(&file, b"/Subtype/Image"),
            2
        );
    }

    #[test]
    fn a_photo_with_other_colors_is_still_a_photo() {
        // The mark says that the colors are red, green and blue as they are.
        let mark = b"\xff\xee\0\x0eAdobe\0\x64\0\0\0\0\0";
        let photo = picture(ImageFormat::Jpeg);
        let photo = [&photo[..2], mark, &photo[2..]].concat();
        assert_eq!(depaper_pdf_pictures::jpeg::picture_only(&photo), None);
        let (file, has_left_out) = written(&[photo]);
        assert!(!has_left_out);
        assert_eq!(count(&file, b"DCTDecode"), 1);
    }

    #[test]
    fn a_picture_that_nobody_can_read_is_noticed() {
        let mut half = picture(ImageFormat::Jpeg);
        half.truncate(half.len() / 2);
        let whole = picture(ImageFormat::Jpeg);
        assert!(written(&[whole.clone(), half]).1);
        assert!(!written(&[whole]).1);
    }

    #[test]
    fn a_picture_that_is_not_drawn_is_noticed() {
        let mut file = PdfDoc::new();
        file.add_page(100.0, 100.0).image_room();
        file.finish().unwrap();
        assert!(has_left_out_pictures());
        PdfDoc::new().finish().unwrap();
        assert!(!has_left_out_pictures());
    }
}
