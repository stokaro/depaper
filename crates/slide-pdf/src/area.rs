//! Shapes that DeckCraft draws together as one picture.

use std::ops::Range;
use std::sync::Arc;

use deckcraft_model::{MediaId, Presentation, Shape, ShapeKind, Slide};
use deckcraft_render::{Image, RenderOpts, SlidePart};
use deckcraft_text::datetime::DateTime;

use crate::photo::is_photo;
use crate::shapes::{Element, Sheet};
use crate::{Scale, has_own_picture, queue};

pub struct Area {
    sheet: Sheet,
    shapes: Shapes,
    /// Their texts in the list of DeckCraft.
    pub texts: Range<usize>,
    content: Content,
    /// The photo is drawn later, in front of this area.
    photo: Option<SmallPhoto>,
}

/// Takes the place of a photo where a person sees only its form, or an unclear part.
pub struct SmallPhoto {
    pub media: MediaId,
    pub file: Arc<Vec<u8>>,
}

enum Shapes {
    /// With the background for the layout and the master.
    All,
    /// The background without a shape.
    None,
    /// The way to each of them, see [`Element`].
    These(Vec<Vec<usize>>),
}

impl Area {
    pub fn background() -> Self {
        Self {
            sheet: Sheet::Layout,
            shapes: Shapes::None,
            texts: 0..0,
            content: Content::default(),
            photo: None,
        }
    }

    pub fn everything(sheet: Sheet) -> Self {
        Self {
            sheet,
            shapes: Shapes::All,
            texts: 0..0,
            content: Content {
                words: true,
                photo: false,
            },
            photo: None,
        }
    }

    pub fn of(presentation: &Presentation, element: Element<'_>) -> Self {
        Self {
            sheet: element.sheet,
            shapes: Shapes::These(vec![element.way]),
            texts: element.texts,
            content: Content::of(presentation, element.shape),
            photo: None,
        }
    }

    /// The shadow, the glow and the reflection of a photo.
    pub fn behind(photo: SmallPhoto, element: &Element<'_>) -> Self {
        Self {
            sheet: element.sheet,
            shapes: Shapes::These(vec![element.way.clone()]),
            texts: element.texts.start..element.texts.start,
            content: Content::default(),
            photo: Some(photo),
        }
    }

    /// Whether the next shape in front of the others can be in the same picture.
    pub fn takes(&self, element: &Element<'_>) -> bool {
        let is_open = matches!(self.shapes, Shapes::These(_)) && self.photo.is_none();
        self.sheet == element.sheet && is_open
    }

    pub fn add(&mut self, presentation: &Presentation, element: Element<'_>) {
        if let Shapes::These(ways) = &mut self.shapes {
            ways.push(element.way);
            self.texts.end = element.texts.end;
            self.content = self.content.and(Content::of(presentation, element.shape));
        }
    }

    /// A picture of the master or the layout is the same on many slides.
    pub fn is_of_the_slide(&self, slide: &Slide) -> bool {
        let is_background = matches!(self.shapes, Shapes::All | Shapes::None);
        self.sheet == Sheet::Slide || (is_background && has_own_picture(slide))
    }

    /// A photo without loss is much larger than the one in the presentation. Around
    /// letters, somebody would see the loss.
    pub fn is_photo(&self) -> bool {
        self.content.photo && !self.content.words
    }

    /// The whole slide with nothing around the shapes. A shape gets its colors and
    /// fonts from other places, so the others are only hidden.
    pub fn draw(
        &self,
        presentation: &Presentation,
        slide: usize,
        scale: Scale,
        now: Option<DateTime>,
    ) -> Image {
        let part = match self.sheet {
            Sheet::Slide => SlidePart::Content,
            Sheet::Master | Sheet::Layout => SlidePart::Backdrop,
        };
        let options = RenderOpts {
            scale: if self.content.words {
                scale.of_words
            } else {
                scale.usual
            },
            threads: queue::THREADS as u16,
            now,
            transparent_background: matches!(self.shapes, Shapes::These(_)),
            ..RenderOpts::default()
        };
        let ways = match &self.shapes {
            Shapes::All => {
                return deckcraft_render::render_slide_part(presentation, slide, part, &options);
            }
            Shapes::None => &[][..],
            Shapes::These(ways) => &ways[..],
        };
        let mut presentation = presentation.clone();
        self.hide_others(&mut presentation, slide, ways);
        if let Some(photo) = &self.photo {
            let own = presentation.media.iter_mut();
            for own in own.filter(|it| it.id == photo.media) {
                own.data = Arc::clone(&photo.file);
            }
        }
        deckcraft_render::render_slide_part(&presentation, slide, part, &options)
    }

    fn hide_others(&self, presentation: &mut Presentation, slide: usize, ways: &[Vec<usize>]) {
        let ways: Vec<&[usize]> = ways.iter().map(Vec::as_slice).collect();
        let slide = &mut presentation.slides[slide];
        if self.sheet == Sheet::Slide {
            hide(&mut Arc::make_mut(slide).shapes, &ways);
            return;
        }
        let layout = slide.layout;
        for master in &mut presentation.masters {
            let Some(number) = master.layouts.iter().position(|it| it.id == layout) else {
                continue;
            };
            let master = Arc::make_mut(master);
            let (of_master, of_layout) = match self.sheet {
                Sheet::Master => (&ways[..], &[][..]),
                _ => (&[][..], &ways[..]),
            };
            hide(&mut master.shapes, of_master);
            hide(&mut master.layouts[number].shapes, of_layout);
        }
    }
}

/// What can be in a shape, or in all shapes of an area.
#[derive(Clone, Copy, Default)]
struct Content {
    /// Those that would get unclear with fewer points. A table, a chart or a picture
    /// can have them too, and DeckCraft does not say so.
    words: bool,
    photo: bool,
}

impl Content {
    fn of(presentation: &Presentation, shape: &Shape) -> Self {
        let is_photo = |media| {
            let media = presentation.media(media);
            media.is_some_and(|media| is_photo(&media.data))
        };
        let words = match &shape.kind {
            ShapeKind::Group { children, .. } => {
                let children = children.iter().map(|it| Self::of(presentation, it));
                return children.fold(Self::default(), Self::and);
            }
            ShapeKind::Picture { fill } if is_photo(fill.media) => {
                return Self {
                    words: false,
                    photo: true,
                };
            }
            ShapeKind::Shape
            | ShapeKind::Connector { .. }
            | ShapeKind::Ink { .. }
            | ShapeKind::Media(_) => shape.text.as_ref().is_some_and(|text| !text.is_empty()),
            _ => true,
        };
        Self {
            words,
            photo: false,
        }
    }

    fn and(self, other: Self) -> Self {
        Self {
            words: self.words || other.words,
            photo: self.photo || other.photo,
        }
    }
}

/// The ways are in the order in which the shapes are drawn.
fn hide(shapes: &mut [Shape], mut ways: &[&[usize]]) {
    for (number, shape) in shapes.iter_mut().enumerate() {
        let here = ways.partition_point(|way| way.first() == Some(&number));
        let (own, others) = ways.split_at(here);
        ways = others;
        let inside: Vec<&[usize]> = own.iter().map(|way| &way[1..]).collect();
        match &mut shape.kind {
            _ if inside.iter().any(|way| way.is_empty()) => {}
            ShapeKind::Group { children, .. } if !own.is_empty() => hide(children, &inside),
            _ => shape.hidden = true,
        }
    }
}
