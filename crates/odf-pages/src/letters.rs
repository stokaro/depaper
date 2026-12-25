//! How letters look.

use craft_xml::El;
use deckcraft_model::style::{Fill, Line};
use deckcraft_model::text::{Caps, Strike};
use deckcraft_model::{ColorRef, Rgba, RunProps};

use crate::paint::is_dark;
use crate::styles::Styles;
use crate::values::{color, faded, length, percent};

/// OpenDocument has these three for each group of scripts.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shape {
    size: f64,
    is_bold: bool,
    is_italic: bool,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            size: 18.0,
            is_bold: false,
            is_italic: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Script {
    Western,
    Asian,
    Complex,
}

const SCRIPTS: [(Script, &str); 3] = [
    (Script::Western, ""),
    (Script::Asian, "-asian"),
    (Script::Complex, "-complex"),
];

/// The look of letters, after some styles on top of each other.
#[derive(Clone)]
pub struct Letters {
    shapes: [Shape; 3],
    /// Everything that is the same for all scripts.
    props: RunProps,
    /// Nothing if the ground decides about it.
    color: Option<Rgba>,
    opacity: f64,
    /// The color of letters that have none: black, or white on a dark ground.
    usual: Rgba,
}

impl Default for Letters {
    fn default() -> Self {
        Self {
            shapes: [Shape::default(); 3],
            props: RunProps {
                underline: Some("none".into()),
                strike: Some(Strike::None),
                caps: Some(Caps::None),
                ..RunProps::default()
            },
            color: None,
            opacity: 1.0,
            usual: Rgba::BLACK,
        }
    }
}

impl Letters {
    pub fn on(is_dark: bool) -> Self {
        let usual = if is_dark { Rgba::WHITE } else { Rgba::BLACK };
        Self {
            usual,
            ..Self::default()
        }
    }

    pub fn apply_all<'a>(&mut self, groups: impl Iterator<Item = &'a El>, styles: &Styles<'_>) {
        for group in groups {
            self.apply(group, styles);
        }
    }

    /// Puts a `style:text-properties` on top.
    pub fn apply(&mut self, group: &El, styles: &Styles<'_>) {
        for ((_, ending), shape) in SCRIPTS.iter().zip(&mut self.shapes) {
            let own = |name: &str| group.attr(&format!("{name}{ending}"));
            let of = |start: &str| own(&format!("{start}:font-size"));
            let size = of(if ending.is_empty() { "fo" } else { "style" });
            if let Some(size) =
                size.and_then(|size| length(size).or_else(|| Some(shape.size * percent(size)?)))
            {
                shape.size = size.clamp(1.0, 4_000.0);
            }
            let start = if ending.is_empty() { "fo" } else { "style" };
            if let Some(weight) = own(&format!("{start}:font-weight")) {
                let number: Option<u32> = weight.parse().ok();
                shape.is_bold = number.map_or(weight == "bold", |weight| weight >= 600);
            }
            if let Some(slope) = own(&format!("{start}:font-style")) {
                shape.is_italic = slope != "normal";
            }
        }
        self.fonts(group, styles);
        self.lines(group);
        self.colors(group);
        if let Some(position) = group.attr("style:text-position") {
            let height = position.split_whitespace().next().unwrap_or_default();
            self.props.baseline = match height {
                "super" => Some(0.33),
                "sub" => Some(-0.33),
                height => percent(height).map(|height| height.clamp(-1.0, 1.0)),
            };
        }
        if let Some(space) = group.attr("fo:letter-spacing") {
            self.props.spacing = Some(length(space).unwrap_or(0.0).clamp(-100.0, 1_000.0));
        }
        let small = group.attr("fo:font-variant");
        if let Some(small) = small {
            self.props.caps = Some(if small == "small-caps" {
                Caps::Small
            } else {
                Caps::None
            });
        }
        if let Some(case) = group.attr("fo:text-transform") {
            self.props.caps = Some(if case == "uppercase" {
                Caps::All
            } else {
                Caps::None
            });
        }
        if let Some(language) = group.attr("fo:language").filter(|it| *it != "none") {
            let country = group.attr("fo:country").filter(|it| *it != "none");
            let country = country.map(|country| format!("-{country}"));
            self.props.lang = Some(format!("{language}{}", country.unwrap_or_default()));
        }
    }

    fn fonts(&mut self, group: &El, styles: &Styles<'_>) {
        for (script, ending) in SCRIPTS {
            let start = if ending.is_empty() { "fo" } else { "style" };
            let named = group.attr(&format!("style:font-name{ending}"));
            let named = named.map(|name| styles.font(name).unwrap_or(name));
            let direct = group.attr(&format!("{start}:font-family{ending}"));
            let Some(family) = named.or(direct).and_then(first_family) else {
                continue;
            };
            let place = match script {
                Script::Western => &mut self.props.font,
                Script::Asian => &mut self.props.font_ea,
                Script::Complex => &mut self.props.font_cs,
            };
            *place = Some(family);
        }
    }

    fn lines(&mut self, group: &El) {
        if let Some(style) = group.attr("style:text-underline-style") {
            let is_double = group.attr("style:text-underline-type") == Some("double");
            let is_bold = matches!(
                group.attr("style:text-underline-width"),
                Some("bold" | "thick")
            );
            let name = match (style, is_bold) {
                ("none", _) => "none",
                ("wave", _) if is_double => "wavyDbl",
                (_, _) if is_double => "dbl",
                ("dotted", false) => "dotted",
                ("dotted", true) => "dottedHeavy",
                ("dash", false) => "dash",
                ("dash", true) => "dashHeavy",
                ("long-dash", false) => "dashLong",
                ("long-dash", true) => "dashLongHeavy",
                ("dot-dash", false) => "dotDash",
                ("dot-dash", true) => "dotDashHeavy",
                ("dot-dot-dash", false) => "dotDotDash",
                ("dot-dot-dash", true) => "dotDotDashHeavy",
                ("wave", false) => "wavy",
                ("wave", true) => "wavyHeavy",
                (_, false) => "sng",
                (_, true) => "heavy",
            };
            self.props.underline = Some(name.into());
        }
        if let Some(line) = group.attr("style:text-underline-color") {
            self.props.underline_color = color(line).map(ColorRef::rgb);
        }
        let style = group.attr("style:text-line-through-style");
        let kind = group.attr("style:text-line-through-type");
        if style.is_some() || kind.is_some() {
            self.props.strike = Some(match (style, kind) {
                (Some("none"), _) | (None, Some("none")) => Strike::None,
                (_, Some("double")) => Strike::Double,
                _ => Strike::Single,
            });
        }
    }

    fn colors(&mut self, group: &El) {
        if let Some(ground) = group.attr("fo:background-color") {
            self.props.highlight = color(ground).map(ColorRef::rgb);
        }
        let own = group.attr("fo:color").and_then(color);
        let opacity = group.attr("loext:opacity").and_then(percent);
        if let Some(color) = own {
            self.color = Some(color);
        }
        if own.is_none() && group.attr("style:use-window-font-color") == Some("true") {
            // LibreOffice writes an opacity of 0% next to it, and means nothing
            // by that.
            (self.color, self.opacity) = (None, 1.0);
        } else if let Some(opacity) = opacity {
            self.opacity = opacity.clamp(0.0, 1.0);
        }
        if let Some(outline) = group.attr("style:text-outline") {
            self.props.outline =
                (outline == "true").then(|| Line::solid(ColorRef::rgb(self.color()), 0.5));
        }
    }

    /// A text can have a ground of its own.
    fn color(&self) -> Rgba {
        let ground = self.props.highlight.clone().map(Fill::solid);
        let is_dark = ground.and_then(|ground| is_dark(&ground, |_| None));
        let usual = match is_dark {
            Some(true) => Rgba::WHITE,
            Some(false) => Rgba::BLACK,
            None => self.usual,
        };
        self.color.unwrap_or(usual)
    }

    /// The size of the letters that most texts have.
    pub fn size(&self) -> f64 {
        self.shapes[0].size
    }

    /// The look of this text.
    pub fn props(&self, text: &str) -> RunProps {
        let script = script(text);
        let shape = SCRIPTS.iter().position(|(known, _)| *known == script);
        let shape = self.shapes[shape.unwrap_or_default()];
        let mut props = self.props.clone();
        props.size = Some(shape.size);
        props.bold = Some(shape.is_bold);
        props.italic = Some(shape.is_italic);
        // The white inside of letters that are only an outline.
        let color = if props.outline.is_some() {
            Rgba::WHITE
        } else {
            self.color()
        };
        props.fill = Some(Fill::solid(faded(color, self.opacity)));
        props
    }
}

/// The first of some families, without its quotes.
fn first_family(families: &str) -> Option<String> {
    let first = families.split(',').next().unwrap_or_default();
    let first = first.trim().trim_matches(['\'', '"']).trim();
    (!first.is_empty()).then(|| first.to_owned())
}

/// The script of the first letter that belongs to one.
fn script(text: &str) -> Script {
    let known = text.chars().find_map(|letter| match u32::from(letter) {
        // Hebrew, Arabic and the scripts of India and Southeast Asia.
        0x590..=0x109f | 0x1780..=0x17ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff => {
            Some(Script::Complex)
        }
        0x1100..=0x11ff
        | 0x2e80..=0xd7ff
        | 0xf900..=0xfaff
        | 0xff00..=0xffef
        | 0x20000..=0x3ffff => Some(Script::Asian),
        _ if letter.is_alphabetic() => Some(Script::Western),
        _ => None,
    });
    known.unwrap_or(Script::Western)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;

    fn letters(groups: &[&str]) -> Letters {
        let mut letters = Letters::default();
        for group in groups {
            let group = parse(format!("<x {group}/>").as_bytes()).unwrap();
            letters.apply(&group, &Styles::default());
        }
        letters
    }

    #[test]
    fn a_size_in_percent_is_a_part_of_the_one_below() {
        let letters = letters(&[r#"fo:font-size="20pt""#, r#"fo:font-size="50%""#]);
        assert_eq!(letters.props("a").size, Some(10.0));
    }

    #[test]
    fn each_script_has_its_own_size() {
        let letters = letters(&[
            r#"fo:font-size="20pt" style:font-size-asian="30pt" style:font-size-complex="40pt"
               fo:font-weight="bold" style:font-weight-complex="normal""#,
        ]);
        let look = |text: &str| {
            let props = letters.props(text);
            (props.size.unwrap(), props.bold.unwrap())
        };
        assert_eq!(look("1. word"), (20.0, true));
        assert_eq!(look("1. \u{6f22}"), (30.0, false));
        assert_eq!(look("\u{5d0}"), (40.0, false));
    }

    #[test]
    fn a_later_style_takes_a_line_away() {
        let line = r#"style:text-underline-style="solid" style:text-line-through-style="solid""#;
        let none = r#"style:text-underline-style="none" style:text-line-through-style="none""#;
        let with = letters(&[line]).props("a");
        assert_eq!(with.underline.as_deref(), Some("sng"));
        assert_eq!(with.strike, Some(Strike::Single));
        let without = letters(&[line, none]).props("a");
        assert_eq!(without.underline.as_deref(), Some("none"));
        assert_eq!(without.strike, Some(Strike::None));
    }

    #[test]
    fn the_first_family_of_a_list_counts() {
        let letters = letters(&[r#"fo:font-family="'Liberation Sans', Arial""#]);
        assert_eq!(letters.props("a").font.as_deref(), Some("Liberation Sans"));
    }
}
