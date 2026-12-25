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

const MOST_LEVELS: usize = 9;

/// The kinds of a number. WordCraft knows those up to the last one.
const LAST_KIND: i32 = 0x27;
const BULLET: i32 = 23;
const NO_NUMBER: i32 = 255;

/// The highest first number that WordCraft knows.
const LAST_START: i32 = 32_767;

/// The bytes that WordCraft shows before and behind a number.
const MOST_AROUND: usize = 8;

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
    /// Whether the file has its number as text, and whether nothing is in this text.
    pub has_number: bool,
    pub is_number_empty: bool,
    /// Whether the looks of the letters begin new in it.
    pub is_plain: bool,
    pub has_words: bool,
    /// The list of the paragraph before, if WordCraft counts it.
    before: Option<i32>,
}

/// What a level shows before the text.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sign {
    Nothing,
    /// The numbers of so many levels, up to this one, with points between them.
    Numbers(usize),
    /// WordCraft shows something else.
    Other,
}

impl Sign {
    /// The first letter is the length, and the low ones stand for the numbers of the
    /// levels.
    fn new(sign: &str, level: usize) -> Option<Self> {
        let mut letters = sign.chars();
        let length = letters.next()? as usize;
        if length == 0 {
            return Some(Self::Nothing);
        }
        let letters: Vec<char> = letters.take(length).collect();
        let is_number = |letter: &char| (*letter as usize) < MOST_LEVELS;
        let first = letters.iter().position(is_number);
        let last = letters.iter().rposition(is_number);
        let (Some(first), Some(last)) = (first, last) else {
            return Some(Self::Other);
        };
        let fits = |around: &[char]| {
            let is_known = |letter: &char| !letter.is_control() && *letter != '%';
            let bytes: usize = around.iter().map(|letter| letter.len_utf8()).sum();
            bytes <= MOST_AROUND && around.iter().all(is_known)
        };
        let numbers: String = letters[first..=last].iter().collect();
        let known = (0..=level).find(|start| {
            let levels = (*start..=level).map(|level| char::from(level as u8).to_string());
            levels.collect::<Vec<_>>().join(".") == numbers
        });
        let known = known.filter(|_| fits(&letters[..first]) && fits(&letters[last + 1..]));
        Some(known.map_or(Self::Other, |start| Self::Numbers(level + 1 - start)))
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Level {
    kind: i32,
    sign: Option<Sign>,
    /// Whether the file says something about its numbers that WordCraft does not know.
    is_open: bool,
    first: Option<i32>,
    all: Option<i32>,
}

impl Level {
    fn is_silent(&self) -> bool {
        self.kind == NO_NUMBER || self.sign == Some(Sign::Nothing)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Levels {
    count: usize,
    all: [Level; MOST_LEVELS],
    /// The same as in [`Level`], for the whole list.
    is_open: bool,
}

impl Levels {
    fn last(&mut self) -> Option<&mut Level> {
        self.all[..self.count].last_mut()
    }

    /// Nothing if the file does not say how it is.
    fn level(&self, level: i32) -> Option<&Level> {
        let level = self.all[..self.count].get(usize::try_from(level).ok()?);
        level.filter(|_| !self.is_open)
    }

    /// Whether WordCraft shows the numbers of a level in the way of the file. All that
    /// is not known here is wrong.
    fn is_counted(&self, level: i32) -> bool {
        let Some(Sign::Numbers(shown)) = self.level(level).and_then(|level| level.sign) else {
            return false;
        };
        let end = level as usize + 1;
        self.all[end - shown..end].iter().all(|level| {
            !level.is_open && (0..=LAST_KIND).contains(&level.kind) && level.kind != BULLET
        })
    }

    fn indent(&self, level: i32) -> String {
        let level = level.clamp(0, MOST_LEVELS as i32 - 1);
        let own = self.all[level as usize];
        let first = own.first.unwrap_or(HANGING);
        let all = own.all.unwrap_or(INDENT * (level + 1));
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
    /// The list that is read now, all lists, and the numbers that the text has for
    /// them, with what the file says only about this number.
    now: (i32, Levels),
    is_override: bool,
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
        let (list, levels) = &mut self.now;
        match name {
            "list" | "listoverride" => {
                *levels = Levels::default();
                self.is_override = name == "listoverride";
            }
            "listlevel" => levels.count = (levels.count + 1).min(MOST_LEVELS),
            "listid" => {
                *list = number.unwrap_or_default();
                if !self.is_override && self.all.len() < MOST_LISTS {
                    self.all.entry(*list).or_insert(*levels);
                }
            }
            "ls" if self.numbers.len() < MOST_LISTS => {
                self.numbers.insert(number.unwrap_or_default(), self.now);
            }
            // How the numbers look, and what only the program needs.
            "ls" | "listtemplateid" | "listsimple" | "listhybrid" | "listname"
            | "liststylename" | "listpicture" | "listoverridecount" | "lfolevel" | "leveljc"
            | "leveljcn" | "levelfollow" | "levelspace" | "levelindent" | "leveltemplateid"
            | "levelnumbers" => {}
            // Another first number in one of the levels.
            "listoverridestartat" => {
                for level in &mut levels.all {
                    level.is_open = true;
                }
            }
            _ => {
                let is_on = number != Some(0);
                let is_of_list = name.starts_with("list") || name.starts_with("lfo");
                levels.is_open |= is_on && is_of_list;
                let Some(level) = levels.last() else { return };
                match name {
                    "levelnfc" | "levelnfcn" => level.kind = number.unwrap_or_default(),
                    "levelstartat" => {
                        let start = number.unwrap_or_default();
                        level.is_open |= !(0..=LAST_START).contains(&start);
                    }
                    "fi" => level.first = number,
                    "li" => level.all = number,
                    // They make another number of a letter, or hide it.
                    "caps" | "v" => level.is_open |= is_on,
                    _ => level.is_open |= is_on && name.starts_with("level"),
                }
            }
        }
    }

    /// The sign of the level that is read now.
    pub fn sign(&mut self, sign: &str) {
        let levels = &mut self.now.1;
        let place = levels.count.saturating_sub(1);
        if let Some(level) = levels.last() {
            level.sign = Sign::new(sign, place);
        }
    }

    /// The list with this number, as the file has it before its text. The two tables
    /// can stand in any order.
    fn list(&self, number: i32) -> (i32, Levels) {
        let (list, own) = self.numbers.get(&number).copied().unwrap_or_default();
        let mut levels = self.all.get(&list).copied().unwrap_or_default();
        levels.is_open |= own.is_open;
        for (level, own) in levels.all.iter_mut().zip(&own.all) {
            level.is_open |= own.is_open;
        }
        (list, levels)
    }

    /// Says whether the entry lacks a word that is the sign of its level.
    pub fn end_paragraph(&mut self, entry: Entry, has_words: bool) -> bool {
        let paragraph = std::mem::take(&mut self.paragraph);
        let has_number = paragraph.has_number;
        let has_words = has_words || paragraph.has_words;
        let lacks_number = !has_number || paragraph.is_number_empty;
        let Some((number, start, end)) = entry.list else {
            self.open += u64::from(entry.is_described && lacks_number && has_words);
            return false;
        };
        let (list, levels) = self.list(number);
        let level = levels.level(entry.level);
        let word = self.words.entry(start).or_default();
        word.end = end;
        // The number 0 is no list.
        let is_silent = number == 0 || level.is_some_and(Level::is_silent);
        let is_bullet = level.is_some_and(|level| level.kind == BULLET);
        // For a level without a number, WordCraft shows a bullet. Often it is the one
        // of a heading, and LibreOffice writes each heading as such a list.
        if !has_number && is_silent {
            word.change.get_or_insert_with(|| NOTHING.into());
            let level = level.filter(|_| number != 0);
            if level.is_some_and(|level| level.kind != NO_NUMBER) {
                // It has a number that WordCraft does not count now.
                self.begun.insert(list);
            }
            let sign = level.and_then(|level| level.sign);
            return sign.is_some_and(|sign| sign != Sign::Nothing);
        }
        let is_first = self.begun.insert(list);
        if has_number {
            word.change.get_or_insert_with(|| match entry.has_indent {
                true => NOTHING.into(),
                false => levels.indent(entry.level),
            });
            self.open += u64::from(lacks_number && has_words && !is_silent && !is_bullet);
            return false;
        }
        self.paragraph.before = Some(list);
        let is_next = paragraph.before.map_or(is_first, |before| before == list);
        let is_right = is_bullet || is_next && levels.is_counted(entry.level);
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
