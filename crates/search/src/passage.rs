//! The part of a text that shows why a document was found.

use std::ops::Range;

use crate::pattern::Pattern;
use crate::query::{Node, Phrase, Places, Search, Term, TextField};
use crate::text::{base_form, folded, letters, words};

/// The length of a passage in characters.
const LENGTH: usize = 150;

/// How many characters of a passage are before the first match, if the text is
/// longer than the passage.
const BEFORE: usize = 50;

/// A word that a passage shows in bold.
#[derive(Clone, Debug, PartialEq)]
enum Mark {
    /// The word itself, without other forms of it.
    Word(String),
    Base(String),
    Letters(String),
    Pattern(Pattern),
}

impl Search {
    /// One passage of the content as HTML, with the found words inside of
    /// `<b>`. It is empty without a complete word.
    pub fn content_passage(&self, content: &str) -> String {
        self.passage(content, TextField::Content)
    }

    /// The same for the notes of a document. A word without the name of a field
    /// does not look for documents there, but it is marked, like in v3.6.3.
    pub fn note_passage(&self, notes: &str) -> String {
        self.passage(notes, TextField::Note)
    }

    fn passage(&self, text: &str, field: TextField) -> String {
        let mut marks = Vec::new();
        collect(&self.node, field, &mut marks);
        if marks.is_empty() {
            return String::new();
        }
        let found = self.found(text, &marks);
        passage(text, &found, marks.len()).unwrap_or_default()
    }

    /// The places of the marks in the text, with the number of the mark.
    fn found(&self, text: &str, marks: &[Mark]) -> Vec<(Range<usize>, usize)> {
        let has_base = marks.iter().any(|mark| matches!(mark, Mark::Base(_)));
        let mut found = Vec::new();
        for word in words(text) {
            if word.is_asian {
                find_letters(word.text, word.start, marks, &mut found);
                continue;
            }
            let folded = folded(word.text);
            let base = has_base
                .then(|| base_form(self.language, &folded))
                .flatten();
            let mark = marks.iter().position(|mark| match mark {
                Mark::Word(text) => *text == folded,
                Mark::Base(text) => Some(text) == base.as_ref(),
                Mark::Pattern(pattern) => {
                    pattern.matches(&folded)
                        || base.as_ref().is_some_and(|base| pattern.matches(base))
                }
                Mark::Letters(_) => false,
            });
            found.extend(mark.map(|mark| (word.start..word.end(), mark)));
        }
        found
    }
}

fn find_letters(text: &str, first: usize, marks: &[Mark], found: &mut Vec<(Range<usize>, usize)>) {
    let letters = letters(text);
    let mut position = 0;
    while position < letters.len() {
        let rest = &letters[position..];
        let length = marks.iter().enumerate().find_map(|(number, mark)| {
            let Mark::Letters(wanted) = mark else {
                return None;
            };
            let length = wanted.chars().count();
            let is_here = rest.len() >= length
                && wanted
                    .chars()
                    .zip(rest)
                    .all(|(wanted, (letter, _))| wanted == *letter);
            is_here.then_some((number, length))
        });
        let Some((number, length)) = length.filter(|(_, length)| *length > 0) else {
            position += 1;
            continue;
        };
        let start = position
            .checked_sub(1)
            .map_or(0, |before| letters[before].1);
        let end = letters[position + length - 1].1;
        found.push((first + start..first + end, number));
        position += length;
    }
}

fn is_marked(places: Places, field: TextField) -> bool {
    places.includes(field) || (places == Places::Usual && field == TextField::Note)
}

/// The words that a document must have in this field.
fn collect(node: &Node, field: TextField, marks: &mut Vec<Mark>) {
    let mut add = |mark: Mark| {
        if !marks.contains(&mark) {
            marks.push(mark);
        }
    };
    match node {
        Node::Term(places, term) if is_marked(*places, field) => match term {
            Term::Word(word) => add(Mark::Base(word.clone())),
            Term::Phrase(phrase) => add_phrase(phrase, &mut add),
            Term::Pattern(pattern) => add(Mark::Pattern(pattern.clone())),
            Term::Any => {}
        },
        Node::Simple(simple) if simple.fields().iter().any(|(known, _)| *known == field) => {
            simple
                .marked_words()
                .into_iter()
                .map(Mark::Word)
                .for_each(&mut add);
            let letters = simple.words.iter().flat_map(|word| &word.letters);
            letters.cloned().map(Mark::Letters).for_each(&mut add);
        }
        Node::And(nodes) | Node::Or(nodes) => {
            nodes.iter().for_each(|node| collect(node, field, marks));
        }
        Node::Maybe(nodes) | Node::Require(nodes) => {
            nodes.iter().for_each(|node| collect(node, field, marks));
        }
        Node::Boost(node, _) => collect(node, field, marks),
        _ => {}
    }
}

/// The words of a phrase. Asian letters are there in pairs.
fn add_phrase(phrase: &Phrase, add: &mut impl FnMut(Mark)) {
    let mut letters = String::new();
    let mut last = None;
    for (position, token) in &phrase.tokens {
        let is_pair = words(token).any(|word| word.is_asian);
        let goes_on = is_pair && last.is_some_and(|last| last + 1 == *position);
        if !goes_on && !letters.is_empty() {
            add(Mark::Letters(std::mem::take(&mut letters)));
        }
        last = is_pair.then_some(*position);
        match (is_pair, goes_on) {
            (true, true) => letters.extend(token.chars().last()),
            (true, false) => letters.push_str(token),
            (false, _) => add(Mark::Base(token.clone())),
        }
    }
    if !letters.is_empty() {
        add(Mark::Letters(letters));
    }
}

/// Chooses the part of the text with the most different marks, the first one if
/// several have the same number.
fn passage(text: &str, found: &[(Range<usize>, usize)], marks: usize) -> Option<String> {
    let mut best: Option<(usize, usize, usize)> = None;
    for (first, (range, _)) in found.iter().enumerate() {
        let limit = after(text, range.start, LENGTH);
        let near = found[first..]
            .iter()
            .take_while(|(range, _)| range.end <= limit);
        let mut different: Vec<_> = near.clone().map(|(_, mark)| *mark).collect();
        let count = different.len();
        different.sort_unstable();
        different.dedup();
        let is_better = best.is_none_or(|(most, ..)| different.len() > most);
        if is_better && count > 0 {
            best = Some((different.len(), first, first + count));
        }
        if different.len() == marks {
            break;
        }
    }
    let (first, last) = match best {
        Some((_, first, last)) => (first, last),
        // One word that is longer than a passage.
        None => (0, found.len().min(1)),
    };
    let found = &found[first..last];
    let (start_of_first, end_of_last) = (found.first()?.0.start, found.last()?.0.end);

    // The beginning of the text is better than a part of a sentence.
    let mut start = 0;
    if after(text, 0, LENGTH) < end_of_last {
        let used = text[start_of_first..end_of_last].chars().count();
        let before = BEFORE.min(LENGTH.saturating_sub(used));
        let earliest = before_position(text, start_of_first, before);
        let is_inside = text[..earliest].ends_with(char::is_alphanumeric);
        start = earliest;
        if is_inside {
            // Not in the middle of a word.
            let rest = &text[earliest..start_of_first];
            let end = rest.find(|character: char| !character.is_alphanumeric());
            start = end.map_or(start_of_first, |end| earliest + end);
        }
    }
    let is_first = |character: char| match start {
        0 => !character.is_whitespace(),
        _ => character.is_alphanumeric(),
    };
    let rest = &text[start..start_of_first];
    let start = start + rest.find(is_first).unwrap_or(rest.len());
    let limit = after(text, start, LENGTH);
    let end = if limit == text.len() {
        text.trim_end().len()
    } else {
        let ends = words(&text[start..]).map(|word| start + word.end());
        ends.take_while(|end| *end <= limit).last().unwrap_or(limit)
    };
    let end = end.max(end_of_last);

    let mut html = String::with_capacity(end - start + 16);
    let mut position = start;
    for (range, _) in found {
        escape(&text[position..range.start], &mut html);
        html.push_str("<b>");
        escape(&text[range.clone()], &mut html);
        html.push_str("</b>");
        position = range.end;
    }
    escape(&text[position..end], &mut html);
    Some(html)
}

/// The position this many characters behind another one.
fn after(text: &str, position: usize, count: usize) -> usize {
    let mut characters = text[position..].char_indices();
    let end = characters.nth(count);
    end.map_or(text.len(), |(length, _)| position + length)
}

fn before_position(text: &str, position: usize, count: usize) -> usize {
    match count.checked_sub(1) {
        Some(count) => {
            let start = text[..position].char_indices().rev().nth(count);
            start.map_or(0, |(start, _)| start)
        }
        None => position,
    }
}

fn escape(text: &str, html: &mut String) {
    for character in text.chars() {
        match character {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            '\'' => html.push_str("&#x27;"),
            _ => html.push(character),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Context, Language, Within};

    fn query(text: &str) -> Search {
        let context = Context {
            language: Some(Language::English),
            now: "2026-05-06T10:20:30+02:00[Europe/Berlin]".parse().unwrap(),
            sees_notes: true,
        };
        Search::of_query(text, &context).unwrap()
    }

    fn simple(text: &str) -> Search {
        Search::of_words(text, Within::TitleAndContent)
    }

    #[test]
    fn the_found_words_are_bold() {
        for (search, content, expected) in [
            (
                query("organization"),
                "Two organizations.",
                "Two <b>organizations</b>.",
            ),
            (
                query("\"annual report\""),
                "Annual reports",
                "<b>Annual</b> <b>reports</b>",
            ),
            (query("light*"), "A lighthouse", "A <b>lighthouse</b>"),
            (query("cafe NOT tea"), "Café tea", "<b>Café</b> tea"),
            (query("title:cafe"), "Café", ""),
            (
                query("東京都"),
                "これは東京都の報告",
                "これは<b>東京都</b>の報告",
            ),
            (
                simple("alert(1)"),
                "<i>alert(1)</i>",
                "&lt;i&gt;<b>alert</b>(<b>1</b>)&lt;/i&gt;",
            ),
            (simple("house"), "A lighthouse", ""),
            (simple("house"), "Houses, a house", "Houses, a <b>house</b>"),
        ] {
            assert_eq!(search.content_passage(content), expected, "{content}");
        }
        assert_eq!(
            query("notes:zebra").note_passage("A zebra"),
            "A <b>zebra</b>"
        );
        assert_eq!(query("zebra").note_passage("A zebra"), "A <b>zebra</b>");
        assert_eq!(query("title:zebra").note_passage("A zebra"), "");
        let title = Search::of_words("cafe", Within::Title);
        assert_eq!(title.content_passage("Café"), "");
    }

    #[test]
    fn the_beginning_of_a_text_is_the_first_choice() {
        let content = "Annual report 2017 of the garden club\nMembers: 48\nFinances\n\
                       Income: 1,204.50 EUR\nExpenses: 987.10 EUR\nPlans for 2018\n\
                       A new greenhouse and a summer party";
        let passage = query("greenhouse").content_passage(content);
        let (start, end) = passage.split_once("<b>greenhouse</b>").unwrap();
        assert!(start.starts_with("Annual report"));
        assert_eq!(end, " and a summer");
    }

    #[test]
    fn a_long_text_is_cut_between_words() {
        let content = format!("{} needle {}", "word ".repeat(100), "word ".repeat(100));
        let passage = simple("needle").content_passage(&content);
        let text = passage.replace("<b>", "").replace("</b>", "");
        assert!((130..=LENGTH).contains(&text.len()), "{passage}");
        assert!(passage.starts_with("word ") && passage.trim_end().ends_with(" word"));
        assert!(passage.contains(" <b>needle</b> "));
    }

    #[test]
    fn the_part_with_the_most_words_wins() {
        let content = format!(
            "one {} one two {} one two",
            "x ".repeat(200),
            "x ".repeat(200)
        );
        let passage = simple("one two").content_passage(&content);
        assert!(passage.contains("<b>one</b> <b>two</b> x"), "{passage}");
    }

    #[test]
    fn strange_texts_are_fine() {
        let long = "ä".repeat(400);
        assert_eq!(simple(&long).content_passage(&long), "");
        let word = "ä".repeat(40);
        let content = format!("{long} {word} {long}");
        let expected = format!("<b>{word}</b>");
        assert!(simple(&word).content_passage(&content).contains(&expected));
        assert_eq!(simple("a").content_passage(""), "");
        assert_eq!(query("NOT a").content_passage("a b"), "");
    }
}
