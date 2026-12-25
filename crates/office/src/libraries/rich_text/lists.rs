//! The numbers and bullets of lists.
//!
//! WordCraft counts the entries itself and does not know which of them belong
//! together: each list that goes on after other text begins at its first number
//! again. A wrong number of a paragraph is worse than none. Most files have the
//! right one as text beside each entry, so the page and the text get that one, and
//! the entry is a usual paragraph for WordCraft.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::Change;

/// A file has some hundred lists at most.
const MOST_LISTS: usize = 10_000;

/// In place of a word, because the letters behind it would become a part of the word
/// before it.
pub const NOTHING: &str = "\\depapernone ";

/// How far the text of a level stands from the edge, and its first line from there.
const INDENT: i32 = 720;
const HANGING: i32 = -360;

/// The settings of a paragraph that decide about its number.
#[derive(Clone, Copy, Debug, Default)]
pub struct Entry {
    /// The number of the list, with the place of the word for it.
    list: Option<(i32, usize, usize)>,
    pub level: i32,
    pub has_indent: bool,
    /// In the way of Word 6, a paragraph has a description of its number and no list.
    pub is_described: bool,
}

impl Entry {
    pub fn list(&mut self, number: i32, at: &Range<usize>) {
        self.list = Some((number, at.start, at.end));
    }
}

/// What has come before the end of the paragraph that is read now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Paragraph {
    /// Whether the file has its number as text.
    pub has_number: bool,
    /// Whether the looks of the letters begin new in it.
    pub is_plain: bool,
    pub has_words: bool,
    /// The list of the paragraph before, if WordCraft counts it.
    before: Option<i32>,
}

/// The levels of a list, one bit for each.
#[derive(Clone, Copy, Debug, Default)]
struct Levels {
    now: u16,
    without_number: u16,
    /// Those of them that have a word as their sign.
    with_word: u16,
    bullets: u16,
    /// WordCraft does not count them in the way of the file.
    others: u16,
    indents: [(Option<i32>, Option<i32>); 9],
}

impl Levels {
    fn indent(&self, level: i32) -> String {
        let level = level.clamp(0, 8);
        let (first, all) = self.indents[level as usize];
        let first = first.unwrap_or(HANGING);
        let all = all.unwrap_or(INDENT * (level + 1));
        format!("\\fi{first}\\li{all} ")
    }
}

/// A word that puts paragraphs into a list. They have it in common until the next
/// `\pard`.
#[derive(Debug, Default)]
struct Word {
    end: usize,
    /// What stands there for WordCraft.
    change: Option<String>,
    /// The entries whose number comes from WordCraft and is right.
    counted: u64,
}

#[derive(Debug, Default)]
pub struct Lists {
    /// The list that is read now, all lists, and the same with the numbers that the
    /// text has for them.
    now: (i32, Levels),
    all: HashMap<i32, Levels>,
    numbers: HashMap<i32, (i32, Levels)>,
    begun: HashSet<i32>,
    /// By their places.
    words: HashMap<usize, Word>,
    pub paragraph: Paragraph,
    /// The entries whose number is missing or can be wrong.
    open: u64,
}

impl Lists {
    pub fn part(&mut self, name: &str, number: Option<i32>) {
        /// The last kind of a number that WordCraft knows.
        const KINDS: i32 = 0x27;
        const BULLET: i32 = 23;
        const NO_NUMBER: i32 = 255;
        let (list, levels) = &mut self.now;
        match name {
            "list" | "listoverride" => *levels = Levels::default(),
            "listlevel" => levels.now = if levels.now == 0 { 1 } else { levels.now << 1 },
            "levelnfc" => match number.unwrap_or_default() {
                NO_NUMBER => levels.without_number |= levels.now,
                BULLET => levels.bullets |= levels.now,
                0..=KINDS => {}
                _ => levels.others |= levels.now,
            },
            // The list begins at another number, or looks different.
            "listoverridestartat" | "listoverrideformat" => levels.others = u16::MAX,
            "fi" | "li" => {
                let level = levels.now.checked_ilog2().unwrap_or_default() as usize;
                if let Some((first, all)) = levels.indents.get_mut(level) {
                    *(if name == "fi" { first } else { all }) = number;
                }
            }
            "listid" => {
                *list = number.unwrap_or_default();
                if self.all.len() < MOST_LISTS {
                    self.all.entry(*list).or_insert(*levels);
                }
            }
            "ls" if self.numbers.len() < MOST_LISTS => {
                let mut known = self.all.get(list).copied().unwrap_or_default();
                known.others |= levels.others;
                self.numbers
                    .insert(number.unwrap_or_default(), (*list, known));
            }
            _ => {}
        }
    }

    /// The sign of the level that is read now. Its first letter is the length.
    pub fn sign(&mut self, sign: &str) {
        if sign.chars().next().is_some_and(|length| length != '\0') {
            let levels = &mut self.now.1;
            levels.with_word |= levels.now;
        }
    }

    /// Says whether the entry lacks a word that is the sign of its level.
    pub fn end_paragraph(&mut self, entry: Entry, has_words: bool) -> bool {
        let paragraph = std::mem::take(&mut self.paragraph);
        let has_number = paragraph.has_number;
        let has_words = has_words || paragraph.has_words;
        let Some((number, start, end)) = entry.list else {
            let is_open = entry.is_described && !has_number && has_words;
            self.open += u64::from(is_open);
            return false;
        };
        let known = self.numbers.get(&number).copied();
        let (list, levels) = known.unwrap_or_default();
        let level = u32::try_from(entry.level).unwrap_or_default();
        let level = 1_u16.checked_shl(level).unwrap_or_default();
        let word = self.words.entry(start).or_default();
        word.end = end;
        // The number 0 is no list. For a level without a number, WordCraft shows a
        // bullet. Often it is the one of a heading, and LibreOffice writes each
        // heading as such a list.
        if !has_number && (number == 0 || levels.without_number & level != 0) {
            word.change.get_or_insert_with(|| NOTHING.into());
            return number != 0 && levels.with_word & level != 0;
        }
        let is_first = self.begun.insert(list);
        if has_number {
            word.change.get_or_insert_with(|| match entry.has_indent {
                true => NOTHING.into(),
                false => levels.indent(entry.level),
            });
            return false;
        }
        self.paragraph.before = Some(list);
        let is_next = paragraph.before.map_or(is_first, |before| before == list);
        let is_right = levels.bullets & level != 0
            || (is_next && known.is_some() && levels.others & level == 0);
        if has_words && is_right {
            word.counted += 1;
        } else if has_words {
            self.open += 1;
        }
        false
    }

    /// WordCraft begins again in each cell.
    pub fn end_cell(&mut self) {
        self.paragraph.before = None;
    }

    /// The number of the entries whose number is missing or can be wrong.
    pub fn finish(self, changes: &mut Vec<Change>) -> u64 {
        let mut open = self.open;
        for (start, word) in self.words {
            if let Some(change) = word.change {
                changes.push(Change::new(start..word.end, &change));
                open += word.counted;
            }
        }
        open
    }
}
