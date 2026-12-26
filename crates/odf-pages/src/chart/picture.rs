//! A chart as a picture, for pages that DeckCraft does not write.

use deckcraft_model::chart::Chart;
use deckcraft_model::{Shape, ShapeId, ShapeKind, Size, Slide, Xfrm};
use deckcraft_render::render_shape;

/// DeckCraft leaves this space around a shape, in points.
const AROUND: f64 = 8.0;
/// The longest side, in points.
const LONGEST: f64 = 2_000.0;

/// The width, the height and the pixels as red, green, blue and opacity. `size` is in
/// points, and `scale` has the pixels of a point.
pub fn picture(
    chart: Chart,
    (width, height): (f64, f64),
    scale: f64,
) -> Option<(u32, u32, Vec<u8>)> {
    let is_usual = |side: f64| side.is_finite() && side >= 1.0;
    if !is_usual(width) || !is_usual(height) {
        return None;
    }
    let scale = scale * (LONGEST / width.max(height)).min(1.0);
    let part = crate::page::empty(Size::new(width, height), 0);
    let id = ShapeId(1);
    let slide = Slide {
        shapes: vec![Shape {
            id,
            xfrm: Some(Xfrm::new(0.0, 0.0, width, height)),
            kind: ShapeKind::Chart(Box::new(chart)),
            ..Shape::default()
        }],
        ..Slide::default()
    };
    let image = render_shape(&part, &slide, id, scale)?;
    let pixels = image.to_straight();
    let start = (AROUND * scale).round() as usize;
    let side = |length: f64| ((length * scale).floor() as usize).max(1);
    let (across, down) = (side(width), side(height));
    let line = image.width as usize * 4;
    let mut inner = Vec::with_capacity(across * down * 4);
    for row in pixels.chunks_exact(line).skip(start).take(down) {
        inner.extend_from_slice(row.get(start * 4..(start + across) * 4)?);
    }
    let whole = inner.len() == across * down * 4;
    whole.then_some((across as u32, down as u32, inner))
}
