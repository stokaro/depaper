//! The shapes of a slide in the order in which they are drawn.

use std::ops::Range;

use deckcraft_model::resolve::{self, Ctx};
use deckcraft_model::{Presentation, Shape, ShapeKind, Slide};
use deckcraft_render::PlacedText;
use kurbo::{Affine, Rect};

/// DeckCraft draws no deeper groups.
const MOST_LEVELS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sheet {
    Master,
    Layout,
    Slide,
}

/// A shape, or a group that is drawn as a whole.
pub struct Element<'a> {
    pub sheet: Sheet,
    /// Its number in each group around it, from the outside to the inside.
    pub way: Vec<usize>,
    pub shape: &'a Shape,
    /// From the group around it to the slide.
    pub parent: Affine,
    /// Its texts in the list of DeckCraft.
    pub texts: Range<usize>,
}

/// What the colors and fonts of a shape are taken from.
pub struct Contexts<'a> {
    master: Ctx<'a>,
    layout: Option<Ctx<'a>>,
    pub slide: Ctx<'a>,
}

impl<'a> Contexts<'a> {
    pub fn new(presentation: &'a Presentation, slide: &'a Slide) -> Option<Self> {
        let own = Ctx::for_slide(presentation, slide)?;
        Some(Self {
            master: Ctx::for_master(presentation, own.master),
            layout: own
                .layout
                .map(|layout| Ctx::for_layout(presentation, own.master, layout)),
            slide: own,
        })
    }

    pub fn of(&self, sheet: Sheet) -> &Ctx<'a> {
        match (sheet, &self.layout) {
            (Sheet::Master, _) => &self.master,
            (Sheet::Layout, Some(layout)) => layout,
            _ => &self.slide,
        }
    }
}

/// Nothing if the texts of DeckCraft are not those of the shapes. They come in
/// one list without the shapes that they belong to.
pub fn elements<'a>(
    contexts: &Contexts<'a>,
    slide: &'a Slide,
    texts: &[PlacedText],
) -> Option<Vec<Element<'a>>> {
    let mut found = Found::default();
    let (has_layout, has_master) = resolve::show_master_shapes(slide, contexts.slide.layout);
    if has_master {
        let shapes = &contexts.slide.master.shapes;
        found.add_all(contexts, Sheet::Master, shapes);
    }
    if let Some(layout) = contexts.slide.layout.filter(|_| has_layout) {
        found.add_all(contexts, Sheet::Layout, &layout.shapes);
    }
    found.add_all(contexts, Sheet::Slide, &slide.shapes);
    let is_same = |element: &Element<'_>| {
        let own = element.shape.text.as_ref();
        let own = own.filter(|_| !matches!(element.shape.kind, ShapeKind::Group { .. }));
        own.filter(|_| element.texts.len() == 1).is_none_or(|text| {
            let placed = &texts[element.texts.start].body;
            placed.paragraphs.len() == text.paragraphs.len()
        })
    };
    let fits = found.texts == texts.len() && found.elements.iter().all(is_same);
    fits.then_some(found.elements)
}

#[derive(Default)]
struct Found<'a> {
    elements: Vec<Element<'a>>,
    texts: usize,
}

impl<'a> Found<'a> {
    fn add_all(&mut self, contexts: &Contexts<'a>, sheet: Sheet, shapes: &'a [Shape]) {
        for (number, shape) in shapes.iter().enumerate() {
            // The fields of a layout for the text of a slide have only an example.
            if sheet == Sheet::Slide || shape.ph.is_none() {
                let context = contexts.of(sheet);
                self.add(context, sheet, shape, vec![number], Affine::IDENTITY);
            }
        }
    }

    fn add(
        &mut self,
        context: &Ctx<'_>,
        sheet: Sheet,
        shape: &'a Shape,
        way: Vec<usize>,
        parent: Affine,
    ) {
        if way.len() > MOST_LEVELS + 1 || shape.hidden {
            return;
        }
        let frame = resolve::xfrm(context, shape);
        if !frame.is_finite() {
            return;
        }
        let has_effects = shape.effects.as_ref().is_some_and(|it| !it.is_empty());
        if let ShapeKind::Group { children, child } = &shape.kind
            && !has_effects
        {
            let inside = Rect::new(child.x, child.y, child.x + child.w, child.y + child.h);
            let parent = parent * deckcraft_geom::group_child_affine(&frame, inside);
            for (number, shape) in children.iter().enumerate() {
                let way = way.iter().copied().chain([number]).collect();
                self.add(context, sheet, shape, way, parent);
            }
            return;
        }
        let first = self.texts;
        self.texts += texts(context, shape, way.len() - 1);
        self.elements.push(Element {
            sheet,
            way,
            shape,
            parent,
            texts: first..self.texts,
        });
    }
}

/// How many texts DeckCraft has for a shape.
fn texts(context: &Ctx<'_>, shape: &Shape, level: usize) -> usize {
    if level > MOST_LEVELS || shape.hidden || !resolve::xfrm(context, shape).is_finite() {
        return 0;
    }
    match &shape.kind {
        ShapeKind::Group { children, .. } => {
            let children = children.iter();
            children.map(|it| texts(context, it, level + 1)).sum()
        }
        ShapeKind::Table(table) => {
            let heights = vec![1.0; table.rows.len()];
            let cells = deckcraft_render::table_cell_rects(table, &heights);
            let cells = cells
                .iter()
                .filter_map(|(row, column, _)| table.cell(*row, *column));
            cells.filter(|cell| !cell.text.is_empty()).count()
        }
        ShapeKind::Chart(_) | ShapeKind::Ink { .. } => 0,
        _ => usize::from(shape.text.as_ref().is_some_and(|text| !text.is_empty())),
    }
}
