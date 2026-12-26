//! The shapes that look the same if they are drawn without DeckCraft.
//!
//! This is a list of what is known. Everything else stays a picture that DeckCraft
//! draws, so a new kind of shape or effect is right without a change here. The
//! rules for lines, forms in groups and the borders of pictures go back to the
//! crate `deckcraft-render`, see `licenses/deckcraft-MIT.txt`.

use deckcraft_geom::preset::{self, FillMode, Geometry, SubPath};
use deckcraft_model::resolve::{self, Ctx};
use deckcraft_model::style::{
    Compound, Dash, Effects, Line, LineCap, LineJoin, PictureFill, PictureMode,
};
use deckcraft_model::{Fill, Geom, Presentation, Rgba, Shape, ShapeKind};
use deckcraft_render::PlacedText;
use depaper_pdf_pictures::Queue;
use kurbo::{Affine, BezPath, Rect, Shape as _};

use crate::area::SmallPhoto;
use crate::cover::has_holes;
use crate::photo::{Form as PhotoForm, Photo, Photos, Wanted, one_point};
use crate::shapes::{Element, Sheet};
use crate::strokes;

/// The points of a reflected photo for each point of the page.
const REFLECTION: f64 = 100.0 / 72.0;

/// The page and the forms on it in points.
pub enum Step {
    Area {
        path: BezPath,
        color: Rgba,
        even_odd: bool,
    },
    Line {
        path: BezPath,
        color: Rgba,
        width: f64,
        cap: LineCap,
        join: LineJoin,
        /// The line is visible only outside of this form.
        outside: Option<BezPath>,
        /// The PDF file has its outline, because a viewer would show another line.
        is_form: bool,
    },
    Photo {
        photo: Photo,
        /// The place of the whole picture, and what is visible of it.
        place: Rect,
        visible: Rect,
        by: Affine,
        opacity: f64,
        /// It is no part of a master or a layout.
        is_own: bool,
    },
    /// The number of the text.
    Text(usize),
}

pub struct Plain<'a> {
    pub presentation: &'a Presentation,
    pub photos: &'a mut Photos,
    pub queue: &'a mut Queue,
    /// The points of a picture for each point of the page.
    pub scale: f64,
}

/// A form with its place on the page.
struct Form {
    geometry: Geometry,
    width: f64,
    height: f64,
    by: Affine,
}

impl Plain<'_> {
    /// Nothing for a shape that DeckCraft has to draw. The second part is a photo with
    /// a shadow, a glow or a reflection, which DeckCraft has to draw behind it.
    pub fn steps(
        &mut self,
        context: &Ctx<'_>,
        element: &Element<'_>,
        texts: &[PlacedText],
    ) -> Option<(Vec<Step>, Option<SmallPhoto>)> {
        let shape = element.shape;
        let picture = match &shape.kind {
            ShapeKind::Shape | ShapeKind::Connector { .. } => None,
            ShapeKind::Picture { fill } => Some(fill),
            _ => return None,
        };
        let (fill, color) = resolve::fill(context, shape);
        let text = texts.get(element.texts.clone()).and_then(<[_]>::first);
        // The words of a shape can stand beside it, so DeckCraft must not draw them.
        let has_photo = picture.is_some() || (is_picture(fill.as_ref()) && text.is_none());
        let (effects, _) = resolve::effects(context, shape);
        let effects = effects.filter(|effects| !is_flat(effects));
        if effects
            .as_ref()
            .is_some_and(|it| !has_photo || !is_behind(it))
        {
            return None;
        }
        let mut behind = None;
        let form = form(context, element)?;
        let mut steps = Vec::new();
        let is_own = element.sheet == Sheet::Slide;
        match (picture, fill) {
            (Some(picture), fill) => {
                let (photo, hides_all) = self.photo(picture, &form, is_own)?;
                // The fill is behind the picture, and DeckCraft has more rules for it.
                if !hides_all && fill.is_some_and(|fill| !fill.is_none()) {
                    return None;
                }
                if let Some(effects) = &effects {
                    // DeckCraft fills the hole of a photo, and it would be visible here.
                    let paths = &form.geometry.paths;
                    if paths.iter().any(|it| it.even_odd && has_holes(&it.path)) {
                        return None;
                    }
                    let photo = photo.as_ref().filter(|_| hides_all);
                    behind = Some(self.behind(picture, effects, photo?)?);
                }
                steps.extend(photo);
            }
            (None, None | Some(Fill::None)) => {}
            (None, Some(Fill::Solid { color: own })) => {
                let color = context.color(&own, color);
                steps.extend(areas(&form, color));
            }
            (None, Some(Fill::Picture(picture))) => {
                let (photo, hides_all) = self.photo(&picture, &form, is_own)?;
                if let Some(effects) = &effects {
                    let photo = photo.as_ref().filter(|_| hides_all);
                    behind = Some(self.behind(&picture, effects, photo?)?);
                }
                steps.extend(photo);
            }
            (None, Some(_)) => return None,
        }
        let lines = line(context, shape, &form, picture.is_some())?;
        let is_pale = |step: &Step| matches!(step, Step::Line { color, .. } if color.a < 255);
        // DeckCraft draws the line behind the photo too. The border of a picture is around
        // the photo, so all of it is visible there. That of a shape is half on the photo.
        if behind.is_none() || !lines.iter().any(is_pale) {
            steps.extend(lines);
        } else if picture.is_none() {
            return None;
        }
        if let Some(text) = text {
            let is_bent = text.layout.rotation == 0.0
                && deckcraft_render::text_warp(context, shape, form.geometry.text_rect).is_some();
            if is_bent || !crate::text::is_plain(text) {
                return None;
            }
            steps.push(Step::Text(element.texts.start));
        }
        Some((steps, behind))
    }

    /// A shadow and a glow need only the form of the photo, and a reflection is unclear.
    fn behind(
        &mut self,
        picture: &PictureFill,
        effects: &Effects,
        photo: &Step,
    ) -> Option<SmallPhoto> {
        let Step::Photo { photo, place, .. } = photo else {
            return None;
        };
        let media = picture.media;
        let file = if effects.reflection.is_none() {
            one_point(photo.color)?
        } else {
            let points = |side: f64| (side * REFLECTION).ceil().max(1.0) as u32;
            let size = (points(place.width()), points(place.height()));
            self.photos.small(self.presentation, media, size)?
        };
        Some(SmallPhoto { media, file })
    }

    /// The whole page behind all shapes. Nothing for one that DeckCraft has to draw.
    pub fn background(
        &mut self,
        context: &Ctx<'_>,
        fill: &Fill,
        color: Option<Rgba>,
        is_own: bool,
    ) -> Option<Vec<Step>> {
        let size = self.presentation.slide_size;
        let page = Rect::new(0.0, 0.0, size.width, size.height);
        match fill {
            Fill::None => Some(Vec::new()),
            Fill::Solid { color: own } => Some(vec![Step::Area {
                path: page.to_path(0.1),
                color: context.color(own, color),
                even_odd: false,
            }]),
            Fill::Picture(picture) => {
                let form = Form {
                    geometry: preset::build("rect", page.width(), page.height(), &[])?,
                    width: page.width(),
                    height: page.height(),
                    by: Affine::IDENTITY,
                };
                Some(Vec::from_iter(self.photo(picture, &form, is_own)?.0))
            }
            _ => None,
        }
    }

    /// No step for a photo that nobody sees. The second part says whether nobody sees
    /// what is behind it.
    fn photo(
        &mut self,
        picture: &PictureFill,
        form: &Form,
        is_own: bool,
    ) -> Option<(Option<Step>, bool)> {
        let PictureMode::Stretch { fill_rect: edge } = picture.mode else {
            return None;
        };
        let is_changed =
            picture.adjust != Default::default() || (picture.upright && !is_upright(form.by));
        let outline = match &form.geometry.paths[..] {
            _ if is_box(&form.geometry, form.width, form.height) => None,
            [part] if part.fill == FillMode::Norm => Some(part),
            _ => return None,
        };
        if is_changed || edge.iter().any(|it| !it.is_finite()) {
            return None;
        }
        let opacity = picture.alpha.unwrap_or(1.0).clamp(0.0, 1.0);
        // A viewer has 255 steps from nothing to everything.
        if opacity < 0.5 / 255.0 {
            return Some((None, false));
        }
        let (width, height) = (form.width, form.height);
        let inside = Rect::new(
            edge[0] * width,
            edge[1] * height,
            (1.0 - edge[2]) * width,
            (1.0 - edge[3]) * height,
        );
        let place = deckcraft_render::crop_dest(inside, picture.crop);
        let whole = match outline {
            None => Rect::new(0.0, 0.0, width, height),
            Some(part) => part.path.bounding_box(),
        };
        let visible = place.intersect(whole);
        // The curves of an ellipse are not exact.
        let is_everywhere = place.inflate(0.05, 0.05).contains_rect(whole);
        if outline.is_some() && !is_everywhere {
            return None;
        }
        let visible = self.on_the_page(visible, form.by)?;
        let has_no_area = |it: Rect| it.width() <= 0.0 || it.height() <= 0.0;
        if !place.is_finite() || has_no_area(place) || has_no_area(visible) {
            return None;
        }
        let share = |from: f64, start: f64, side: f64| (from - start) / side;
        let part = Rect::new(
            share(visible.x0, place.x0, place.width()),
            share(visible.y0, place.y0, place.height()),
            share(visible.x1, place.x0, place.width()),
            share(visible.y1, place.y0, place.height()),
        );
        let of_the_picture = Affine::scale_non_uniform(1.0 / place.width(), 1.0 / place.height())
            * Affine::translate(-place.origin().to_vec2());
        let wanted = Wanted {
            media: picture.media,
            part,
            form: outline.map(|part| PhotoForm {
                path: of_the_picture * part.path.clone(),
                even_odd: part.even_odd,
            }),
            size: place.size(),
            most_points: visible.area() * self.scale * self.scale,
        };
        let photo = self.photos.get(self.presentation, wanted, self.queue)?;
        let hides_all = is_everywhere && photo.is_opaque && opacity >= 1.0;
        let step = Step::Photo {
            photo,
            place,
            visible,
            by: form.by,
            opacity,
            is_own,
        };
        Some((Some(step), hides_all))
    }

    /// Nobody sees what is beside the page, so it must not be in the file. Nothing
    /// for a turned form that the edge of the page cuts.
    fn on_the_page(&self, visible: Rect, by: Affine) -> Option<Rect> {
        let size = self.presentation.slide_size;
        let page = Rect::new(0.0, 0.0, size.width, size.height);
        let place = by.transform_rect_bbox(visible);
        if place.intersect(page) == place {
            return Some(visible);
        }
        is_upright(by).then(|| visible.intersect(by.inverse().transform_rect_bbox(page)))
    }
}

/// A frame for three dimensions that turns and raises nothing changes nothing.
fn is_flat(effects: &Effects) -> bool {
    effects.is_empty() && effects.raw3d.is_none()
}

/// Whether DeckCraft draws all of them behind the shape, and nothing in front of it.
fn is_behind(effects: &Effects) -> bool {
    is_flat(&Effects {
        outer_shadow: None,
        glow: None,
        reflection: None,
        ..effects.clone()
    })
}

fn is_upright(by: Affine) -> bool {
    let [_, b, c, _, _, _] = by.as_coeffs();
    b.abs() < 1e-9 && c.abs() < 1e-9
}

fn is_picture(fill: Option<&Fill>) -> bool {
    matches!(fill, Some(Fill::Picture(_)))
}

/// A group can have a scale of its own. The form then has the size that it has on
/// the page, so that its text and the round corners keep theirs.
fn form(context: &Ctx<'_>, element: &Element<'_>) -> Option<Form> {
    let frame = resolve::xfrm(context, element.shape);
    let by = element.parent * frame.affine();
    let [a, b, c, d, _, _] = by.as_coeffs();
    let (across, down) = (a.hypot(b), c.hypot(d));
    let is_usable = |scale: f64| scale.is_finite() && scale > 1e-9;
    if !is_usable(across) || !is_usable(down) || !by.is_finite() {
        return None;
    }
    let is_scaled =
        element.way.len() > 1 && ((across - 1.0).abs() >= 1e-9 || (down - 1.0).abs() >= 1e-9);
    let (across, down) = if is_scaled {
        (across, down)
    } else {
        (1.0, 1.0)
    };
    let form = Form {
        geometry: deckcraft_render::shape_geometry(element.shape, frame.w * across, frame.h * down),
        width: frame.w * across,
        height: frame.h * down,
        by: by * Affine::scale_non_uniform(1.0 / across, 1.0 / down),
    };
    // DeckCraft leaves out a form that is far larger than a screen.
    let is_near = |part: &SubPath| {
        let place = form.by.transform_rect_bbox(part.path.bounding_box());
        let sides = [place.x0, place.y0, place.x1, place.y1];
        sides.iter().all(|side| side.abs() < 1e5)
    };
    form.geometry.paths.iter().all(is_near).then_some(form)
}

fn is_box(geometry: &Geometry, width: f64, height: f64) -> bool {
    let [part] = &geometry.paths[..] else {
        return false;
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let place = part.path.bounding_box();
    let is_same = near(place.x0, 0.0)
        && near(place.y0, 0.0)
        && near(place.x1, width)
        && near(place.y1, height);
    is_same && (part.path.area().abs() - width * height).abs() <= 1e-3 * width * height
}

fn areas(form: &Form, color: Rgba) -> Vec<Step> {
    let parts = form
        .geometry
        .paths
        .iter()
        .filter(|part| part.fill != FillMode::None);
    let parts = parts.map(|part| {
        let color = match part.fill {
            FillMode::Lighten => color.lerp(Rgba::WHITE.with_alpha(color.a), 0.4),
            FillMode::LightenLess => color.lerp(Rgba::WHITE.with_alpha(color.a), 0.2),
            FillMode::Darken => color.lerp(Rgba::BLACK.with_alpha(color.a), 0.4),
            FillMode::DarkenLess => color.lerp(Rgba::BLACK.with_alpha(color.a), 0.2),
            _ => color,
        };
        Step::Area {
            path: form.by * part.path.clone(),
            color,
            even_odd: part.even_odd,
        }
    });
    parts.collect()
}

/// Nothing for a line that DeckCraft has to draw.
fn line(context: &Ctx<'_>, shape: &Shape, form: &Form, is_picture: bool) -> Option<Vec<Step>> {
    let (line, color) = resolve::line(context, shape);
    let own = match &line.fill {
        None | Some(Fill::None) => return Some(Vec::new()),
        Some(Fill::Solid { color }) => color,
        Some(_) => return None,
    };
    if !is_simple(&line) {
        return None;
    }
    let color = context.color(own, color);
    let has_sharp_corners =
        matches!(&shape.geom, Geom::Preset { name, .. } if preset::mitred_by_default(name));
    let join = line.join.unwrap_or(if has_sharp_corners {
        LineJoin::Miter
    } else {
        LineJoin::Round
    });
    let cap = line.cap.unwrap_or_default();
    // DeckCraft makes no line thinner than half a point of its picture.
    let width = line.width.unwrap_or(0.75).max(0.18);
    let outline = form.by * form.geometry.outline();
    let lines = form.geometry.paths.iter().filter(|part| part.stroke);
    let lines = lines.map(|part| Step::Line {
        path: form.by * part.path.clone(),
        color,
        width: if is_picture { 2.0 * width } else { width },
        cap,
        join,
        outside: is_picture.then(|| outline.clone()),
        is_form: strokes::has_dot(&part.path, cap),
    });
    Some(lines.collect())
}

fn is_simple(line: &Line) -> bool {
    let has_no_end = [&line.head, &line.tail]
        .iter()
        .all(|end| end.as_ref().is_none_or(|end| end.kind == "none"));
    let is_whole = line
        .dash
        .as_ref()
        .is_none_or(|dash: &Dash| dash.pattern().is_empty());
    let is_one = matches!(line.compound, None | Some(Compound::Single));
    has_no_end
        && is_whole
        && is_one
        && line
            .width
            .is_none_or(|width| width.is_finite() && width >= 0.0)
}
