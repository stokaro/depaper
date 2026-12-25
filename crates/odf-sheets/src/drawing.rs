//! Pictures, charts and drawings on a sheet.

use std::io::Cursor;
use std::sync::Arc;

use craft_odf::style::{Properties, Styles};
use craft_odf::units;
use craft_xml::El;
use deckcraft_model::chart::{Chart as Drawn, ChartType, Series as Row};
use deckcraft_model::style::{ColorBase, ColorRef, Fill};
use depaper_odf_pages::{Files, base64, chart, local, transform, turned};
use gridcraft_core::CellRef;
use gridcraft_model::{
    Anchor, Chart, ChartKind, Color, Image, LegendPos, Series, Shape, ShapeFormat, ShapeKind,
    ShapeTextAlign, ShapeTextAnchor, Sheet,
};
use gridcraft_pdf::{Font, text_width};
use image::{ImageFormat, RgbaImage};

use crate::Lost;
use crate::looks::PIXEL;
use crate::values::{AsSaved, words};

const GRAPHIC: &str = "style:graphic-properties";
const TEXT: &str = "style:text-properties";
const PARAGRAPH: &str = "style:paragraph-properties";
/// Groups can stand in groups.
const DEEPEST: usize = 30;
/// Drawings on all sheets.
const MOST_DRAWINGS: usize = 20_000;

pub struct Drawer<'a> {
    pub files: &'a mut dyn Files,
    pub styles: &'a Styles,
    pub lost: &'a mut Lost,
    /// Texts that stand on no page.
    pub texts: &'a mut Vec<String>,
}

/// A place in points, from the cell or from the sheet that the drawing belongs to.
#[derive(Clone, Copy)]
struct Place {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    /// The turn to the right, in degrees.
    turn: f64,
}

/// The style of a drawing and the one of its text.
struct Look {
    layers: Vec<Properties>,
}

impl Look {
    fn get(&self, group: &str, name: &str) -> Option<&str> {
        let mut layers = self.layers.iter().rev();
        layers.find_map(|layer| layer.get(group, name))
    }

    fn color(&self, name: &str) -> Option<Color> {
        self.get(GRAPHIC, name).and_then(units::rgb).map(Color::Rgb)
    }
}

impl Drawer<'_> {
    /// Draws an element of a sheet or of one of its cells.
    pub fn draw(&mut self, element: &El, cell: Option<CellRef>, sheet: &mut Sheet) {
        self.any(element, cell, sheet, 0);
    }

    fn any(&mut self, element: &El, cell: Option<CellRef>, sheet: &mut Sheet, depth: usize) {
        let drawn = sheet.shapes.len() + sheet.images.len() + sheet.charts.len();
        if depth > DEEPEST || drawn >= MOST_DRAWINGS {
            self.lost.shapes += 1;
            self.keep(element);
            return;
        }
        match element.name.as_str() {
            "draw:g" | "draw:a" => {
                for child in element.elements() {
                    self.any(child, cell, sheet, depth + 1);
                }
            }
            "draw:frame" => self.frame(element, cell, sheet),
            "draw:line" | "draw:connector" | "draw:measure" => self.line(element, cell, sheet),
            "draw:rect"
            | "draw:ellipse"
            | "draw:circle"
            | "draw:custom-shape"
            | "draw:polygon"
            | "draw:polyline"
            | "draw:path"
            | "draw:regular-polygon"
            | "draw:caption" => {
                self.shape(element, cell, sheet);
            }
            "draw:control" => self.lost.has_controls = true,
            name if name.starts_with("dr3d:") => self.lost.objects += 1,
            _ => {}
        }
    }

    /// The text of an element that is on no page.
    fn keep(&mut self, element: &El) {
        let lines = element.descendants();
        let lines = lines.filter(|it| matches!(it.name.as_str(), "text:p" | "text:h"));
        let lines = lines
            .map(El::deep_text)
            .filter(|line| !line.trim().is_empty());
        self.texts.extend(lines);
    }

    fn frame(&mut self, frame: &El, cell: Option<CellRef>, sheet: &mut Sheet) {
        let Some(place) = place(frame) else { return };
        let has = |name: &str| frame.child(name).is_some();
        if has("draw:text-box") {
            self.shape(frame, cell, sheet);
            return;
        }
        if let Some(object) = frame.child("draw:object")
            && self.object(object, place, cell, sheet)
        {
            return;
        }
        let is_object = [
            "draw:object",
            "draw:object-ole",
            "draw:plugin",
            "draw:applet",
        ]
        .iter()
        .any(|name| has(name));
        // A program can write the same picture in several formats.
        let mut images = frame.children("draw:image");
        let picture = images.find_map(|image| Some((image, self.picture(image)?)));
        let Some((image, bytes)) = picture else {
            if is_object {
                self.lost.objects += 1;
            } else if let Some(image) = frame.child("draw:image") {
                self.lose(image);
            }
            self.keep(frame);
            return;
        };
        for image in frame.children("draw:image") {
            self.keep(image);
        }
        let look = self.look(frame);
        let clip = look.get(GRAPHIC, "fo:clip").map(str::to_owned);
        let Some((mime, data)) = drawable(bytes, clip.as_deref(), place.turn) else {
            self.lose(image);
            return;
        };
        sheet.images.push(Image {
            id: sheet.images.len() as u32 + 1,
            anchor: anchor(place, cell, sheet),
            data: Arc::new(data),
            mime: mime.to_owned(),
            alt: String::new(),
        });
    }

    fn picture(&mut self, image: &El) -> Option<Vec<u8>> {
        if let Some(bytes) = image.child("office:binary-data") {
            return Some(base64(&bytes.deep_text()));
        }
        let name = local(image.attr("xlink:href")?)?;
        self.files.read(name)
    }

    fn lose(&mut self, image: &El) {
        let name = image.attr("xlink:href").unwrap_or_default();
        // LibreOffice writes a frame for a picture that is not there yet.
        if name.is_empty() && image.child("office:binary-data").is_none() {
            return;
        }
        let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
        self.lost.pictures.push(name.to_owned());
    }

    /// A chart, or the words of another document. True if it is drawn.
    fn object(
        &mut self,
        object: &El,
        place: Place,
        cell: Option<CellRef>,
        sheet: &mut Sheet,
    ) -> bool {
        let mut part = |part: &str| {
            let name = object.attr("xlink:href").and_then(local)?;
            let name = name.trim_end_matches('/');
            let part = self.files.read(&format!("{name}/{part}"))?;
            crate::tree(&part)
        };
        let (content, common) = (part("content.xml"), part("styles.xml"));
        // The element can also have the document inside of it.
        let content = content.or_else(|| object.elements().next().cloned());
        let Some(content) = content else { return false };
        let is_chart = content
            .child("office:body")
            .is_some_and(|body| body.child("office:chart").is_some());
        let drawn = chart(&content, common.as_ref(), false);
        let Some(drawn) = drawn.filter(|_| is_chart) else {
            self.keep(&content);
            return false;
        };
        let is_simpler = !drawn.others.is_empty() || drawn.is_simpler || drawn.is_cut;
        let Some(own) = grid_chart(&drawn.chart, anchor(place, cell, sheet), sheet) else {
            self.keep(&content);
            return false;
        };
        self.lost.charts += u64::from(is_simpler);
        self.texts.extend(drawn.others);
        sheet.charts.push(own);
        true
    }

    fn look(&self, element: &El) -> Look {
        let mut layers = Vec::new();
        for (family, name) in [
            ("graphic", "draw:style-name"),
            ("paragraph", "draw:text-style-name"),
        ] {
            if let Some(name) = element.attr(name) {
                layers.push(self.styles.resolve(family, Some(name)));
            } else if family == "graphic" {
                layers.push(self.styles.resolve(family, None));
            }
        }
        let inner = element.child("draw:text-box").unwrap_or(element);
        if let Some(line) = inner.child("text:p") {
            let own = |family: &str, name: Option<&str>| {
                let mut chain = self.styles.chain(family, name.unwrap_or_default());
                chain.reverse();
                chain.into_iter().map(|it| it.properties.clone()).collect()
            };
            let paragraph: Vec<_> = own("paragraph", line.attr("text:style-name"));
            layers.extend(paragraph);
            let first = line.elements().find(|it| it.name == "text:span");
            let span: Vec<_> = own("text", first.and_then(|it| it.attr("text:style-name")));
            layers.extend(span);
        }
        Look { layers }
    }

    /// A line stands as a flat one that is turned. So it can go in all directions.
    fn line(&mut self, element: &El, cell: Option<CellRef>, sheet: &mut Sheet) {
        let point = |name: &str| element.attr(name).and_then(units::length_pt);
        let ends = ["svg:x1", "svg:y1", "svg:x2", "svg:y2"].map(point);
        let [Some(x1), Some(y1), Some(x2), Some(y2)] = ends else {
            self.keep(element);
            return;
        };
        let look = self.look(element);
        // A connection can go around other drawings, but here it is straight.
        let is_straight = element.name != "draw:connector"
            || matches!(element.attr("draw:type"), Some("line" | "lines"));
        self.lost.shapes += u64::from(!is_straight || element.name == "draw:measure");
        let (across, down) = (x2 - x1, y2 - y1);
        let length = across.hypot(down);
        if length > 0.0 && length.is_finite() {
            let place = Place {
                x: (x1 + x2 - length) / 2.0,
                y: (y1 + y2) / 2.0,
                width: length,
                height: 0.0,
                turn: down.atan2(across).to_degrees(),
            };
            let has = |name: &str| look.get(GRAPHIC, name).is_some_and(|it| !it.is_empty());
            let (start, end) = (has("draw:marker-start"), has("draw:marker-end"));
            let turn = if start && !end { 180.0 } else { 0.0 };
            self.push(
                sheet,
                cell,
                Place {
                    turn: place.turn + turn,
                    ..place
                },
                if start || end {
                    ShapeKind::Arrow
                } else {
                    ShapeKind::Line
                },
                &look,
                String::new(),
            );
        }
        let text = words(element, &AsSaved).text;
        if !text.trim().is_empty() {
            let place = Place {
                x: x1.min(x2),
                y: y1.min(y2),
                width: across.abs().max(50.0),
                height: down.abs(),
                turn: 0.0,
            };
            self.bare(sheet, cell, place, &look, text);
        }
    }

    fn shape(&mut self, element: &El, cell: Option<CellRef>, sheet: &mut Sheet) {
        let inner = element.child("draw:text-box").unwrap_or(element);
        let text = words(inner, &AsSaved).text;
        let Some(place) = place(element) else {
            self.keep(inner);
            return;
        };
        let look = self.look(element);
        // Drawings in a text box have no place of their own on the sheet.
        for child in inner.elements().flat_map(El::elements) {
            if child.name == "draw:frame" {
                self.frame(child, cell, sheet);
            }
        }
        let form = element.child("draw:enhanced-geometry");
        let form = form.and_then(|form| form.attr("draw:type"));
        let kind = match element.name.as_str() {
            "draw:frame" => Some(ShapeKind::TextBox),
            "draw:rect" if element.attr("draw:corner-radius").is_some() => {
                Some(ShapeKind::RoundedRectangle)
            }
            "draw:rect" | "draw:caption" => Some(ShapeKind::Rectangle),
            "draw:ellipse" | "draw:circle" => {
                let is_whole = matches!(element.attr("draw:kind"), None | Some("full"));
                is_whole.then_some(ShapeKind::Ellipse)
            }
            "draw:custom-shape" => match form.unwrap_or_default() {
                "rectangle" | "ooxml-rect" | "flowchart-process" | "mso-spt1" | "mso-spt202" => {
                    Some(ShapeKind::Rectangle)
                }
                "round-rectangle" | "ooxml-roundRect" | "mso-spt2" => {
                    Some(ShapeKind::RoundedRectangle)
                }
                "ellipse" | "circle" | "ooxml-ellipse" | "flowchart-connector" | "mso-spt3" => {
                    Some(ShapeKind::Ellipse)
                }
                "isosceles-triangle" | "ooxml-triangle" | "mso-spt5" => Some(ShapeKind::Triangle),
                _ => None,
            },
            _ => None,
        };
        match kind {
            Some(kind) => self.push(sheet, cell, place, kind, &look, text),
            None => {
                self.lost.shapes += 1;
                if !text.trim().is_empty() {
                    self.bare(sheet, cell, place, &look, text);
                }
            }
        }
    }

    /// Only the text of a drawing.
    fn bare(
        &mut self,
        sheet: &mut Sheet,
        cell: Option<CellRef>,
        place: Place,
        look: &Look,
        text: String,
    ) {
        self.push(sheet, cell, place, ShapeKind::TextBox, look, text);
        if let Some(shape) = sheet.shapes.last_mut() {
            shape.format.no_fill = true;
            shape.format.no_line = true;
            shape.fill = Color::Auto;
            shape.format.text_color = readable(shape.format.text_color, None);
        }
    }

    fn push(
        &mut self,
        sheet: &mut Sheet,
        cell: Option<CellRef>,
        place: Place,
        kind: ShapeKind,
        look: &Look,
        text: String,
    ) {
        let get = |name: &str| look.get(GRAPHIC, name);
        let is_box = kind == ShapeKind::TextBox;
        let fill = match get("draw:fill") {
            Some("solid") => look.color("draw:fill-color"),
            None if !is_box => look.color("draw:fill-color"),
            // Of a gradient, a hatch and a picture only the color is there.
            Some("gradient" | "hatch" | "bitmap") => {
                self.lost.shapes += 1;
                look.color("draw:fill-color")
            }
            _ => None,
        };
        let has_line = match get("draw:stroke") {
            Some(stroke) => stroke != "none",
            None => !is_box,
        };
        let line = look.color("svg:stroke-color");
        let letters = |name: &str| look.get(TEXT, name);
        let size = letters("fo:font-size").and_then(units::length_pt);
        let size = size.unwrap_or(10.0).clamp(1.0, 400.0);
        let name = letters("style:font-name").and_then(|name| self.styles.font(name));
        let name = name.map(|face| face.family.trim_matches(['\'', '"']).to_owned());
        let color = letters("fo:color").and_then(units::rgb);
        let format = ShapeFormat {
            no_fill: fill.is_none(),
            no_line: !has_line,
            line_width_pt: get("svg:stroke-width").and_then(units::length_pt),
            font_size: Some(size as f32),
            bold: letters("fo:font-weight") == Some("bold"),
            italic: letters("fo:font-style") == Some("italic"),
            font: name,
            text_color: readable(color.map(Color::Rgb), fill),
            align: Some(match look.get(PARAGRAPH, "fo:text-align") {
                Some("center") => ShapeTextAlign::Center,
                Some("end" | "right") => ShapeTextAlign::Right,
                _ => ShapeTextAlign::Left,
            }),
            anchor: Some(match get("draw:textarea-vertical-align") {
                Some("middle") => ShapeTextAnchor::Middle,
                Some("bottom") => ShapeTextAnchor::Bottom,
                _ => ShapeTextAnchor::Top,
            }),
            ..ShapeFormat::default()
        };
        let mut place = place;
        if is_box && !text.contains('\n') && place.turn == 0.0 {
            // The letters here can be a little wider. One line stays one line.
            let family = Font::family_for(format.font.as_deref().unwrap_or_default());
            let font = Font::styled(family, format.bold, format.italic);
            let needed = f64::from(text_width(font, size as f32, &text)) + 4.0 * PIXEL;
            if needed > place.width && needed < place.width * 1.1 {
                place.width = needed;
            }
        }
        sheet.shapes.push(Shape {
            id: sheet.shapes.len() as u32 + 1,
            kind,
            anchor: anchor(place, cell, sheet),
            fill: fill.unwrap_or(Color::Auto),
            line: line.unwrap_or(Color::Rgb(0)),
            text: text.trim_end().to_owned(),
            format,
            rotation: place.turn.rem_euclid(360.0) as f32,
            math: Default::default(),
        });
    }
}

/// White letters need a ground.
fn readable(color: Option<Color>, ground: Option<Color>) -> Option<Color> {
    let is_light = |color: &Color| match color {
        Color::Rgb(color) => {
            let [_, red, green, blue] = color.to_be_bytes().map(u32::from);
            red * 299 + green * 587 + blue * 114 > 230_000
        }
        _ => false,
    };
    match color {
        Some(color) if is_light(&color) && ground.is_none_or(|it| is_light(&it)) => {
            Some(Color::Rgb(0))
        }
        color => color,
    }
}

fn place(element: &El) -> Option<Place> {
    let length = |name: &str| element.attr(name).and_then(units::length_pt);
    let width = length("svg:width").or_else(|| length("fo:min-width"));
    let height = length("svg:height").or_else(|| {
        let inner = element.child("draw:text-box")?;
        inner.attr("fo:min-height").and_then(units::length_pt)
    });
    let (width, height) = (width.unwrap_or(0.0), height.unwrap_or(0.0));
    let (mut x, mut y) = (
        length("svg:x").unwrap_or(0.0),
        length("svg:y").unwrap_or(0.0),
    );
    let mut turn = 0.0;
    if let Some(steps) = element.attr("draw:transform") {
        let (rect, angle) = turned(transform(steps), width.abs(), height.abs())?;
        (x, y, turn) = (x + rect.x0, y + rect.y0, angle);
    } else {
        // A mirrored drawing goes to the left or up.
        (x, y) = (x + width.min(0.0), y + height.min(0.0));
    }
    let place = Place {
        x,
        y,
        width: width.abs(),
        height: height.abs(),
        turn,
    };
    let all = [place.x, place.y, place.width, place.height, place.turn];
    let is_usual = |part: &f64| part.is_finite() && part.abs() < 1e7;
    all.iter().all(is_usual).then_some(place)
}

fn anchor(place: Place, cell: Option<CellRef>, sheet: &Sheet) -> Anchor {
    let (x, y) = (place.x / PIXEL, place.y / PIXEL);
    let (cell, dx, dy) = match cell {
        Some(cell) => (cell, x, y),
        None => {
            let (x, y) = (x.max(0.0), y.max(0.0));
            let cell = CellRef::new(sheet.row_at(y), sheet.col_at(x));
            (
                cell,
                x - sheet.col_left(cell.col),
                y - sheet.row_top(cell.row),
            )
        }
    };
    Anchor {
        cell,
        dx: dx as f32,
        dy: dy as f32,
        width: (place.width / PIXEL) as f32,
        height: (place.height / PIXEL) as f32,
        mode: Default::default(),
    }
}

/// The bytes of a picture that GridCraft can draw, with their type. `clip` has
/// what each side loses.
fn drawable(bytes: Vec<u8>, clip: Option<&str>, turn: f64) -> Option<(&'static str, Vec<u8>)> {
    let is = |start: &[u8]| bytes.starts_with(start);
    let mime = if is(b"\x89PNG") {
        Some("image/png")
    } else if is(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else {
        None
    };
    let quarter = (turn.rem_euclid(360.0) / 90.0).round() as i32 % 4;
    let clip = clip.map(sides).filter(|sides| *sides != [0.0; 4]);
    if let (Some(mime), None, 0) = (mime, &clip, quarter) {
        // GridCraft needs the size only. Broken bytes show nothing.
        deckcraft_render::decode_image(&bytes)?;
        return Some((mime, bytes));
    }
    let picture = deckcraft_render::decode_image(&bytes)?;
    let (width, height) = (picture.width(), picture.height());
    let mut picture = RgbaImage::from_raw(width, height, picture.into_raw())?;
    if let Some([top, right, bottom, left]) = clip {
        let (across, down) = deckcraft_render::image_dpi(&bytes).unwrap_or((96.0, 96.0));
        let part = |length: f64, dots: f64, all: u32| {
            (length / 72.0 * dots).round().clamp(0.0, f64::from(all)) as u32
        };
        let (left, right) = (part(left, across, width), part(right, across, width));
        let (top, bottom) = (part(top, down, height), part(bottom, down, height));
        let width = width.saturating_sub(left + right);
        let height = height.saturating_sub(top + bottom);
        if width == 0 || height == 0 {
            return None;
        }
        picture = image::imageops::crop_imm(&picture, left, top, width, height).to_image();
    }
    picture = match quarter {
        1 => image::imageops::rotate90(&picture),
        2 => image::imageops::rotate180(&picture),
        3 => image::imageops::rotate270(&picture),
        _ => picture,
    };
    let mut png = Cursor::new(Vec::new());
    picture.write_to(&mut png, ImageFormat::Png).ok()?;
    Some(("image/png", png.into_inner()))
}

/// `rect(1cm, 0cm, 0cm, 2cm)`: top, right, bottom, left.
fn sides(clip: &str) -> [f64; 4] {
    let inner = clip.trim().strip_prefix("rect(");
    let inner = inner
        .and_then(|inner| inner.strip_suffix(')'))
        .unwrap_or_default();
    let mut lengths = inner
        .split([',', ' '])
        .filter(|part| !part.is_empty())
        .map(|part| units::length_pt(part).unwrap_or(0.0).max(0.0));
    [(); 4].map(|()| lengths.next().unwrap_or(0.0))
}

fn grid_chart(chart: &Drawn, anchor: Anchor, sheet: &Sheet) -> Option<Chart> {
    let kind = kind(chart.kind)?;
    let text = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
    let list = |parts: Vec<String>| (!parts.is_empty()).then(|| format!("{{{}}}", parts.join(",")));
    let numbers = |values: &[Option<f64>]| {
        let number = |value: &Option<f64>| value.map_or("#N/A".to_owned(), |it| it.to_string());
        list(values.iter().map(number).collect())
    };
    let labels: Vec<_> = chart.categories.iter().map(|label| text(label)).collect();
    let labels = list(labels);
    let is_circle = matches!(chart.kind, ChartType::Pie | ChartType::Doughnut);
    let series = |row: &Row| {
        let x = numbers(&row.x_values);
        let line = row.line.as_ref().and_then(|line| line.fill.as_ref());
        let color = match row.kind.unwrap_or(chart.kind) {
            ChartType::Line
            | ChartType::LineMarkers
            | ChartType::StackedLine
            | ChartType::Scatter
            | ChartType::Radar => line.or(row.fill.as_ref()),
            _ => row.fill.as_ref(),
        };
        Series {
            name: Some(text(&row.name)),
            categories: x.or_else(|| labels.clone()),
            values: numbers(&row.values).unwrap_or_default(),
            bubble_sizes: numbers(&row.sizes),
            color: color.and_then(solid).filter(|_| !is_circle),
            secondary: row.secondary_axis,
            kind: row.kind.and_then(self::kind),
            smooth: row.smooth,
            quartiles: Default::default(),
            trendlines: Vec::new(),
            number_format: row.number_format.clone().or(chart.y_format.clone()),
            innermost_categories: false,
        }
    };
    let title = |title: &Option<String>| title.clone().filter(|title| !title.trim().is_empty());
    Some(Chart {
        id: sheet.charts.len() as u32 + 1,
        kind,
        anchor,
        title: title(&chart.title),
        series: chart.series.iter().map(series).collect(),
        legend: match chart.legend.as_deref() {
            None => LegendPos::None,
            Some("l") => LegendPos::Left,
            Some("t") => LegendPos::Top,
            Some("b") => LegendPos::Bottom,
            Some(_) => LegendPos::Right,
        },
        data_labels: chart.data_labels
            || chart.series.iter().any(|row| row.data_labels == Some(true)),
        data_table: None,
        gridlines: chart.gridlines,
        style: 2,
        hole_size: 50,
        first_slice_angle: 0,
        x_title: title(&chart.axis_titles.0),
        y_title: title(&chart.axis_titles.1),
        source: None,
        by_rows: false,
        pivot: None,
    })
}

fn solid(fill: &Fill) -> Option<Color> {
    match fill {
        Fill::Solid {
            color:
                ColorRef {
                    base: ColorBase::Rgb { rgb },
                    ..
                },
        } => Some(Color::rgb(rgb.r, rgb.g, rgb.b)),
        _ => None,
    }
}

fn kind(kind: ChartType) -> Option<ChartKind> {
    Some(match kind {
        ChartType::Column => ChartKind::ColumnClustered,
        ChartType::StackedColumn => ChartKind::ColumnStacked,
        ChartType::PercentColumn => ChartKind::ColumnStacked100,
        ChartType::Bar => ChartKind::BarClustered,
        ChartType::StackedBar => ChartKind::BarStacked,
        ChartType::PercentBar => ChartKind::BarStacked100,
        ChartType::Line => ChartKind::Line,
        ChartType::LineMarkers => ChartKind::LineMarkers,
        ChartType::StackedLine => ChartKind::LineStacked,
        ChartType::Area => ChartKind::Area,
        ChartType::StackedArea => ChartKind::AreaStacked,
        ChartType::Pie => ChartKind::Pie,
        ChartType::Doughnut => ChartKind::Doughnut,
        ChartType::Scatter => ChartKind::Scatter,
        ChartType::Bubble => ChartKind::Bubble,
        ChartType::Radar | ChartType::FilledRadar => ChartKind::Radar,
        ChartType::Stock => ChartKind::Stock,
        ChartType::Combo => ChartKind::Combo,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_can_be_turned_or_mirrored() {
        let read = |attributes: &str| {
            let text = format!("<draw:rect {attributes}/>");
            place(&craft_xml::parse(text.as_bytes()).unwrap()).unwrap()
        };
        let plain = read(r#"svg:x="1pt" svg:y="2pt" svg:width="30pt" svg:height="-4pt""#);
        assert_eq!((plain.x, plain.y), (1.0, -2.0));
        assert_eq!((plain.width, plain.height, plain.turn), (30.0, 4.0, 0.0));
        let turned = read(
            r#"svg:width="30pt" svg:height="10pt" draw:transform="rotate (-1.5707963) translate (50pt 5pt)""#,
        );
        assert_eq!((turned.x.round(), turned.y.round()), (30.0, 15.0));
        assert_eq!(turned.turn.round(), 90.0);
    }

    #[test]
    fn a_clip_has_four_sides() {
        assert_eq!(sides("rect(1pt, 2pt, 3pt, 4pt)"), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(sides("rect(1pt 2pt 3pt auto)"), [1.0, 2.0, 3.0, 0.0]);
        assert_eq!(sides("auto"), [0.0; 4]);
    }

    #[test]
    fn white_letters_without_a_ground_become_black() {
        let (white, blue) = (Color::Rgb(0xff_ffff), Color::Rgb(0xff));
        assert_eq!(readable(Some(white), None), Some(Color::Rgb(0)));
        assert_eq!(readable(Some(white), Some(blue)), Some(white));
        assert_eq!(readable(Some(blue), None), Some(blue));
    }
}
