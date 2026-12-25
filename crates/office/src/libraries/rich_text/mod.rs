//! Reads a Rich Text file without WordCraft: its words and the number of its
//! pictures, to find what WordCraft loses, and what the file says about itself.
//!
//! WordCraft does not read all parts of such a file. Some have another form that it
//! reads, so the file gets this form before WordCraft opens it.

mod formula;
mod lists;
mod picture;
mod shape;

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

use craft_rtf::codepage::{MAC_ROMAN_CODE_PAGE, charset_code_page, is_text_code_page};
use craft_rtf::{TextDecoder, Token, Tokens};
use encoding_rs::Encoding;
use wordcraft_doc::symbol_fonts::{is_symbol_font, symbol_char};

use self::formula::Part;
use self::lists::{Entry, Lists, NOTHING, Paragraph};
use self::picture::Picture;
use self::shape::{Form, Shape};
use super::pictures::Pictures;

/// Deeper groups change the state of this one.
const DEEPEST: usize = 10_000;

/// A file has some hundred fonts at most.
const MOST_FONTS: usize = 10_000;

const ANSI: u16 = 1252;

/// The code page of a font that has signs in the places of the letters.
const SIGNS: u16 = 42;
const FONTS_WITH_SIGNS: [&str; 3] = ["Symbol", "Wingdings", "Webdings"];

/// The fields that show words from other places, which can be empty, or a picture or a
/// shape, which counts on its own.
const CAN_BE_EMPTY: [&str; 38] = [
    "ADDIN",
    "ADDRESSBLOCK",
    "ASK",
    "AUTHOR",
    "AUTOTEXT",
    "AUTOTEXTLIST",
    "BIBLIOGRAPHY",
    "CITATION",
    "COMMENTS",
    "CONTROL",
    "DATABASE",
    "DOCPROPERTY",
    "DOCVARIABLE",
    "EMBED",
    "FILLIN",
    "GREETINGLINE",
    "HYPERLINK",
    "IF",
    "INCLUDETEXT",
    "INDEX",
    "INFO",
    "KEYWORDS",
    "LASTSAVEDBY",
    "LINK",
    "MERGEFIELD",
    "NEXT",
    "NEXTIF",
    "QUOTE",
    "RD",
    "SHAPE",
    "SKIPIF",
    "SUBJECT",
    "TA",
    "TC",
    "TITLE",
    "TOA",
    "TOC",
    "XE",
];

/// The code pages in which two bytes are one letter.
const PAGES_WITH_PAIRS: [u16; 4] = [932, 936, 949, 950];

/// The ends of the names of fonts that Windows made for the letters of a group of
/// languages, with the number for these letters.
const LANGUAGES: [(&str, i32); 9] = [
    (" CE", 238),
    (" Cyr", 204),
    (" Greek", 161),
    (" Tur", 162),
    (" Baltic", 186),
    (" (Hebrew)", 177),
    (" (Arabic)", 178),
    (" (Vietnamese)", 163),
    (" (Thai)", 222),
];

/// The name of the property with the picture of a shape.
const PICTURE: &str = "pib";

/// The start of a group that WordCraft leaves out, because nobody knows its name.
const HIDDEN: &str = "\\*\\depaperold ";

#[derive(Debug, Default, PartialEq)]
pub struct RichText {
    /// The words of the text, of notes, comments and text boxes, and of the
    /// headers and footers that a page can have.
    pub text: String,
    /// What the same pages have.
    pub counts: Counts,
    /// The names are those of [`super::properties`].
    pub properties: Vec<(&'static str, String)>,
    /// Whether all groups have an end.
    pub is_whole: bool,
    changes: Vec<Change>,
    /// Those that somebody can have cut.
    pictures: Vec<Picture>,
}

/// What else than words a file shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub pictures: u64,
    /// Lines, boxes and other drawn things.
    pub shapes: u64,
    /// Pictures of shapes, for programs that do not know the shape.
    pub copies: u64,
    /// Files of other programs that have no picture or text to show.
    pub objects: u64,
    /// Places whose words a program has to calculate, for example the day on which
    /// somebody prints the file.
    pub open_places: u64,
    /// Entries of lists whose number is missing or can be wrong.
    pub open_numbers: u64,
}

impl std::ops::AddAssign for Counts {
    fn add_assign(&mut self, other: Self) {
        self.pictures += other.pictures;
        self.shapes += other.shapes;
        self.copies += other.copies;
        self.objects += other.objects;
        self.open_places += other.open_places;
        self.open_numbers += other.open_numbers;
    }
}

/// Bytes of the file, and what stands there for WordCraft.
#[derive(Debug, PartialEq)]
struct Change {
    place: Range<usize>,
    text: String,
}

impl Change {
    fn new(place: Range<usize>, text: &str) -> Self {
        let text = text.to_owned();
        Self { place, text }
    }
}

impl RichText {
    /// The file with the parts of it that WordCraft does not read in another form.
    pub fn for_word_craft<'a>(&mut self, content: &'a [u8]) -> Cow<'a, [u8]> {
        let mut pictures = Pictures::new(1.0);
        let cut = self.pictures.iter();
        let cut = cut.filter_map(|picture| picture.change(content, &mut pictures));
        self.changes.extend(cut);
        // The first of two for one place stays the first.
        self.changes.sort_by_key(|change| change.place.start);
        if self.changes.is_empty() {
            return content.into();
        }
        let mut whole = Vec::with_capacity(content.len());
        let mut start = 0;
        for change in &self.changes {
            if change.place.start < start {
                continue;
            }
            whole.extend(&content[start..change.place.start]);
            whole.extend(change.text.as_bytes());
            start = change.place.end;
        }
        whole.extend(&content[start..]);
        whole.into()
    }
}

/// Where the words of a group belong.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Place {
    #[default]
    Text,
    /// A header or a footer.
    Edge(Pages),
    /// Nobody sees them.
    Nowhere,
    /// What old programs show in place of a shape.
    Copy,
    Picture,
    Fonts,
    Styles,
    Lists,
    /// The sign of a level in a list.
    Sign,
    /// Between the properties.
    About,
    Property(&'static str),
    Time(&'static str),
    /// The instruction of a field.
    Field,
    /// An entry in the list of a field.
    Choice,
    /// A property of a shape, with its name and its value.
    Setting,
    Name,
    Value,
    Formula,
}

#[derive(Default)]
struct Field {
    instruction: String,
    /// The end of the group with the result, and whether something is in it.
    end: Option<(usize, bool)>,
    /// The parts of a field that a person fills in.
    kind: i32,
    result: Option<i32>,
    default: i32,
    choices: Vec<String>,
}

/// What a field shows that has no result in the file.
enum Shown {
    Words(String),
    /// A letter in the font of the result.
    Letter(u8),
    /// WordCraft knows the number.
    PageNumber,
    Picture,
    /// Nobody can say it without the program.
    Open,
}

impl Field {
    /// The first word of the instruction, and the others.
    fn parts(&self) -> (String, &str) {
        let instruction = self.instruction.trim();
        let (name, rest) = instruction
            .split_once(char::is_whitespace)
            .unwrap_or((instruction, ""));
        (name.to_ascii_uppercase(), rest.trim())
    }

    fn is_page_number(&self) -> bool {
        // The same as in WordCraft.
        let names = ["PAGE", "NUMPAGES", "SECTIONPAGES", "SECTION", "PAGEREF"];
        names.contains(&self.parts().0.as_str())
    }

    fn shown(mut self) -> Option<Shown> {
        if let Some(words) = self.form() {
            return Some(Shown::Words(words));
        }
        if self.end.is_some_and(|(_, is_filled)| is_filled) {
            return None;
        }
        let (name, rest) = self.parts();
        match name.as_str() {
            "EQ" => Some(Shown::Words(arguments(rest))),
            // Behind the name of the macro or of the place.
            "MACROBUTTON" | "GOTOBUTTON" => {
                let words = rest.split_once(char::is_whitespace);
                let words = words.map(|(_, words)| words.trim().to_owned());
                Some(words.map_or(Shown::Open, Shown::Words))
            }
            "SYMBOL" => {
                let letter: Option<u8> = rest.split_whitespace().next()?.parse().ok();
                let font = font_of(rest).filter(|font| is_symbol_font(font));
                Some(match (letter, font) {
                    (None, _) => Shown::Open,
                    (Some(letter), None) => Shown::Letter(letter),
                    (Some(letter), Some(font)) => symbol_char(font, letter.into())
                        .map_or(Shown::Open, |sign| Shown::Words(sign.into())),
                })
            }
            "INCLUDEPICTURE" => Some(Shown::Picture),
            _ if self.kind != 0 => None,
            _ if self.is_page_number() => self.end.is_none().then_some(Shown::PageNumber),
            "" | "SET" | "PRIVATE" | "PRINT" | "ADVANCE" | "FORMTEXT" => None,
            // An empty result can be right for these. Others have a number or a date, or
            // the program draws them, and some files have an empty result for them.
            name if self.end.is_some() && CAN_BE_EMPTY.contains(&name) => None,
            _ => Some(Shown::Open),
        }
    }

    /// The result of a box or a list, which only its numbers have.
    fn form(&mut self) -> Option<String> {
        const NOT_SET: i32 = 25;
        const BOX: i32 = 1;
        const LIST: i32 = 2;
        let result = self.result.filter(|result| *result != NOT_SET);
        let result = result.unwrap_or(self.default);
        match self.kind {
            BOX if result == 1 => Some("\u{2612}".into()),
            BOX => Some("\u{2610}".into()),
            LIST => {
                let choices = std::mem::take(&mut self.choices);
                let choice = usize::try_from(result).ok();
                let choice = choice.and_then(|choice| choices.into_iter().nth(choice));
                choice.filter(|choice| !choice.trim().is_empty())
            }
            _ => None,
        }
    }
}

/// The font that the instruction of a field names.
fn font_of(instruction: &str) -> Option<&str> {
    let (_, font) = instruction.split_once("\\f")?;
    let font = font.trim_start();
    match font.strip_prefix('"') {
        Some(font) => font.split('"').next(),
        None => font.split_whitespace().next(),
    }
}

/// The words in the instruction of a field that puts letters above or beside each
/// other, for example `\o\ad(\s\up 9(ruby),base)`.
fn arguments(instruction: &str) -> String {
    let mut words = String::new();
    let mut letters = instruction.chars().peekable();
    let mut is_switch = false;
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => match letters.next_if(|next| !next.is_alphanumeric()) {
                Some(mark @ ('\\' | '(' | ')' | ',' | ';')) => words.push(mark),
                _ => is_switch = true,
            },
            '(' => {
                is_switch = false;
                words.push(' ');
            }
            ')' | ',' | ';' => {
                is_switch = false;
                words.push(' ');
            }
            _ if is_switch => {}
            _ => words.push(letter),
        }
    }
    let words: Vec<_> = words.split_whitespace().collect();
    words.join(" ")
}

#[derive(Clone, Copy, Debug, Default)]
struct Group {
    place: Place,
    pages: Pages,
    /// What a group replaces that has its words two times, for old and for new
    /// programs.
    replaced: Option<Place>,
    /// The code page of the font.
    page: Option<u16>,
    /// How many letters stand for one that old programs do not know.
    fallback: usize,
    is_hidden: bool,
    is_deleted: bool,
    /// Whether the group with the words for old programs has begun.
    is_replaced: bool,
    is_note: bool,
    /// Whether the paragraph begins on a new page.
    is_on_new_page: bool,
    entry: Entry,
    /// Whether this is the number of an entry.
    is_number: bool,
    /// What a group with paragraphs of its own interrupts.
    around: Option<Paragraph>,
    kind: Kind,
}

impl Group {
    fn is_text_replaced(&self) -> bool {
        matches!(self.replaced, Some(Place::Text | Place::Edge(_)))
    }
}

/// What ends with a group.
#[derive(Clone, Copy, Debug, Default)]
enum Kind {
    #[default]
    Usual,
    Field,
    /// The result of a field, and an embedded file. The numbers are those of the
    /// pictures and bytes before.
    Result((u64, usize)),
    Object((u64, usize)),
    Shape,
    PartsOfShape,
    PictureOfShape,
    Formula,
}

#[derive(Default)]
struct Reader {
    found: RichText,
    open: Vec<Group>,
    /// Groups that are too deep for the list.
    deeper: usize,
    now: Group,
    decoder: TextDecoder,
    page: u16,
    fonts: HashMap<i32, u16>,
    default_font: i32,
    /// The places behind the words that give a font the letters of the file.
    usual_fonts: Vec<usize>,
    /// The number of the font that is read now, the place behind the number, and
    /// whether the font says which letters it has.
    font: i32,
    font_at: usize,
    has_letters: bool,
    /// The place behind the number of the style that is read now.
    style_at: Option<usize>,
    lists: Lists,
    /// Whether the number that is read now has begun.
    is_number_begun: bool,
    value: String,
    time: [i32; 6],
    field: Field,
    /// The word that comes now, with its star.
    at: Range<usize>,
    picture: Picture,
    letters: Letters,
    /// The shapes that are open now, from the outside.
    shapes: Vec<Shape>,
    /// The name of a property of a shape, and the places of the words before the
    /// property and the name.
    property: String,
    property_at: Range<usize>,
    name_at: Range<usize>,
    formula: Vec<Part>,
    nowhere: String,
    edge: String,
    edges: Vec<(Pages, String)>,
    /// One for each of [`Pages`].
    counts: [Counts; 3],
    has_first_page: bool,
    has_left_pages: bool,
}

/// Letters in a code page that WordCraft does not know, because it has another meaning
/// for them.
#[derive(Default)]
struct Letters {
    page: u16,
    bytes: Vec<u8>,
    place: Range<usize>,
}

/// The pages that have a header or a footer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Pages {
    #[default]
    Usual,
    First,
    Left,
}

pub fn read(content: &[u8]) -> RichText {
    let start = Group {
        fallback: 1,
        ..Group::default()
    };
    let mut reader = Reader {
        now: start,
        page: ANSI,
        ..Reader::default()
    };
    let (mut is_first, mut is_optional) = (false, false);
    let mut tokens = Tokens::new(content);
    let mut star = 0;
    loop {
        let start = tokens.offset();
        let Some(token) = tokens.next() else { break };
        if !matches!(token, Token::Hex(_) | Token::Text(_)) {
            reader.end_letters();
        }
        match token {
            Token::Open => reader.start(tokens.offset()),
            Token::Close => {
                reader.end(tokens.offset());
                if reader.open.is_empty() {
                    reader.found.is_whole = true;
                    reader.end_paragraph(tokens.offset() - 1);
                    break;
                }
            }
            Token::Star => {
                is_optional = is_first;
                star = start;
                continue;
            }
            Token::Word { name, param } => {
                if name == "u" {
                    reader.is_number_begun = true;
                    let (decoder, place, fallback) = reader.place();
                    decoder.unicode(param.unwrap_or_default(), fallback, place);
                } else if !reader.decoder.skip() {
                    let start = if is_optional { star } else { start };
                    reader.at = start..tokens.offset();
                    reader.word(name, param, is_first, is_optional);
                }
            }
            Token::Hex(byte) => {
                reader.is_number_begun = true;
                reader.bytes(&[byte], start..tokens.offset());
            }
            Token::Text(bytes) => {
                let end = tokens.offset();
                let bytes = reader.without_blanks(end - bytes.len(), bytes);
                reader.bytes(bytes, end - bytes.len()..end);
            }
            Token::Symbol(symbol) => {
                if !reader.decoder.skip() {
                    reader.symbol(symbol);
                }
            }
            Token::Bin(_) => {
                reader.decoder.skip();
            }
        }
        (is_first, is_optional) = (token == Token::Open, false);
    }
    reader.end_letters();
    let (decoder, place, _) = reader.place();
    decoder.finish(place);
    reader.finished()
}

impl Reader {
    fn finished(mut self) -> RichText {
        // Many files have a header for a kind of page that they do not have.
        for (pages, is_there) in [
            (Pages::Usual, true),
            (Pages::First, self.has_first_page),
            (Pages::Left, self.has_left_pages),
        ] {
            if is_there {
                self.found.counts += self.counts[pages as usize];
            } else {
                self.edges.retain(|edge| edge.0 != pages);
            }
        }
        for (_, words) in std::mem::take(&mut self.edges) {
            self.found.text.push('\n');
            self.found.text += &words;
        }
        // For WordCraft, they have the letters of the default font.
        let default = self.fonts.get(&self.default_font);
        if default.is_some_and(|page| ![SIGNS, self.page].contains(page)) {
            let page = format!("\\cpg{} ", self.page);
            for at in std::mem::take(&mut self.usual_fonts) {
                self.change(at..at, &page);
            }
        }
        self.found.counts.open_numbers = self.lists.finish(&mut self.found.changes);
        self.found
    }

    fn place(&mut self) -> (&mut TextDecoder, &mut String, usize) {
        let is_shown = !self.now.is_hidden && !self.now.is_deleted;
        let place = match self.now.place {
            Place::Text if is_shown => &mut self.found.text,
            Place::Edge(_) if is_shown => &mut self.edge,
            Place::Property(_)
            | Place::Choice
            | Place::Name
            | Place::Value
            | Place::Formula
            | Place::Fonts
            | Place::Styles
            | Place::Sign => &mut self.value,
            Place::Field => &mut self.field.instruction,
            _ => {
                self.nowhere.clear();
                &mut self.nowhere
            }
        };
        (&mut self.decoder, place, self.now.fallback)
    }

    fn bytes(&mut self, bytes: &[u8], at: Range<usize>) {
        let page = self.page();
        if self.letters.page != page {
            self.end_letters();
        }
        if !is_text_code_page(page) && page != SIGNS
            || self.now.is_number && PAGES_WITH_PAIRS.contains(&page)
        {
            // Some stand for a letter that old programs do not know.
            let copies = bytes.iter().take_while(|_| self.decoder.skip()).count();
            let letters = &mut self.letters;
            if letters.bytes.is_empty() {
                letters.page = page;
                letters.place.start = at.start + copies;
            }
            letters.bytes.extend(&bytes[copies..]);
            letters.place.end = at.end;
            return;
        }
        if page != SIGNS {
            let (decoder, place, _) = self.place();
            decoder.bytes(bytes, page, place);
            return;
        }
        // A check mark has the place of a letter, and is no word.
        let mut signs = String::new();
        self.decoder.bytes(bytes, ANSI, &mut signs);
        if !signs.trim().is_empty() {
            self.letter('\u{2022}');
        }
    }

    fn end_letters(&mut self) {
        let Letters { page, bytes, place } = std::mem::take(&mut self.letters);
        if bytes.is_empty() {
            return;
        }
        let is_text = matches!(
            self.now.place,
            Place::Text | Place::Edge(_) | Place::Formula | Place::Field
        );
        let encoding = encoding(page);
        let words = encoding.and_then(|encoding| {
            encoding.decode_without_bom_handling_and_without_replacement(&bytes)
        });
        // Old versions of LibreOffice name a Japanese font for a bullet of Windows.
        let is_known = words.is_some() || encoding.is_some() && self.now.is_number;
        let words = words.unwrap_or_else(|| encoding_rs::WINDOWS_1252.decode(&bytes).0);
        if bytes.is_ascii() || !is_text {
        } else if is_known {
            self.change(place, &escaped(&words));
        } else {
            self.counts().open_places += 1;
        }
        let (decoder, place, _) = self.place();
        decoder.finish(place);
        *place += &words;
    }

    fn page(&self) -> u16 {
        let is_shown = matches!(self.now.place, Place::Text | Place::Edge(_));
        match self.now.place {
            Place::Text | Place::Edge(_) | Place::Formula | Place::Field => {}
            Place::Nowhere | Place::Copy | Place::Picture => return ANSI,
            _ => return self.page,
        }
        let usual = || self.fonts.get(&self.default_font).copied();
        let page = self.now.page.filter(|page| is_shown || *page != SIGNS);
        let page = page.or_else(|| usual().filter(|page| *page != SIGNS));
        page.unwrap_or(self.page)
    }

    fn letter(&mut self, letter: char) {
        let (decoder, place, _) = self.place();
        decoder.char(letter, place);
    }

    fn start(&mut self, at: usize) {
        let (decoder, place, _) = self.place();
        decoder.group(place);
        if self.now.replaced.is_some() && !self.now.is_replaced {
            self.now.is_replaced = true;
            if self.now.is_text_replaced() {
                self.change(at..at, HIDDEN);
            }
        }
        if self.open.len() >= DEEPEST {
            self.deeper += 1;
            return;
        }
        if self.now.place == Place::Formula {
            self.words_of_formula();
            self.formula.push(Part::default());
        }
        self.open.push(self.now);
        self.now.replaced = None;
        self.now.is_replaced = false;
        self.now.around = None;
        self.now.kind = Kind::Usual;
    }

    /// Paragraphs that stand inside of another one, for example those of a note.
    fn start_paragraphs(&mut self) {
        let mut around = std::mem::take(&mut self.lists.paragraph);
        around.has_words |= self.has_words();
        self.now.around = Some(around);
    }

    fn has_words(&self) -> bool {
        let words = match self.now.place {
            Place::Edge(_) => &self.edge,
            _ => &self.found.text,
        };
        !words.is_empty() && !words.ends_with('\n')
    }

    /// LibreOffice writes a blank before each number, and TextEdit a tab. WordCraft does
    /// not know the place for it, and the number has no room before the text then.
    fn without_blanks<'a>(&mut self, at: usize, bytes: &'a [u8]) -> &'a [u8] {
        if !self.now.is_number || self.is_number_begun {
            return bytes;
        }
        let is_blank = |byte: &&u8| matches!(byte, b' ' | b'\t');
        let blanks = bytes.iter().take_while(is_blank).count();
        self.is_number_begun = blanks < bytes.len();
        if blanks > 0 {
            self.change(at..at + blanks, "");
        }
        &bytes[blanks..]
    }

    fn end(&mut self, at: usize) {
        let (decoder, place, _) = self.place();
        decoder.group(place);
        if self.deeper > 0 {
            self.deeper -= 1;
            return;
        }
        if self.now.around.is_some() {
            self.look_at_list();
        }
        let Some(before) = self.open.pop() else {
            return;
        };
        let ended = std::mem::replace(&mut self.now, before);
        if let Some(around) = ended.around {
            self.lists.paragraph = around;
        }
        if ended.is_number && !before.is_number {
            self.lists.paragraph.is_number_empty = !self.is_number_begun;
        }
        match ended.place {
            Place::Fonts => self.end_font(),
            Place::Styles => self.end_style(),
            _ => {}
        }
        if ended.is_note && !before.is_note {
            self.letter('\n');
        }
        if ended.place != before.place {
            match ended.place {
                Place::Picture => {
                    self.picture.place.end = at - 1;
                    let picture = std::mem::take(&mut self.picture);
                    self.found.pictures.push(picture);
                }
                Place::Property(key) => {
                    let value = std::mem::take(&mut self.value);
                    self.add(key, value);
                }
                Place::Time(key) => {
                    let value = time(self.time);
                    self.add(key, value);
                }
                Place::Edge(pages) => {
                    let words = std::mem::take(&mut self.edge);
                    self.edges.push((pages, words));
                }
                Place::Choice => {
                    let choice = std::mem::take(&mut self.value);
                    self.field.choices.push(choice);
                }
                Place::Sign => {
                    let sign = std::mem::take(&mut self.value);
                    self.lists.sign(&sign);
                }
                Place::Name => self.end_name(),
                Place::Value => {
                    let value = std::mem::take(&mut self.value);
                    if let Some(shape) = self.shapes.last_mut() {
                        shape.setting(&self.property, &value);
                    }
                }
                _ => {}
            }
        } else if ended.place == Place::Formula {
            self.words_of_formula();
            if let (Some(part), Some(around)) = (self.formula.pop(), self.formula.last_mut()) {
                around.add(part);
            }
        }
        let inside = at - 1;
        match ended.kind {
            Kind::Usual => {}
            Kind::Field => self.end_field(at),
            Kind::Result(before) => self.field.end = Some((inside, self.count() != before)),
            Kind::Object(before) if self.count() == before => self.counts().objects += 1,
            Kind::Object(_) => {}
            Kind::PictureOfShape => {
                let number = self.found.pictures.len().checked_sub(1);
                if let (Some(shape), Some(number)) = (self.shapes.last_mut(), number) {
                    shape.picture(inside, number);
                }
            }
            Kind::PartsOfShape => {
                if let Some((shape, around)) = self.shapes.split_last() {
                    let found = &mut self.found;
                    shape.end(inside, around, &mut found.changes, &mut found.pictures);
                    // LibreOffice writes the picture of a frame two times.
                    self.counts[ended.pages as usize].pictures += shape.lost_pictures();
                    let words = shape.drawn_words().to_owned();
                    self.add_words(&words);
                }
            }
            Kind::Shape => {
                if let Some(shape) = self.shapes.pop() {
                    shape.end_old(at, &mut self.found.changes);
                }
            }
            Kind::Formula => {
                self.words_of_formula();
                let formula = std::mem::take(&mut self.formula);
                let words = formula.into_iter().next().unwrap_or_default().finish();
                if self.add_words(&words) {
                    self.change(at..at, &escaped(&words));
                }
            }
        }
    }

    /// WordCraft drops the settings of a last paragraph without an end, for example
    /// its number in a list. TextEdit writes such files.
    fn end_paragraph(&mut self, inside: usize) {
        self.look_at_list();
        let text = &self.found.text;
        if !text.is_empty() && !text.ends_with('\n') {
            self.change(inside..inside, "\\par ");
        }
    }

    fn change(&mut self, place: Range<usize>, text: &str) {
        self.found.changes.push(Change::new(place, text));
    }

    /// Whether somebody can see them.
    fn add_words(&mut self, words: &str) -> bool {
        let is_shown = self.is_shown() && !words.is_empty();
        if is_shown {
            let (_, place, _) = self.place();
            *place += words;
        }
        is_shown
    }

    /// The field ends before `at`.
    fn end_field(&mut self, at: usize) {
        let field = std::mem::take(&mut self.field);
        let end = field.end;
        match field.shown().filter(|_| self.is_shown()) {
            None => {}
            Some(Shown::Words(words)) => {
                if self.add_words(&words) {
                    self.change(at..at, &escaped(&words));
                }
            }
            Some(Shown::Letter(letter)) => match end {
                Some((end, _)) => {
                    self.change(end..end, &format!("\\'{letter:02x}"));
                    self.letter(char::from(letter));
                }
                None => self.counts().open_places += 1,
            },
            Some(Shown::PageNumber) => self.change(at - 1..at - 1, "{\\fldrslt 1}"),
            Some(Shown::Picture) => self.counts().pictures += 1,
            Some(Shown::Open) => self.counts().open_places += 1,
        }
    }

    fn end_name(&mut self) {
        self.property = std::mem::take(&mut self.value).trim().to_owned();
        if let Some(shape) = self.shapes.last() {
            let places = [&self.property_at, &self.name_at];
            shape.property(&self.property, places, &mut self.found.changes);
        }
    }

    fn words_of_formula(&mut self) {
        let words = std::mem::take(&mut self.value);
        if let Some(part) = self.formula.last_mut() {
            part.push(&words);
        }
    }

    fn is_shown(&self) -> bool {
        let is_text = matches!(self.now.place, Place::Text | Place::Edge(_));
        is_text && !self.now.is_hidden && !self.now.is_deleted
    }

    /// The number of pictures and of bytes in the text.
    fn count(&self) -> (u64, usize) {
        let bytes = self.found.text.trim_end().len() + self.edge.trim_end().len();
        (self.counts[self.now.pages as usize].pictures, bytes)
    }

    fn counts(&mut self) -> &mut Counts {
        &mut self.counts[self.now.pages as usize]
    }

    fn add(&mut self, key: &'static str, value: String) {
        self.found.properties.push((key, value));
    }

    fn symbol(&mut self, symbol: u8) {
        match symbol {
            b'~' => self.letter('\u{a0}'),
            b'_' => self.letter('\u{2011}'),
            b'\\' | b'{' | b'}' => self.letter(char::from(symbol)),
            b'\r' | b'\n' => {
                self.look_at_list();
                self.letter('\n');
            }
            _ => {}
        }
    }

    fn word(&mut self, name: &str, number: Option<i32>, is_first: bool, is_optional: bool) {
        // The group for new programs stands in one that they do not show.
        if name == "ud"
            && let Some(group) = self
                .open
                .iter()
                .rev()
                .find(|group| group.replaced.is_some())
        {
            self.now.place = group.replaced.unwrap_or_default();
            if group.is_text_replaced() {
                self.change(self.at.clone(), "");
            }
            return;
        }
        if name == "uc" {
            self.now.fallback = number.unwrap_or_default().max(0) as usize;
            return;
        }
        match self.now.place {
            Place::Nowhere if name == "defshp" => {
                // The picture is a copy of the shape before it.
                let pictures = &mut self.counts().pictures;
                *pictures = pictures.saturating_sub(1);
                return;
            }
            Place::Nowhere if name == "pnlvlcont" => {
                // The paragraph goes on with the entry before it.
                if let Some(around) = self.open.last_mut() {
                    around.entry.is_described = false;
                }
                return;
            }
            Place::Picture if is_first => {
                // What the program says about the picture.
                self.now.place = Place::Nowhere;
                return;
            }
            Place::Picture => return self.picture.word(name, number),
            Place::Copy => {
                match name {
                    "pict" => {
                        self.counts().copies += 1;
                        self.start_picture();
                        self.now.place = Place::Picture;
                    }
                    "nonshppict" => self.now.place = Place::Nowhere,
                    _ => {}
                }
                return;
            }
            Place::Nowhere | Place::Choice | Place::Name | Place::Sign => return,
            Place::Setting => {
                self.shape(name, number);
                return;
            }
            Place::Value => return self.value_of_shape(name),
            Place::Formula => {
                if let Some(part) = self.formula.last_mut().filter(|_| is_first) {
                    part.name(name);
                }
                match name {
                    "mmathPict" => self.now.place = Place::Nowhere,
                    "f" => self.font_of_words(number),
                    _ => {
                        self.letter_of(name);
                    }
                }
                return;
            }
            Place::Field => return self.instruction(name, number),
            Place::Fonts => return self.font(name, number),
            Place::Styles => {
                match name {
                    "s" => self.style_at = Some(self.at.end),
                    _ if is_first && is_optional => self.now.place = Place::Nowhere,
                    _ => {}
                }
                return;
            }
            Place::Lists => {
                match name {
                    "leveltext" => self.now.place = Place::Sign,
                    // The picture before the entries of the list.
                    "levelpicture" => self.counts().pictures += 1,
                    _ => self.lists.part(name, number),
                }
                return;
            }
            Place::About | Place::Property(_) => return self.about(name, number),
            Place::Time(_) => return self.part_of_time(name, number),
            Place::Text | Place::Edge(_) => {}
        }
        // LibreOffice ends the last paragraph of a section two times, and WordCraft
        // begins a page for the empty one.
        if name == "sect" && self.now.is_on_new_page && self.found.text.ends_with('\n') {
            let start = self.at.start;
            self.change(start..start, "\\pard");
        }
        if ["par", "sect", "cell", "nestcell"].contains(&name) {
            self.look_at_list();
        }
        if ["cell", "nestcell", "trowd"].contains(&name) {
            self.lists.end_cell();
        }
        let is_before_number = name == "tab" && self.now.is_number && !self.is_number_begun;
        if self.starts_place(name) || self.shape(name, number) {
            return;
        }
        if !is_before_number && self.letter_of(name) {
            self.is_number_begun = true;
            return;
        }
        let is_on = number != Some(0);
        match name {
            "ansicpg" => self.set_page(number.and_then(|page| u16::try_from(page).ok())),
            "mac" => self.set_page(Some(MAC_ROMAN_CODE_PAGE)),
            "pc" => self.set_page(Some(437)),
            "pca" => self.set_page(Some(850)),
            "deff" => self.default_font = number.unwrap_or_default(),
            "f" => self.font_of_words(number),
            "v" => self.now.is_hidden = is_on,
            "deleted" => self.now.is_deleted = is_on,
            "tab" => {
                self.change(self.at.clone(), NOTHING);
            }
            // The number has the look of its paragraph, if this has begun before it.
            "plain" if self.now.is_number && self.lists.paragraph.is_plain => {
                self.change(self.at.clone(), NOTHING);
            }
            "plain" => {
                self.lists.paragraph.is_plain |= !self.now.is_number;
                self.now.is_hidden = false;
                self.now.is_deleted = false;
                self.now.page = None;
            }
            "pard" => {
                self.now.is_on_new_page = false;
                self.now.entry = Entry::default();
            }
            "pagebb" => self.now.is_on_new_page = is_on,
            // The paragraph has the look of a heading, and WordCraft adds its own.
            "outlinelevel" => self.change(self.at.clone(), NOTHING),
            "ls" => self.now.entry.list(number.unwrap_or_default(), &self.at),
            "ilvl" => self.now.entry.level = number.unwrap_or_default(),
            "li" | "lin" | "fi" => self.now.entry.has_indent = true,
            "titlepg" => self.has_first_page = true,
            "facingp" => self.has_left_pages = true,
            "chdate" | "chdpl" | "chdpa" | "chtime" => self.counts().open_places += 1,
            // A program that does not know the name leaves out the group.
            _ if is_first && is_optional => self.now.place = Place::Nowhere,
            _ => {}
        }
    }

    /// The names that decide about the words of their group.
    fn starts_place(&mut self, name: &str) -> bool {
        self.now.pages = match name {
            "headerf" | "footerf" => Pages::First,
            "headerl" | "footerl" => Pages::Left,
            _ => self.now.pages,
        };
        self.now.place = match name {
            "fonttbl" => Place::Fonts,
            "stylesheet" => Place::Styles,
            "listtable" | "listoverridetable" => Place::Lists,
            "info" => Place::About,
            "header" | "headerr" | "headerf" | "headerl" | "footer" | "footerr" | "footerf"
            | "footerl" => {
                self.start_paragraphs();
                Place::Edge(self.now.pages)
            }
            "footnote" | "annotation" => {
                self.start_paragraphs();
                self.letter('\n');
                self.now.is_note = true;
                return true;
            }
            "shppict" | "mmath" | "result" => return true,
            // Most groups in a formula have no star.
            "moMath" | "moMathPara" => {
                self.now.kind = Kind::Formula;
                self.formula.push(Part::default());
                self.value.clear();
                Place::Formula
            }
            // WordCraft calculates it.
            "fldrslt" if self.field.is_page_number() => {
                self.field.end = Some((self.at.end, true));
                Place::Nowhere
            }
            "fldrslt" => {
                self.now.kind = Kind::Result(self.count());
                return true;
            }
            "upr" => {
                self.change(self.at.clone(), "");
                self.now.replaced = Some(self.now.place);
                Place::Nowhere
            }
            "pict" => {
                self.counts().pictures += 1;
                self.start_picture();
                Place::Picture
            }
            // WordCraft leaves out the whole group, also the picture of the file.
            "object" => {
                self.now.kind = Kind::Object(self.count());
                self.change(self.at.clone(), "");
                return true;
            }
            "field" => {
                self.now.kind = Kind::Field;
                self.field = Field::default();
                return true;
            }
            "fldinst" => Place::Field,
            // Word 97 writes both for the same entry.
            "listtext" | "pntext" if !self.lists.paragraph.has_number => {
                self.change(self.at.clone(), "");
                self.lists.paragraph.has_number = true;
                self.now.is_number = true;
                self.is_number_begun = false;
                return true;
            }
            "pn" => {
                if let Some(around) = self.open.last_mut() {
                    around.entry.is_described = true;
                }
                Place::Nowhere
            }
            "colortbl" | "revtbl" | "rsidtbl" | "generator" | "nonshppict" | "listtext"
            | "pntext" | "pntxta" | "pntxtb" | "pnseclvl" | "bkmkstart" | "bkmkend" | "xe"
            | "tc" | "tcn" | "txe" | "rxe" | "objdata" | "objclass" | "objname" | "objalias"
            | "objsect" | "objtime" | "atnid" | "atnauthor" | "atnref" | "atndate" | "atntime"
            | "atnicn" | "atnparent" | "atrfstart" | "atrfend" | "background" | "template"
            | "private" | "mmathPict" | "mmathPr" | "filetbl" | "xmlnstbl" | "themedata"
            | "colorschememapping" | "latentstyles" | "datastore" => Place::Nowhere,
            // The looks of the parts of a formula.
            name if name.starts_with('m') && name.ends_with("Pr") => Place::Nowhere,
            _ => return false,
        };
        true
    }

    /// The names in a shape, and those that begin one.
    fn shape(&mut self, name: &str, number: Option<i32>) -> bool {
        let form = match name {
            "shp" => Some(Form::Shape),
            "shpgrp" => Some(Form::Group),
            "do" => Some(Form::Old),
            _ => None,
        };
        let at = self.at.clone();
        if let Some(form) = form {
            let around = self.shapes.last();
            let is_flat = self.now.is_note
                || around.is_some_and(|around| around.is_flat || around.form != Form::Group);
            let mut shape = Shape::new(form, is_flat);
            match form {
                Form::Old => shape.old_name(at),
                _ if shape.is_open() => self.change(at, ""),
                _ => {}
            }
            self.counts().shapes += u64::from(form != Form::Group);
            self.shapes.push(shape);
            self.now.kind = Kind::Shape;
            return true;
        }
        let Some(shape) = self.shapes.last_mut() else {
            return false;
        };
        match name {
            "shpinst" => {
                shape.start(at, &mut self.found.changes);
                self.now.kind = Kind::PartsOfShape;
            }
            "sp" => {
                self.property_at = at;
                self.now.place = Place::Setting;
            }
            "sn" => {
                self.name_at = at;
                self.now.place = Place::Name;
            }
            "sv" => {
                self.now.place = Place::Value;
                if self.property == PICTURE {
                    self.change(at, "");
                }
            }
            "shptxt" => {
                shape.text();
                self.start_paragraphs();
                self.letter('\n');
            }
            "dptxbxtext" => {
                shape.old_name(at);
                self.start_paragraphs();
                self.letter('\n');
            }
            // A copy for old programs.
            "shprslt" => {
                self.now.place = Place::Copy;
                if shape.is_open() {
                    self.now.place = Place::Nowhere;
                    self.change(at, HIDDEN);
                }
            }
            _ => {
                shape.place(name, number);
                return false;
            }
        }
        true
    }

    fn value_of_shape(&mut self, name: &str) {
        if name != "pict" {
            return;
        }
        self.now.place = Place::Nowhere;
        if self.property == PICTURE {
            self.start_picture();
            self.now.place = Place::Picture;
            self.now.kind = Kind::PictureOfShape;
            self.counts().pictures += 1;
        } else if let Some(shape) = self.shapes.last_mut() {
            shape.pictures_in_area += 1;
        }
    }

    fn start_picture(&mut self) {
        self.picture = Picture::default();
        self.picture.place = self.at.clone();
    }

    fn letter_of(&mut self, name: &str) -> bool {
        self.letter(match name {
            "par" | "line" | "softline" | "lbr" | "cell" | "nestcell" | "row" | "nestrow"
            | "sect" | "page" | "softpage" | "column" | "softcol" => '\n',
            "tab" => '\t',
            "emdash" => '\u{2014}',
            "endash" => '\u{2013}',
            "bullet" => '\u{2022}',
            "lquote" => '\u{2018}',
            "rquote" => '\u{2019}',
            "ldblquote" => '\u{201c}',
            "rdblquote" => '\u{201d}',
            "emspace" | "enspace" | "qmspace" => ' ',
            _ => return false,
        });
        true
    }

    fn font_of_words(&mut self, number: Option<i32>) {
        self.now.page = self.fonts.get(&number.unwrap_or_default()).copied();
    }

    fn set_page(&mut self, page: Option<u16>) {
        // The number 0 is the page of each computer.
        if let Some(page) = page.filter(|page| *page != 0) {
            self.page = page;
        }
    }

    fn font(&mut self, name: &str, number: Option<i32>) {
        let page = match name {
            "f" => {
                self.end_font();
                self.font = number.unwrap_or_default();
                self.font_at = self.at.end;
                return;
            }
            // Another name, or the file of the font.
            "panose" | "falt" | "fname" | "fontemb" => {
                self.now.place = Place::Nowhere;
                return;
            }
            "fcharset" if number == Some(2) => Some(SIGNS),
            "fcharset" if number == Some(0) => {
                if self.usual_fonts.len() < MOST_FONTS {
                    self.usual_fonts.push(self.at.end);
                }
                Some(self.page)
            }
            // The usual letters of the computer.
            "fcharset" if number == Some(1) => None,
            "fcharset" => number.map(page_of_font),
            "cpg" => number.and_then(|page| u16::try_from(page).ok()),
            _ => return,
        };
        self.has_letters = true;
        self.add_font(page);
    }

    fn add_font(&mut self, page: Option<u16>) {
        let page = page.filter(|page| *page != 0);
        if let Some(page) = page.filter(|_| self.fonts.len() < MOST_FONTS) {
            self.fonts.insert(self.font, page);
        }
    }

    /// Some programs write only the name of a font, for example "Arial CE".
    fn end_font(&mut self) {
        let name = std::mem::take(&mut self.value);
        let name = name.trim().trim_end_matches(';');
        if std::mem::take(&mut self.has_letters) {
            return;
        }
        if FONTS_WITH_SIGNS.iter().any(|font| name.starts_with(font)) {
            self.add_font(Some(SIGNS));
        } else if let Some((_, number)) = LANGUAGES.iter().find(|(end, _)| name.ends_with(end)) {
            self.add_font(charset_code_page(*number));
            let at = self.font_at;
            self.change(at..at, &format!("\\fcharset{number} "));
        }
    }

    /// WordCraft gives some styles its own look, for example another color. The text
    /// has the look of the author beside the number of the style, so another name is
    /// enough.
    fn end_style(&mut self) {
        let name = std::mem::take(&mut self.value).to_ascii_lowercase();
        let known = [
            "heading",
            "title",
            "quote",
            "intense quote",
            "code",
            "html preformatted",
            "plain text",
        ];
        let at = self.style_at.take();
        if let Some(at) = at.filter(|_| known.iter().any(|known| name.trim().starts_with(known))) {
            self.change(at..at, " -");
        }
    }

    fn look_at_list(&mut self) {
        let has_words = self.has_words();
        let lacks_word = self.lists.end_paragraph(self.now.entry, has_words);
        self.counts().open_places += u64::from(lacks_word);
    }

    fn about(&mut self, name: &str, number: Option<i32>) {
        let mut count = |keys: &[&'static str]| {
            for (key, number) in keys.iter().zip(std::iter::repeat(number)) {
                let number = number.filter(|number| *number > 0);
                self.found
                    .properties
                    .extend(number.map(|number| (*key, number.to_string())));
            }
        };
        self.now.place = match name {
            "title" => Place::Property("dc:title"),
            "subject" => Place::Property("dc:subject"),
            "author" => Place::Property("dc:creator"),
            "operator" => Place::Property("meta:last-author"),
            "keywords" => Place::Property("meta:keyword"),
            "doccomm" => Place::Property("dc:description"),
            "category" => Place::Property("cp:category"),
            "company" => Place::Property("extended-properties:Company"),
            "manager" => Place::Property("extended-properties:Manager"),
            "creatim" => Place::Time(super::properties::CREATED),
            "revtim" => Place::Time(super::properties::MODIFIED),
            "printim" => Place::Time("meta:print-date"),
            "nofpages" => return count(&super::properties::PAGES),
            "nofwords" => return count(&["meta:word-count"]),
            "nofchars" => return count(&["meta:character-count"]),
            "upr" => {
                self.now.replaced = Some(self.now.place);
                Place::Nowhere
            }
            "comment" | "hlinkbase" | "buptim" | "userprops" => Place::Nowhere,
            _ => return,
        };
        self.time = [0; 6];
    }

    fn instruction(&mut self, name: &str, number: Option<i32>) {
        if name == "f" {
            self.font_of_words(number);
        }
        let number = number.unwrap_or_default();
        match name {
            "fftype" => self.field.kind = number,
            "ffres" => self.field.result = Some(number),
            "ffdefres" => self.field.default = number,
            "ffl" => self.now.place = Place::Choice,
            // The one of a field in the instruction. Only its result is a part of it.
            "fldinst" => self.now.place = Place::Nowhere,
            "ffname" | "ffdeftext" | "ffformat" | "ffhelptext" | "ffstattext" | "ffentrymcr"
            | "ffexitmcr" | "datafield" => self.now.place = Place::Nowhere,
            _ => {}
        }
    }

    fn part_of_time(&mut self, name: &str, number: Option<i32>) {
        let names = ["yr", "mo", "dy", "hr", "min", "sec"];
        if let Some(part) = names.iter().position(|other| *other == name) {
            self.time[part] = number.unwrap_or_default();
        }
    }
}

/// The file does not say in which time zone, so clients get the numbers in the
/// file. A time that is not possible is an empty text.
fn time([year, month, day, hour, minute, second]: [i32; 6]) -> String {
    let time = jiff::civil::DateTime::new(
        year.try_into().unwrap_or_default(),
        month.try_into().unwrap_or_default(),
        day.try_into().unwrap_or_default(),
        hour.try_into().unwrap_or(-1),
        minute.try_into().unwrap_or(-1),
        second.try_into().unwrap_or(-1),
        0,
    );
    let time = time.ok().filter(|_| year > 0);
    time.map(|time| format!("{time}Z")).unwrap_or_default()
}

/// The code page for the letters of a font. No file has the last one, and nobody knows
/// its letters.
fn page_of_font(letters: i32) -> u16 {
    match letters {
        // On a Mac: Japanese, Korean, simple and traditional Chinese, Hebrew, Arabic,
        // Greek, Turkish, Thai, Central European and Cyrillic.
        78 => 10001,
        79 => 10003,
        80 => 10008,
        81 => 10002,
        83 => 10005,
        84 => 10004,
        85 => 10006,
        86 => 10081,
        87 => 10021,
        88 => 10029,
        89 => 10007,
        // Korean in another order.
        130 => 1361,
        _ => charset_code_page(letters).unwrap_or(u16::MAX),
    }
}

/// The code pages that WordCraft does not know, as far as somebody else does, and those
/// with pairs.
fn encoding(page: u16) -> Option<&'static Encoding> {
    if let 28591..=28606 = page {
        let name = format!("iso-8859-{}", page - 28590);
        return Encoding::for_label(name.as_bytes());
    }
    let name = match page {
        932 | 10001 => "shift_jis",
        936 | 10008 | 20936 | 51936 => "gbk",
        949 | 10003 | 51949 => "euc-kr",
        950 | 10002 => "big5",
        10007 => "x-mac-cyrillic",
        20866 => "koi8-r",
        21866 => "koi8-u",
        51932 => "euc-jp",
        54936 => "gb18030",
        65001 => "utf-8",
        _ => return None,
    };
    Encoding::for_label(name.as_bytes())
}

fn escaped_bytes(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let digits = |byte: &u8| [byte >> 4, byte & 15].map(|digit| char::from(DIGITS[digit as usize]));
    bytes.iter().flat_map(digits).collect()
}

/// Letters as Rich Text, in a group of their own.
fn escaped(text: &str) -> String {
    let mut rich = String::from("{\\uc1");
    for unit in text.encode_utf16() {
        // Old programs show the letter after the number.
        rich += &format!("\\u{}?", unit.cast_signed());
    }
    rich.push('}');
    rich
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use depaper_test_documents::rich_text::{drawn, letter};
    use image::{ImageFormat, Rgb, RgbImage};
    use wordcraft_doc::{Document, InlineObject};

    use super::*;
    use crate::libraries::word::joined;

    fn text(body: &str) -> String {
        let read = read(format!("{{\\rtf1\\ansi {body}}}").as_bytes());
        assert!(read.is_whole);
        read.text
    }

    #[test]
    fn each_language_has_a_code_page() {
        let fonts = "{\\fonttbl{\\f0\\fcharset0 A;}{\\f1\\fcharset204 B;}{\\f2\\fcharset128 C;}}";
        assert_eq!(text(&format!("{fonts}\\'dcber")), "\u{dc}ber");
        let words = "{\\f1\\'e1\\'f3\\'eb}{\\f2 \\'8b\\'e0\\'8a\\'7a}";
        let expected = "\u{431}\u{443}\u{43b}\u{91d1}\u{984d}";
        assert_eq!(text(&format!("{fonts}{words}")), expected);
        assert_eq!(text("\\ansicpg1251\\'e1"), "\u{431}");
        // The one of the default font holds for a font without one.
        let file = "{\\rtf1\\deff1{\\fonttbl{\\f0\\fcharset0 A;}{\\f1\\fcharset204 B;}{\\f3 C;}}\
                    \\'e1{\\f3\\'e1}{\\f0\\'e1}}";
        assert_eq!(read(file.as_bytes()).text, "\u{431}\u{431}\u{e1}");
        assert_eq!(again(file), "\u{431}\u{431}\u{e1}");
    }

    #[test]
    fn letters_of_a_font_are_right_or_have_a_line() {
        for (letters, words, expected, open) in [
            (78, "\\'8b\\'e0\\'8a\\'7a", "\u{91d1}\u{984d}", 0),
            (79, "\\'c7\\'d1", "\u{d55c}", 0),
            (80, "\\'d6\\'d0", "\u{4e2d}", 0),
            (81, "\\'a4\\'a4", "\u{4e2d}", 0),
            (89, "\\'e1\\'80", "\u{431}\u{410}", 0),
            (1, "\\'e1", "\u{e1}", 0),
            // Only on a Mac.
            (78, "a\\'fd", "a\u{fd}", 1),
            (85, "\\'e1", "\u{e1}", 1),
            (86, "\\'e1", "\u{e1}", 1),
            (88, "\\'e1", "\u{e1}", 1),
            (130, "\\'88a", "\u{2c6}a", 1),
            // Nobody knows the number.
            (99, "\\'e1", "\u{e1}", 1),
            (99, "words", "words", 0),
        ] {
            let file = format!(
                "{{\\rtf1{{\\fonttbl{{\\f0 A;}}{{\\f1\\fcharset{letters} B;}}}}\\f1 {words}}}"
            );
            let read = read(file.as_bytes());
            let found = (read.text.as_str(), read.counts.open_places);
            assert_eq!(found, (expected, open), "{letters}");
            assert_eq!(again(&file), expected, "{letters}");
        }
    }

    #[test]
    fn the_name_of_a_font_can_say_which_letters_it_has() {
        let fonts = "{\\fonttbl{\\f0 Arial;}{\\f5 Arial CE;}{\\f1\\fswiss{\\*\\panose 020b}Arial Cyr{\\*\\falt A};}\
                     \\f3 Arial Greek;{\\f4\\fcharset238 Arial Greek;}}";
        let words = "{\\f5\\'b3}{\\f1\\'e1}{\\f0\\'b3}{\\f3\\'e1}{\\f4\\'b3}";
        let expected = "\u{142}\u{431}\u{b3}\u{3b1}\u{142}";
        assert_eq!(text(&format!("{fonts}{words}")), expected);
        assert_eq!(again(&format!("{{\\rtf1{fonts}{words}}}")), expected);
    }

    #[test]
    fn a_code_page_that_the_library_does_not_know_is_read_or_has_a_line() {
        let open = |file: &str| read(file.as_bytes()).counts.open_places;
        for (page, letters, expected) in [
            (
                65001,
                "Gr\\'c3\\'b6\\'c3\n\\'9fe \\u8364\\'e2 a",
                "Gr\u{f6}\u{df}e \u{20ac} a",
            ),
            (20866, "\\'ce\\'c5\\'d4", "\u{43d}\u{435}\u{442}"),
            (28592, "\\'b1 {\\b\\'b3}", "\u{105} \u{142}"),
        ] {
            let file = format!(
                "{{\\rtf1\\ansicpg{page}{{\\fonttbl{{\\f0\\fcharset0 A;}}}}\\f0 {letters}}}"
            );
            assert_eq!(read(file.as_bytes()).text, expected);
            assert_eq!((again(&file), open(&file)), (expected.into(), 0));
            let title = format!("{{\\rtf1\\ansicpg{page}{{\\info{{\\title {letters}}}}}}}");
            let title = read(title.as_bytes()).properties.remove(0).1;
            assert!(expected.starts_with(&title[..2]), "{title}");
        }
        // No UTF-8, and a page for which there is no table.
        assert_eq!(open("{\\rtf1\\ansicpg65001 Gr\\'f6\\'dfe}"), 1);
        assert_eq!(open("{\\rtf1\\ansicpg1361 \\'88a}"), 1);
        assert_eq!(open("{\\rtf1\\ansicpg1361 words}"), 0);
        assert_eq!(open("{\\rtf1\\ansicpg0 Gr\\'f6\\'dfe}"), 0);
    }

    #[test]
    fn a_broken_letter_in_a_number_is_one_of_windows() {
        for (bytes, expected) in [
            ("\\'95", "\u{2022}"),
            ("\\'96", "\u{2013}"),
            ("(\\'83A)", "(\u{30a2})"),
        ] {
            let file = format!(
                "{{\\rtf1{{\\fonttbl{{\\f0 A;}}{{\\f3\\fcharset128 OpenSymbol;}}}}\
                 {{\\listtext\\pard\\plain \\f3 {bytes}\\tab}}\\ls1 One}}"
            );
            let text = read(file.as_bytes()).text;
            assert_eq!(text, format!("{expected}\tOne"));
            assert_eq!(again(&file), text);
        }
    }

    #[test]
    fn letters_are_whole_after_another_number_of_copies() {
        let letters = "\\'c3\\'b6\\'c3\\'9f";
        let field = format!("{{\\field{{\\*\\fldinst MACROBUTTON None {letters}}}}}");
        for copies in ["\\uc0", "\\uc1", "\\uc2"] {
            let file = format!("{{\\rtf1\\ansicpg65001{copies} {letters}{field}}}");
            assert_eq!(read(file.as_bytes()).text, "\u{f6}\u{df}\u{f6}\u{df}");
            assert_eq!(again(&file), "\u{f6}\u{df}\u{f6}\u{df}", "{copies}");
        }
    }

    #[test]
    fn a_sign_is_no_word() {
        let fonts = "{\\fonttbl{\\f0\\fcharset0 A;}{\\f1\\fcharset2 Any;}{\\f2 Wingdings;}}";
        let words = "a{\\f1\\'fc}{\\f2 \\'fc}{\\f1  }{\\f2\\u-3844\\'fc b}{\\f0\\'fc}";
        assert_eq!(
            text(&format!("{fonts}{words}")),
            "a\u{2022}\u{2022}\u{f0fc}\u{2022}\u{fc}"
        );
    }

    #[test]
    fn a_letter_for_old_programs_is_not_read_two_times() {
        assert_eq!(text("a\\u8364?b"), "a\u{20ac}b");
        assert_eq!(text("a\\u8364\\'80b"), "a\u{20ac}b");
        assert_eq!(text("{\\uc0\\u8364 b}\\u8364 ?c"), "\u{20ac}b\u{20ac}c");
        assert_eq!(text("{\\uc2\\u8364 ??c}"), "\u{20ac}c");
        let both = "{\\upr{old}{\\*\\ud{new}}} end";
        assert_eq!(text(both), "new end");
    }

    #[test]
    fn a_word_keeps_its_parts() {
        assert_eq!(
            text("Con{\\b tract}\\par A\\~B\\cell"),
            "Contract\nA\u{a0}B\n"
        );
        assert_eq!(text("a\\-b"), "ab");
    }

    #[test]
    fn what_nobody_sees_is_no_word() {
        assert_eq!(text("a{\\v hidden}{\\deleted old}b"), "ab");
        assert_eq!(text("a{\\*\\unknown words}{\\pict\\pngblip 00}b"), "ab");
        assert_eq!(text("{\\field{\\*\\fldinst REF a}{\\fldrslt 7}}"), "7");
        // The number of the page can be another one now.
        assert_eq!(text("{\\field{\\*\\fldinst PAGE}{\\fldrslt 7}}"), "");
        assert_eq!(
            text("{\\headerf First}{\\headerl Left}{\\header Usual}").trim(),
            "Usual"
        );
        let pages = "\\facingp\\titlepg{\\headerf First}{\\headerl Left}";
        assert_eq!(text(pages).trim(), "First\nLeft");
    }

    #[test]
    fn the_result_of_a_form_is_only_in_its_numbers() {
        let field = |form: &str| {
            format!("a {{\\field{{\\*\\fldinst F{{\\*\\formfield{{{form}}}}}}}{{\\fldrslt}}}} b")
        };
        let list = "{\\*\\ffl One}{\\*\\ffl Two}";
        for (form, expected) in [
            ("\\fftype1\\ffres1".into(), "\u{2612}"),
            ("\\fftype1\\ffres25\\ffdefres1".into(), "\u{2612}"),
            ("\\fftype1\\ffres0\\ffdefres1".into(), "\u{2610}"),
            (format!("\\fftype2\\ffres25\\ffdefres0{list}"), "One"),
            (format!("\\fftype2\\ffres1\\ffdefres0{list}"), "Two"),
            (format!("\\fftype2\\ffres7{list}"), ""),
            ("\\fftype0\\ffres1".into(), ""),
        ] {
            let file = format!("{{\\rtf1 {}}}", field(&form));
            let read = read(file.as_bytes());
            assert_eq!(read.text, format!("a {expected} b"), "{form}");
            assert_eq!(again(&file), format!("a {expected} b"), "{form}");
        }
    }

    /// What WordCraft shows of the file, after the changes for it.
    fn shown(file: &str) -> Document {
        let file = file.as_bytes();
        let mut read = read(file);
        let changed = read.for_word_craft(file).into_owned();
        wordcraft_formats::import("rtf", &changed).unwrap().unwrap()
    }

    fn again(file: &str) -> String {
        let document = shown(file);
        joined(&document, document.shown_stories())
    }

    #[test]
    fn a_field_without_a_result_is_not_empty() {
        for (instruction, result, expected) in [
            ("SYMBOL 169", "{\\fldrslt\\f0}", "\u{a9}"),
            // In the fonts with signs, and once without a place for the result.
            (
                "SYMBOL 252 \\\\f \"Wingdings\" \\\\s 5",
                "{\\fldrslt\\f0}",
                "\u{2713}",
            ),
            ("SYMBOL 254 \\\\f Wingdings", "", "\u{1f5f9}"),
            ("SYMBOL 97 \\\\f \"Webdings\"", "{\\fldrslt}", "\u{2714}"),
            ("SYMBOL 97 \\\\f \"Symbol\"", "{\\fldrslt}", "\u{3b1}"),
            ("MACROBUTTON NoMacro [Your name]", "", "[Your name]"),
            ("GOTOBUTTON Place page 7", "{\\fldrslt}", "page 7"),
            (
                "GOTOBUTTON Place {\\field{\\*\\fldinst PAGEREF Place }{\\fldrslt 8}}",
                "",
                "8",
            ),
            (
                "EQ \\\\o\\\\ad(\\\\s\\\\up 9(above),below)",
                "{\\fldrslt}",
                "above below",
            ),
            ("eq \\\\f(1;2) a", "", "1 2 a"),
        ] {
            let field = format!("{{\\field{{\\*\\fldinst {{ {instruction} }}}}{result}}}");
            let file = format!("{{\\rtf1{{\\fonttbl{{\\f0 Arial;}}}}a {field} b}}");
            let read = read(file.as_bytes());
            assert_eq!(
                (read.text, read.counts.open_places),
                (format!("a {expected} b"), 0)
            );
            assert_eq!(again(&file), format!("a {expected} b"));
        }
        let field = "{\\rtf1 a{\\field{\\*\\fldinst DATE}} \\chdate}";
        assert_eq!(read(field.as_bytes()).counts.open_places, 2);
        for (instruction, result, expected) in [
            ("MERGEFIELD Name", "", 0),
            ("IF 1 = 2 a", " ", 0),
            ("SHAPE", "{\\shp}", 0),
            ("DATE", "", 1),
            ("TIME \\\\@ HH:mm", " ", 1),
            ("SEQ Table", "", 1),
            ("REF a", "", 1),
            ("PAGE", "", 0),
            ("SYMBOL 173 \\\\f Wingdings", "", 1),
            ("SYMBOL 9731", "", 1),
            ("AUTONUM \\\\* Arabic", "", 1),
            ("AUTONUMLGL", " ", 1),
            ("AUTONUMOUT", "", 1),
            ("LISTNUM", "", 1),
            ("LISTNUM", "1)", 0),
            ("GOTOBUTTON Place {\\field{\\*\\fldinst PAGEREF a}}", "", 1),
        ] {
            let field = format!("{{\\field{{\\*\\fldinst {instruction} }}{{\\fldrslt {result}}}}}");
            let file = format!("{{\\rtf1 a{field}}}");
            assert_eq!(
                read(file.as_bytes()).counts.open_places,
                expected,
                "{field}"
            );
        }
    }

    #[test]
    fn a_new_group_replaces_an_old_one() {
        let file = "{\\rtf1 a {\\upr{old}{\\*\\ud{new \\u1489?}}} b}";
        assert_eq!(again(file), "a new \u{5d1} b");
    }

    #[test]
    fn the_last_paragraph_keeps_its_number() {
        let lists = "{\\*\\listtable{\\list{\\listlevel\\levelnfc0\\levelstartat1\
                     {\\leveltext\\'02\\'00.;}{\\levelnumbers\\'01;}}\\listid7}}\
                     {\\*\\listoverridetable{\\listoverride\\listid7\\listoverridecount0\\ls1}}";
        for end in ["", "\\par"] {
            let document = shown(&format!("{{\\rtf1{lists}\\pard\\ls1 One\\par Two{end}}}"));
            let paragraphs = document.body.iter().filter_map(|block| block.as_para());
            let numbered: Vec<bool> = paragraphs
                .map(|paragraph| paragraph.props.numbering.is_some())
                .collect();
            assert_eq!(numbered, [true, true], "{end}");
        }
    }

    /// Two lists, the first one with two levels.
    const LISTS: &str = "{\\*\\listtable\
        {\\list{\\listlevel\\levelnfc0{\\leveltext\\'03\\'a7 \\'00;}{\\levelnumbers\\'03;}\\fi-400\\li800}\
        {\\listlevel\\levelnfc0{\\leveltext\\'03(\\'01);}{\\levelnumbers\\'02;}}\\listid7}\
        {\\list{\\listlevel\\levelnfc23{\\leveltext\\'01\\'95;}{\\levelnumbers;}}\\listid8}}\
        {\\*\\listoverridetable{\\listoverride\\listid7\\ls1}{\\listoverride\\listid8\\ls2}\
        {\\listoverride\\listid7{\\lfolevel\\listoverridestartat\\levelstartat5}\\ls3}}";

    /// The text, and how many entries can have a wrong number.
    fn listed(body: &str) -> (String, u64) {
        let file = format!(
            "{{\\rtf1{{\\fonttbl{{\\f0 Arial;}}{{\\f1\\fcharset2 Symbol;}}}}{LISTS}{body}}}"
        );
        let read = read(file.as_bytes());
        let shown = again(&file);
        let words = |text: &str| {
            let mut words: Vec<_> = text.split_whitespace().map(str::to_owned).collect();
            words.sort();
            words
        };
        assert_eq!(words(&read.text), words(&shown), "{body}");
        assert_eq!(read.counts.open_places, 0, "{body}");
        (shown, read.counts.open_numbers)
    }

    #[test]
    fn the_saved_number_of_an_entry_is_text() {
        for (entry, note) in [
            // LibreOffice writes the number behind the first settings of the paragraph,
            // and Word before them.
            (
                "\\pard\\plain{\\listtext\\pard\\plain  NUMBER\\tab}\\ilvl0\\ls1 \\fi-360\\li720 {TEXT}\\par",
                "",
            ),
            (
                "{\\listtext\\pard\\plain\\f0 NUMBER\\tab}\\pard\\plain\\ls1\\ilvl0 TEXT{\\footnote\\pard\\ls0 Note}\\par",
                "Note",
            ),
            // TextEdit.
            (
                "\\pard\\li720\\fi-720\\ls1\\ilvl0 {\\listtext\tNUMBER\t}TEXT\\par",
                "",
            ),
            (
                "\\pard\\li720\\fi-720\\ls1\\ilvl0{\\listtext\\tab NUMBER\\tab}TEXT\\par",
                "",
            ),
            // Word 6 and WordPad.
            (
                "\\pard{\\pntext\\f0 NUMBER\\tab}{\\*\\pn\\pnlvlbody\\pndec}\\fi-360\\li720 TEXT\\par",
                "",
            ),
            (
                "{\\pntext NUMBER\\tab}\\pard{\\*\\pn\\pnlvlbody\\pndec}TEXT{\\listtext 9}{\\pntext 9}\\par",
                "",
            ),
        ] {
            let entry =
                |number: &str, text: &str| entry.replace("NUMBER", number).replace("TEXT", text);
            let between = "\\pard Between\\par";
            let body = [&entry("\\'a7 1", "One"), between, &entry("\\'a7 2", "Two")];
            let (text, open) = listed(&body.concat());
            let (text, notes) = text.split_once("\n\n").unwrap_or((&text, ""));
            let expected = "\u{a7} 1\tOne\nBetween\n\u{a7} 2\tTwo";
            assert_eq!((text.trim_end(), open), (expected, 0));
            assert_eq!(notes.is_empty(), note.is_empty());
            assert!(notes.contains(note));
        }
    }

    #[test]
    fn a_saved_number_is_right_in_a_header_and_in_a_cell() {
        let entry =
            |number: &str| format!("\\pard{{\\listtext {number}\\tab}}\\intbl\\ls1\\ilvl1 Words");
        let row = format!(
            "\\trowd\\cellx2000\\cellx4000{}\\cell{}\\cell\\row",
            entry("1.2.3"),
            entry("1.2.4")
        );
        let header = format!("{{\\header{}\\par}}", entry("7.").replace("\\intbl", ""));
        let (text, open) = listed(&format!("{header}{row}\\pard End\\par"));
        for number in ["1.2.3\tWords", "1.2.4\tWords", "7.\tWords"] {
            assert_eq!(text.matches(number).count(), 1, "{text}");
        }
        assert_eq!(open, 0);
    }

    #[test]
    fn a_saved_bullet_is_a_real_one() {
        let bullet =
            "\\pard{\\pntext\\f1\\'B7\\tab}{\\*\\pn\\pnlvlblt\\pnf1{\\pntxtb\\'B7}}\\f0 One\\par";
        assert_eq!(listed(bullet), ("\u{2022}\tOne".into(), 0));
        let bullet = "\\pard\\plain{\\listtext\\pard\\plain\\f1 \\'b7\\tab}\\ls2 One\\par";
        assert_eq!(listed(bullet), ("\u{2022}\tOne".into(), 0));
    }

    #[test]
    fn an_entry_with_a_saved_number_keeps_its_indent() {
        let indent = |settings: &str| {
            let body = format!("\\pard{{\\listtext 1.\\tab}}\\ls1{settings} One\\par");
            let document = shown(&format!("{{\\rtf1{LISTS}{body}}}"));
            let paragraph = document.body.iter().find_map(|block| block.as_para());
            let settings = &paragraph.unwrap().props;
            assert!(settings.numbering.is_none());
            (settings.indent_left, settings.indent_first)
        };
        assert_eq!(indent("\\fi-200\\li600"), (Some(30.0), Some(-10.0)));
        // Those of the level, or the usual ones.
        assert_eq!(indent(""), (Some(40.0), Some(-20.0)));
        assert_eq!(indent("\\ilvl1"), (Some(72.0), Some(-18.0)));
    }

    #[test]
    fn a_number_that_can_be_wrong_is_counted() {
        for (body, expected) in [
            // WordCraft counts these in the right way.
            (
                "\\pard\\ls1 One\\par Two\\par\\ilvl1 Three\\par\\pard\\ls1 Four\\par",
                0,
            ),
            (
                "\\pard\\ls2 One\\par\\pard Between\\par\\pard\\ls2 Two\\par",
                0,
            ),
            ("\\pard\\ls1 One{\\footnote\\pard Note}\\par Two\\par", 0),
            // The list goes on after other text, in another list and in a cell.
            (
                "\\pard\\ls1 One\\par\\pard Between\\par\\pard\\ls1 Two\\par Three\\par",
                1,
            ),
            ("\\pard\\ls2 One\\par\\pard\\ls1 Two\\par", 1),
            (
                "\\trowd\\cellx2000\\cellx4000\\pard\\intbl\\ls1 One\\cell Two\\cell\\row\\pard End",
                1,
            ),
            (
                "\\pard{\\listtext 1.}\\ls1 One\\par\\pard\\ls1 Two{\\footnote\\pard Note}\\par",
                1,
            ),
            ("\\pard{\\listtext 1.}\\ls1 One\\par Two\\par", 1),
            ("\\pard\\ls1 One\\par{\\listtext 2.}Two\\par", 1),
            // It begins at another number, or the file does not have it.
            ("\\pard\\ls3 One\\par", 1),
            ("\\pard\\ls9 One\\par", 1),
            ("\\pard\\ls0 One\\par", 0),
            (
                "{\\*\\listoverridetable{\\listoverride\\listid8\\ls0}}\\pard\\ls0 One\\par",
                0,
            ),
            // Word 6 and WordPad.
            (
                "\\pard{\\*\\pn\\pnlvlbody\\pndec}One\\par Two\\par\\pard Three\\par",
                2,
            ),
            ("\\pard{\\*\\pn\\pnlvlcont}One\\par", 0),
            // The saved number is empty.
            ("\\pard{\\listtext\\tab}\\ls1 One\\par", 1),
            ("\\pard{\\listtext\\tab}\\ls9 One\\par", 1),
            ("\\pard{\\listtext\\tab}\\ls2 One\\par", 0),
            ("\\pard{\\listtext\\tab}\\ls0 One\\par", 0),
            ("\\pard{\\listtext\\bullet\\tab}\\ls1 One\\par", 0),
            (
                "\\pard{\\pntext\\tab}{\\*\\pn\\pnlvlbody\\pndec}One\\par",
                1,
            ),
        ] {
            assert_eq!(listed(body).1, expected, "{body}");
        }
    }

    #[test]
    fn only_a_level_that_word_craft_knows_is_without_a_line() {
        let own = "{\\leveltext\\leveltemplateid7\\'02\\'01.;}";
        // The first level, the second one, and what the list says of both.
        for (first, second, list, number) in [
            ("", own, "", Some("1.")),
            (
                "",
                "\\levelnfcn4{\\leveltext\\'03(\\'01);}",
                "",
                Some("(a)"),
            ),
            (
                "",
                "{\\leveltext\\'05\\'a7 \\'00.\\'01;}\\levellegal0\\levelnorestart0\\levelold0\\caps0",
                "\\listsimple0\\listhybrid{\\listname ;}",
                Some("\u{a7} 1.1"),
            ),
            // Other signs than WordCraft shows.
            ("", "{\\leveltext\\'03\\'00-\\'01;}", "", None),
            ("", "{\\leveltext\\'02\\'00.;}", "", None),
            ("", "{\\leveltext\\'04Note;}", "", None),
            ("", "{\\leveltext\\'0aParagraph\\'01;}", "", None),
            ("", "{\\leveltext\\'02\\'01%;}", "", None),
            ("", "", "", None),
            // Another count, in this level or in the one that it shows.
            ("", &format!("{own}\\levelnorestart1"), "", None),
            ("", &format!("{own}\\levelstartat-1"), "", None),
            ("", &format!("{own}\\levelnfc4\\caps"), "", None),
            ("", &format!("{own}\\levelnfc60"), "", None),
            ("", &format!("{own}\\levelnew"), "", None),
            ("", "{\\leveltext\\'03\\'00.\\'01;}\\levellegal1", "", None),
            ("\\levelnew2", "{\\leveltext\\'03\\'00.\\'01;}", "", None),
            ("\\levelnfc23", "{\\leveltext\\'03\\'00.\\'01;}", "", None),
            ("\\levelnfc60", "{\\leveltext\\'03\\'00.\\'01;}", "", None),
            ("\\levelnew2", own, "", Some("1.")),
            ("", own, "\\listrestarthdn1", None),
            ("", own, "\\liststyleid9", None),
        ] {
            let file = format!(
                "{{\\rtf1{{\\*\\listtable{{\\list{{\\listlevel\\levelnfc0{{\\leveltext\\'01\\'00;}}{first}}}\
                 {{\\listlevel\\levelnfc0{second}}}{list}\\listid1}}}}\
                 {{\\*\\listoverridetable{{\\listoverride\\listid1\\ls1}}}}\\pard\\ls1\\ilvl1 One\\par}}"
            );
            let open = read(file.as_bytes()).counts.open_numbers;
            assert_eq!(open, u64::from(number.is_none()), "{first} {second} {list}");
            // The same with the two tables in the other order.
            let [start, lists, numbers] = ["{\\*\\listtable", "{\\*\\listoverridetable", "\\pard"]
                .map(|part| file.find(part).unwrap());
            let file = [
                &file[..start],
                &file[lists..numbers],
                &file[start..lists],
                &file[numbers..],
            ];
            let file = file.concat();
            let open = read(file.as_bytes()).counts.open_numbers;
            assert_eq!(open, u64::from(number.is_none()), "{file}");
            if let Some(number) = number {
                assert_eq!(label(&file), number, "{second}");
            }
        }
        // Without levels, or with less than the entry needs.
        for list in ["", "{\\listlevel\\levelnfc0{\\leveltext\\'01\\'00;}}"] {
            let file = format!(
                "{{\\rtf1{{\\*\\listtable{{\\list{list}\\listid1}}}}\
                 {{\\*\\listoverridetable{{\\listoverride\\listid1\\ls1}}}}\\pard\\ls1\\ilvl1 One\\par}}"
            );
            assert_eq!(read(file.as_bytes()).counts.open_numbers, 1, "{list}");
        }
    }

    /// The number that WordCraft shows for the first paragraph.
    fn label(file: &str) -> String {
        let document = shown(file);
        let mut paragraphs = document.body.iter().filter_map(|block| block.as_para());
        let entry = paragraphs.next().unwrap().props.numbering.unwrap();
        let mut counters = wordcraft_doc::numbering::Counters::default();
        let label = counters.next_label(&document.numbering, entry.num, entry.level);
        label.unwrap().0
    }

    #[test]
    fn a_level_without_a_sign_shows_nothing() {
        let file = |body: &str| {
            format!(
                "{{\\rtf1{{\\*\\listtable{{\\list{{\\listlevel\\levelnfc0{{\\leveltext\\'00;}}}}\
                 {{\\listlevel\\levelnfc0{{\\leveltext\\'03\\'00.\\'01;}}}}\\listid1}}}}\
                 {{\\*\\listoverridetable{{\\listoverride\\listid1\\ls1}}}}{body}}}"
            )
        };
        let one = file("\\pard\\ls1 One\\par");
        let paragraph = shown(&one)
            .body
            .iter()
            .find_map(|block| block.as_para().cloned());
        assert!(paragraph.unwrap().props.numbering.is_none());
        assert_eq!(read(one.as_bytes()).counts, Counts::default());
        // WordCraft does not count the first two.
        let next = file("\\pard\\ls1 One\\par Two\\par\\pard\\ls1\\ilvl1 Three\\par");
        assert_eq!(read(next.as_bytes()).counts.open_numbers, 1);
    }

    /// Red at the left and blue at the right, 10 points wide and 4 high.
    fn half_red(kind: &str, form: ImageFormat) -> String {
        let color = |x, _| Rgb(if x < 5 { [255, 0, 0] } else { [0, 0, 255] });
        let mut content = Cursor::new(Vec::new());
        let picture = RgbImage::from_fn(10, 4, color);
        picture.write_to(&mut content, form).unwrap();
        drawn(kind, content.get_ref())
    }

    #[test]
    fn what_was_cut_from_a_picture_is_not_in_the_document() {
        let picture = half_red("pngblip", ImageFormat::Png);
        let cut = |words: &str| picture.replace("\\picscalex100", &format!("\\picscalex50{words}"));
        // The picture is 1134 wide.
        let right = "\\piccropr567\\piccropl-20";
        let shape = |sides: &str| {
            format!(
                "{{\\shp{{\\*\\shpinst\\shpleft0\\shptop0\\shpright600\\shpbottom400\
                 {{\\sp{{\\sn shapeType}}{{\\sv 75}}}}{{\\sp{{\\sn pib}}{{\\sv {picture}}}}}{sides}}}}}"
            )
        };
        let member = format!(
            "{{\\shpgrp{{\\*\\shpinst\\shpleft0\\shptop0\\shpright600\\shpbottom400{}}}}}",
            shape("{\\sp{\\sn cropFromRight}{\\sv 32768}}")
        );
        let old_copy = |picture: &str| {
            format!(
                "{{\\shp{{\\*\\shpinst\\shpleft0\\shptop0\\shpright600\\shpbottom400\
                 {{\\sp{{\\sn shapeType}}{{\\sv 187}}}}}}{{\\shprslt\\par\\pard {picture}\\par}}}}"
            )
        };
        for (body, points, size) in [
            (picture.clone(), (10, 4), Some((56.7, 56.7))),
            (cut("\\piccropb-9"), (10, 4), Some((28.35, 56.7))),
            (cut(right), (5, 4), Some((14.2, 56.7))),
            (cut("\\piccropt567"), (10, 2), Some((28.35, 28.4))),
            (shape(""), (10, 4), None),
            (
                shape("{\\sp{\\sn cropFromRight}{\\sv 32768}}"),
                (5, 4),
                None,
            ),
            (member, (5, 4), None),
            // The shape and its picture say that another part is cut away.
            (
                shape("{\\sp{\\sn cropFromTop}{\\sv 32768}}")
                    .replace("\\picscalex100", "\\piccropr567\\picscalex100"),
                (5, 2),
                None,
            ),
            // Larger than WordCraft makes a picture.
            (
                cut(right).replace("\\picscalex50", "\\picscalex1500"),
                (5, 4),
                Some((425.3, 56.7)),
            ),
            (
                picture.replace("\\picwgoal1134", "\\picwgoal100\\picscalex2000"),
                (10, 4),
                Some((100.0, 56.7)),
            ),
            // The copy of a shape that WordCraft does not know.
            (old_copy(&cut(right)), (5, 4), None),
        ] {
            let document = shown(&format!("{{\\rtf1 a{body}}}"));
            let media: Vec<_> = document.media.values().collect();
            assert_eq!(media.len(), 1, "{body}");
            let picture = image::load_from_memory(media[0]).unwrap().to_rgb8();
            assert_eq!(picture.dimensions(), points, "{body}");
            let is_blue = picture.pixels().any(|point| point[2] > 200);
            assert_eq!(is_blue, points.0 == 10);
            let mut sizes = Vec::new();
            document.objects_in_reading_order(&mut |object| {
                if let InlineObject::Image { w, h, .. } = object {
                    sizes.push((*w, *h));
                }
            });
            if let Some((width, height)) = size {
                let (w, h) = sizes[0];
                assert!(
                    (w - width).abs() < 0.1 && (h - height).abs() < 0.1,
                    "{sizes:?}"
                );
            }
        }
        // Nobody can cut them, so the line about pictures counts them.
        let drawing = drawn("wmetafile8", b"").replace("\\picwgoal", "\\piccropr9\\picwgoal");
        for body in [
            drawing,
            cut("\\piccropr1134"),
            cut(right).replace("8950", "0000"),
        ] {
            let file = format!("{{\\rtf1 a{body}}}");
            assert_eq!(read(file.as_bytes()).counts.pictures, 1);
            assert!(shown(&file).media.is_empty(), "{body}");
            let file = format!("{{\\rtf1 a{}}}", old_copy(&body));
            let counts = read(file.as_bytes()).counts;
            assert_eq!((counts.copies, counts.pictures), (1, 0));
            assert!(shown(&file).media.is_empty(), "{body}");
        }
    }

    #[test]
    fn a_heading_has_only_the_look_and_the_signs_of_the_file() {
        // As LibreOffice writes it.
        let empty = "{\\listlevel\\levelnfc255{\\leveltext \\'00;}{\\levelnumbers;}}";
        // Without a kind of the number, it is a usual one.
        let numbered = "{\\listlevel{\\leveltext \\'01\\'00;}{\\levelnumbers\\'01;}}";
        let word = "{\\listlevel\\levelnfc255{\\leveltext \\'07Article;}{\\levelnumbers;}}";
        let file = format!(
            "{{\\rtf1{{\\stylesheet{{\\s0 Normal;}}{{\\s1\\sbasedon0\\outlinelevel0\\b heading 1;}}}}\
             {{\\*\\listtable{{\\list{empty}\\listid1}}{{\\list{numbered}{empty}{word}\\listid2}}}}\
             {{\\*\\listoverridetable{{\\listoverride\\listid1\\ls1}}{{\\listoverride\\listid2\\ls2}}}}\
             \\pard\\s1\\ilvl0\\outlinelevel0\\ls1\\b\\fs36 Bold\\par\\pard\\plain\\ls2 One\\par\
             \\pard\\ls2\\ilvl1 Second\\par\\pard\\ilvl2\\ls2{{Third}}{{\\par}}}}"
        );
        let document = shown(&file);
        let paragraphs: Vec<_> = document
            .body
            .iter()
            .filter_map(|block| block.as_para())
            .collect();
        let has_number = |place: usize| paragraphs[place].props.numbering.is_some();
        assert_eq!([0, 1, 2, 3].map(has_number), [false, true, false, false]);
        // The word of the third level is nowhere.
        assert_eq!(read(file.as_bytes()).counts.open_places, 1);
        assert_eq!(paragraphs[0].props.style, None);
        let look = &paragraphs[0].runs[0].props;
        assert_eq!((look.bold, look.size), (Some(true), Some(18.0)));
    }

    #[test]
    fn a_section_behind_a_new_page_begins_on_it() {
        let file = "{\\rtf1 a\\par\\pard\\pagebb x\\par \\sect\\sectd\\sbknone\\pard b\\par}";
        let on_new_page = |file: &str| {
            let document = shown(file);
            let paragraphs = document.body.iter().filter_map(|block| block.as_para());
            paragraphs
                .filter(|paragraph| paragraph.props.page_break_before == Some(true))
                .count()
        };
        assert_eq!(on_new_page(file), 1);
        assert_eq!(on_new_page(&file.replace("x\\par ", "x\\par y")), 2);
    }

    #[test]
    fn a_formula_is_one_line() {
        let formula = |parts: &str| format!("{{\\rtf1 a {{\\mmath{{\\*\\moMath {parts}}}}} b}}");
        for (parts, expected) in [
            ("{\\mr x}{\\mr =1}", "x=1"),
            ("{\\mf{\\mnum{\\mr 1}}{\\mden{\\mr 10}}}", "1/(10)"),
            ("{\\msSup{\\me{\\mr ab}}{\\msup{\\mr 2}}}", "(ab)^2"),
            (
                "{\\md{\\mdPr{\\mbegChr [}{\\mendChr ]}}{\\me{\\mr a}}{\\me{\\mr b}}}",
                "[a|b]",
            ),
            (
                "{\\mnary{\\mnaryPr{\\mchr \\u8721?}}{\\msub{\\mr k=1}}{\\msup{\\mr n}}{\\me{\\mr k}}}",
                "\u{2211}_(k=1)^n k",
            ),
            ("{\\mrad{\\mdeg}{\\me{\\mr 2x}}}", "\u{221a}(2x)"),
            (
                "{\\mf{\\mfPr{\\mtype noBar}}{\\mnum{\\mr n}}{\\mden{\\mr k}}}",
                "n\u{a6}k",
            ),
            (
                "{\\macc{\\maccPr{\\mchr \\u8407?}}{\\me{\\mr a}}}",
                "a\u{20d7}",
            ),
            ("{\\mbar{\\mbarPr{\\mpos top}}{\\me{\\mr x}}}", "x\u{305}"),
        ] {
            let file = formula(parts);
            assert_eq!(read(file.as_bytes()).text, format!("a {expected} b"));
            assert_eq!(again(&file), format!("a {expected} b"));
        }
        // Word writes the Greek letters of a formula in a font of their own.
        let greek = "{\\rtf1{\\fonttbl{\\f1\\fcharset161 Cambria Math Greek;}}\
                     {\\mmath{\\*\\moMath {\\f1{\\mr \\'f0}}{\\mr r}}}}";
        assert_eq!(read(greek.as_bytes()).text, "\u{3c0}r");
        assert_eq!(again(greek), "\u{3c0}r");
    }

    /// The place and the size of each shape on the page.
    fn shapes(document: &Document) -> Vec<(f32, f32, f32, f32)> {
        let mut shapes = Vec::new();
        document.objects_in_reading_order(&mut |object| {
            if let InlineObject::Shape { w, h, float, .. } = object {
                shapes.push((float.x, float.y, *w, *h));
            }
        });
        shapes
    }

    #[test]
    fn a_form_that_word_craft_does_not_know_is_a_box() {
        let place = "\\shpleft200\\shptop400\\shpright2200\\shpbottom1400";
        for (parts, words) in [
            (
                "{\\sp{\\sn shapeType}{\\sv 187}}{\\shptxt Star\\par}",
                "Star",
            ),
            ("{\\shptxt None\\par}", "None"),
            (
                "{\\sp{\\sn shapeType}{\\sv 136}}{\\sp{\\sn gtextUNICODE}{\\sv Draft}}",
                "Draft",
            ),
        ] {
            let file =
                format!("{{\\rtf1 a{{\\shp{{\\*\\shpinst{place}{parts}}}{{\\shprslt old}}}}}}");
            let read = read(file.as_bytes());
            assert_eq!((read.counts.shapes, read.text.contains(words)), (1, true));
            assert!(again(&file).contains(words), "{words}");
            assert_eq!(shapes(&shown(&file)), [(10.0, 20.0, 100.0, 50.0)]);
        }
    }

    #[test]
    fn a_level_line_is_a_flat_rectangle() {
        let line = |bottom: i32| {
            format!(
                "{{\\rtf1 a{{\\shp{{\\*\\shpinst\\shpleft200\\shptop400\\shpright2200\\shpbottom{bottom}\
                 {{\\sp{{\\sn shapeType}}{{\\sv 20}}}}}}}}}}"
            )
        };
        assert_eq!(shapes(&shown(&line(400))), [(10.0, 20.0, 100.0, 1.0)]);
        // Another one stays a loss.
        assert_eq!(read(line(900).as_bytes()).counts.shapes, 1);
        assert_eq!(shapes(&shown(&line(900))), []);
        let old = "{\\rtf1 a{\\*\\do\\dobxpage\\dobypage\\dpline\\dpptx0\\dppty0\\dpptx2000\\dppty0\\dpx200\
                   \\dpy400\\dpxsize2000\\dpysize0}}";
        assert_eq!(shapes(&shown(old)), [(10.0, 20.0, 100.0, 1.0)]);
    }

    #[test]
    fn a_member_of_a_group_keeps_its_place() {
        let area = |start: &str, [left, top, right, bottom]: [i32; 4]| {
            let edges = [
                ("Left", left),
                ("Top", top),
                ("Right", right),
                ("Bottom", bottom),
            ];
            edges
                .map(|(edge, value)| format!("{{\\sp{{\\sn {start}{edge}}}{{\\sv {value}}}}}"))
                .concat()
        };
        let member = |place, words: &str| {
            let place = area("rel", place);
            format!("{{\\shp{{\\*\\shpinst{place}{{\\shptxt {words}\\par}}}}}}")
        };
        let inner = format!(
            "{{\\shpgrp{{\\*\\shpinst{}{}{}}}}}",
            area("rel", [500, 500, 1000, 1000]),
            area("group", [0, 0, 10, 10]),
            member([0, 0, 5, 10], "Inner")
        );
        let file = format!(
            "{{\\rtf1 a{{\\shpgrp{{\\*\\shpinst\\shpleft1000\\shptop2000\\shpright3000\\shpbottom4000\
             \\shpbxpage\\shpbypage{}{}{inner}}}{{\\shprslt old}}}}b}}",
            area("group", [0, 0, 1000, 1000]),
            member([0, 0, 500, 250], "Outer"),
        );
        let read = read(file.as_bytes());
        assert_eq!((read.counts.shapes, read.is_whole), (2, true));
        let words = again(&file);
        assert!(
            words.contains("Outer") && words.contains("Inner"),
            "{words}"
        );
        assert!(!words.contains("old") && !words.contains("Left"), "{words}");
        let expected = [(50.0, 100.0, 50.0, 25.0), (100.0, 150.0, 25.0, 50.0)];
        assert_eq!(shapes(&shown(&file)), expected);
    }

    #[test]
    fn a_shape_in_a_note_or_in_another_one_is_text() {
        let shape = |parts: &str| {
            format!(
                "{{\\shp{{\\*\\shpinst{{\\sp{{\\sn shapeType}}{{\\sv 202}}}}{{\\shptxt {parts}\\par}}}}}}"
            )
        };
        let file = format!(
            "{{\\rtf1 a{{\\footnote N {}}}{}}}",
            shape("Note"),
            shape(&shape("Deep"))
        );
        let words = again(&file);
        assert!(words.contains("Note") && words.contains("Deep"), "{words}");
        assert!(
            !words.contains("shapeType") && !words.contains("202"),
            "{words}"
        );
    }

    #[test]
    fn an_old_text_box_is_a_new_one() {
        let one = "\\dptxbx{\\dptxbxtext\\pard One\\par}\\dpx200\\dpy400\\dpxsize2000\\dpysize1000";
        let file = |parts: &str| format!("{{\\rtf1 a{{\\*\\do\\dobxpage\\dobypage{parts}}}b}}");
        assert_eq!(shapes(&shown(&file(one))), [(10.0, 20.0, 100.0, 50.0)]);
        assert!(again(&file(one)).contains("One"));
        let two = format!(
            "\\dpgroup\\dpcount2{one}{}\\dpendgroup",
            one.replace("One", "Two")
        );
        let words = again(&file(&two));
        assert!(words.contains("One") && words.contains("Two"), "{words}");
    }

    #[test]
    fn a_picture_stays_with_its_shape_and_its_file() {
        let picture = drawn("pngblip", &depaper_test_documents::office::picture());
        let place = "\\shpleft200\\shptop400\\shpright2200\\shpbottom1400";
        let shape = format!(
            "{{\\shp{{\\*\\shpinst{place}{{\\sp{{\\sn shapeType}}{{\\sv 75}}}}\
             {{\\sp{{\\sn pib}}{{\\sv {picture}}}}}{{\\sp{{\\sn pibName}}{{\\sv Name}}}}}}}}"
        );
        let object = format!("{{\\object\\objemb{{\\*\\objdata 0102}}{{\\result {picture}}}}}");
        let empty = "{\\object\\objemb{\\*\\objdata 0102}{\\result}}";
        let file = format!("{{\\rtf1 a{shape}{object}{empty}b}}");
        let read = read(file.as_bytes());
        assert_eq!(
            (
                read.counts.pictures,
                read.counts.shapes,
                read.counts.objects
            ),
            (2, 1, 1)
        );
        let document = shown(&file);
        assert_eq!(shapes(&document), [(10.0, 20.0, 100.0, 50.0)]);
        let mut sizes = Vec::new();
        document.objects_in_reading_order(&mut |object| {
            if let InlineObject::Image { w, h, .. } = object {
                sizes.push((*w, *h));
            }
        });
        assert_eq!(sizes.len(), 2);
        assert_eq!(sizes[0], (100.0, 50.0));
        assert!(!again(&file).contains("Name"));
    }

    #[test]
    fn the_properties_have_the_usual_names() {
        let about = "{\\info{\\title A \\'dc}{\\author Erika}{\\creatim\\yr2013\\mo12\\dy23\\hr10\
                     \\min15}{\\revtim\\yr0}{\\*\\company C}{\\nofpages3}{\\upr{\\subject old}\
                     {\\*\\ud{\\subject \\u1489?}}}}text";
        let file = format!("{{\\rtf1 {about}}}");
        let read = read(file.as_bytes());
        assert_eq!(read.text, "text");
        let expected = [
            ("dc:title", "A \u{dc}"),
            ("dc:creator", "Erika"),
            ("dcterms:created", "2013-12-23T10:15:00Z"),
            ("dcterms:modified", ""),
            ("extended-properties:Company", "C"),
            ("meta:page-count", "3"),
            ("xmpTPg:NPages", "3"),
            ("dc:subject", "\u{5d1}"),
        ];
        assert_eq!(
            read.properties,
            expected.map(|(key, value)| (key, value.to_owned()))
        );
    }

    #[test]
    fn a_damaged_file_ends() {
        let letter = letter().content;
        assert!(read(letter.as_bytes()).is_whole);
        for length in 0..letter.len() {
            let read = read(&letter.as_bytes()[..length]);
            assert!(!read.is_whole, "{length}");
        }
        let deep = "{".repeat(1_000_000) + "words" + &"}".repeat(1_000_000);
        let read = read(deep.as_bytes());
        assert_eq!((read.text.as_str(), read.is_whole), ("words", true));
        // The parts of the last picture are too deep.
        let shape = "{\\shp{\\*\\shpinst{\\sp{\\sn pib}{\\sv{\\pict{\\*\\blipuid a}a}}}}}";
        for depth in DEEPEST - 8..DEEPEST {
            let deep = "{".repeat(depth) + shape + &"}".repeat(depth);
            assert!(super::read(deep.as_bytes()).is_whole);
        }
    }
}
