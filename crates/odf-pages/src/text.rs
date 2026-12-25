//! Paragraphs and lists.

use craft_xml::{El, Node};
use deckcraft_model::style::ColorRef;
use deckcraft_model::text::{
    Action, Align, Bullet, Hyperlink, ParaProps, RunKind, Spacing, TabStop,
};
use deckcraft_model::{MediaId, Paragraph, Run, SlideId};

use crate::letters::Letters;
use crate::styles::{Layers, Styles};
use crate::values::{color, length, percent};

/// Lists inside of each other. OpenDocument has ten levels.
const DEEPEST_LIST: usize = 10;

/// What the fields on a page show.
#[derive(Clone, Default)]
pub struct Fields {
    pub number: String,
    pub count: String,
    pub name: String,
    pub header: String,
    pub footer: String,
    /// Nothing if the page shows the date of the day, and the file has no day.
    pub date: Option<String>,
}

/// Fields that have the text that the author saw. A few others are left out here,
/// because they can be empty in every program, such as a hidden text.
const FIELDS: [&str; 42] = [
    "author-initials",
    "author-name",
    "bookmark-ref",
    "chapter",
    "character-count",
    "creation-date",
    "creation-time",
    "creator",
    "database-display",
    "database-name",
    "database-row-number",
    "date",
    "dde-connection",
    "description",
    "editing-cycles",
    "editing-duration",
    "expression",
    "file-name",
    "image-count",
    "initial-creator",
    "keywords",
    "modification-date",
    "modification-time",
    "note-ref",
    "object-count",
    "page-name",
    "paragraph-count",
    "print-date",
    "print-time",
    "printed-by",
    "reference-ref",
    "sequence",
    "sequence-ref",
    "sheet-name",
    "subject",
    "table-count",
    "table-formula",
    "template-name",
    "time",
    "title",
    "user-field-get",
    "variable-get",
];

/// The things outside of a text that it can ask for.
pub trait World {
    /// The picture of a list label. Nothing if it cannot be drawn.
    fn picture(&mut self, image: &El) -> Option<MediaId>;
    /// The page with this name.
    fn page(&self, name: &str) -> Option<SlideId>;
    /// A comment inside of a paragraph.
    fn comment(&mut self, annotation: &El);
    /// Something with a place on the page, but inside of a text.
    fn inserted(&mut self, element: &El);
    /// A field without a value in the file. It is empty on the page.
    fn empty_field(&mut self);
}

/// The look of a text before its own paragraphs say something.
#[derive(Clone, Default)]
pub struct Base<'a> {
    pub layers: Layers<'a>,
    /// The levels of an outline below the first one.
    pub levels: Vec<Layers<'a>>,
    /// Whether the text stands on a dark ground.
    pub is_dark: bool,
}

impl<'a> Base<'a> {
    fn level(&self, depth: usize) -> &Layers<'a> {
        depth
            .checked_sub(2)
            .and_then(|at| self.levels.get(at))
            .unwrap_or(&self.layers)
    }
}

/// Reads the paragraphs of one text.
pub struct Reader<'a, 'r> {
    pub styles: &'r Styles<'a>,
    pub fields: &'r Fields,
    pub world: &'r mut dyn World,
    pub base: &'r Base<'a>,
    /// The last number of each level, and the level of the list style that it
    /// is from.
    numbers: [(u32, Option<&'a El>); DEEPEST_LIST],
    done: Vec<Paragraph>,
}

/// The place of a paragraph in its lists.
#[derive(Clone, Copy, Default)]
struct Place<'a> {
    depth: usize,
    list: Option<&'a El>,
    /// The first paragraph of an item has the label, and the others have not.
    has_label: bool,
    start: Option<u32>,
}

impl<'a, 'r> Reader<'a, 'r> {
    pub fn new(
        styles: &'r Styles<'a>,
        fields: &'r Fields,
        world: &'r mut dyn World,
        base: &'r Base<'a>,
    ) -> Self {
        Self {
            styles,
            fields,
            world,
            base,
            numbers: [(0, None); DEEPEST_LIST],
            done: Vec::new(),
        }
    }

    /// All paragraphs directly inside of an element, for example a text box.
    pub fn read(mut self, parent: &'a El) -> Vec<Paragraph> {
        self.blocks(parent, Place::default());
        self.done
    }

    fn blocks(&mut self, parent: &'a El, place: Place<'a>) {
        for element in parent.elements() {
            match element.name.as_str() {
                "text:p" | "text:h" => self.paragraph(element, place),
                "text:list" => self.list(element, place),
                "text:section" | "text:index-body" | "text:table-of-content" => {
                    self.blocks(element, place);
                }
                // A table inside of an inserted letter, cell by cell.
                "table:table"
                | "table:table-header-rows"
                | "table:table-rows"
                | "table:table-row"
                | "table:table-cell" => self.blocks(element, place),
                _ => {}
            }
        }
    }

    fn list(&mut self, list: &'a El, outer: Place<'a>) {
        let depth = (outer.depth + 1).min(DEEPEST_LIST);
        let named = list.attr("text:style-name");
        let named = named.and_then(|name| self.styles.other("text:list-style", name));
        for item in list.elements() {
            let place = Place {
                depth,
                list: named.or(outer.list),
                has_label: item.name == "text:list-item",
                start: item.attr("text:start-value").and_then(|it| it.parse().ok()),
            };
            let mut is_first = true;
            for element in item.elements() {
                match element.name.as_str() {
                    "text:p" | "text:h" => {
                        let has_label = place.has_label && is_first;
                        self.paragraph(element, Place { has_label, ..place });
                        is_first = false;
                    }
                    "text:list" => self.list(element, place),
                    _ => {}
                }
            }
        }
    }

    fn paragraph(&mut self, element: &'a El, place: Place<'a>) {
        let base = self.base;
        let mut layers = base.level(place.depth).clone();
        if let Some(name) = element.attr("text:style-name") {
            layers.extend(self.styles.chain("paragraph", name));
        }
        let mut letters = Letters::on(base.is_dark);
        letters.apply_all(layers.groups("style:text-properties"), self.styles);

        let mut props = paragraph_props(&layers, &letters);
        self.label(&layers, place, &letters, &mut props);
        let mut line = Line {
            runs: Vec::new(),
            ends_with_space: true,
        };
        let look = Look {
            letters: letters.clone(),
            link: None,
        };
        self.inline(element, &look, &mut line);
        if line.ends_with_space
            && let Some(last) = line.runs.last_mut()
            && last.kind == RunKind::Text
            && last.text.ends_with(' ')
            && element
                .children
                .last()
                .is_some_and(|last| matches!(last, Node::Text(_)))
        {
            last.text.pop();
        }
        line.runs
            .retain(|run| run.kind != RunKind::Text || !run.text.is_empty());
        self.done.push(Paragraph {
            level: u8::try_from(place.depth.saturating_sub(1).min(8)).unwrap_or_default(),
            props,
            runs: line.runs,
            end_props: letters.props(""),
            ..Paragraph::default()
        });
    }

    fn inline(&mut self, parent: &'a El, look: &Look, line: &mut Line) {
        for node in &parent.children {
            let element = match node {
                Node::Text(text) | Node::CData(text) => {
                    line.collapse(text, look);
                    continue;
                }
                Node::El(element) => element,
                _ => continue,
            };
            let fields = self.fields;
            match element.name.as_str() {
                "text:span" => {
                    let mut look = look.clone();
                    if let Some(name) = element.attr("text:style-name") {
                        let mut layers = Layers::default();
                        layers.extend(self.styles.chain("text", name));
                        let groups = layers.groups("style:text-properties");
                        look.letters.apply_all(groups, self.styles);
                    }
                    self.inline(element, &look, line);
                }
                "text:a" => {
                    let mut look = look.clone();
                    look.link = self.link(element);
                    self.inline(element, &look, line);
                }
                "text:s" => {
                    let count = element.attr("text:c").and_then(|count| count.parse().ok());
                    let count = count.unwrap_or(1_usize).min(1_000);
                    line.add(&" ".repeat(count), look);
                }
                "text:tab" => line.add("\t", look),
                "text:line-break" => line.break_line(look),
                "text:page-number" => {
                    let is_empty = element.attr("style:num-format") == Some("");
                    let number = if is_empty { "" } else { fields.number.as_str() };
                    line.add(number, look);
                }
                "text:page-count" => line.add(&fields.count, look),
                "loext:page-name" | "text:page-name" | "text:sheet-name"
                    if !fields.name.is_empty() =>
                {
                    line.add(&fields.name, look);
                }
                "presentation:footer" => line.add(&fields.footer, look),
                "presentation:header" => line.add(&fields.header, look),
                "presentation:date-time" => match &fields.date {
                    Some(date) => line.add(date, look),
                    None => self.world.empty_field(),
                },
                "office:annotation" => self.world.comment(element),
                "text:tracked-changes" | "office:annotation-end" | "office:event-listeners" => {}
                name if name.starts_with("draw:") || name.starts_with("dr3d:") => {
                    self.world.inserted(element);
                }
                name => {
                    let field = name.strip_prefix("text:");
                    // The length of a line. Its unit and a gap have elements of
                    // the same name.
                    let is_length =
                        name == "text:measure" && element.attr("text:kind") == Some("value");
                    if (is_length || field.is_some_and(|name| FIELDS.contains(&name)))
                        && element.deep_text().trim().is_empty()
                    {
                        self.world.empty_field();
                    }
                    self.inline(element, look, line);
                }
            }
        }
    }

    fn link(&self, element: &El) -> Option<Hyperlink> {
        let target = element.attr("xlink:href")?;
        let action = match target.strip_prefix('#') {
            Some(name) => Action::Slide {
                slide: self.world.page(name)?,
            },
            None => Action::Url { url: target.into() },
        };
        Some(link(action))
    }

    /// The number or the sign before the first line, and the place for it.
    fn label(
        &mut self,
        layers: &Layers<'a>,
        place: Place<'a>,
        letters: &Letters,
        props: &mut ParaProps,
    ) {
        // The numbers below an item begin again after the next one.
        if place.depth > 0 {
            self.numbers[place.depth..].fill((0, None));
        }
        props.bullet = Some(Bullet::None);
        if place.depth == 0 {
            return;
        }
        let own = layers.list_name();
        let own = own.and_then(|name| self.styles.other("text:list-style", name));
        let list = place.list.or(own).or_else(|| layers.list());
        let level = list.and_then(|list| {
            let mut levels = list.elements();
            levels.find(|level| {
                let depth = level
                    .attr("text:level")
                    .and_then(|depth| depth.parse().ok());
                depth == Some(place.depth)
            })
        });
        let Some(level) = level else {
            return;
        };
        let space = level.child("style:list-level-properties");
        let long = |name: &str| space.and_then(|space| length(space.attr(name)?));
        let aligned = space.and_then(|space| space.child("style:list-level-label-alignment"));
        let (left, first) = if let Some(aligned) = aligned {
            let long = |name: &str| aligned.attr(name).and_then(length);
            (long("fo:margin-left"), long("fo:text-indent"))
        } else {
            let label = long("text:min-label-width").unwrap_or(0.0);
            let before = long("text:space-before").unwrap_or(0.0);
            (Some(before + label), Some(-label))
        };
        let (left, first) = (left.unwrap_or(0.0), first.unwrap_or(0.0));
        props.margin_left = Some(props.margin_left.unwrap_or(0.0) + left);
        props.indent = Some(props.indent.unwrap_or(0.0) + first);

        let is_number = level.name == "text:list-level-style-number";
        let at = place.depth - 1;
        if place.has_label && is_number {
            // LibreOffice writes each item as a list of its own, and counts on
            // as long as the lists have the same style.
            let next = match self.numbers[at] {
                (last, Some(known)) if std::ptr::eq(known, level) => last.saturating_add(1),
                _ => {
                    let first = level.attr("text:start-value");
                    first.and_then(|it| it.parse().ok()).unwrap_or(1)
                }
            };
            self.numbers[at] = (place.start.unwrap_or(next), Some(level));
        }
        let is_off = layers.get("style:paragraph-properties", "text:enable-numbering");
        if !place.has_label || is_off == Some("false") {
            return;
        }
        let mut look = letters.clone();
        let text = level.child("style:text-properties");
        if let Some(text) = text {
            // The size of a label is a part of the size of the text.
            let size = text.attr("fo:font-size");
            if let Some(size) = size.and_then(percent) {
                props.bullet_size = Some(size.clamp(0.05, 4.0));
            } else if let Some(size) = size.and_then(length) {
                props.bullet_size_points = Some(size.clamp(1.0, 4_000.0));
            }
            if text.attr("style:use-window-font-color") != Some("true") {
                props.bullet_color = text.attr("fo:color").and_then(color).map(ColorRef::rgb);
            }
            look.apply(text, self.styles);
        }
        props.bullet = Some(match level.name.as_str() {
            "text:list-level-style-bullet" => {
                props.bullet_font = look.props("").font;
                let sign = level.attr("text:bullet-char").unwrap_or_default();
                match crate::symbols::usual(sign) {
                    "" => Bullet::None,
                    sign => Bullet::Char { char: sign.into() },
                }
            }
            "text:list-level-style-image" => {
                let height = long("fo:height").filter(|height| *height > 0.0);
                props.bullet_size_points = height.map(|height| height.clamp(1.0, 4_000.0));
                match self.world.picture(level) {
                    Some(media) => Bullet::Picture { media },
                    None => Bullet::None,
                }
            }
            _ => number_label(level, self.numbers[at].0),
        });
    }
}

pub fn link(action: Action) -> Hyperlink {
    Hyperlink {
        action,
        tooltip: String::new(),
        highlight_click: false,
        sound: None,
        stop_sound: false,
        zoom_return: None,
    }
}

fn number_label(level: &El, number: u32) -> Bullet {
    let format = level.attr("style:num-format").unwrap_or("1");
    let before = level.attr("style:num-prefix").unwrap_or_default().trim();
    let after = level.attr("style:num-suffix").unwrap_or_default().trim();
    let start = match format {
        "" => return Bullet::None,
        "a" => "alphaLc",
        "A" => "alphaUc",
        "i" => "romanLc",
        "I" => "romanUc",
        _ => "arabic",
    };
    let end = match (before, after) {
        ("(", ")") => "ParenBoth",
        (_, ")") => "ParenR",
        ("", "") if start == "arabic" => "Plain",
        _ => "Period",
    };
    Bullet::AutoNum {
        scheme: format!("{start}{end}"),
        start_at: number,
    }
}

/// A number in the form that the page style asks for.
pub fn written(number: usize, format: &str) -> String {
    let letters = |first: u8| {
        // After Z, OpenDocument goes on with AA, BB and so on.
        let letter = char::from(first + u8::try_from((number.max(1) - 1) % 26).unwrap_or_default());
        letter
            .to_string()
            .repeat(((number.max(1) - 1) / 26 + 1).min(100))
    };
    match format {
        "a" => letters(b'a'),
        "A" => letters(b'A'),
        "i" => roman(number).to_lowercase(),
        "I" => roman(number),
        "" => String::new(),
        _ => number.to_string(),
    }
}

fn roman(mut number: usize) -> String {
    const PARTS: [(usize, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    if number > 100_000 {
        return number.to_string();
    }
    let mut text = String::new();
    for (value, letters) in PARTS {
        while number >= value {
            text += letters;
            number -= value;
        }
    }
    text
}

fn paragraph_props(layers: &Layers<'_>, letters: &Letters) -> ParaProps {
    const GROUP: &str = "style:paragraph-properties";
    let get = |name: &str| layers.get(GROUP, name);
    let side = |side: &str| layers.side(GROUP, "fo:margin", side).and_then(length);
    let is_rtl = get("style:writing-mode").is_some_and(|mode| mode.starts_with("rl"));
    let align = match get("fo:text-align") {
        Some("center") => Align::Center,
        Some("justify") => Align::Justify,
        Some("end") if is_rtl => Align::Left,
        Some("end" | "right") => Align::Right,
        Some("left") => Align::Left,
        _ if is_rtl => Align::Right,
        _ => Align::Left,
    };
    let least = get("style:line-height-at-least").and_then(length);
    let between = get("style:line-spacing").and_then(length);
    let line = match get("fo:line-height") {
        Some(height) => percent(height)
            .map(Spacing::Pct)
            .or_else(|| length(height).map(Spacing::Pts)),
        None => None,
    };
    // A line has a height of about 1.2 times the size of its letters.
    let usual = letters.size() * 1.2;
    let line = line
        .or_else(|| least.filter(|least| *least > usual).map(Spacing::Pts))
        .or_else(|| between.map(|space| Spacing::Pts(usual + space)));
    let left = side("left").unwrap_or(0.0);
    let tabs = layers
        .groups(GROUP)
        .rev()
        .find_map(|group| group.child("style:tab-stops"));
    let tabs = tabs.map(|tabs| {
        let tabs = tabs.children("style:tab-stop").take(100);
        let tabs = tabs.filter_map(|tab| {
            let align = match tab.attr("style:type") {
                Some("center") => "ctr",
                Some("right") => "r",
                Some("char") => "dec",
                _ => "l",
            };
            Some(TabStop {
                pos: left + length(tab.attr("style:position")?)?,
                align: align.into(),
            })
        });
        tabs.collect()
    });
    ParaProps {
        align: Some(align),
        margin_left: Some(left),
        margin_right: side("right"),
        indent: Some(get("fo:text-indent").and_then(length).unwrap_or(0.0)),
        line_spacing: Some(line.unwrap_or(Spacing::Pct(1.0))),
        space_before: Some(Spacing::Pts(side("top").unwrap_or(0.0).max(0.0))),
        space_after: Some(Spacing::Pts(side("bottom").unwrap_or(0.0).max(0.0))),
        tabs,
        default_tab: get("style:tab-stop-distance")
            .and_then(length)
            .filter(|tab| *tab > 0.0),
        rtl: Some(is_rtl),
        ..ParaProps::default()
    }
}

#[derive(Clone)]
struct Look {
    letters: Letters,
    link: Option<Hyperlink>,
}

/// The runs of a paragraph.
struct Line {
    runs: Vec<Run>,
    ends_with_space: bool,
}

impl Line {
    /// Spaces and line ends in the file count as one space, and as none at the
    /// start of a paragraph.
    fn collapse(&mut self, text: &str, look: &Look) {
        let mut short = String::with_capacity(text.len());
        for letter in text.chars() {
            let is_space = matches!(letter, ' ' | '\t' | '\r' | '\n');
            if !is_space {
                short.push(letter);
            } else if !self.ends_with_space {
                short.push(' ');
            }
            self.ends_with_space = is_space;
        }
        self.push(&short, look);
    }

    fn add(&mut self, text: &str, look: &Look) {
        if !text.is_empty() {
            self.ends_with_space = false;
            self.push(text, look);
        }
    }

    fn push(&mut self, text: &str, look: &Look) {
        if text.is_empty() {
            return;
        }
        let mut props = look.letters.props(text);
        props.link.clone_from(&look.link);
        match self.runs.last_mut() {
            Some(last) if last.kind == RunKind::Text && last.props == props => last.text += text,
            _ => self.runs.push(Run::with(text, props)),
        }
    }

    fn break_line(&mut self, look: &Look) {
        self.runs.push(Run {
            text: String::new(),
            props: look.letters.props(""),
            kind: RunKind::Break,
        });
        self.ends_with_space = true;
    }
}
