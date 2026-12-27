//! The part of a text that shows why a document was found.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::time::Instant;

use aho_corasick::{AhoCorasick, MatchKind};

use crate::near::{has_near_words, is_near};
use crate::pattern::Pattern;
use crate::query::{Node, Phrase, Places, Search, Term, TextField};
use crate::text::{base_form, folded, is_too_long, letters, words};
use crate::{Error, Language};

/// The length of a passage in characters.
const LENGTH: usize = 150;

/// How many characters of a passage are before the first match, if the text is
/// longer than the passage.
const BEFORE: usize = 50;

/// How many words of a text a search reads before it looks at the time. Each
/// one can need a comparison with thousands of patterns.
const WORDS_AT_ONCE: usize = 64;

/// Shows why documents were found.
#[derive(Debug)]
pub struct Passages {
    language: Option<Language>,
    content: Marks,
    notes: Marks,
    until: Instant,
}

/// What a passage shows in bold. Each word, pattern or row of letters has a
/// number.
#[derive(Debug, Default)]
struct Marks {
    count: usize,
    /// Words as they are, without other forms of them.
    words: HashMap<String, usize>,
    bases: HashMap<String, usize>,
    /// The ones of these words that can have a typing error.
    near: Vec<(String, usize)>,
    patterns: Vec<(Pattern, usize)>,
    /// Asian letters that stand together.
    letters: Vec<String>,
    /// The number of each one of them.
    letter_numbers: Vec<usize>,
    letter_finder: Option<AhoCorasick>,
}

impl Search {
    /// The passages for all documents of this search. After `until`, each one
    /// is empty, because a long text and a search with many words need much
    /// time together.
    pub fn passages(&self, until: Instant) -> Result<Passages, Error> {
        Ok(Passages {
            language: self.language,
            content: Marks::read(&self.node, TextField::Content)?,
            notes: Marks::read(&self.node, TextField::Note)?,
            until,
        })
    }
}

impl Passages {
    /// One passage of the content as HTML, with the found words inside of
    /// `<b>`. It is empty without a complete word.
    pub fn of_content(&self, content: &str) -> String {
        self.of(content, &self.content)
    }

    /// The same for the notes of a document. A word without the name of a field
    /// does not look for documents there, but it is marked, like in v3.6.3.
    pub fn of_notes(&self, notes: &str) -> String {
        self.of(notes, &self.notes)
    }

    fn of(&self, text: &str, marks: &Marks) -> String {
        if marks.count == 0 {
            return String::new();
        }
        let found = self.found(text, marks);
        let passage = found.and_then(|found| passage(text, &found, marks.count));
        passage.unwrap_or_default()
    }

    /// The places of the marks in the text, with the number of the mark, or
    /// nothing if there is no time left.
    fn found(&self, text: &str, marks: &Marks) -> Option<Vec<(Range<usize>, usize)>> {
        let (mut found, mut near) = (Vec::new(), Vec::new());
        for (count, word) in words(text).enumerate() {
            if count % WORDS_AT_ONCE == 0 && Instant::now() >= self.until {
                return None;
            }
            if word.is_asian {
                marks.find_letters(word.text, word.start, &mut found);
                continue;
            }
            let range = word.start..word.end();
            let word = folded(word.text);
            if let Some(mark) = marks.of_word(&word, self.language) {
                found.push((range, mark));
            } else {
                let marks = marks.near_to(&word, self.language);
                near.extend(marks.map(|mark| (range.clone(), mark)));
            }
        }
        // The right word is a better reason than a similar one.
        let exact: HashSet<_> = found.iter().map(|(_, mark)| *mark).collect();
        near.retain(|(_, mark)| !exact.contains(mark));
        if !near.is_empty() {
            near.dedup_by_key(|(range, _)| range.start);
            found.append(&mut near);
            found.sort_by_key(|(range, _)| range.start);
        }
        Some(found)
    }
}

impl Marks {
    /// The words that a document must have in this field.
    fn read(node: &Node, field: TextField) -> Result<Self, Error> {
        let mut marks = Self::default();
        marks.collect(node, field);
        if !marks.letters.is_empty() {
            // The first one that fits, in the order of the search.
            let finder = AhoCorasick::builder()
                .match_kind(MatchKind::LeftmostFirst)
                .build(&marks.letters)
                .map_err(|_| Error::TooExpensive)?;
            marks.letter_finder = Some(finder);
        }
        Ok(marks)
    }

    fn collect(&mut self, node: &Node, field: TextField) {
        match node {
            Node::Near(places, term) if is_marked(*places, field) => {
                self.collect(&Node::Term(*places, term.clone()), field);
                if places.includes(field) {
                    self.add_near(term);
                }
            }
            Node::Term(places, term) if is_marked(*places, field) => match term {
                Term::Word(word) => self.add_base(word),
                Term::Letter(letter) => self.add_letters(letter.clone()),
                Term::Phrase(phrase) => self.add_phrase(phrase),
                Term::Pattern(pattern) => {
                    self.patterns.push((pattern.clone(), self.count));
                    self.count += 1;
                }
                Term::Any => {}
            },
            Node::Simple(simple) if simple.fields().iter().any(|(known, _)| *known == field) => {
                for word in simple.marked_words() {
                    add(&mut self.words, word, &mut self.count);
                }
                let letters = simple.words.iter().flat_map(|word| &word.letters);
                letters.for_each(|letters| self.add_letters(letters.clone()));
            }
            Node::And(nodes) | Node::Or(nodes) => {
                nodes.iter().for_each(|node| self.collect(node, field));
            }
            Node::Maybe(nodes) | Node::Require(nodes) => {
                nodes.iter().for_each(|node| self.collect(node, field));
            }
            Node::Boost(node, _) => self.collect(node, field),
            _ => {}
        }
    }

    fn add_base(&mut self, word: &str) {
        add(&mut self.bases, word.to_owned(), &mut self.count);
    }

    /// The words of this term have a number already.
    fn add_near(&mut self, term: &Term) {
        let words = match term {
            Term::Word(word) => vec![word],
            Term::Phrase(phrase) => phrase.tokens.iter().map(|(_, word)| word).collect(),
            _ => Vec::new(),
        };
        for word in words.into_iter().filter(|word| has_near_words(word)) {
            let mark = self.bases.get(word);
            self.near.extend(mark.map(|mark| (word.clone(), *mark)));
        }
    }

    /// The letters are never empty.
    fn add_letters(&mut self, letters: String) {
        self.letters.push(letters);
        self.letter_numbers.push(self.count);
        self.count += 1;
    }

    /// The words of a phrase. Several Asian letters are there in pairs, and the
    /// next pair begins with the end of the last one.
    fn add_phrase(&mut self, phrase: &Phrase) {
        let mut letters = String::new();
        let mut last = None;
        for (position, token) in phrase.tokens.iter().chain(&phrase.letter) {
            let is_asian = words(token).any(|word| word.is_asian);
            let goes_on = is_asian
                && token.chars().nth(1).is_some()
                && token.chars().next() == letters.chars().last()
                && last.is_some_and(|last| last + 1 == *position);
            if !goes_on && !letters.is_empty() {
                self.add_letters(std::mem::take(&mut letters));
            }
            last = Some(*position);
            match (is_asian, goes_on) {
                (true, true) => letters.extend(token.chars().last()),
                (true, false) => letters.push_str(token),
                (false, _) => self.add_base(token),
            }
        }
        if !letters.is_empty() {
            self.add_letters(letters);
        }
    }

    fn of_word(&self, word: &str, language: Option<Language>) -> Option<usize> {
        // The index leaves such a word out too.
        if is_too_long(word) {
            return None;
        }
        if let Some(mark) = self.words.get(word) {
            return Some(*mark);
        }
        if self.bases.is_empty() && self.patterns.is_empty() {
            return None;
        }
        let base = base_form(language, word)?;
        if let Some(mark) = self.bases.get(&base) {
            return Some(*mark);
        }
        let mut patterns = self.patterns.iter();
        let fits = |pattern: &Pattern| pattern.matches(word) || pattern.matches_base(&base);
        let (_, mark) = patterns.find(|(pattern, _)| fits(pattern))?;
        Some(*mark)
    }

    /// The words that this one can be with a typing error.
    fn near_to(&self, word: &str, language: Option<Language>) -> impl Iterator<Item = usize> {
        let base = match self.near.is_empty() || is_too_long(word) {
            true => None,
            false => base_form(language, word),
        };
        let near = self
            .near
            .iter()
            .filter(move |(word, _)| base.as_deref().is_some_and(|base| is_near(word, base)));
        near.map(|(_, mark)| *mark)
    }

    fn find_letters(&self, text: &str, first: usize, found: &mut Vec<(Range<usize>, usize)>) {
        let Some(finder) = &self.letter_finder else {
            return;
        };
        let mut folded = String::with_capacity(text.len());
        // Where each letter begins in the folded text, and ends in the other.
        let mut places = Vec::new();
        for (letter, end) in letters(text) {
            places.push((folded.len(), end));
            folded.push(letter);
        }
        let letter_at = |position| places.partition_point(|(start, _)| *start < position);
        for part in finder.find_iter(&folded) {
            let (from, to) = (letter_at(part.start()), letter_at(part.end()));
            let start = from.checked_sub(1).map_or(0, |before| places[before].1);
            let end = places[to - 1].1;
            let number = self.letter_numbers[part.pattern().as_usize()];
            found.push((first + start..first + end, number));
        }
    }
}

/// Gives a new word the next number.
fn add(marks: &mut HashMap<String, usize>, word: String, count: &mut usize) {
    marks.entry(word).or_insert_with(|| {
        *count += 1;
        *count - 1
    });
}

fn is_marked(places: Places, field: TextField) -> bool {
    places.includes(field) || (places == Places::Usual && field == TextField::Note)
}

/// Chooses the part of the text with the most different marks, the first one if
/// several have the same number.
fn passage(text: &str, found: &[(Range<usize>, usize)], marks: usize) -> Option<String> {
    let mut best: Option<(usize, usize, usize)> = None;
    // How often each mark is in the part from `first` to `end`.
    let mut counts = vec![0_usize; marks];
    let (mut different, mut end) = (0, 0);
    for (first, (range, mark)) in found.iter().enumerate() {
        let limit = after(text, range.start, LENGTH);
        while let Some((_, mark)) = found.get(end).filter(|(range, _)| range.end <= limit) {
            different += usize::from(counts[*mark] == 0);
            counts[*mark] += 1;
            end += 1;
        }
        if end <= first {
            // One word that is longer than a passage.
            end = first + 1;
            continue;
        }
        if best.is_none_or(|(most, ..)| different > most) {
            best = Some((different, first, end));
        }
        if different == marks {
            break;
        }
        counts[*mark] -= 1;
        different -= usize::from(counts[*mark] == 0);
    }
    let (first, last) = match best {
        Some((_, first, last)) => (first, last),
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
    use std::time::Duration;

    use super::*;
    use crate::{Context, Within};

    fn query(text: &str) -> Search {
        let context = Context {
            language: Some(Language::English),
            now: "2026-05-06T10:20:30+02:00[Europe/Berlin]".parse().unwrap(),
            sees_notes: true,
            sees_custom_fields: true,
            is_tolerant: false,
        };
        Search::of_query(text, &context).unwrap()
    }

    fn simple(text: &str) -> Search {
        Search::of_words(text, Within::TitleAndContent)
    }

    fn passages(search: &Search) -> Passages {
        search
            .passages(Instant::now() + Duration::from_secs(60))
            .unwrap()
    }

    fn in_content(search: &Search, content: &str) -> String {
        passages(search).of_content(content)
    }

    fn in_notes(search: &Search, notes: &str) -> String {
        passages(search).of_notes(notes)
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
            assert_eq!(in_content(&search, content), expected, "{content}");
        }
        assert_eq!(in_notes(&query("notes:zebra"), "A zebra"), "A <b>zebra</b>");
        assert_eq!(in_notes(&query("zebra"), "A zebra"), "A <b>zebra</b>");
        assert_eq!(in_notes(&query("title:zebra"), "A zebra"), "");
        let title = Search::of_words("cafe", Within::Title);
        assert_eq!(in_content(&title, "Café"), "");
    }

    #[test]
    fn the_beginning_of_a_text_is_the_first_choice() {
        let content = "Annual report 2017 of the garden club\nMembers: 48\nFinances\n\
                       Income: 1,204.50 EUR\nExpenses: 987.10 EUR\nPlans for 2018\n\
                       A new greenhouse and a summer party";
        let passage = in_content(&query("greenhouse"), content);
        let (start, end) = passage.split_once("<b>greenhouse</b>").unwrap();
        assert!(start.starts_with("Annual report"));
        assert_eq!(end, " and a summer");
    }

    #[test]
    fn a_long_text_is_cut_between_words() {
        let content = format!("{} needle {}", "word ".repeat(100), "word ".repeat(100));
        let passage = in_content(&simple("needle"), &content);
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
        let passage = in_content(&simple("one two"), &content);
        assert!(passage.contains("<b>one</b> <b>two</b> x"), "{passage}");
    }

    #[test]
    fn strange_texts_are_fine() {
        let long = "ä".repeat(400);
        assert_eq!(in_content(&simple(&long), &long), "");
        let word = "ä".repeat(40);
        let content = format!("{long} {word} {long}");
        let expected = format!("<b>{word}</b>");
        assert!(in_content(&simple(&word), &content).contains(&expected));
        assert_eq!(in_content(&simple("a"), ""), "");
        assert_eq!(in_content(&query("NOT a"), "a b"), "");
    }
    #[test]
    fn the_first_letters_of_the_search_win() {
        for (search, expected) in [
            (query("東京 OR 東京都"), "これは<b>東京</b>都の報告"),
            (query("東京都 OR 東京"), "これは<b>東京都</b>の報告"),
            (query("京都 OR 東京"), "これは<b>東京</b>都の報告"),
            (query("告 OR 京都の"), "これは東<b>京都の</b>報<b>告</b>"),
        ] {
            assert_eq!(in_content(&search, "これは東京都の報告"), expected);
        }
        // The second letter has its mark as a character of its own.
        let search = query("カガ");
        let content = "aカカ\u{3099}b";
        assert_eq!(in_content(&search, content), "a<b>カカ\u{3099}</b>b");
    }

    /// 1,300 pairs of letters that are nowhere, in the order of their codes.
    fn many_pairs() -> String {
        let letters: Vec<_> = ('\u{5000}'..).take(2600).collect();
        let pairs = letters
            .chunks(2)
            .map(|pair| format!("{}{}", pair[0], pair[1]));
        format!("\"{}\"", pairs.collect::<Vec<_>>().join("a"))
    }

    #[test]
    fn many_letters_cost_no_more_than_a_few() {
        let query = many_pairs();
        assert!(query.chars().count() < 4096);
        let search = self::query(&format!("和平 OR {query}"));
        let mut content: String = ('\u{4e00}'..).take(300).cycle().take(300_000).collect();
        content.push_str("和平");
        let start = Instant::now();
        let passage = in_content(&search, &content);
        assert!(passage.ends_with("<b>和平</b>"), "{passage}");
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn without_time_a_passage_is_empty() {
        let search = query("fox OR notes:fox");
        let late = search.passages(Instant::now()).unwrap();
        assert_eq!(late.of_content("A fox"), "");
        assert_eq!(late.of_notes("A fox"), "");

        // Each word needs a comparison with each pattern.
        let patterns = vec!["*aa*b"; 400];
        let search = query(&patterns.join(" OR "));
        let content = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ".repeat(100_000);
        let start = Instant::now();
        let passages = search.passages(start + Duration::from_millis(100)).unwrap();
        assert_eq!(passages.of_content(&content), "");
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_text_full_of_matches_is_fast() {
        let content = "a b ".repeat(200_000);
        let start = Instant::now();
        let passage = in_content(&simple("a b c"), &content);
        assert!(
            passage.starts_with("<b>a</b> <b>b</b> <b>a</b>"),
            "{passage}"
        );
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}
