//! Paragraphs and lists.

use craft_xml::{El, Node};
use deckcraft_model::style::{ColorRef, Fill};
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
    /// The number of a list item in a script that nobody here knows.
    fn other_number(&mut self);
    /// Words that the author hid.
    fn hidden(&mut self, words: String);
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
    /// The number in the last label of each level.
    last_label: [Option<u32>; DEEPEST_LIST],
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
            last_label: [None; DEEPEST_LIST],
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
        let mut parts = element.descendants();
        if parts.any(|part| part.name == "text:hidden-paragraph" && is_hidden(part)) {
            return self.world.hidden(element.deep_text());
        }
        let base = self.base;
        let mut layers = base.level(place.depth).clone();
        if let Some(name) = element.attr("text:style-name") {
            layers.extend(self.styles.chain("paragraph", name));
        }
        let mut letters = Letters::on(base.is_dark);
        letters.apply_all(layers.groups("style:text-properties"), self.styles);

        let mut props = paragraph_props(&layers, &letters);
        let label = self.label(&layers, place, &letters, &mut props);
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
        if let Some(label) = label.filter(|_| !line.runs.is_empty()) {
            line.runs.insert(0, label);
        }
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
                "text:hidden-text" if is_hidden(element) => {
                    let words = element.deep_text();
                    let own = element.attr("text:string-value").unwrap_or_default();
                    let is_empty = words.trim().is_empty();
                    self.world.hidden(if is_empty { own.into() } else { words });
                }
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

    /// The number or the sign before the first line, and the place for it. A
    /// number that DeckCraft cannot make is the first part of the text.
    fn label(
        &mut self,
        layers: &Layers<'a>,
        place: Place<'a>,
        letters: &Letters,
        props: &mut ParaProps,
    ) -> Option<Run> {
        // The numbers below an item begin again after the next one.
        if place.depth > 0 {
            self.numbers[place.depth..].fill((0, None));
        }
        props.bullet = Some(Bullet::None);
        if place.depth == 0 {
            return None;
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
        let level = level?;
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
            return None;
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
        let mut run = None;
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
            _ => {
                let number = self.numbers[at].0;
                let last = self.last_label[at].replace(number);
                let label = number_label(level, number, last == Some(number));
                if !label.is_known {
                    self.world.other_number();
                }
                if !label.words.is_empty() {
                    // The text begins at the next tab, which is the left side.
                    let is_left = matches!(props.align, None | Some(Align::Left | Align::Justify));
                    let has_space = is_left && first < 0.0;
                    let gap = if has_space { "\t" } else { " " };
                    let mut own = look.props(&label.words);
                    let size = letters.props(&label.words).size;
                    let part = props.bullet_size.unwrap_or(1.0);
                    own.size = props
                        .bullet_size_points
                        .or_else(|| size.map(|size| size * part));
                    if let Some(color) = &props.bullet_color {
                        own.fill = Some(Fill::solid(color.clone()));
                    }
                    run = Some(Run {
                        props: own,
                        ..Run::new(label.words + gap)
                    });
                }
                label.bullet
            }
        });
        run
    }
}

/// Depaper does not calculate the condition of a hidden part. It is hidden if the
/// file does not say that it is not.
fn is_hidden(part: &El) -> bool {
    part.attr("text:is-hidden") != Some("false")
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

/// The number of a list item. DeckCraft makes the usual ones itself.
#[derive(Debug, PartialEq)]
struct Label {
    bullet: Bullet,
    /// All other ones, with the words around them.
    words: String,
    is_known: bool,
}

/// The number of an item with the words around it, and whether the script of the
/// number is known here. `is_again` says that the item before has the same number.
fn number_label(level: &El, number: u32, is_again: bool) -> Label {
    let none = Label {
        bullet: Bullet::None,
        words: String::new(),
        is_known: true,
    };
    let format = level.attr("style:num-format").unwrap_or("1");
    // LibreOffice does not show the words around a number that is not there.
    if format.is_empty() {
        return none;
    }
    let before = level.attr("style:num-prefix").unwrap_or_default();
    let after = level.attr("style:num-suffix").unwrap_or_default();
    // DeckCraft makes these labels itself, also in bold letters. It counts on if two
    // of them have the same number, and it does not know 0.
    let start = match format {
        "1" => Some("arabic"),
        "i" => Some("romanLc"),
        "I" => Some("romanUc"),
        "a" if number <= 26 => Some("alphaLc"),
        "A" if number <= 26 => Some("alphaUc"),
        _ => None,
    };
    let end = match (before.trim(), after.trim()) {
        ("", ".") => Some("Period"),
        ("", ")") => Some("ParenR"),
        ("(", ")") => Some("ParenBoth"),
        ("", "") if format == "1" => Some("Plain"),
        _ => None,
    };
    if let (Some(start), Some(end)) = (start, end)
        && number > 0
        && !is_again
    {
        let scheme = format!("{start}{end}");
        let start_at = number;
        let bullet = Bullet::AutoNum { scheme, start_at };
        return Label { bullet, ..none };
    }
    let is_joined = level.attr("style:num-letter-sync") == Some("true");
    let own = counted(number, format, is_joined);
    let is_known = own.is_some();
    let own = own.unwrap_or_else(|| number.to_string());
    Label {
        words: format!("{before}{own}{after}").trim().to_owned(),
        is_known,
        ..none
    }
}

/// The digits 0 of scripts that count as the Latin one does.
const ZEROS: [char; 17] = [
    '\u{660}', '\u{6f0}', '\u{966}', '\u{9e6}', '\u{a66}', '\u{ae6}', '\u{b66}', '\u{be6}',
    '\u{c66}', '\u{ce6}', '\u{d66}', '\u{e50}', '\u{ed0}', '\u{f20}', '\u{1040}', '\u{17e0}',
    '\u{ff10}',
];
const RUSSIAN: &str = "абвгдежзиклмнопрстуфхцчшщыэюя";
const UKRAINIAN: &str = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя";
const KANA: &str =
    "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲン";
const IROHA: &str = "イロハニホヘトチリヌルヲワカヨタレソツネナラムウヰノオクヤマケフコエテアサキユメミシヱヒモセスン";

/// A number in one of the forms that LibreOffice offers. A form in another script
/// is a list of its first signs, for example `①, ②, ③, ...`. Nothing if it is not
/// known here.
fn counted(number: u32, format: &str, is_joined: bool) -> Option<String> {
    let mut signs = format.split(", ");
    let (first, second) = (signs.next()?, signs.next().unwrap_or_default());
    let mut letters = first.chars();
    let sign = letters.next()?;
    let whole = usize::try_from(number).ok()?;
    if letters.next().is_some() {
        return match first {
            "01" => Some(format!("{number:02}")),
            "1st" => {
                let end = match (number % 10, number % 100) {
                    (_, 11..=13) => "th",
                    (1, _) => "st",
                    (2, _) => "nd",
                    (3, _) => "rd",
                    _ => "th",
                };
                Some(format!("{number}{end}"))
            }
            _ => None,
        };
    }
    if ZEROS.contains(&char::from_u32(u32::from(sign).checked_sub(1)?)?) {
        let zero = u32::from(sign) - 1;
        let digits = number.to_string();
        let digits = digits.bytes().map(|digit| zero + u32::from(digit - b'0'));
        return digits.map(char::from_u32).collect();
    }
    if number == 0 {
        // No script below has a sign for it.
        return Some("0".into());
    }
    // `Аа, Аб` goes on as numbers do, and `АА, ББ` says each letter again.
    let cyrillic = |alphabet: &str| {
        let is_known = !format.contains("ББ") && !format.contains("бб");
        let text = is_known.then(|| in_letters(whole, alphabet, false))?;
        let is_large = sign.is_uppercase();
        let mut text = text.chars();
        let first = text.next()?;
        let first = if is_large {
            first.to_uppercase().collect::<String>()
        } else {
            first.to_string()
        };
        Some(first + text.as_str())
    };
    match (sign, second) {
        ('1', "") => Some(number.to_string()),
        ('a', "") => Some(in_letters(whole, LATIN, is_joined)),
        ('A', "") => Some(in_letters(whole, LATIN, is_joined).to_uppercase()),
        ('i', "") => Some(roman(whole).to_lowercase()),
        ('I', "") => Some(roman(whole)),
        ('①', _) => {
            let sign = match number {
                1..=20 => char::from_u32(0x2460 + number - 1),
                21..=35 => char::from_u32(0x3251 + number - 21),
                36..=50 => char::from_u32(0x32b1 + number - 36),
                _ => None,
            };
            Some(sign.map_or_else(|| number.to_string(), String::from))
        }
        ('一', "二") => chinese(number),
        ('ア', "イ") => KANA.chars().cycle().nth((whole - 1) % 46).map(String::from),
        ('イ', "ロ") => IROHA
            .chars()
            .cycle()
            .nth((whole - 1) % 48)
            .map(String::from),
        _ if format.ends_with("(ru)") => cyrillic(RUSSIAN),
        _ if format.ends_with("(uk)") => cyrillic(UKRAINIAN),
        _ => None,
    }
}

const LATIN: &str = "abcdefghijklmnopqrstuvwxyz";

/// `aa` comes after `z`. Then comes `bb` if the letters are joined, and else `ab`.
fn in_letters(number: usize, alphabet: &str, is_joined: bool) -> String {
    let alphabet: Vec<char> = alphabet.chars().collect();
    let size = alphabet.len();
    let mut rest = number.max(1) - 1;
    if is_joined {
        let times = (rest / size + 1).min(100);
        return alphabet[rest % size].to_string().repeat(times);
    }
    let mut letters = Vec::new();
    loop {
        letters.push(alphabet[rest % size]);
        if rest < size {
            break;
        }
        rest = rest / size - 1;
    }
    letters.iter().rev().collect()
}

/// Up to 99, as nobody makes a list with more items on one page.
fn chinese(number: u32) -> Option<String> {
    const DIGITS: [&str; 10] = ["", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    let digit = |digit: u32| DIGITS[digit as usize];
    Some(match number {
        1..=9 => digit(number).to_owned(),
        10..=19 => format!("十{}", digit(number % 10)),
        20..=99 => format!("{}十{}", digit(number / 10), digit(number % 10)),
        _ => return None,
    })
}

/// A number in the form that the page style asks for.
pub fn written(number: usize, format: &str) -> String {
    match format {
        // LibreOffice goes on with AA, BB and so on here.
        "a" => in_letters(number, LATIN, true),
        "A" => in_letters(number, LATIN, true).to_uppercase(),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn label(attributes: &str, number: u32) -> Label {
        let text = format!("<text:list-level-style-number {attributes}/>");
        let level = crate::xml::parse(text.as_bytes()).unwrap();
        number_label(&level, number, false)
    }

    /// The words of a label that DeckCraft does not make itself.
    fn words(attributes: &str, number: u32) -> String {
        let label = label(attributes, number);
        assert_eq!((label.bullet, label.is_known), (Bullet::None, true));
        label.words
    }

    #[test]
    fn a_label_has_all_of_its_words() {
        let step = r#"style:num-prefix="Step " style:num-suffix=":" style:num-format="1""#;
        assert_eq!(words(step, 3), "Step 3:");
        assert_eq!(
            words(r#"style:num-prefix="§ " style:num-format="1""#, 1),
            "§ 1"
        );
        // A list can begin with 0.
        assert_eq!(
            words(r#"style:num-suffix="." style:num-format="1""#, 0),
            "0."
        );
        let usual = Bullet::AutoNum {
            scheme: "arabicPeriod".into(),
            start_at: 2,
        };
        let format = r#"style:num-suffix="." style:num-format="1""#;
        assert_eq!(label(format, 2).bullet, usual);
        assert_eq!(label(format, 2).words, "");
        // LibreOffice shows nothing without a number.
        let none = r#"style:num-prefix="Art" style:num-format="""#;
        assert_eq!(words(none, 1), "");
    }

    #[test]
    fn two_items_with_the_same_number_keep_it() {
        let text = r#"<text:list-level-style-number style:num-suffix="." style:num-format="1"/>"#;
        let level = crate::xml::parse(text.as_bytes()).unwrap();
        assert_eq!(number_label(&level, 1, true).words, "1.");
    }

    #[test]
    fn numbers_have_the_script_of_the_list() {
        let shown = |format: &str, number| counted(number, format, false).unwrap_or_default();
        for (format, numbers) in [
            ("a", [(1, "a"), (26, "z"), (27, "aa"), (28, "ab")]),
            ("I", [(1, "I"), (4, "IV"), (9, "IX"), (14, "XIV")]),
            ("1st", [(1, "1st"), (2, "2nd"), (12, "12th"), (23, "23rd")]),
            (
                "01, 02, 03, ...",
                [(1, "01"), (9, "09"), (10, "10"), (100, "100")],
            ),
            (
                "一, 二, 三, ...",
                [(1, "一"), (10, "十"), (12, "十二"), (33, "三十三")],
            ),
            (
                "①, ②, ③, ...",
                [(1, "①"), (20, "⑳"), (33, "㉝"), (51, "51")],
            ),
            ("१, २, ३, ...", [(0, "०"), (1, "१"), (10, "१०"), (12, "१२")]),
            (
                "ア, イ, ウ, ...",
                [(1, "ア"), (6, "カ"), (46, "ン"), (47, "ア")],
            ),
            (
                "イ, ロ, ハ, ...",
                [(1, "イ"), (33, "コ"), (48, "ン"), (49, "イ")],
            ),
            (
                "А, Б, .., Аа, Аб, ... (ru)",
                [(1, "А"), (29, "Я"), (30, "Аа"), (33, "Аг")],
            ),
            (
                "а, б, .., аа, аб, ... (uk)",
                [(5, "ґ"), (20, "п"), (33, "я"), (34, "аа")],
            ),
        ] {
            for (number, sign) in numbers {
                assert_eq!(shown(format, number), sign, "{number} in {format}");
            }
        }
        assert_eq!(counted(28, "a", true).as_deref(), Some("bb"));
        // Nobody here knows this one. The report says so.
        assert_eq!(counted(2, "א, ב, ג, ...", false), None);
        let other = r#"style:num-suffix="." style:num-format="א, ב, ג, ...""#;
        let other = label(other, 2);
        assert_eq!((other.words.as_str(), other.is_known), ("2.", false));
    }
}
