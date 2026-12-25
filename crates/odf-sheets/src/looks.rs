//! How a cell looks: letters, ground, lines, place of the text and form of the number.

use std::collections::HashMap;

use craft_odf::style::{Map, Properties, Styles};
use craft_odf::units;
use deckcraft_model::style::Fill as Ground;
use deckcraft_model::{ColorRef, Rgba};
use gridcraft_core::region::{Region, find};
use gridcraft_model::{
    BorderLine, BorderStyle, Color, Fill, HAlign, NumFmt, ReadingOrder, Style, StyleId, StyleTable,
    Underline, VAlign, VertAlign, Workbook,
};

const LETTERS: &str = "style:text-properties";
const CELL: &str = "style:table-cell-properties";
const PARAGRAPH: &str = "style:paragraph-properties";
/// The style that a cell without another one has.
const USUAL: &str = "Default";
/// The size of a point on a screen, in points of a page.
pub const PIXEL: f64 = 72.0 / 96.0;

/// What a style says about the cells that have it.
#[derive(Clone, Debug)]
pub struct Look {
    pub style: Style,
    /// The content is on the screen, but on no page.
    pub is_not_printed: bool,
    /// A ground or a line is drawn for a cell without a value.
    pub is_visible: bool,
    pub has_lines: bool,
    /// The same number for the same ground and lines.
    pub empty_look: usize,
    /// The style changes with the value of the cell.
    pub maps: Vec<Map>,
}

/// How the value of a cell goes into the workbook.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Form {
    /// A text, as the style has it.
    #[default]
    Text,
    /// A text with several lines.
    Lines,
    /// A number in the form of the style.
    Number,
    /// A number, with its own text in the place of a form.
    Fixed(String),
    /// The text of a number that no form of the workbook gives, and its color.
    Shown(Color),
}

/// What a single cell has on top of its style.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Own {
    pub form: Form,
    /// The style of the letters, if all of them have the same one.
    pub letters: Option<String>,
    /// The size of the letters in tenths of a point, if the lines would not fit.
    pub size: Option<u16>,
}

pub struct Looks {
    pub styles: Styles,
    known: HashMap<String, Look>,
    ids: HashMap<(String, Own), StyleId>,
    empty_looks: HashMap<String, usize>,
}

impl Looks {
    pub fn new(styles: Styles) -> Self {
        Self {
            styles,
            known: HashMap::new(),
            ids: HashMap::new(),
            empty_looks: HashMap::new(),
        }
    }

    pub fn look(&mut self, name: &str) -> &Look {
        if !self.known.contains_key(name) {
            let mut look = self.read(name);
            let empty = format!("{:?} {:?}", look.style.fill, look.style.borders);
            let number = self.empty_looks.len();
            look.empty_look = *self.empty_looks.entry(empty).or_insert(number);
            self.known.insert(name.to_owned(), look);
        }
        &self.known[name]
    }

    /// The look of one cell, without a place in the workbook.
    pub fn style(&mut self, name: &str, own: &Own) -> Style {
        let mut style = self.look(name).style.clone();
        if let Some(letters) = &own.letters {
            let letters = self.own(letters);
            self.letters(&letters, &mut style);
        }
        if let Some(size) = own.size {
            style.font.size = f32::from(size) / 10.0;
        }
        match &own.form {
            Form::Text => return style,
            Form::Lines => {
                style.align.wrap = true;
                return style;
            }
            Form::Number => {}
            Form::Fixed(text) => {
                let text = text.replace('"', "\"\\\"\"");
                // Without a part for them, a number below zero gets a sign.
                style.num_fmt = NumFmt::new(&format!("\"{text}\";\"{text}\";\"{text}\""));
            }
            Form::Shown(color) => {
                if style.align.h == HAlign::General {
                    style.align.h = HAlign::Right;
                }
                if *color != Color::Auto {
                    style.font.color = *color;
                }
                style.num_fmt = NumFmt::default();
            }
        }
        // A number is never cut into two lines, and its letters are smaller before
        // a part of it is lost.
        style.align.wrap = false;
        style.align.shrink = true;
        style
    }

    pub fn id(&mut self, name: &str, own: Own, table: &mut StyleTable) -> StyleId {
        let key = (name.to_owned(), own);
        if let Some(id) = self.ids.get(&key) {
            return *id;
        }
        let id = table.intern(self.style(name, &key.1));
        // Each number with a text of its own would stay here.
        if !matches!(key.1.form, Form::Fixed(_)) {
            self.ids.insert(key, id);
        }
        id
    }

    /// The properties of a style for letters, without the usual ones of the file.
    fn own(&self, name: &str) -> Vec<Properties> {
        let mut chain = self.styles.chain("text", name);
        chain.reverse();
        chain.iter().map(|style| style.properties.clone()).collect()
    }

    fn read(&self, name: &str) -> Look {
        const FAMILY: &str = "table-cell";
        let name = match self.styles.style(FAMILY, name) {
            Some(_) => name,
            None => USUAL,
        };
        let all = self.styles.resolve(FAMILY, Some(name));
        let mut style = Style::default();
        style.font.name = "Liberation Sans".into();
        style.font.size = 10.0;
        style.font.minor = false;
        self.letters(std::slice::from_ref(&all), &mut style);
        let get = |name: &str| all.get(CELL, name);
        let color = get("fo:background-color").and_then(units::rgb);
        if let Some(color) = color {
            style.fill = Fill::solid(Color::Rgb(color));
            // LibreOffice makes letters without a color white on dark ground.
            if style.font.color == Color::Auto && is_dark(color) {
                style.font.color = Color::Rgb(0xff_ffff);
            }
        }
        let side = |side: &str| {
            let own = get(&format!("fo:border-{side}"));
            own.or_else(|| get("fo:border"))
                .map(line)
                .unwrap_or_default()
        };
        let borders = &mut style.borders;
        [borders.left, borders.right, borders.top, borders.bottom] =
            ["left", "right", "top", "bottom"].map(side);
        [borders.diag_down, borders.diag_up] = ["style:diagonal-tl-br", "style:diagonal-bl-tr"]
            .map(|name| get(name).map(line).unwrap_or_default());
        let lines = [
            borders.left,
            borders.right,
            borders.top,
            borders.bottom,
            borders.diag_down,
            borders.diag_up,
        ];
        let has_lines = lines.iter().any(|line| !line.is_none());
        let align = &mut style.align;
        let paragraph = |name: &str| all.get(PARAGRAPH, name);
        let is_fixed = get("style:text-align-source") != Some("value-type");
        align.h = match paragraph("fo:text-align").filter(|_| is_fixed) {
            _ if get("style:repeat-content") == Some("true") => HAlign::Fill,
            Some("start" | "left") => HAlign::Left,
            Some("end" | "right") => HAlign::Right,
            Some("center") => HAlign::Center,
            Some("justify") => HAlign::Justify,
            _ => HAlign::General,
        };
        align.v = match get("style:vertical-align") {
            Some("top") => VAlign::Top,
            Some("middle") => VAlign::Center,
            _ => VAlign::Bottom,
        };
        align.wrap = get("fo:wrap-option") == Some("wrap") || align.h == HAlign::Justify;
        align.shrink = get("style:shrink-to-fit") == Some("true");
        let indent = paragraph("fo:margin-left").and_then(units::length_pt);
        if let Some(indent) = indent.filter(|_| align.h != HAlign::Center) {
            align.indent = (indent / PIXEL / 9.0).round().clamp(0.0, 100.0) as u8;
        }
        align.rotation = match get("style:rotation-angle").and_then(units::angle_deg) {
            _ if get("style:direction") == Some("ttb") => 255,
            Some(angle) => {
                let angle = angle.rem_euclid(360.0);
                let angle = if angle > 180.0 { angle - 360.0 } else { angle };
                // Nobody draws letters that stand on their heads.
                let angle = if angle == 180.0 { 0.0 } else { angle };
                angle.round().clamp(-90.0, 90.0) as i16
            }
            None => 0,
        };
        align.reading_order = match paragraph("style:writing-mode") {
            Some("rl-tb" | "rl") => Some(ReadingOrder::RightToLeft),
            Some("lr-tb" | "lr") => Some(ReadingOrder::LeftToRight),
            _ => None,
        };
        let chain = self.styles.chain(FAMILY, name);
        let form = chain.iter().find_map(|style| style.data_style.as_deref());
        let form = form.or_else(|| self.styles.default_style(FAMILY)?.data_style.as_deref());
        if let Some(code) = form.and_then(|form| self.styles.data_styles().format_code(form)) {
            style.num_fmt = NumFmt::new(&code);
        }
        let maps = chain.iter().find(|style| !style.maps.is_empty());
        let maps = maps.map(|style| style.maps.clone()).unwrap_or_default();
        Look {
            maps,
            style,
            is_not_printed: get("style:print-content") == Some("false"),
            is_visible: color.is_some() || has_lines,
            has_lines,
            empty_look: 0,
        }
    }

    fn letters(&self, layers: &[Properties], style: &mut Style) {
        let get = |name: &str| layers.iter().rev().find_map(|it| it.get(LETTERS, name));
        let font = &mut style.font;
        let named = get("style:font-name").and_then(|name| self.styles.font(name));
        let family = named.map(|face| face.family.as_str());
        if let Some(name) = family.or_else(|| get("fo:font-family")) {
            name.trim_matches(['\'', '"']).clone_into(&mut font.name);
        }
        if let Some(size) = get("fo:font-size") {
            let part = units::percent(size).map(|part| part * f64::from(font.size));
            if let Some(size) = units::length_pt(size).or(part) {
                font.size = size.clamp(1.0, 409.0) as f32;
            }
        }
        if let Some(weight) = get("fo:font-weight") {
            font.bold = weight == "bold" || weight.parse().is_ok_and(|weight: u32| weight >= 600);
        }
        if let Some(slant) = get("fo:font-style") {
            font.italic = matches!(slant, "italic" | "oblique");
        }
        if let Some(line) = get("style:text-underline-style") {
            let is_double = get("style:text-underline-type") == Some("double");
            font.underline = match line {
                "none" => Underline::None,
                _ if is_double => Underline::Double,
                _ => Underline::Single,
            };
        }
        let through = [
            "style:text-line-through-style",
            "style:text-line-through-type",
        ];
        if let Some(line) = through.iter().find_map(|name| get(name)) {
            font.strike = line != "none";
        }
        if let Some(place) = get("style:text-position") {
            let place = place.split(' ').next().unwrap_or_default();
            font.vert = match place {
                "super" => VertAlign::Superscript,
                "sub" => VertAlign::Subscript,
                _ => match units::percent(place) {
                    Some(part) if part > 0.0 => VertAlign::Superscript,
                    Some(part) if part < 0.0 => VertAlign::Subscript,
                    _ => VertAlign::Baseline,
                },
            };
        }
        if get("style:use-window-font-color") == Some("true") {
            font.color = Color::Auto;
        } else if let Some(color) = get("fo:color").and_then(units::rgb) {
            font.color = Color::Rgb(color);
        }
    }

    /// The signs of the language that the numbers and dates of the file have.
    pub fn region(&self) -> Option<&'static Region> {
        let all = self.styles.resolve("table-cell", Some(USUAL));
        let language = all.get(LETTERS, "fo:language")?;
        let country = all.get(LETTERS, "fo:country")?;
        find(&format!("{language}-{country}"))
    }

    /// The look of a rule. It has only what the rule changes.
    pub fn change(&self, name: &str) -> Style {
        let mut chain = self.styles.chain("table-cell", name);
        chain.retain(|style| style.name != USUAL);
        chain.reverse();
        let layers: Vec<_> = chain.iter().map(|it| it.properties.clone()).collect();
        let mut style = Style::default();
        self.letters(&layers, &mut style);
        let get = |name: &str| layers.iter().rev().find_map(|it| it.get(CELL, name));
        if let Some(color) = get("fo:background-color").and_then(units::rgb) {
            style.fill = Fill::solid(Color::Rgb(color));
            if style.font.color == Color::Auto && is_dark(color) {
                style.font.color = Color::Rgb(0xff_ffff);
            }
        }
        let side = |side: &str| {
            let own = get(&format!("fo:border-{side}"));
            own.or_else(|| get("fo:border"))
                .map(line)
                .unwrap_or_default()
        };
        let borders = &mut style.borders;
        [borders.left, borders.right, borders.top, borders.bottom] =
            ["left", "right", "top", "bottom"].map(side);
        style
    }
}

/// The usual look of the file, for the cells that nobody has changed.
pub fn usual(looks: &mut Looks, workbook: &mut Workbook) {
    let style = looks.look(USUAL).style.clone();
    workbook.styles = StyleTable::with_default(style);
}

fn is_dark(color: u32) -> bool {
    let [_, red, green, blue] = color.to_be_bytes();
    let color = ColorRef::rgb(Rgba::rgb(red, green, blue));
    depaper_odf_pages::is_dark(&Ground::Solid { color }, |_| None) == Some(true)
}

fn line(text: &str) -> BorderLine {
    let line = units::border(text);
    if line.is_none() {
        return BorderLine::default();
    }
    let width = line.width.unwrap_or(0.75);
    let is_thin = width < 1.2;
    let style = match line.style.as_str() {
        "dotted" => BorderStyle::Dotted,
        "dashed" | "fine-dashed" if is_thin => BorderStyle::Dashed,
        "dashed" | "fine-dashed" => BorderStyle::MediumDashed,
        "dash-dot" if is_thin => BorderStyle::DashDot,
        "dash-dot" => BorderStyle::MediumDashDot,
        "dash-dot-dot" if is_thin => BorderStyle::DashDotDot,
        "dash-dot-dot" => BorderStyle::MediumDashDotDot,
        style if style.starts_with("double") => BorderStyle::Double,
        _ if is_thin => BorderStyle::Thin,
        _ if width < 2.2 => BorderStyle::Medium,
        _ => BorderStyle::Thick,
    };
    BorderLine {
        style,
        color: Color::Rgb(line.color.unwrap_or(0)),
    }
}
