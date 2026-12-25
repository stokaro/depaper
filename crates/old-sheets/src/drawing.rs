//! Shapes and pictures ([MS-ODRAW]). The records for them stand inside of the
//! records of Excel, in a list of their own.

use std::sync::Arc;

use crate::record::{Fields, wide_text};

/// Groups inside each other. Real files have two or three.
const DEEPEST: usize = 50;
const MOST_SHAPES: usize = 100_000;

const STORE_OF_PICTURES: u16 = 0xf001;
const GROUP: u16 = 0xf003;
const SHAPE: u16 = 0xf004;
const STORED_PICTURE: u16 = 0xf007;
const AREA_OF_GROUP: u16 = 0xf009;
const HEAD: u16 = 0xf00a;
const SETTINGS: u16 = 0xf00b;
const PLACE_IN_GROUP: u16 = 0xf00f;
const PLACE_IN_SHEET: u16 = 0xf010;
const OBJECT: u16 = 0xf011;

/// Something that stands on the cells.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub form: Form,
    /// Nothing if the file does not say it.
    pub place: Option<Place>,
    pub is_hidden: bool,
    /// A line goes from the lower left corner to the upper right one.
    pub is_mirrored: bool,
    /// Degrees to the right.
    pub turn: f64,
    pub fill: Fill,
    pub line: Option<Color>,
    pub text: String,
    pub letters: Letters,
    /// The number of a picture in the file, from 1.
    pub(crate) picture_number: Option<u32>,
    pub picture: Option<Picture>,
    /// The parts of the picture that its author cut away, from 0 to 1: left, top,
    /// right and bottom.
    pub cut: [f64; 4],
    /// Whether an object of Excel belongs to the shape.
    pub(crate) has_object: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    #[default]
    Other,
    /// Only the frame around its parts.
    Group,
    Rectangle,
    RoundRectangle,
    Ellipse,
    Triangle,
    Line,
    TextBox,
    Picture,
    /// Its text has the words of the chart, one name in a line.
    Chart,
    /// A button, a box to check, and so on.
    Control,
}

/// What a shape has behind its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    None,
    Color(Color),
    Picture,
    /// Several colors that go into each other, a pattern or a texture.
    Other,
}

/// How the text of a shape looks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Letters {
    /// The number of the font that most letters have.
    pub(crate) font: Option<u16>,
    pub name: Option<String>,
    /// In points.
    pub size: Option<f64>,
    pub is_bold: bool,
    pub is_italic: bool,
    /// Nothing for the usual color of the system.
    pub color: Option<Color>,
    /// The number of the side in the file: 1 is the left or the top, 2 the
    /// middle, and 3 the right or the bottom.
    pub side: u8,
    pub height: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Rgb([u8; 3]),
    /// A place in the palette of the file.
    Palette(u16),
}

/// The corners of a shape.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub start: Corner,
    pub end: Corner,
    /// The part of the area between the corners, for a shape in a group: left,
    /// top, right and bottom, from 0 to 1.
    pub part: [f64; 4],
}

/// A cell, and a place in it from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corner {
    pub column: u16,
    pub row: u16,
    pub right: f64,
    pub down: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub format: Format,
    pub content: Arc<[u8]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Tiff,
    /// A picture of Windows without the head of a BMP file.
    Bitmap,
    /// Drawings for Windows and for old Macs, and what nobody knows.
    Other,
}

#[derive(Clone, Copy)]
struct Record<'a> {
    kind: u16,
    instance: u16,
    is_container: bool,
    body: &'a [u8],
}

impl<'a> Record<'a> {
    /// The records in a list. The last one can be cut off.
    fn list(content: &'a [u8]) -> impl Iterator<Item = Self> {
        let mut fields = Fields(content);
        std::iter::from_fn(move || {
            let [form, kind] = fields.u16s()?;
            let length = usize::try_from(fields.u32()?).ok()?;
            let body = fields.take(length.min(fields.0.len()))?;
            Some(Self {
                kind,
                instance: form >> 4,
                // Some programs forget to say it.
                is_container: form & 0xf == 0xf || (0xf000..=SHAPE).contains(&kind),
                body,
            })
        })
    }

    fn parts(self) -> impl Iterator<Item = Self> {
        Self::list(if self.is_container { self.body } else { &[] })
    }
}

/// The pictures of a file. A shape names them by their number.
pub fn pictures(content: &[u8]) -> Vec<Option<Picture>> {
    let stores = Record::list(content).flat_map(Record::parts);
    let stores = stores.filter(|part| part.kind == STORE_OF_PICTURES);
    let pictures = stores.flat_map(Record::parts);
    let pictures = pictures.filter(|part| part.kind == STORED_PICTURE);
    pictures.map(|part| picture(part.body)).collect()
}

fn picture(stored: &[u8]) -> Option<Picture> {
    let mut fields = Fields(stored);
    let head = fields.take(36)?;
    fields.take(head[33].into())?;
    let record = Record::list(fields.0).next()?;
    let format = match record.kind {
        0xf01d | 0xf02a => Format::Jpeg,
        0xf01e => Format::Png,
        0xf01f => Format::Bitmap,
        0xf029 => Format::Tiff,
        _ => Format::Other,
    };
    // One or two check sums of 16 bytes, and one byte without a meaning.
    let head = if record.instance & 1 == 0 { 17 } else { 33 };
    let content = record.body.get(head..).filter(|it| !it.is_empty())?;
    Some(Picture {
        format,
        content: content.into(),
    })
}

/// The shapes of one sheet, in the order of the file.
pub fn shapes(content: &[u8]) -> Vec<Shape> {
    let mut shapes = Vec::new();
    for record in Record::list(content) {
        add(record, None, 0, &mut shapes);
    }
    shapes
}

/// A group, with the area that its parts count in.
#[derive(Clone, Copy)]
struct Group {
    place: Option<Place>,
    area: [f64; 4],
}

fn add(record: Record<'_>, group: Option<Group>, depth: usize, shapes: &mut Vec<Shape>) {
    if depth > DEEPEST || shapes.len() >= MOST_SHAPES {
        return;
    }
    if record.kind == SHAPE {
        shapes.extend(shape(record, group));
        return;
    }
    let mut group = group;
    for (index, part) in record.parts().enumerate() {
        // The first part of a group is the group itself.
        if record.kind == GROUP && index == 0 && part.kind == SHAPE {
            let Some(own) = shape(part, group) else {
                continue;
            };
            group = area(part).map(|area| Group {
                place: own.place,
                area,
            });
            shapes.push(own);
            continue;
        }
        add(part, group, depth + 1, shapes);
    }
}

fn area(shape: Record<'_>) -> Option<[f64; 4]> {
    let area = shape.parts().find(|part| part.kind == AREA_OF_GROUP)?;
    numbers(area.body)
}

fn numbers(body: &[u8]) -> Option<[f64; 4]> {
    let mut fields = Fields(body);
    let mut numbers = [0.0; 4];
    for number in &mut numbers {
        *number = fields.i32()?.into();
    }
    Some(numbers)
}

/// Nothing for a shape that somebody deleted, and for the sheet itself, which is
/// the group around all others.
fn shape(record: Record<'_>, group: Option<Group>) -> Option<Shape> {
    let mut shape = Shape::default();
    let mut settings = Settings::default();
    for part in record.parts() {
        match part.kind {
            HEAD => {
                let mut fields = Fields(part.body);
                fields.u32()?;
                let flags = fields.u32()?;
                if flags & 0x0c != 0 {
                    return None;
                }
                shape.is_mirrored = matches!(flags & 0xc0, 0x40 | 0x80);
                shape.form = match part.instance {
                    _ if flags & 0x01 != 0 => Form::Group,
                    1 => Form::Rectangle,
                    2 => Form::RoundRectangle,
                    3 => Form::Ellipse,
                    5 => Form::Triangle,
                    20 | 32 => Form::Line,
                    75 => Form::Picture,
                    202 => Form::TextBox,
                    _ => Form::Other,
                };
            }
            SETTINGS => settings.read(part),
            PLACE_IN_GROUP => shape.place = numbers(part.body).and_then(|own| inside(group?, own)),
            PLACE_IN_SHEET => shape.place = place(part.body),
            OBJECT => shape.has_object = true,
            _ => {}
        }
    }
    shape.is_hidden = settings.is_hidden;
    shape.turn = settings.turn;
    shape.picture_number = settings.picture.filter(|number| *number > 0);
    shape.text = settings.text;
    shape.cut = settings.cut;
    if !matches!(shape.form, Form::Group | Form::Picture) {
        let has_area = shape.form != Form::Line;
        shape.fill = match settings.kind_of_fill {
            _ if !has_area || !settings.has_fill => Fill::None,
            0 => Fill::Color(settings.fill),
            3 => Fill::Picture,
            _ => Fill::Other,
        };
        shape.line = settings.has_line.then_some(settings.line);
    }
    Some(shape)
}

fn place(body: &[u8]) -> Option<Place> {
    let mut fields = Fields(body);
    let [_, numbers @ ..]: [u16; 9] = fields.u16s()?;
    let corner = |[column, right, row, down]: [u16; 4]| Corner {
        column,
        row,
        right: (f64::from(right) / 1024.0).min(1.0),
        down: (f64::from(down) / 256.0).min(1.0),
    };
    let [a, b, c, d, e, f, g, h] = numbers;
    Some(Place {
        start: corner([a, b, c, d]),
        end: corner([e, f, g, h]),
        part: [0.0, 0.0, 1.0, 1.0],
    })
}

/// The place of a shape from its place in the numbers of its group.
fn inside(group: Group, own: [f64; 4]) -> Option<Place> {
    let place = group.place?;
    let [left, top, right, bottom] = group.area;
    let [width, height] = [right - left, bottom - top];
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let part = place.part;
    let [part_width, part_height] = [part[2] - part[0], part[3] - part[1]];
    let across = |x: f64| part[0] + (x - left) / width * part_width;
    let down = |y: f64| part[1] + (y - top) / height * part_height;
    Some(Place {
        part: [across(own[0]), down(own[1]), across(own[2]), down(own[3])],
        ..place
    })
}

/// What a shape says about itself. All other shapes have these values too.
struct Settings {
    picture: Option<u32>,
    cut: [f64; 4],
    /// The words of a shape that is made of letters.
    text: String,
    turn: f64,
    is_hidden: bool,
    has_fill: bool,
    /// 0 for one color.
    kind_of_fill: u32,
    fill: Color,
    has_line: bool,
    line: Color,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            picture: None,
            cut: [0.0; 4],
            text: String::new(),
            turn: 0.0,
            is_hidden: false,
            has_fill: true,
            kind_of_fill: 0,
            fill: Color::Rgb([0xff; 3]),
            has_line: true,
            line: Color::Rgb([0; 3]),
        }
    }
}

impl Settings {
    fn read(&mut self, record: Record<'_>) {
        let mut fields = Fields(record.body);
        let heads: Vec<_> = (0..record.instance)
            .map_while(|_| Some((fields.u16()?, fields.u32()?)))
            .collect();
        // Long values stand behind the list, in the same order.
        let mut long = fields;
        for (head, value) in heads {
            let is_long = head & 0x8000 != 0;
            let content = if is_long {
                let length = usize::try_from(value).unwrap_or(usize::MAX);
                long.take(length.min(long.0.len())).unwrap_or_default()
            } else {
                &[]
            };
            // Two halves: the values of 16 flags, and whether they count.
            let flag = |bit: u32| (value >> (bit + 16) & 1 != 0).then_some(value >> bit & 1 != 0);
            let part = f64::from(value.cast_signed()) / 65_536.0;
            match head & 0x3fff {
                0x0004 => self.turn = part,
                // A number below 0 makes the frame larger than the picture.
                0x0100 => self.cut[1] = part.clamp(0.0, 1.0),
                0x0101 => self.cut[3] = part.clamp(0.0, 1.0),
                0x0102 => self.cut[0] = part.clamp(0.0, 1.0),
                0x0103 => self.cut[2] = part.clamp(0.0, 1.0),
                0x00c0 if is_long => self.text = wide_text(content),
                0x0104 if !is_long => self.picture = Some(value),
                0x0180 => self.kind_of_fill = value,
                0x0181 => self.fill = color(value),
                0x01bf => self.has_fill = flag(4).unwrap_or(self.has_fill),
                0x01c0 => self.line = color(value),
                0x01ff => self.has_line = flag(3).unwrap_or(self.has_line),
                0x03bf => self.is_hidden = flag(1).unwrap_or(self.is_hidden),
                _ => {}
            }
        }
    }
}

fn color(value: u32) -> Color {
    let [red, green, blue, form] = value.to_le_bytes();
    if form & 0x09 != 0 {
        return Color::Palette(u16::from_le_bytes([red, green]));
    }
    Color::Rgb([red, green, blue])
}
