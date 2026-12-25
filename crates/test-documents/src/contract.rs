//! A contract whose paragraphs have numbers, as Word and other programs write it.
//! Usual text stands between the entries of its lists, so a program that does not
//! know which entries belong together shows wrong numbers.

use crate::office::{Parts, frame, links, part};
use crate::rich_text::HEAD;

/// The levels of each list: the kind of the number in both formats, and its text.
const LISTS: [&[(&str, u8, &str)]; 4] = [
    &[
        ("decimal", 0, "\u{a7} %1"),
        ("decimal", 0, "(%2)"),
        ("decimal", 0, "%1.%2.%3"),
    ],
    &[("upperLetter", 3, "%1.")],
    &[("upperRoman", 1, "%1.")],
    &[("bullet", 23, "\u{f0b7}")],
];

/// The list and the level, the number that the file has as text, and the words.
type Paragraph = (Option<(usize, usize)>, &'static str, &'static str);

const PARAGRAPHS: [Paragraph; 22] = [
    (None, "", "Mietvertrag"),
    (Some((0, 0)), "\u{a7} 1", "Mietsache"),
    (None, "", "Vermietet wird eine erfundene Wohnung."),
    (Some((0, 1)), "(1)", "Die Wohnung hat drei Zimmer."),
    (Some((0, 2)), "1.1.1", "Das erste Zimmer hat einen Balkon."),
    (None, "", "Der Balkon ist klein."),
    (Some((0, 2)), "1.1.2", "Das zweite Zimmer hat keinen."),
    (None, "", "Zur Wohnung geh\u{f6}rt ein Keller."),
    (Some((0, 1)), "(2)", "Der Keller ist trocken."),
    (Some((0, 0)), "\u{a7} 2", "Mietzeit"),
    (None, "", "Der Vertrag beginnt am 1. Mai."),
    (Some((0, 1)), "(1)", LONG),
    (None, "", "Eine Verl\u{e4}ngerung ist m\u{f6}glich."),
    (
        Some((0, 1)),
        "(2)",
        "Die K\u{fc}ndigung braucht einen Brief.",
    ),
    (Some((0, 0)), "\u{a7} 3", "Miete"),
    (None, "", "Anlagen"),
    (Some((1, 0)), "A.", "\u{dc}bergabe"),
    (Some((1, 0)), "B.", "Hausordnung"),
    // Another list without a word between them.
    (Some((2, 0)), "I.", "Vermieter"),
    (Some((2, 0)), "II.", "Mieter"),
    (Some((3, 0)), "\u{f0b7}", "Schl\u{fc}ssel"),
    (Some((3, 0)), "\u{f0b7}", "Z\u{e4}hlerstand"),
];

/// It needs a second line on the page.
const LONG: &str = "Der Vertrag endet nach zwei Jahren, wenn ihn niemand verl\u{e4}ngert, und \
                    die Wohnung ist dann in dem Zustand, in dem sie am ersten Tag war.";

/// The entries in the cells of a table behind the text. They go on with the list of
/// the appendix.
const CELLS: [Paragraph; 2] = [
    (Some((1, 0)), "C.", "Grundriss"),
    (Some((1, 0)), "D.", "Energieausweis"),
];

/// How far a level stands from the edge, and the room for its number.
fn indent((_, level): (usize, usize)) -> (usize, usize) {
    ((level + 1) * 720, if level == 2 { 720 } else { 480 })
}

/// The program that wrote the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    /// It writes a number before the settings of the paragraph.
    Word,
    /// It writes a number behind the first settings, with a blank before it.
    LibreOffice,
    /// It knows no table of lists.
    WordPad,
}

/// The words of the pages, line by line.
#[must_use]
pub fn lines() -> Vec<String> {
    PARAGRAPHS
        .iter()
        .chain(&CELLS)
        .map(|(_, number, words)| {
            let number = number.replace('\u{f0b7}', "\u{2022}");
            format!("{number} {words}").trim().to_owned()
        })
        .collect()
}

/// A letter as Rich Text, for programs with and without the letters of Unicode.
fn escaped(text: &str) -> String {
    let letters = text.chars().map(|letter| match u32::from(letter) {
        0xf0b7 => "\\f6\\'b7".into(),
        code @ 0x80.. => format!("\\u{code}\\'{code:02x}"),
        _ => letter.to_string(),
    });
    letters.collect()
}

#[must_use]
pub fn rich_text(program: Program) -> String {
    let level = |list: usize, (level, (_, kind, text)): (usize, &(&str, u8, &str))| {
        // The numbers are the levels, and their places follow the text.
        let mut letters = String::new();
        let mut places = String::new();
        let mut count = 0;
        let mut rest = text.chars();
        while let Some(letter) = rest.next() {
            count += 1;
            if letter == '%' {
                let number = rest.next().and_then(|number| number.to_digit(10));
                letters += &format!("\\'{:02x}", number.unwrap_or(1) - 1);
                places += &format!("\\'{count:02x}");
            } else if letter == '\u{f0b7}' {
                letters += "\\u-3913 ?";
            } else {
                letters += &escaped(&letter.to_string());
            }
        }
        let (left, hanging) = indent((list, level));
        let font = if *kind == 23 { "\\f6" } else { "" };
        format!(
            "{{\\listlevel\\levelnfc{kind}\\leveljc0\\levelstartat1\\levelfollow0\
             {{\\leveltext\\'{count:02x}{letters};}}{{\\levelnumbers{places};}}{font}\\fi-{hanging}\\li{left}}}"
        )
    };
    let tables = LISTS.iter().enumerate().map(|(list, levels)| {
        let levels: String = levels
            .iter()
            .enumerate()
            .map(|part| level(list, part))
            .collect();
        format!("{{\\list{levels}\\listid{0}}}", list + 1)
    });
    let tables: String = tables.collect();
    let numbers = (1..=LISTS.len())
        .map(|list| format!("{{\\listoverride\\listid{list}\\listoverridecount0\\ls{list}}}"));
    let numbers: String = numbers.collect();
    let paragraph = |(list, number, words): &Paragraph, table: &str| {
        let words = escaped(words);
        let number = escaped(number);
        let look = "\\pard\\plain\\fs22";
        let Some((list, level)) = *list else {
            return format!("{look}{table} {words}");
        };
        let (left, hanging) = indent((list, level));
        let indent = format!("\\fi-{hanging}\\li{left}");
        let place = format!("\\ls{}\\ilvl{level}", list + 1);
        match program {
            Program::Word => format!(
                "{{\\listtext\\pard\\plain\\fs22 {number}\\tab}}{look}{indent}{table}{place} {{{words}}}"
            ),
            Program::LibreOffice => format!(
                "{look}{table}{{\\listtext\\pard\\plain  {number}\\tab}}{place} {indent}{{{words}}}"
            ),
            Program::WordPad => format!(
                "\\pard{table}{{\\pntext\\fs22 {number}\\tab}}{{\\*\\pn\\pnlvlbody\\pndec}}{indent}\\fs22 {words}"
            ),
        }
    };
    let text: String = PARAGRAPHS
        .iter()
        .map(|part| paragraph(part, "") + "\\par\n")
        .collect();
    let cells: String = CELLS
        .iter()
        .map(|part| paragraph(part, "\\intbl") + "\\cell\n")
        .collect();
    let tables = match program {
        Program::WordPad => String::new(),
        _ => format!("{{\\*\\listtable{tables}}}{{\\*\\listoverridetable{numbers}}}"),
    };
    let head = HEAD.replace("{\\f5", "{\\f6\\froman\\fcharset2 Symbol;}{\\f5");
    format!(
        "{head}{tables}\n{text}\\trowd\\trgaph108\\cellx3000\\cellx6000\n{cells}\\row\\pard\\plain\\par}}"
    )
}

/// The same contract as a Word file. It has no numbers as text.
#[must_use]
pub fn docx() -> Parts {
    let space = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    let look = "<w:rPr><w:rFonts w:ascii=\"Times New Roman\" w:hAnsi=\"Times New Roman\"/><w:sz w:val=\"22\"/></w:rPr>";
    let paragraph = |(list, _, words): &Paragraph| {
        let place = list.map(|(list, level)| {
            let list = list + 1;
            format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{list}\"/></w:numPr>")
        });
        let place = place.unwrap_or_default();
        format!("<w:p><w:pPr>{place}{look}</w:pPr><w:r>{look}<w:t>{words}</w:t></w:r></w:p>")
    };
    let cell = |part: &Paragraph| {
        format!(
            "<w:tc><w:tcPr><w:tcW w:w=\"3000\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>",
            paragraph(part)
        )
    };
    let text: String = PARAGRAPHS.iter().map(paragraph).collect();
    let cells: String = CELLS.iter().map(cell).collect();
    let level = |list: usize, (level, (kind, _, text)): (usize, &(&str, u8, &str))| {
        let (left, hanging) = indent((list, level));
        let font = match *kind {
            "bullet" => "<w:rPr><w:rFonts w:ascii=\"Symbol\" w:hAnsi=\"Symbol\"/></w:rPr>",
            _ => "",
        };
        format!(
            "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{kind}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{left}\" w:hanging=\"{hanging}\"/></w:pPr>{font}</w:lvl>"
        )
    };
    let lists = LISTS.iter().enumerate().map(|(list, levels)| {
        let levels: String = levels
            .iter()
            .enumerate()
            .map(|part| level(list, part))
            .collect();
        format!("<w:abstractNum w:abstractNumId=\"{list}\">{levels}</w:abstractNum>")
    });
    let lists: String = lists.collect();
    let numbers = (0..LISTS.len()).map(|list| {
        format!(
            "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{list}\"/></w:num>",
            list + 1
        )
    });
    let numbers: String = numbers.collect();
    let types = [
        ("word/document.xml", "wordprocessingml.document.main"),
        ("word/numbering.xml", "wordprocessingml.numbering"),
    ];
    let mut parts = frame("word/document.xml", &types, "Synthetic contract");
    parts.extend([
        links("word/_rels/document.xml.rels", &[(1, "numbering", "numbering.xml")]),
        part("word/document.xml", &format!("<w:document {space}><w:body>{text}<w:tbl><w:tblPr><w:tblW w:w=\"6000\" w:type=\"dxa\"/><w:tblInd w:w=\"108\" w:type=\"dxa\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr>{cells}</w:tr></w:tbl><w:p/><w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"567\" w:footer=\"567\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>")),
        part("word/numbering.xml", &format!("<w:numbering {space}>{lists}{numbers}</w:numbering>")),
    ]);
    parts
}
