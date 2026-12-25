//! Fillings, lines and shadows.

use craft_odf::units::angle_deg;
use craft_xml::El;
use deckcraft_model::style::{
    ColorBase, ColorRef, Dash, Effects, Fill, Glow, Gradient, GradientShape, GradientStop, Line,
    LineCap, LineJoin, PatternFill, PictureFill, PictureMode, Shadow,
};
use deckcraft_model::{ColorTransform, MediaId, Rgba};
use kurbo::{Affine, BezPath, Rect};

use crate::path::{bounds, svg};
use crate::styles::Styles;
use crate::values::{color, faded, length, number, percent};

/// A line without a width is as thin as the screen or the printer can draw it.
const THINNEST: f64 = 0.4;
const MOST_STOPS: usize = 256;

/// A picture in the file that can be drawn, with its usual size in points.
#[derive(Clone, Copy)]
pub struct Picture {
    pub media: MediaId,
    /// The color of all points together.
    pub color: Rgba,
    pub width: f64,
    pub height: f64,
}

/// Reads what the attributes of a style say about paint.
pub struct Paint<'a, 'r> {
    pub styles: &'r Styles<'a>,
    /// An angle without a unit has tenths of a degree. OpenOffice and
    /// LibreOffice wrote them so before version 1.3 of the format.
    pub has_tenths: bool,
}

/// A line with its ends, which DeckCraft has in fewer forms.
pub struct Stroke {
    pub line: Line,
    pub color: ColorRef,
    pub start: Option<End>,
    pub end: Option<End>,
}

/// The arrow at an end of a line. It points up, and the line ends at zero.
pub struct End {
    pub path: BezPath,
    /// How much of the line is below the arrow.
    pub covers: f64,
}

impl<'a> Paint<'a, '_> {
    fn angle(&self, text: Option<&str>) -> f64 {
        let text = text.unwrap_or("0");
        let part = if self.has_tenths && number(text).is_some() {
            0.1
        } else {
            1.0
        };
        angle_deg(text).map_or(0.0, |angle| (angle * part).rem_euclid(360.0))
    }

    /// Nothing if the attributes do not name a filling.
    pub fn fill(
        &self,
        get: &dyn Fn(&str) -> Option<&'a str>,
        picture: &mut dyn FnMut(&El) -> Option<Picture>,
        (width, height): (f64, f64),
    ) -> Option<Fill> {
        let kind = get("draw:fill")?;
        let plain = get("draw:fill-color")
            .and_then(color)
            .unwrap_or(Rgba::WHITE);
        let opacity = get("draw:opacity").and_then(percent).unwrap_or(1.0);
        let fading = get("draw:opacity-name");
        let fading = fading.and_then(|name| self.styles.other("draw:opacity", name));
        let named = |attribute: &str, element: &str| self.styles.other(element, get(attribute)?);
        Some(match kind {
            "solid" => match fading {
                Some(fading) => self.gradient(fading, |_| (plain, plain), Some(fading)),
                None => Fill::solid(faded(plain, opacity)),
            },
            "gradient" => match named("draw:fill-gradient-name", "draw:gradient") {
                Some(gradient) => {
                    let mut fill = self.gradient(gradient, ends, fading);
                    if let Fill::Gradient(gradient) = &mut fill
                        && fading.is_none()
                        && opacity < 1.0
                    {
                        for stop in &mut gradient.stops {
                            stop.color.mods.push(alpha(opacity));
                        }
                    }
                    fill
                }
                None => Fill::solid(faded(plain, opacity)),
            },
            "hatch" => {
                let hatch = named("draw:fill-hatch-name", "draw:hatch");
                let is_solid = get("draw:fill-hatch-solid") == Some("true");
                let ground = faded(plain, if is_solid { opacity } else { 0.0 });
                match hatch {
                    Some(hatch) => self.hatch(hatch, ground),
                    None => Fill::solid(ground),
                }
            }
            "bitmap" => {
                let image = named("draw:fill-image-name", "draw:fill-image");
                let picture = image.and_then(picture)?;
                let mode = tiles(get, picture, width, height);
                Fill::Picture(PictureFill {
                    media: picture.media,
                    crop: [0.0; 4],
                    mode,
                    alpha: (opacity < 1.0).then_some(opacity.max(0.0)),
                    adjust: Default::default(),
                    upright: false,
                    artistic: None,
                })
            }
            _ => Fill::None,
        })
    }

    /// `colors` has the first and the last color of a gradient, `fading` says
    /// where it lets the ground through.
    fn gradient(
        &self,
        gradient: &El,
        colors: impl Fn(&El) -> (Rgba, Rgba),
        fading: Option<&El>,
    ) -> Fill {
        let border = gradient
            .attr("draw:border")
            .and_then(percent)
            .unwrap_or(0.0);
        let border = border.clamp(0.0, 1.0);
        let (first, last) = colors(gradient);
        let mut stops = more_stops(gradient);
        if stops.len() < 2 {
            stops = vec![(0.0, first), (1.0, last)];
        }
        // Both can go in opposite directions.
        let is_turned = fading.is_some_and(|fading| {
            let angle = |it: &El| self.angle(it.attr("draw:angle"));
            let is_line = |it: &El| matches!(it.attr("draw:style"), None | Some("linear"));
            let between = (angle(gradient) - angle(fading)).rem_euclid(360.0);
            is_line(gradient) && is_line(fading) && (between - 180.0).abs() < 45.0
        });
        let fade = |at: f64| {
            let at = if is_turned { 1.0 - at } else { at };
            let side = |name: &str| fading.and_then(|fading| percent(fading.attr(name)?));
            let (start, end) = (side("draw:start"), side("draw:end"));
            let (start, end) = (start.unwrap_or(1.0), end.unwrap_or(1.0));
            (start + (end - start) * at).clamp(0.0, 1.0)
        };
        let stops: Vec<_> = stops
            .into_iter()
            .map(|(at, color)| (at, faded(color, fade(at))))
            .collect();
        // Before the first color comes the border, which has the same color.
        let inside = 1.0 - border;
        let from_start = stops.first().map(|(_, color)| (0.0, color.clone()));
        let from_start = from_start.into_iter().chain(
            stops
                .iter()
                .map(|(at, color)| (border + inside * at, color.clone())),
        );
        let style = gradient.attr("draw:style").unwrap_or("linear");
        // DeckCraft counts to the right from a line that goes to the right, and
        // OpenDocument to the left from one that goes down.
        let turn = (90.0 - self.angle(gradient.attr("draw:angle"))).rem_euclid(360.0);
        let line = GradientShape::Linear {
            angle: turn,
            scaled: false,
        };
        let (stops, shape): (Vec<_>, _) = match style {
            // From the middle to both sides, with the border outside.
            "axial" => {
                let outside = stops.last().map(|(_, color)| color.clone());
                let side = |way: f64| {
                    let stops = stops.iter();
                    stops.map(move |(at, color)| (0.5 + way * inside * at / 2.0, color.clone()))
                };
                let edge = |at: f64| outside.clone().map(|color| (at, color));
                let left = edge(0.0).into_iter().chain(side(-1.0).rev());
                (left.chain(side(1.0)).chain(edge(1.0)).collect(), line)
            }
            // From the outside to the middle, and DeckCraft begins there.
            "radial" | "ellipsoid" | "square" | "rectangular" => {
                let stops: Vec<_> = from_start.map(|(at, color)| (1.0 - at, color)).collect();
                let middle = |name: &str| {
                    let middle = gradient.attr(name).and_then(percent);
                    middle.unwrap_or(0.5).clamp(0.0, 1.0)
                };
                let (x, y) = (middle("draw:cx"), middle("draw:cy"));
                let is_round = matches!(style, "radial" | "ellipsoid");
                let shape = GradientShape::Path {
                    path: if is_round { "circle" } else { "rect" }.into(),
                    focus: [x, y, 1.0 - x, 1.0 - y],
                };
                (stops.into_iter().rev().collect(), shape)
            }
            _ => (from_start.collect(), line),
        };
        let stops = stops
            .into_iter()
            .map(|(pos, color)| GradientStop { pos, color });
        Fill::Gradient(Gradient {
            stops: stops.collect(),
            shape,
            flip: None,
            rotate_with_shape: true,
            tile: [0.0; 4],
        })
    }

    fn hatch(&self, hatch: &El, ground: ColorRef) -> Fill {
        let ink = hatch.attr("draw:color").and_then(color);
        // Other than for gradients, this is the same in all versions.
        let turn = hatch.attr("draw:rotation").unwrap_or("0");
        let part = if number(turn).is_some() { 0.1 } else { 1.0 };
        let turn = angle_deg(turn).map_or(0.0, |turn| (turn * part).rem_euclid(180.0));
        let is_wide = hatch
            .attr("draw:distance")
            .and_then(length)
            .is_some_and(|it| it > 4.0);
        let is_double = matches!(hatch.attr("draw:style"), Some("double" | "triple"));
        // DeckCraft has only these four directions.
        let direction = (turn / 45.0).round() as u32 % 4;
        let preset = match (is_double, direction, is_wide) {
            (true, 0 | 2, true) => "lgGrid",
            (true, 0 | 2, false) => "smGrid",
            (true, _, true) => "openDmnd",
            (true, _, false) => "diagCross",
            (false, 0, true) => "horz",
            (false, 0, false) => "ltHorz",
            (false, 1, true) => "wdUpDiag",
            (false, 1, false) => "ltUpDiag",
            (false, 2, true) => "vert",
            (false, 2, false) => "ltVert",
            (false, _, true) => "wdDnDiag",
            (false, _, false) => "ltDnDiag",
        };
        Fill::Pattern(PatternFill {
            preset: preset.into(),
            fg: ColorRef::rgb(ink.unwrap_or(Rgba::BLACK)),
            bg: ground,
        })
    }

    /// Nothing if the attributes do not name a line.
    pub fn stroke(&self, get: &dyn Fn(&str) -> Option<&'a str>) -> Option<Stroke> {
        let kind = get("draw:stroke")?;
        if kind == "none" {
            return Some(Stroke {
                line: Line::none(),
                color: ColorRef::rgb(Rgba::BLACK),
                start: None,
                end: None,
            });
        }
        let width = get("svg:stroke-width")
            .and_then(length)
            .unwrap_or(0.0)
            .abs();
        let width = width.max(THINNEST);
        let rgb = get("svg:stroke-color")
            .and_then(color)
            .unwrap_or(Rgba::BLACK);
        let opacity = get("svg:stroke-opacity");
        let opacity = opacity.and_then(|it| percent(it).or_else(|| number(it)));
        let color = faded(rgb, opacity.unwrap_or(1.0));
        let mut line = Line::solid(color.clone(), width);
        line.cap = Some(match get("svg:stroke-linecap") {
            Some("round") => LineCap::Round,
            Some("square") => LineCap::Square,
            _ => LineCap::Flat,
        });
        line.join = Some(match get("draw:stroke-linejoin") {
            Some("miter" | "middle") => LineJoin::Miter,
            Some("bevel" | "none") => LineJoin::Bevel,
            _ => LineJoin::Round,
        });
        if kind == "dash" {
            let dash = get("draw:stroke-dash");
            let dash = dash.and_then(|name| self.styles.other("draw:stroke-dash", name));
            line.dash = dash.map(|dash| dashes(dash, width));
        }
        let end = |side: &str| {
            let get = |name: &str| get(&format!("draw:marker-{side}{name}"));
            let marker = self.styles.other("draw:marker", get("")?)?;
            let own = get("-width").and_then(length).unwrap_or(width * 3.0);
            end(marker, own, get("-center") == Some("true"))
        };
        Some(Stroke {
            line,
            color,
            start: end("start"),
            end: end("end"),
        })
    }
}

/// Whether letters without a color must be white on this ground. The limit is
/// the one that LibreOffice shows, and it needs the same amount of light for all
/// colors. Nothing if there is no ground.
pub fn is_dark(fill: &Fill, picture: impl Fn(MediaId) -> Option<Rgba>) -> Option<bool> {
    let seen = |color: &ColorRef| {
        let ColorBase::Rgb { rgb } = &color.base else {
            return [1.0; 3];
        };
        let opacity = color.mods.iter().find_map(|change| match change {
            ColorTransform::Alpha(part) => Some(f64::from(*part) / 100_000.0),
            _ => None,
        });
        let opacity = opacity.unwrap_or(1.0);
        // What is below counts as white.
        [rgb.r, rgb.g, rgb.b].map(|part| 1.0 - opacity * (1.0 - f64::from(part) / 255.0))
    };
    let color = match fill {
        Fill::None => return None,
        Fill::Solid { color } => seen(color),
        Fill::Gradient(gradient) => {
            let (first, last) = (gradient.stops.first()?, gradient.stops.last()?);
            let (first, last) = (seen(&first.color), seen(&last.color));
            [0, 1, 2].map(|at| f64::midpoint(first[at], last[at]))
        }
        Fill::Picture(fill) => seen(&ColorRef::rgb(picture(fill.media)?)),
        Fill::Pattern(pattern) => seen(&pattern.bg),
        _ => return None,
    };
    let light = |part: f64| {
        if part <= 0.040_45 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    };
    let [red, green, blue] = color.map(light);
    Some(0.2126 * red + 0.7152 * green + 0.0722 * blue < 0.345)
}

fn alpha(opacity: f64) -> ColorTransform {
    ColorTransform::Alpha((opacity.clamp(0.0, 1.0) * 100_000.0).round() as i32)
}

/// The first and the last color of a gradient. A color can be darker than its
/// value says.
fn ends(gradient: &El) -> (Rgba, Rgba) {
    let end = |side: &str| {
        let own = gradient.attr(&format!("draw:{side}-color")).and_then(color);
        let Rgba { r, g, b, .. } = own.unwrap_or(Rgba::BLACK);
        let light = gradient.attr(&format!("draw:{side}-intensity"));
        let light = light.and_then(percent).unwrap_or(1.0).clamp(0.0, 1.0);
        let part = |value: u8| (f64::from(value) * light).round() as u8;
        Rgba::rgb(part(r), part(g), part(b))
    };
    (end("start"), end("end"))
}

/// Gradients with more than two colors are an extension of LibreOffice.
fn more_stops(gradient: &El) -> Vec<(f64, Rgba)> {
    let stops = gradient.children("loext:gradient-stop").take(MOST_STOPS);
    let stops = stops.filter_map(|stop| {
        let place = stop
            .attr("svg:offset")
            .or_else(|| stop.attr("loext:offset"))?;
        let place = percent(place).or_else(|| number(place))?;
        Some((
            place.clamp(0.0, 1.0),
            color(stop.attr("loext:color-value")?)?,
        ))
    });
    stops.collect()
}

/// How a picture fills an area.
fn tiles<'a>(
    get: &dyn Fn(&str) -> Option<&'a str>,
    picture: Picture,
    width: f64,
    height: f64,
) -> PictureMode {
    let size = |name: &str, own: f64, all: f64| {
        let size = get(name)
            .and_then(|size| length(size).or_else(|| percent(size).map(|part| part.abs() * all)));
        size.filter(|size| *size > 0.0).unwrap_or(own)
    };
    let wide = size("draw:fill-image-width", picture.width, width);
    let high = size("draw:fill-image-height", picture.height, height);
    let point = get("draw:fill-image-ref-point").unwrap_or("center");
    match get("style:repeat") {
        Some("stretch") => PictureMode::default(),
        Some("no-repeat") if width > 0.0 && height > 0.0 => {
            let (left, top) = (width - wide, height - high);
            let (x, y) = place(point);
            let (across, down) = (left / width, top / height);
            PictureMode::Stretch {
                fill_rect: [across * x, down * y, across * (1.0 - x), down * (1.0 - y)],
            }
        }
        _ => {
            let (x, y) = place(point);
            let names = [["tl", "t", "tr"], ["l", "ctr", "r"], ["bl", "b", "br"]];
            let offset =
                |name: &str, tile: f64| get(name).and_then(percent).map_or(0.0, |part| part * tile);
            PictureMode::Tile {
                tx: offset("draw:fill-image-ref-point-x", wide),
                ty: offset("draw:fill-image-ref-point-y", high),
                sx: wide / picture.width.max(1e-6),
                sy: high / picture.height.max(1e-6),
                flip: "none".into(),
                align: names[(y * 2.0) as usize][(x * 2.0) as usize].into(),
            }
        }
    }
}

fn place(point: &str) -> (f64, f64) {
    let x = if point.contains("left") {
        0.0
    } else if point.contains("right") {
        1.0
    } else {
        0.5
    };
    let y = if point.starts_with("top") {
        0.0
    } else if point.starts_with("bottom") {
        1.0
    } else {
        0.5
    };
    (x, y)
}

/// The lengths are parts of the width of the line.
fn dashes(dash: &El, width: f64) -> Dash {
    let long = |name: &str| {
        let text = dash.attr(name)?;
        let part = length(text)
            .map(|long| long / width)
            .or_else(|| percent(text))?;
        Some(part.clamp(0.0, 1e4))
    };
    let count = |name: &str| {
        dash.attr(name)
            .and_then(|count| count.parse::<usize>().ok())
    };
    let gap = long("draw:distance").unwrap_or(1.0).max(0.1);
    let mut pattern = Vec::new();
    for kind in ["draw:dots1", "draw:dots2"] {
        // A dot without a length is as long as the line is wide.
        let dot = long(&format!("{kind}-length")).filter(|long| *long > 0.0);
        let count = count(kind).unwrap_or(0).min(20);
        pattern.extend(std::iter::repeat_n((dot.unwrap_or(1.0), gap), count));
    }
    if pattern.is_empty() {
        return Dash::Preset {
            name: "solid".into(),
        };
    }
    Dash::Custom { pattern }
}

fn end(marker: &El, width: f64, is_centered: bool) -> Option<End> {
    let mut path = svg(marker.attr("svg:d")?);
    let own = bounds(&path)?;
    if own.width() <= 0.0 || width <= 0.0 {
        return None;
    }
    let factor = width / own.width();
    let height = own.height() * factor;
    let top = if is_centered { -height / 2.0 } else { 0.0 };
    let middle = Rect::new(own.x0, own.y0, own.x1, own.y0).center();
    path.apply_affine(
        Affine::translate((0.0, top))
            * Affine::scale(factor)
            * Affine::translate(-middle.to_vec2()),
    );
    Some(End {
        path,
        // A line that goes on below an open arrow would show its flat end.
        covers: if is_centered { 0.0 } else { height * 0.8 },
    })
}

/// The shadow, the glow and the soft edge of an object.
pub fn effects<'a>(get: &dyn Fn(&str) -> Option<&'a str>) -> Option<Effects> {
    let long = |name: &str| get(name).and_then(length);
    let seen = |name: &str| get(name).and_then(percent).unwrap_or(1.0).clamp(0.0, 1.0);
    let mut effects = Effects::default();
    if get("draw:shadow") == Some("visible") {
        let x = long("draw:shadow-offset-x").unwrap_or(0.0);
        let y = long("draw:shadow-offset-y").unwrap_or(0.0);
        let rgb = get("draw:shadow-color").and_then(color);
        effects.outer_shadow = Some(Shadow {
            color: faded(
                rgb.unwrap_or(Rgba::rgb(128, 128, 128)),
                seen("draw:shadow-opacity"),
            ),
            blur: long("loext:shadow-blur").unwrap_or(0.0).clamp(0.0, 1_000.0),
            dist: x.hypot(y),
            dir: y.atan2(x).to_degrees().rem_euclid(360.0),
            inner: false,
            sx: 1.0,
            sy: 1.0,
            kx: 0.0,
            ky: 0.0,
            align: "tl".into(),
            rotate_with_shape: false,
        });
    }
    if let Some(radius) = long("loext:glow-radius").filter(|radius| *radius > 0.0) {
        let rgb = get("loext:glow-color")
            .and_then(color)
            .unwrap_or(Rgba::WHITE);
        let hidden = get("loext:glow-transparency")
            .and_then(percent)
            .unwrap_or(0.0);
        effects.glow = Some(Glow {
            color: faded(rgb, 1.0 - hidden),
            radius: radius.min(1_000.0),
        });
    }
    effects.soft_edge = long("loext:softedge-radius").filter(|radius| *radius > 0.0);
    (!effects.is_empty()).then_some(effects)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_white_where_libreoffice_has_white_ones() {
        let is_white = |rgb: &str| {
            let fill = Fill::solid(ColorRef::rgb(color(rgb).unwrap()));
            is_dark(&fill, |_| None).unwrap()
        };
        for dark in [
            "#9d9d9d", "#ff00ff", "#8080ff", "#00a000", "#ff0000", "#000000",
        ] {
            assert!(is_white(dark), "{dark}");
        }
        for light in [
            "#a0a0a0", "#ff8000", "#00c000", "#ff8080", "#a0a0ff", "#ffffff",
        ] {
            assert!(!is_white(light), "{light}");
        }
        let faint = Fill::solid(faded(Rgba::rgb(0, 0, 96), 0.2));
        assert_eq!(is_dark(&faint, |_| None), Some(false));
        assert_eq!(is_dark(&Fill::None, |_| None), None);
    }

    #[test]
    fn a_color_and_its_transparency_can_go_in_opposite_directions() {
        let opacities = |angle: &str| {
            let text = format!(
                r##"<s><office:styles>
                <draw:gradient draw:name="g" draw:start-color="#ff0000" draw:end-color="#00ff00"
                    draw:angle="270deg"/>
                <draw:opacity draw:name="o" draw:start="0%" draw:end="100%" draw:angle="{angle}"/>
                </office:styles></s>"##
            );
            let root = crate::xml::parse(text.as_bytes()).unwrap();
            let styles = Styles::new(Some(&root), None);
            let paint = Paint {
                styles: &styles,
                has_tenths: true,
            };
            let get = |name: &str| match name {
                "draw:fill" => Some("gradient"),
                "draw:fill-gradient-name" => Some("g"),
                "draw:opacity-name" => Some("o"),
                _ => None,
            };
            let Some(Fill::Gradient(gradient)) = paint.fill(&get, &mut |_| None, (1.0, 1.0)) else {
                panic!("no gradient");
            };
            let stops = gradient.stops.iter();
            stops
                .map(|stop| stop.color.mods.first().cloned())
                .collect::<Vec<_>>()
        };
        let clear = Some(alpha(0.0));
        assert_eq!(opacities("270deg").first(), Some(&clear));
        assert_ne!(opacities("90deg").first(), Some(&clear));
        assert_eq!(opacities("90deg").last(), Some(&clear));
    }
}
