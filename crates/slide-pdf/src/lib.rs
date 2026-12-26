//! Writes slides as PDF files.
//!
//! DeckCraft reads a presentation, and says where each letter stands. Its own
//! crate for PDF files draws two pictures of each slide, and lets all of them
//! wait in the memory until they are compressed. So a long presentation needed
//! more memory than the converter has.
//!
//! Here, only a few of them can wait, and most shapes need no picture. Photos go
//! into the file as they are, each of them once. Text, areas and lines are drawn as
//! such. DeckCraft draws all others, and their picture stands at its place in the
//! order.

mod area;
mod draw;
mod jpeg;
mod links;
mod photo;
mod picture;
mod plain;
mod queue;
mod shapes;
mod text;

use deckcraft_model::resolve::{self, Ctx};
use deckcraft_model::{Presentation, Shape, ShapeKind};
use deckcraft_render::{PlacedText, RenderOpts};
use deckcraft_text::datetime::DateTime;
use krilla::destination::XyzDestination;
use krilla::geom::{Point, Size};
use krilla::metadata::Metadata;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::surface::Surface;
use krilla::{Document, SerializeSettings};

use area::Area;
use photo::Photos;
use picture::Pictures;
use plain::{Plain, Step};
use queue::Queue;
use shapes::{Contexts, Element, Sheet};
use text::Fonts;

/// The most points that a picture of a page has. A page of the size A0 would
/// have four times as many, and there are two such pictures in the memory.
const MOST_POINTS: f64 = 16e6;

/// DeckCraft draws the whole slide for each picture of a part, so a slide with more
/// of them is one picture.
const MOST_PICTURES: usize = 8;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("all slides are hidden")]
    NoPages,
    #[error("the font {0} cannot be written into a PDF file")]
    Font(String),
    #[error("the PDF file could not be written: {0}")]
    Write(String),
}

type Result<T> = std::result::Result<T, Error>;

/// One page for each slide that is not hidden.
pub fn export(presentation: &Presentation) -> Result<Vec<u8>> {
    Queue::run(|queue| write(presentation, queue))
}

fn write(presentation: &Presentation, queue: Queue) -> Result<Vec<u8>> {
    let slides = presentation.slides.iter().enumerate();
    let slides = slides.filter(|(_, slide)| !slide.hidden);
    let slides: Vec<_> = slides.map(|(index, _)| index).collect();
    let mut document = Document::new_with(SerializeSettings {
        enable_tagging: false,
        ..SerializeSettings::default()
    });
    document.set_metadata(metadata(presentation));
    document.set_outline(outline(presentation, &slides));
    let size = presentation.slide_size;
    let size = Size::from_wh(size.width.max(1.0) as f32, size.height.max(1.0) as f32);
    let size = size.filter(|_| !slides.is_empty()).ok_or(Error::NoPages)?;
    let mut pages = Pages {
        presentation,
        size,
        scale: Scale::of(size),
        fonts: Fonts::default(),
        photos: Photos::default(),
        pictures: Pictures::default(),
        queue,
    };
    for slide in &slides {
        let mut page = document.start_page_with(PageSettings::new(size));
        let mut surface = page.surface();
        pages.draw(&mut surface, *slide)?;
        surface.finish();
        for link in links::of(presentation, *slide, &slides) {
            page.add_annotation(link);
        }
        page.finish();
    }
    let written = document.finish();
    written.map_err(|error| Error::Write(format!("{error:?}")))
}

/// The points of a picture for each point of the page.
#[derive(Clone, Copy)]
struct Scale {
    usual: f64,
    /// Small letters get unclear on paper and in a large view.
    of_words: f64,
}

impl Scale {
    fn of(page: Size) -> Self {
        let area = f64::from(page.width()) * f64::from(page.height());
        let most = (MOST_POINTS / area).sqrt();
        Self {
            usual: most.min(200.0 / 72.0),
            of_words: most.min(300.0 / 72.0),
        }
    }
}

fn metadata(presentation: &Presentation) -> Metadata {
    let mut metadata = Metadata::new().creator("DeckCraft".into());
    let title = presentation.props.title.trim();
    if !title.is_empty() {
        metadata = metadata.title(title.into());
    }
    let author = presentation.props.author.trim();
    if !author.is_empty() {
        metadata = metadata.authors(vec![author.into()]);
    }
    metadata
}

fn outline(presentation: &Presentation, slides: &[usize]) -> Outline {
    let mut outline = Outline::new();
    for (page, slide) in slides.iter().enumerate() {
        let title = presentation.slides[*slide].title();
        let title = title.lines().next().unwrap_or_default().trim();
        let number = slide + 1;
        let name = if title.is_empty() {
            format!("Slide {number}")
        } else {
            format!("{number}. {title}")
        };
        let place = XyzDestination::new(page, Point::from_xy(0.0, 0.0));
        outline.push_child(OutlineNode::new(name, place));
    }
    outline
}

struct Pages<'a> {
    presentation: &'a Presentation,
    size: Size,
    scale: Scale,
    fonts: Fonts,
    photos: Photos,
    pictures: Pictures,
    queue: Queue,
}

/// A part of a slide, from the back to the front.
enum Part {
    Plain(Vec<Step>),
    /// Drawn by DeckCraft.
    Picture(Area),
}

impl Pages<'_> {
    fn draw(&mut self, surface: &mut Surface<'_>, slide: usize) -> Result<()> {
        // A date is the same in the pictures and in the text.
        let now = DateTime::now_local();
        let options = RenderOpts {
            now,
            ..RenderOpts::default()
        };
        let texts = deckcraft_render::place_slide_with(self.presentation, slide, &options).texts;
        let parts = self.parts(slide, &texts);
        let parts = parts.unwrap_or_else(|| whole(texts.len()));
        for part in parts {
            match part {
                Part::Plain(steps) => draw::draw(surface, steps, &texts, &mut self.fonts)?,
                Part::Picture(area) => {
                    let drawn = area.draw(self.presentation, slide, self.scale, now);
                    let (pictures, queue) = (&mut self.pictures, &mut self.queue);
                    pictures.put(surface, drawn, self.size, area.is_photo(), queue);
                    for text in &texts[area.texts] {
                        text::hidden(surface, text, &mut self.fonts)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Nothing for a slide that DeckCraft has to draw as a whole.
    fn parts(&mut self, slide: usize, texts: &[PlacedText]) -> Option<Vec<Part>> {
        let presentation = self.presentation;
        let slide = &presentation.slides[slide];
        let contexts = Contexts::new(presentation, slide)?;
        let elements = shapes::elements(&contexts, slide, texts)?;
        // Its colors mix with those behind it, and a picture of its own has nothing
        // behind it.
        let is_mixed = |it: &Element<'_>| has_mixed_colors(contexts.of(it.sheet), it.shape);
        if elements.iter().any(is_mixed) {
            return None;
        }
        let mut plain = Plain {
            presentation,
            photos: &mut self.photos,
            queue: &mut self.queue,
            scale: self.scale.of_words,
        };
        let (fill, color) = resolve::background(&contexts.slide, Some(slide));
        let background = plain.background(&contexts.slide, &fill, color);
        let mut parts = vec![match background {
            Some(steps) => Part::Plain(steps),
            None => Part::Picture(Area::background()),
        }];
        for element in elements {
            let context = contexts.of(element.sheet);
            let steps = plain.steps(context, &element, texts);
            match (steps, parts.last_mut()) {
                (Some(steps), Some(Part::Plain(before))) => before.extend(steps),
                (Some(steps), _) => parts.push(Part::Plain(steps)),
                (None, Some(Part::Picture(area))) if area.takes(&element) => {
                    area.add(presentation, element);
                }
                (None, _) => parts.push(Part::Picture(Area::of(presentation, element))),
            }
        }
        let is_picture = |part: &&Part| matches!(part, Part::Picture(_));
        let pictures = parts.iter().filter(is_picture).count();
        (pictures <= MOST_PICTURES).then_some(parts)
    }
}

/// The background with the master and the layout is one picture, because many
/// slides have the same one.
fn whole(texts: usize) -> Vec<Part> {
    let mut slide = Area::everything(Sheet::Slide);
    slide.texts = 0..texts;
    let behind = Area::everything(Sheet::Layout);
    vec![Part::Picture(behind), Part::Picture(slide)]
}

fn has_mixed_colors(context: &Ctx<'_>, shape: &Shape) -> bool {
    if let ShapeKind::Group { children, .. } = &shape.kind {
        return children.iter().any(|it| has_mixed_colors(context, it));
    }
    let (effects, _) = resolve::effects(context, shape);
    effects.is_some_and(|effects| effects.fill_overlay.is_some())
}
