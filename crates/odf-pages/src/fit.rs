//! Places a text in its box, and lets the box grow with it.
//!
//! In an OpenDocument file the lines of a text can stand in a block that is only
//! as wide as the longest line, and the block has a side of its own in the box.
//! DeckCraft knows this only for the middle, so the margins of the box say where
//! the block stands. This needs the width of the lines, and so all styles.

use std::collections::HashMap;
use std::sync::Arc;

use deckcraft_model::resolve::Ctx;
use deckcraft_model::style::Fill;
use deckcraft_model::text::{Align, Anchor, AutoFit, Spacing, TextDir};
use deckcraft_model::{Presentation, Shape, ShapeId, Xfrm};
use deckcraft_text::{NoFields, fit_height, fit_width};
use kurbo::{Affine, Rect, Vec2};

/// The side of the box where the block of lines stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Across {
    /// The block is as wide as the box. A longer line without an end goes on to
    /// the right.
    All,
    Left,
    Right,
    /// The text is as large as the box, whatever the size of its letters is.
    Stretched,
}

/// The boxes that need it, by the number of their shape.
pub type Sides = HashMap<ShapeId, Across>;

/// How far rounding may go before a line gets an end that it does not need.
const ROUNDING: f64 = 0.5;

pub fn fit(part: &mut Presentation, sides: &Sides) {
    let slides: Vec<_> = part
        .slides
        .iter()
        .map(|slide| {
            let around = Ctx::for_slide(part, slide);
            around
                .map(|around| changes(&around, &slide.shapes, sides))
                .unwrap_or_default()
        })
        .collect();
    let masters: Vec<Vec<_>> = part
        .masters
        .iter()
        .map(|master| {
            let layouts = master.layouts.iter();
            let changes = layouts.map(|layout| {
                changes(
                    &Ctx::for_layout(part, master, layout),
                    &layout.shapes,
                    sides,
                )
            });
            changes.collect()
        })
        .collect();
    for (slide, changes) in part.slides.iter_mut().zip(slides) {
        if !changes.is_empty() {
            apply(&mut Arc::make_mut(slide).shapes, changes);
        }
    }
    for (master, changes) in part.masters.iter_mut().zip(masters) {
        for (layout, changes) in Arc::make_mut(master).layouts.iter_mut().zip(changes) {
            apply(&mut layout.shapes, changes);
        }
    }
}

fn apply(shapes: &mut [Shape], changes: Vec<(usize, Shape)>) {
    for (at, change) in changes {
        if let Some(shape) = shapes.get_mut(at) {
            *shape = change;
        }
    }
}

fn changes(around: &Ctx<'_>, shapes: &[Shape], sides: &Sides) -> Vec<(usize, Shape)> {
    let changes = shapes.iter().enumerate().filter(|(_, shape)| !shape.hidden);
    let changes = changes.filter_map(|(at, shape)| {
        let side = sides.get(&shape.id).copied();
        if side == Some(Across::Stretched) {
            return Some((at, stretch(around, shape)?));
        }
        let moved = side.and_then(|side| move_block(around, shape, side));
        let grown = grow(around, moved.as_ref().unwrap_or(shape));
        Some((at, grown.or(moved)?))
    });
    changes.collect()
}

fn area(place: &Xfrm) -> Rect {
    Rect::new(place.x, place.y, place.x + place.w, place.y + place.h)
}

fn move_block(around: &Ctx<'_>, shape: &Shape, side: Across) -> Option<Shape> {
    let text = shape.text.as_ref()?;
    let props = &text.body;
    let has_ends = props.wrap != Some(false);
    let is_plain = props
        .vert
        .is_none_or(|direction| direction == TextDir::Horizontal);
    let same = match side {
        Across::All if has_ends => return None,
        Across::All | Across::Left => Align::Left,
        Across::Right => Align::Right,
        Across::Stretched => return None,
    };
    let is_same = text
        .paragraphs
        .iter()
        .all(|it| it.props.align.unwrap_or(Align::Left) == same);
    if !is_plain || is_same || props.columns.is_some() {
        return None;
    }
    let area = area(shape.xfrm.as_ref()?);
    let margins = props.inset_l? + props.inset_r?;
    let space = area.width() - margins;
    let block = fit_width(around, shape, text, area, &NoFields) - margins + ROUNDING;
    let block = if has_ends { block.min(space) } else { block };
    let free = space - block;
    let mut shape = shape.clone();
    let props = &mut shape.text.as_mut()?.body;
    match side {
        Across::All if free >= 0.0 => return None,
        Across::All | Across::Left => props.inset_r = Some(props.inset_r? + free),
        Across::Right => props.inset_l = Some(props.inset_l? + free),
        Across::Stretched => {}
    }
    Some(shape)
}

/// LibreOffice stretches each paragraph in one line, and the width and the
/// height on their own. DeckCraft cannot change the form of letters, so they are
/// as large as the box allows. Without this, words can end outside of the page.
fn stretch(around: &Ctx<'_>, shape: &Shape) -> Option<Shape> {
    let area = area(shape.xfrm.as_ref()?);
    let mut shape = shape.clone();
    let props = &mut shape.text.as_mut()?.body;
    if props.vert != Some(TextDir::Horizontal) {
        return None;
    }
    let (across, down) = (
        props.inset_l? + props.inset_r?,
        props.inset_t? + props.inset_b?,
    );
    (props.wrap, props.autofit) = (Some(false), Some(AutoFit::None));
    (props.anchor, props.anchor_ctr) = (Some(Anchor::Middle), Some(true));
    // The sizes are rounded, so the second time corrects the first one.
    for _ in 0..2 {
        let text = shape.text.as_ref()?;
        let width = fit_width(around, &shape, text, area, &NoFields) - across;
        let height = fit_height(around, &shape, text, area, &NoFields) - down;
        let scale = ((area.width() - across) / width).min((area.height() - down) / height);
        if !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        for paragraph in &mut shape.text.as_mut()?.paragraphs {
            let runs = paragraph.runs.iter_mut().map(|run| &mut run.props);
            let props = &mut paragraph.props;
            for size in runs
                .chain([&mut paragraph.def_props, &mut paragraph.end_props])
                .filter_map(|props| props.size.as_mut())
                .chain(props.margin_left.as_mut())
                .chain(props.indent.as_mut())
            {
                *size *= scale;
            }
            for space in [&mut props.space_before, &mut props.space_after] {
                if let Some(Spacing::Pts(points)) = space {
                    *points *= scale;
                }
            }
        }
    }
    Some(shape)
}

/// Only a box with a ground or a frame shows how high it is.
fn grow(around: &Ctx<'_>, shape: &Shape) -> Option<Shape> {
    let text = shape.text.as_ref()?;
    let is_seen = shape.fill.as_ref().is_some_and(|fill| *fill != Fill::None)
        || shape
            .line
            .as_ref()
            .is_some_and(|line| line.fill.as_ref().is_some_and(|it| *it != Fill::None));
    let is_plain = text
        .body
        .vert
        .is_none_or(|direction| direction == TextDir::Horizontal);
    if !shape.text_box || text.body.autofit != Some(AutoFit::Shape) || !is_seen || !is_plain {
        return None;
    }
    let place = shape.xfrm.as_ref()?;
    let area = area(place);
    let more = fit_height(around, shape, text, area, &NoFields) - area.height();
    if !(ROUNDING..=100_000.0).contains(&more) {
        return None;
    }
    let down = match text.body.anchor {
        Some(Anchor::Middle) => 0.0,
        Some(Anchor::Bottom) => -more / 2.0,
        _ => more / 2.0,
    };
    // A turned box keeps the side where the text begins.
    let way = Affine::rotate(place.rot.to_radians()) * Vec2::new(0.0, down).to_point();
    let mut shape = shape.clone();
    let place = shape.xfrm.as_mut()?;
    place.x += way.x;
    place.y += way.y - more / 2.0;
    place.h += more;
    Some(shape)
}
