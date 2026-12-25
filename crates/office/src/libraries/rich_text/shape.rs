//! The shapes of a Rich Text file, and how WordCraft can read more of them.
//!
//! WordCraft knows a text box and a few simple forms. It leaves out all others with
//! their words, and the pictures in them, which are those that do not stand in a
//! line of text. The group for such a shape gets the form of a text box here.
//! WordCraft does not know groups of shapes, so their members stand alone here, at
//! the same places.

use std::ops::Range;

use super::picture::Picture;
use super::{Change, PICTURE, escaped};

/// The forms that WordCraft draws.
const KNOWN: [i32; 11] = [RECTANGLE, 2, ELLIPSE, 4, 5, 6, 13, 66, 67, 68, TEXT_BOX];
const RECTANGLE: i32 = 1;
const ELLIPSE: i32 = 3;
const LINE: i32 = 20;
const CONNECTOR: i32 = 32;
const TEXT_BOX: i32 = 202;

/// A line that is not higher than this, or not wider, is drawn as a flat rectangle.
/// The unit is a twentieth of a point.
const FLAT: f64 = 20.0;

const LOOK_OF_PICTURE: [(&str, i64); 6] = [
    ("fLine", 0),
    ("fFilled", 0),
    ("dxTextLeft", 0),
    ("dyTextTop", 0),
    ("dxTextRight", 0),
    ("dyTextBottom", 0),
];

/// Left, top, right and bottom.
type Area = [f64; 4];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    #[default]
    Shape,
    Group,
    /// A shape or a group in the way of Word 95.
    Old,
}

#[derive(Debug, Default)]
pub struct Shape {
    pub form: Form,
    /// WordCraft reads no shape here, so the words go into the text around it.
    pub is_flat: bool,
    /// Behind the word for the parts of the shape.
    start: usize,
    /// The words for the place of a group.
    anchor: String,
    area: Area,
    /// The place of a member and the size of a group, in the numbers of the group.
    member: Area,
    inner: Area,
    kind: i32,
    line_color: i64,
    has_words: bool,
    /// The end of the picture, and its place in the list of all.
    picture: Option<(usize, usize)>,
    /// The parts of the picture that somebody cut away.
    cut: Area,
    /// Words with a look that only the program can draw.
    drawn_words: String,
    /// The pictures that fill the area. WordCraft leaves them out.
    pub pictures_in_area: u64,
    /// Of an old shape: its first word, and the one before its text.
    names: Vec<Range<usize>>,
    /// The number of its parts, its settings with new names, and whether it has an
    /// area.
    parts: u32,
    settings: Vec<(&'static str, i64)>,
    is_full: bool,
}

impl Shape {
    pub fn new(form: Form, is_flat: bool) -> Self {
        Self {
            form,
            is_flat,
            ..Self::default()
        }
    }

    /// WordCraft reads what stands in this group as text.
    pub fn is_open(&self) -> bool {
        self.is_flat || self.form == Form::Group
    }

    pub fn start(&mut self, name: Range<usize>, changes: &mut Vec<Change>) {
        self.start = name.end;
        if self.is_open() {
            changes.push(Change::new(name, ""));
        }
    }

    pub fn old_name(&mut self, name: Range<usize>) {
        self.names.push(name);
    }

    pub fn text(&mut self) {
        self.has_words = true;
    }

    /// A word for the place of the shape.
    pub fn place(&mut self, name: &str, number: Option<i32>) {
        let value = f64::from(number.unwrap_or_default());
        let [left, top, right, bottom] = &mut self.area;
        match name {
            "shpleft" | "dpx" => *left = value,
            "shptop" | "dpy" => *top = value,
            "shpright" => *right = value,
            "shpbottom" => *bottom = value,
            // The size comes behind the place.
            "dpxsize" => *right = *left + value,
            "dpysize" => *bottom = *top + value,
            "dplinehollow" => self.settings.push(("fLine", 0)),
            "dplinew" => self
                .settings
                .push(("lineWidth", i64::from(number.unwrap_or_default()) * 635)),
            "dplinecor" => self.color("lineColor", number, 0),
            "dplinecog" => self.color("lineColor", number, 8),
            "dplinecob" => self.color("lineColor", number, 16),
            "dpfillfgcr" => self.color("fillColor", number, 0),
            "dpfillfgcg" => self.color("fillColor", number, 8),
            "dpfillfgcb" => self.color("fillColor", number, 16),
            "dpfillpat" => self.is_full = number != Some(0),
            "dptxbx" => self.part(TEXT_BOX),
            "dprect" => self.part(RECTANGLE),
            "dpellipse" => self.part(ELLIPSE),
            "dpline" => self.part(LINE),
            "dparc" | "dppolyline" | "dppolygon" | "dpcallout" => self.part(0),
            "shpbxpage" | "shpbxmargin" | "shpbxcolumn" | "shpbypage" | "shpbymargin"
            | "shpbypara" | "shpwr" | "shpwrk" | "shpfblwtxt" => {
                let number = number.map(|number| number.to_string());
                self.anchor += &format!("\\{name}{}", number.unwrap_or_default());
            }
            _ => {
                let old = name.strip_prefix("dob").filter(|_| self.form == Form::Old);
                if let Some(
                    anchor @ ("xpage" | "xmargin" | "xcolumn" | "ypage" | "ymargin" | "ypara"),
                ) = old
                {
                    self.anchor += &format!("\\shpb{anchor}");
                }
            }
        }
    }

    pub fn setting(&mut self, name: &str, value: &str) {
        let number = value.trim().parse::<i32>().ok();
        let edges = ["Left", "Top", "Right", "Bottom"];
        let edge = |start: &str| {
            let edge = name.strip_prefix(start)?;
            edges.iter().position(|other| *other == edge)
        };
        if let (Some(edge), Some(number)) = (edge("rel"), number) {
            self.member[edge] = number.into();
        } else if let (Some(edge), Some(number)) = (edge("group"), number) {
            self.inner[edge] = number.into();
        } else if let (Some(edge), Some(number)) = (edge("cropFrom"), number) {
            self.cut[edge] = f64::from(number) / f64::from(1 << 16);
        } else if name == "shapeType" {
            self.kind = number.unwrap_or_default();
        } else if name == "lineColor" {
            self.line_color = number.unwrap_or_default().into();
        } else if name == "gtextUNICODE" {
            value.clone_into(&mut self.drawn_words);
        }
    }

    /// `places` has the word before a property, and that before its name.
    pub fn property(&self, name: &str, places: [&Range<usize>; 2], changes: &mut Vec<Change>) {
        let [property, start] = places;
        if name == PICTURE && self.form == Form::Shape {
            let text = if self.is_flat { "" } else { "\\shptxt " };
            changes.push(Change::new(property.clone(), text));
            changes.push(Change::new(start.clone(), "\\*\\sn "));
        } else if self.is_open() {
            changes.push(Change::new(property.clone(), "\\*\\sp "));
        }
    }

    pub fn picture(&mut self, end: usize, number: usize) {
        self.picture = Some((end, number));
    }

    /// The pictures that no page has.
    pub fn lost_pictures(&self) -> u64 {
        if self.picture.is_some() {
            0
        } else {
            self.pictures_in_area
        }
    }

    /// The words that somebody drew, if the shape has some.
    pub fn drawn_words(&self) -> &str {
        &self.drawn_words
    }

    /// The parts of the shape end at `end`. `around` has the groups that it is in.
    pub fn end(
        &self,
        end: usize,
        around: &[Self],
        changes: &mut Vec<Change>,
        pictures: &mut [Picture],
    ) {
        let at = |place: usize, text: &str| Change::new(place..place, text);
        let drawn = escaped(&self.drawn_words);
        if self.form == Form::Group {
            return;
        }
        let group = around.last().filter(|it| it.form == Form::Group);
        let area = group.map_or(self.area, |group| group.outside(self.member, around));
        let [left, top, right, bottom] = area;
        let (width, height) = (right - left, bottom - top);
        if let Some(picture) = self
            .picture
            .and_then(|(_, number)| pictures.get_mut(number))
        {
            picture.cut_of_shape = self.cut;
            picture.size_of_shape = (width >= 1.0 && height >= 1.0).then_some([width, height]);
        }
        if self.is_flat {
            if !self.drawn_words.is_empty() {
                changes.push(at(end, &drawn));
            }
            return;
        }
        let mut first = String::new();
        let mut last = String::new();
        if group.is_some() {
            first += &words(area);
            first += around
                .iter()
                .find(|it| !it.anchor.is_empty())
                .map_or("", |it| &it.anchor);
        }
        let is_box = self.has_words || self.picture.is_some() || !self.drawn_words.is_empty();
        if is_box && (self.picture.is_some() || !KNOWN.contains(&self.kind)) {
            last = settings(&[("shapeType", TEXT_BOX.into())]);
        } else if self.is_flat_line(area) {
            last = settings(&flat_line(self.line_color));
        }
        if let Some((picture, _)) = self.picture {
            first += &settings(&LOOK_OF_PICTURE);
            if width >= 1.0 && height >= 1.0 {
                let size = format!(
                    "\\picwgoal{width:.0}\\pichgoal{height:.0}\\picscalex100\\picscaley100"
                );
                changes.push(at(picture, &size));
            }
        }
        if !self.drawn_words.is_empty() {
            first += &settings(&LOOK_OF_PICTURE);
            last += &format!("{{\\shptxt {drawn}}}");
        }
        if !first.is_empty() {
            changes.push(at(self.start, &(first + " ")));
        }
        if !last.is_empty() {
            changes.push(at(end, &last));
        }
    }

    fn part(&mut self, kind: i32) {
        self.kind = kind;
        self.parts += 1;
    }

    /// One of the three parts of a color.
    fn color(&mut self, name: &'static str, number: Option<i32>, place: u32) {
        let part = i64::from(number.unwrap_or_default().clamp(0, 255)) << place;
        match self.settings.iter_mut().find(|setting| setting.0 == name) {
            Some(setting) => setting.1 |= part,
            None => self.settings.push((name, part)),
        }
    }

    /// WordCraft has no lines, and most of them are level.
    fn is_flat_line(&self, [left, top, right, bottom]: Area) -> bool {
        let is_line = [LINE, CONNECTOR].contains(&self.kind);
        is_line && ((right - left).abs() <= FLAT || (bottom - top).abs() <= FLAT)
    }

    /// An old shape ends at `end`.
    pub fn end_old(&self, end: usize, changes: &mut Vec<Change>) {
        let [name, texts @ ..] = self.names.as_slice() else {
            return;
        };
        let is_flat_line = self.is_flat_line(self.area);
        let is_known = KNOWN.contains(&self.kind) || is_flat_line;
        if self.is_flat || self.parts != 1 || !is_known || texts.len() > 1 {
            if !texts.is_empty() {
                changes.push(Change::new(name.clone(), ""));
            }
            return;
        }
        let mut start = format!("\\shp{{\\*\\shpinst{}{}", words(self.area), self.anchor);
        if is_flat_line {
            let color = self
                .settings
                .iter()
                .find(|setting| setting.0 == "lineColor");
            start += &settings(&flat_line(color.map_or(0, |color| color.1)));
        } else {
            let form = [
                ("shapeType", self.kind.into()),
                ("fFilled", self.is_full.into()),
            ];
            start += &settings(&form);
            start += &settings(&self.settings);
        }
        changes.push(Change::new(name.clone(), &(start + " ")));
        if let [text] = texts {
            changes.push(Change::new(text.clone(), "\\shptxt "));
        }
        changes.push(Change::new(end..end, "}"));
    }

    /// Turns the place of a member into one on the page.
    fn outside(&self, member: Area, around: &[Self]) -> Area {
        let outer = around.iter().rev().skip(1);
        let mut groups = std::iter::once(self).chain(outer.take_while(|it| it.form == Form::Group));
        let mut area = member;
        let mut next = groups.next();
        while let Some(group) = next {
            next = groups.next();
            let own = if next.is_some() {
                group.member
            } else {
                group.area
            };
            let part = |value: f64, start: usize| {
                let size = group.inner[start + 2] - group.inner[start];
                let part = if size == 0.0 {
                    0.0
                } else {
                    (value - group.inner[start]) / size
                };
                own[start] + part * (own[start + 2] - own[start])
            };
            area = [
                part(area[0], 0),
                part(area[1], 1),
                part(area[2], 0),
                part(area[3], 1),
            ];
        }
        area
    }
}

fn words(area: Area) -> String {
    // No page is larger than 22 inches.
    let [left, top, right, bottom] = area.map(|edge| edge.clamp(-31_680.0, 31_680.0).round());
    format!("\\shpleft{left}\\shptop{top}\\shpright{right}\\shpbottom{bottom}")
}

/// Without a frame, because WordCraft makes the area one point high.
fn flat_line(color: i64) -> [(&'static str, i64); 4] {
    [
        ("shapeType", RECTANGLE.into()),
        ("fLine", 0),
        ("fFilled", 1),
        ("fillColor", color),
    ]
}

fn settings(settings: &[(&str, i64)]) -> String {
    let words = |(name, value): &(&str, i64)| format!("{{\\sp{{\\sn {name}}}{{\\sv {value}}}}}");
    settings.iter().map(words).collect()
}
