//! Draws the plain shapes.
//!
//! The way from the forms of DeckCraft to those of `krilla` goes back to a proposal
//! of zest.hogun for the crate `deckcraft-pdf`, see `licenses/deckcraft-MIT.txt`.

use deckcraft_model::Rgba;
use deckcraft_model::style::{LineCap, LineJoin};
use deckcraft_render::PlacedText;
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Size, Transform};
use krilla::num::NormalizedF32;
use krilla::paint::{Fill, FillRule, LineCap as Cap, LineJoin as Join, Stroke};
use krilla::surface::Surface;
use kurbo::{Affine, BezPath, PathEl, Rect, Shape as _};

use crate::Result;
use crate::plain::Step;
use crate::strokes;
use crate::text::{self, Fonts};

/// How exact the outline of a line is, in points of the page.
const OUTLINE: f64 = 0.03;

pub fn draw(
    surface: &mut Surface<'_>,
    steps: Vec<Step>,
    texts: &[PlacedText],
    fonts: &mut Fonts,
) -> Result<()> {
    for step in steps {
        match step {
            Step::Area {
                path,
                color,
                even_odd,
            } => {
                area(surface, &path, color, 1.0, rule(even_odd));
            }
            Step::Line {
                path,
                color,
                width,
                cap,
                join,
                outside,
                is_form,
            } => {
                let stroke = Stroke {
                    line_cap: match cap {
                        LineCap::Flat => Cap::Butt,
                        LineCap::Round => Cap::Round,
                        LineCap::Square => Cap::Square,
                    },
                    line_join: match join {
                        LineJoin::Round => Join::Round,
                        LineJoin::Bevel => Join::Bevel,
                        LineJoin::Miter => Join::Miter,
                    },
                    miter_limit: strokes::MITER_LIMIT as f32,
                    ..stroke(color, width, 1.0)
                };
                let clip = outside.and_then(|form| around(&path, &form, width));
                if let Some(clip) = &clip {
                    surface.push_clip_path(clip, &FillRule::EvenOdd);
                }
                if is_form {
                    let style = strokes::style(width, cap, join);
                    // Two forms in the same place would be darker if they are transparent.
                    let outlines = match color.a {
                        255 => strokes::outlines(&path, &style, OUTLINE),
                        _ => vec![strokes::outline(&path, &style, OUTLINE)],
                    };
                    for outline in outlines {
                        area(surface, &outline, color, 1.0, FillRule::NonZero);
                    }
                } else {
                    line(surface, &path, stroke);
                }
                if clip.is_some() {
                    surface.pop();
                }
            }
            Step::Photo {
                photo,
                place,
                visible,
                by,
                opacity,
                is_own: _,
            } => {
                let (outline, even_odd) = photo.outline(place, visible);
                let part = Rect::new(
                    place.x0 + photo.part.x0 * place.width(),
                    place.y0 + photo.part.y0 * place.height(),
                    place.x0 + photo.part.x1 * place.width(),
                    place.y0 + photo.part.y1 * place.height(),
                );
                let size = Size::from_wh(part.width() as f32, part.height() as f32);
                let (Some(size), Some(clip)) = (size, path(&outline)) else {
                    continue;
                };
                surface.push_transform(&transform(by));
                surface.push_clip_path(&clip, &rule(even_odd));
                surface.push_opacity(share(opacity));
                surface.push_transform(&transform(Affine::translate(part.origin().to_vec2())));
                surface.draw_image(photo.image, size);
                for _ in 0..4 {
                    surface.pop();
                }
            }
            Step::Text(number) => text::shown(surface, &texts[number], fonts)?,
        }
    }
    Ok(())
}

fn rule(even_odd: bool) -> FillRule {
    if even_odd {
        FillRule::EvenOdd
    } else {
        FillRule::NonZero
    }
}

/// Everything around a form, as far as a line of this width goes.
fn around(line: &BezPath, form: &BezPath, width: f64) -> Option<Path> {
    let far = 10.0 * width + 1.0;
    let place = line.bounding_box().union(form.bounding_box());
    let mut around = place.inflate(far, far).to_path(0.1);
    around.extend(form.iter());
    path(&around)
}

pub fn area(surface: &mut Surface<'_>, form: &BezPath, color: Rgba, opacity: f64, rule: FillRule) {
    let opacity = opacity * f64::from(color.a) / 255.0;
    if let Some(path) = path(form).filter(|_| opacity > 0.0) {
        surface.set_stroke(None);
        surface.set_fill(Some(fill(color, opacity, rule)));
        surface.draw_path(&path);
    }
}

pub fn line(surface: &mut Surface<'_>, form: &BezPath, stroke: Stroke) {
    if let Some(path) = path(form).filter(|_| stroke.opacity != NormalizedF32::ZERO) {
        surface.set_fill(None);
        surface.set_stroke(Some(stroke));
        surface.draw_path(&path);
    }
}

pub fn fill(color: Rgba, opacity: f64, rule: FillRule) -> Fill {
    Fill {
        paint: rgb::Color::new(color.r, color.g, color.b).into(),
        opacity: share(opacity),
        rule,
    }
}

pub fn stroke(color: Rgba, width: f64, opacity: f64) -> Stroke {
    Stroke {
        paint: rgb::Color::new(color.r, color.g, color.b).into(),
        width: width as f32,
        line_join: Join::Round,
        opacity: share(opacity * f64::from(color.a) / 255.0),
        ..Stroke::default()
    }
}

fn share(of: f64) -> NormalizedF32 {
    NormalizedF32::new(of.clamp(0.0, 1.0) as f32).unwrap_or(NormalizedF32::ONE)
}

pub fn transform(by: Affine) -> Transform {
    let [a, b, c, d, e, f] = by.as_coeffs().map(|part| part as f32);
    Transform::from_row(a, b, c, d, e, f)
}

fn path(form: &BezPath) -> Option<Path> {
    let mut path = PathBuilder::new();
    for part in form.elements() {
        match *part {
            PathEl::MoveTo(to) => path.move_to(to.x as f32, to.y as f32),
            PathEl::LineTo(to) => path.line_to(to.x as f32, to.y as f32),
            PathEl::QuadTo(a, to) => {
                path.quad_to(a.x as f32, a.y as f32, to.x as f32, to.y as f32);
            }
            PathEl::CurveTo(a, b, to) => path.cubic_to(
                a.x as f32,
                a.y as f32,
                b.x as f32,
                b.y as f32,
                to.x as f32,
                to.y as f32,
            ),
            PathEl::ClosePath => path.close(),
        }
    }
    path.finish()
}
