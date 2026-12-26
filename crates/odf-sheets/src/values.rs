//! The value of a cell, and the words that the file has for it.

use craft_xml::{El, Node};
use gridcraft_core::date::days_from_civil;

/// What a cell holds. The number of a day counts from the end of 1899.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Saved {
    Number(f64),
    Date(f64),
    Time(f64),
    Truth(bool),
    /// A text, or a type that nobody knows.
    Text,
    Nothing,
}

pub fn value(cell: &El) -> Saved {
    let attr = |name: &str| {
        let own = cell.attr(&format!("office:{name}"));
        // Programs from the time before the standard.
        own.or_else(|| cell.attr(&format!("table:{name}")))
    };
    let number = |text: &str| text.trim().parse().ok().filter(|it: &f64| it.is_finite());
    let value = match attr("value-type") {
        None => return Saved::Nothing,
        Some("float" | "percentage" | "currency") => {
            attr("value").and_then(number).map(Saved::Number)
        }
        Some("date") => attr("date-value").and_then(day).map(Saved::Date),
        Some("time") => attr("time-value").and_then(time).map(Saved::Time),
        Some("boolean") => match attr("boolean-value") {
            Some("true" | "1") => Some(Saved::Truth(true)),
            Some("false" | "0") => Some(Saved::Truth(false)),
            _ => None,
        },
        _ => None,
    };
    value.unwrap_or(Saved::Text)
}

/// The value of a cell for which [`value`] has no number.
pub fn unread(cell: &El) -> Option<&str> {
    let names = ["value", "date-value", "time-value", "boolean-value"];
    let mut values = names.iter().filter_map(|name| {
        let own = cell.attr(&format!("office:{name}"));
        own.or_else(|| cell.attr(&format!("table:{name}")))
    });
    values.find(|value| !value.trim().is_empty())
}

/// `2013-12-23` or `2013-12-23T10:15:00.5`, as the number of the day.
pub fn day(text: &str) -> Option<f64> {
    let (day, time) = text.trim().split_once('T').unwrap_or((text.trim(), ""));
    let (is_before, day) = match day.strip_prefix('-') {
        Some(day) => (true, day),
        None => (false, day),
    };
    let mut parts = day.splitn(3, '-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if !(0..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = if is_before { -year } else { year };
    let days = (days_from_civil(year, month, day) - days_from_civil(1899, 12, 30)) as f64;
    // Some programs write the zone. The page shows the time as it was there.
    let time = time.split(['Z', '+', '-']).next().unwrap_or_default();
    let mut part = 0.0;
    for (text, size) in time.split(':').zip([24.0, 1_440.0, 86_400.0]) {
        if !text.is_empty() {
            part += text.parse::<f64>().ok().filter(|it| it.is_finite())? / size;
        }
    }
    Some(days + part)
}

/// `PT10H15M30.5S`, as a part of a day.
fn time(text: &str) -> Option<f64> {
    let text = text.trim();
    let (sign, text) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text),
    };
    let (days, time) = text.strip_prefix('P')?.split_once('T')?;
    let mut sum = match days.strip_suffix('D') {
        Some(days) => days.parse::<f64>().ok()?,
        None if days.is_empty() => 0.0,
        None => return None,
    };
    let mut rest = time;
    for (mark, size) in [('H', 24.0), ('M', 1_440.0), ('S', 86_400.0)] {
        if let Some((number, after)) = rest.split_once(mark) {
            sum += number.replace(',', ".").parse::<f64>().ok()? / size;
            rest = after;
        }
    }
    (rest.is_empty() && sum.is_finite()).then_some(sign * sum)
}

/// The words of a cell or of a line in a header.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    pub text: String,
    /// There is at least one paragraph, and it can be empty.
    pub is_there: bool,
    /// The first address that a part of the text leads to.
    pub link: Option<String>,
    /// The style of the letters, if all of them have the same one.
    pub style: Option<String>,
    /// How to read the words, for example in Japanese. A page does not show it.
    pub readings: Vec<String>,
}

/// Letters of a cell or of a drawing that a page shows. In Excel, a cell has a third of it.
const MOST_LETTERS: usize = 100_000;

/// Takes the end away from a very long text.
pub fn cut(text: &mut String) -> Option<String> {
    let (end, _) = text.char_indices().nth(MOST_LETTERS)?;
    let space = text[..end].rfind(char::is_whitespace);
    // A word stays whole if it is not very long itself.
    let end = space.filter(|space| end - space < 1_000).unwrap_or(end);
    let rest = text.split_off(end);
    text.shrink_to_fit();
    // A few bytes in the file can stand for many spaces.
    (!rest.trim().is_empty()).then_some(rest)
}

/// What stands for a field that has another text on each page or on each day.
pub trait Fields {
    fn field(&self, element: &El) -> Option<String>;
}

/// The text that the file has.
pub struct AsSaved;

impl Fields for AsSaved {
    fn field(&self, _: &El) -> Option<String> {
        None
    }
}

/// The paragraphs of an element, with a line for each. Notes and drawings in a
/// cell have words of their own and are not a part of its text.
pub fn words(element: &El, fields: &dyn Fields) -> Words {
    let mut reader = Reader {
        words: Words::default(),
        fields,
        spans: Vec::new(),
        is_after_space: true,
    };
    reader.paragraphs(element);
    let Reader {
        mut words, spans, ..
    } = reader;
    let mut spans = spans.into_iter();
    if let Some(first) = spans.next()
        && spans.all(|other| other == first)
    {
        words.style = first;
    }
    words
}

struct Reader<'a> {
    words: Words,
    fields: &'a dyn Fields,
    /// The styles of all parts that have letters.
    spans: Vec<Option<String>>,
    /// Several spaces in the file are one on the page.
    is_after_space: bool,
}

impl Reader<'_> {
    fn paragraphs(&mut self, element: &El) {
        for child in element.elements() {
            match child.name.as_str() {
                "text:p" | "text:h" => {
                    if self.words.is_there {
                        self.words.text.push('\n');
                    }
                    self.words.is_there = true;
                    self.is_after_space = true;
                    self.inline(child, None);
                }
                "text:list" | "text:list-item" | "text:list-header" | "text:section" => {
                    self.paragraphs(child);
                }
                _ => {}
            }
        }
    }

    fn inline(&mut self, element: &El, style: Option<&str>) {
        for node in &element.children {
            let child = match node {
                Node::Text(text) | Node::CData(text) => {
                    self.letters(text, style);
                    continue;
                }
                Node::El(child) => child,
                _ => continue,
            };
            match child.name.as_str() {
                "text:s" => {
                    let count = child.attr("text:c").and_then(|count| count.parse().ok());
                    let count: usize = count.unwrap_or(1).min(1_000);
                    self.words.text.extend(std::iter::repeat_n(' ', count));
                    self.is_after_space = false;
                }
                "text:tab" => self.push("\t"),
                "text:line-break" => self.push("\n"),
                "text:a" => {
                    if self.words.link.is_none() {
                        self.words.link = child.attr("xlink:href").map(str::to_owned);
                    }
                    self.inline(child, style);
                }
                "text:span" => self.inline(child, child.attr("text:style-name").or(style)),
                "text:ruby-text" => self.words.readings.push(child.deep_text()),
                "office:annotation" | "office:annotation-end" | "text:note" => {}
                name if name.starts_with("draw:") || name.starts_with("office:") => {}
                name => {
                    // Only the elements for fields can change.
                    let is_field = name.starts_with("text:");
                    match self.fields.field(child).filter(|_| is_field) {
                        Some(text) => {
                            self.push(&text);
                            self.spans.push(style.map(str::to_owned));
                        }
                        None => self.inline(child, style),
                    }
                }
            }
        }
    }

    fn push(&mut self, text: &str) {
        self.words.text += text;
        self.is_after_space = false;
    }

    fn letters(&mut self, text: &str, style: Option<&str>) {
        let start = self.words.text.len();
        for letter in text.chars() {
            let is_space = matches!(letter, ' ' | '\t' | '\n' | '\r');
            if !is_space {
                self.words.text.push(letter);
            } else if !self.is_after_space {
                self.words.text.push(' ');
            }
            self.is_after_space = is_space;
        }
        if self.words.text.len() > start {
            let style = style.map(str::to_owned);
            if self.spans.last() != Some(&style) {
                self.spans.push(style);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_times_are_parts_of_the_same_number() {
        assert_eq!(day("1899-12-30"), Some(0.0));
        assert_eq!(day("2013-12-23"), Some(41_631.0));
        assert_eq!(day("2013-12-23T12:00:00"), Some(41_631.5));
        assert_eq!(day("2013-12-23T06:00:00.000Z"), Some(41_631.25));
        assert_eq!(day("2013-12-23T06:00:00+05:00"), Some(41_631.25));
        for wrong in [
            "",
            "2013",
            "2013-13-01",
            "2013-12-23Tx",
            "x-1-1",
            "99999-1-1",
        ] {
            assert_eq!(day(wrong), None, "{wrong}");
        }
        assert_eq!(time("PT12H00M00S"), Some(0.5));
        assert_eq!(time("-PT36H"), Some(-1.5));
        assert_eq!(time("P1DT6H"), Some(1.25));
        assert_eq!(time("PT0M43.2S"), Some(0.0005));
        for wrong in ["", "12:00", "PT", "PTxH", "PT1H2"] {
            let is_zero = wrong == "PT";
            assert_eq!(time(wrong), is_zero.then_some(0.0), "{wrong}");
        }
    }

    #[test]
    fn a_very_long_text_has_an_end() {
        let mut short = "ä".repeat(MOST_LETTERS);
        assert_eq!(cut(&mut short), None);
        let mut long = "ä".repeat(MOST_LETTERS + 1);
        assert_eq!(cut(&mut long).as_deref(), Some("ä"));
        assert_eq!(long, short);
        let mut words = "word ".repeat(MOST_LETTERS / 5 - 1) + "last-word end";
        assert_eq!(cut(&mut words).as_deref(), Some(" last-word end"));
        let mut spaces = " ".repeat(2 * MOST_LETTERS);
        assert_eq!(cut(&mut spaces), None);
        assert!(spaces.len() < MOST_LETTERS);
    }

    #[test]
    fn words_come_without_the_spaces_of_the_file() {
        let cell = craft_xml::parse(
            br#"<c><office:annotation><text:p>note</text:p></office:annotation>
                <text:p>  one
                  <text:span text:style-name="b">two</text:span><text:s text:c="2"/>three</text:p>
                <text:p><text:a xlink:href="https://example.org">four</text:a><text:line-break/>five</text:p></c>"#,
        );
        let found = words(&cell.unwrap(), &AsSaved);
        assert_eq!(found.text, "one two  three\nfour\nfive");
        assert_eq!(found.link.as_deref(), Some("https://example.org"));
        assert_eq!((found.is_there, found.style), (true, None));
        let cell = craft_xml::parse(
            br#"<c><text:p><text:span text:style-name="b">all</text:span></text:p></c>"#,
        );
        assert_eq!(words(&cell.unwrap(), &AsSaved).style.as_deref(), Some("b"));
        let cell = craft_xml::parse(
            "<c><text:p><text:ruby><text:ruby-base>東京</text:ruby-base>\
             <text:ruby-text>とうきょう</text:ruby-text></text:ruby>都</text:p></c>"
                .as_bytes(),
        );
        let found = words(&cell.unwrap(), &AsSaved);
        assert_eq!((found.text.as_str(), found.style), ("東京都", None));
        assert_eq!(found.readings, ["とうきょう"]);
    }
}
