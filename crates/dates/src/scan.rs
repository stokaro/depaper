//! The search in one text. It looks at each number and each word once, and reads a date from
//! there as far as it goes. So the time grows with the length of the text and not faster.

use time::{Date, Month};

use crate::languages::{LONGEST_WORD, Languages, folded, is_of_word};
use crate::{DateOrder, Part};

/// After so many numbers and words, the search asks whether it is over.
const BETWEEN_QUESTIONS: u32 = 1024;
/// The letters directly behind a day, for example in `3rd` and `1er`.
const OF_ORDINALS: [&str; 13] = [
    "st", "nd", "rd", "th", "er", "re", "e", "eme", "ste", "de", "ten", "a", "o",
];
const DASHES: [char; 5] = ['-', '\u{2010}', '\u{2011}', '\u{2013}', '\u{2212}'];
const LINE_ENDS: [char; 7] = [
    '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
];
/// Between the parts of a date with the name of its month.
const MOST_BETWEEN: usize = 4;

#[derive(Clone, Copy)]
pub(crate) struct Reading<'a> {
    pub order: DateOrder,
    pub languages: &'a Languages,
    /// An OCR field must have a printed day. A search may infer day one.
    pub needs_day: bool,
}

pub(crate) struct Scan<'a> {
    text: &'a str,
    at: usize,
    reading: Reading<'a>,
}

/// Why the search has stopped for a moment.
pub(crate) enum Pause {
    Found(Date, usize, usize),
    /// Somebody can end the search here.
    Question,
    End,
}

impl<'a> Scan<'a> {
    pub fn new(text: &'a str, reading: Reading<'a>) -> Self {
        Self {
            text,
            at: 0,
            reading,
        }
    }

    /// Goes on to the next date, or for some numbers and words. This is the slow part, so it
    /// takes no function of the caller: with one, it would be compiled in the crate of the
    /// caller, and without the optimization that this crate has in tests.
    pub fn go_on(&mut self) -> Pause {
        for _ in 0..BETWEEN_QUESTIONS {
            let rest = &self.text[self.at..];
            let Some(first) = rest.chars().next() else {
                return Pause::End;
            };
            if let Some((date, end)) = self.reading.date_at(&self.text[..self.at], rest) {
                let start = self.at;
                self.at += rest.len() - end.0.len();
                match date {
                    Some(date) => return Pause::Found(date, start, self.at),
                    None => continue,
                }
            }
            // A date begins with a whole number or a whole word.
            let is_same: fn(char) -> bool = match first {
                '0'..='9' => |sign| sign.is_ascii_digit(),
                sign if is_letter(sign) => is_letter,
                _ => |_| false,
            };
            let length = rest.find(|sign| !is_same(sign)).unwrap_or(rest.len());
            self.at += length.max(first.len_utf8());
        }
        Pause::Question
    }
}

fn is_letter(sign: char) -> bool {
    is_of_word(sign) && !sign.is_ascii_digit()
}

/// A number with its digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Number {
    value: u16,
    digits: usize,
}

impl Number {
    fn is_year(self) -> bool {
        self.digits == 4
    }

    fn is_short(self) -> bool {
        self.digits <= 2
    }
}

/// What is left of the text.
#[derive(Clone, Copy)]
struct Rest<'a>(&'a str);

/// What has the form of a date, and the text behind it. There is no date if the calendar
/// does not have it, as with `31 April 2021`. Then `April 2021` is not one either.
type Found<'a> = Option<(Option<Date>, Rest<'a>)>;

impl Rest<'_> {
    fn first(&self) -> Option<char> {
        self.0.chars().next()
    }

    fn number(&mut self) -> Option<Number> {
        let digits = self.0.bytes().take_while(u8::is_ascii_digit).count();
        let value = self.0[..digits.min(4)].parse().ok()?;
        self.0 = &self.0[digits..];
        (digits <= 4).then_some(Number { value, digits })
    }

    fn word(&mut self) -> Option<String> {
        let length = self.0.find(|sign| !is_letter(sign)).unwrap_or(self.0.len());
        let word = &self.0[..length];
        self.0 = &self.0[length..];
        let is_word = length > 0 && word.chars().nth(LONGEST_WORD).is_none();
        is_word.then(|| folded(word))
    }

    fn sign(&mut self, is_wanted: impl Fn(char) -> bool) -> Option<char> {
        let sign = self.first().filter(|sign| is_wanted(*sign))?;
        self.0 = &self.0[sign.len_utf8()..];
        Some(sign)
    }

    /// Goes over the spaces of this line.
    fn spaces(&mut self) -> bool {
        let before = self.0.len();
        let is_space = |sign: char| sign.is_whitespace() && !LINE_ENDS.contains(&sign);
        self.0 = self.0.trim_start_matches(is_space);
        self.0.len() < before
    }

    /// Goes to the next line if this one ends here.
    fn line_end(&mut self) -> bool {
        let before = self.0.len();
        let _ = self.sign(|sign| sign == '\r');
        let _ = self.sign(|sign| sign == '\n');
        let is_end = self.0.len() < before;
        self.spaces();
        is_end
    }

    /// A date ends here. A letter or a digit directly behind it makes something else of it.
    fn is_end(self) -> bool {
        !self.first().is_some_and(char::is_alphanumeric)
    }
}

fn is_apostrophe(sign: char) -> bool {
    sign == '\'' || sign == '\u{2019}'
}

fn is_dash(sign: char) -> bool {
    DASHES.contains(&sign)
}

/// `.`, `/` or `-`, and whether a space is beside it. All dashes are the same.
fn separator(rest: &mut Rest<'_>) -> Option<(char, bool)> {
    let is_before = rest.spaces();
    let sign = rest.sign(|sign| ['.', '/'].contains(&sign) || is_dash(sign))?;
    let is_behind = rest.spaces();
    Some((
        if is_dash(sign) { '-' } else { sign },
        is_before || is_behind,
    ))
}

/// Two digits up to 68 are a year of this century. So the day of a payment in the next year
/// is in the future, and not a hundred years ago.
fn whole_year(year: Number) -> u16 {
    match year.value {
        _ if year.is_year() => year.value,
        0..=68 => 2000 + year.value,
        _ => 1900 + year.value,
    }
}

fn date(year: u16, month: u16, day: u16) -> Option<Date> {
    let month = Month::try_from(u8::try_from(month).ok()?).ok()?;
    Date::from_calendar_date(year.into(), month, u8::try_from(day).ok()?).ok()
}

/// The date, or the one with the day and the month in the other places.
fn either(year: u16, month: u16, day: u16) -> Option<Date> {
    date(year, month, day).or_else(|| date(year, day, month))
}

/// Look for the year before consuming any month names. Otherwise "March
/// 2024-03-15" could consume the year as part of a month without a day.
pub(crate) fn year_first_in_zone(text: &str) -> Option<Date> {
    text.match_indices(|c: char| c.is_ascii_digit())
        .find_map(|(start, _)| {
            if text[..start].ends_with(|c: char| c.is_ascii_digit()) {
                return None;
            }
            let mut rest = Rest(&text[start..]);
            let year = rest.number().filter(|n| n.is_year() && n.value >= 1900)?;
            let separator = rest.sign(|c| matches!(c, '-' | '/' | '.'))?;
            let month = rest.number().filter(|n| n.is_short())?;
            rest.sign(|c| c == separator)?;
            let day = rest.number().filter(|n| n.is_short())?;
            date(year.value, month.value, day.value)
        })
}

impl<'a> Reading<'a> {
    pub fn whole(&self, text: &str) -> Option<Date> {
        let (date, rest) = self.date_at("", text)?;
        date.filter(|_| rest.0.is_empty())
    }

    /// The date that begins here.
    fn date_at<'t>(&self, before: &str, text: &'t str) -> Found<'t> {
        let rest = Rest(text);
        match rest.first()? {
            '0'..='9' => self
                .in_numbers(before, rest)
                .or_else(|| with_units(rest, self.needs_day))
                .or_else(|| self.day_first(rest))
                .or_else(|| self.year_first(rest)),
            sign if is_letter(sign) => self.month_first(rest),
            _ => None,
        }
    }

    fn in_numbers<'t>(&self, before: &str, mut rest: Rest<'t>) -> Found<'t> {
        let one = rest.number()?;
        let (sign, has_space) = separator(&mut rest)?;
        let two = rest.number()?;
        let (other_sign, has_other_space) = separator(&mut rest)?;
        let three = rest.number()?;
        let numbers = [one, two, three];
        let [first, second, third] = numbers.map(|number| number.value);
        let is_same = sign == other_sign;
        let has_space = has_space || has_other_space;
        let date = match numbers.map(Number::is_year) {
            // `Page 1/2 - 2021`
            _ if has_space && !is_same => return None,
            [true, false, false] if two.is_short() && three.is_short() => {
                // The time can be directly behind it: `2021-04-03T10:00`
                let mut behind = rest;
                let has_time = behind.sign(|sign| sign == 'T').is_some()
                    && behind.number().is_some_and(Number::is_short);
                if !has_time && !rest.is_end() {
                    return None;
                }
                let [month, day] = match self.order.is_day_first_after_year() {
                    true => [third, second],
                    false => [second, third],
                };
                return Some((either(first, month, day), rest));
            }
            [false, false, true] if one.is_short() && two.is_short() => {
                let [day, month] = match self.order.is_day_first_before_year() {
                    true => [first, second],
                    false => [second, first],
                };
                either(third, month, day)
            }
            // Four numbers in a row are the address of a computer or a version.
            [false, false, false]
                if is_same && !has_space && !is_in_longer_row(before, sign, rest) =>
            {
                self.with_short_year(numbers)
            }
            _ => return None,
        };
        rest.is_end().then_some((date, rest))
    }

    fn with_short_year(&self, numbers: [Number; 3]) -> Option<Date> {
        let part = |part| numbers[self.order.place(part)];
        let [day, month, year] = [Part::Day, Part::Month, Part::Year].map(part);
        if year.digits != 2 || !day.is_short() || !month.is_short() {
            return None;
        }
        either(whole_year(year), month.value, day.value)
    }

    /// `3 April 2021`, `3rd of April, 2021`, `03-Apr-21`
    fn day_first<'t>(&self, mut rest: Rest<'t>) -> Found<'t> {
        let day = rest.number().filter(|number| number.is_short())?;
        self.ordinal(&mut rest);
        self.between(&mut rest);
        let month = self.month(&mut rest)?;
        let year = self.year(&mut rest)?;
        Some((date(whole_year(year), month.into(), day.value), rest))
    }

    /// `April 3, 2021` and `April 2021`
    fn month_first<'t>(&self, mut rest: Rest<'t>) -> Found<'t> {
        let month = self.month(&mut rest)?;
        let with_day = |mut rest: Rest<'t>| {
            self.between(&mut rest);
            let day = rest.number().filter(|number| number.is_short())?;
            self.ordinal(&mut rest);
            let year = self.year(&mut rest)?;
            Some((date(whole_year(year), month.into(), day.value), rest))
        };
        with_day(rest).or_else(|| {
            if self.needs_day {
                return None;
            }
            let year = self.year(&mut rest).filter(|year| year.is_year())?;
            Some((date(whole_year(year), month.into(), 1), rest))
        })
    }

    /// `2021. április 3.`
    fn year_first<'t>(&self, mut rest: Rest<'t>) -> Found<'t> {
        let year = rest.number().filter(|number| number.is_year())?;
        self.between(&mut rest);
        let month = self.month(&mut rest)?;
        self.between(&mut rest);
        let day = rest.number().filter(|number| number.is_short())?;
        self.ordinal(&mut rest);
        let date = date(whole_year(year), month.into(), day.value);
        rest.is_end().then_some((date, rest))
    }

    /// The year at the end of a date, perhaps on the next line. With two digits, it needs a
    /// sign before it, because it is a time in `3 April 21 Uhr`.
    fn year(&self, rest: &mut Rest<'_>) -> Option<Number> {
        let mut is_direct = self.between(rest);
        if rest.line_end() {
            is_direct = false;
        }
        let year = rest.number()?;
        let is_year = year.is_year() || year.digits == 2 && is_direct;
        (is_year && rest.is_end()).then_some(year)
    }

    fn month(&self, rest: &mut Rest<'_>) -> Option<u8> {
        let first = rest.word()?;
        let mut behind = *rest;
        if self.languages.is_before_number(&first) {
            behind.spaces();
            let number = behind.number().filter(|number| number.is_short())?;
            *rest = behind;
            return u8::try_from(number.value).ok();
        }
        // Some names have several words, for example `dhen Ghearran` in Scottish Gaelic and
        // `d’abril` in Catalan.
        let mut names = self.languages.names(&first).iter();
        let (month, end) = names.find_map(|(words, month)| {
            let mut behind = *rest;
            let mut is_next = |word| {
                let is_apart = behind.spaces() || behind.sign(is_apostrophe).is_some();
                is_apart && behind.word().as_ref() == Some(word)
            };
            words.iter().all(&mut is_next).then_some((*month, behind))
        })?;
        *rest = end;
        Some(month)
    }

    /// What is directly behind a day and belongs to it.
    fn ordinal(&self, rest: &mut Rest<'_>) {
        let mut behind = *rest;
        if behind.sign(|sign| sign == '°').is_some() {
            *rest = behind;
        } else if let Some(word) = behind.word()
            && OF_ORDINALS.contains(&&*word)
            && self.languages.names(&word).is_empty()
        {
            *rest = behind;
        }
    }

    /// Goes over spaces, signs and words such as `of`. The result says whether the last one
    /// was a sign that belongs to a number directly behind it, as in `Apr-21` and `'21`.
    fn between(&self, rest: &mut Rest<'_>) -> bool {
        let mut is_direct = false;
        for _ in 0..MOST_BETWEEN {
            if rest.spaces() {
                is_direct = false;
                continue;
            }
            let is_sign =
                |sign| [',', '.', '/'].contains(&sign) || is_apostrophe(sign) || is_dash(sign);
            if let Some(sign) = rest.sign(is_sign) {
                is_direct = sign != ',';
                continue;
            }
            let mut behind = *rest;
            match behind.word() {
                Some(word) if self.languages.is_between(&word) => *rest = behind,
                _ => break,
            }
        }
        is_direct
    }
}

/// `2021年4月3日` and `2021年4月`, which need no language.
fn with_units(mut rest: Rest<'_>, needs_day: bool) -> Found<'_> {
    let year = with_unit(&mut rest, ['年', '년']).filter(|number| number.is_year())?;
    let month = with_unit(&mut rest, ['月', '월'])?;
    let day = match with_unit(&mut rest, ['日', '일']) {
        Some(day) => day.value,
        None if needs_day => return None,
        None => 1,
    };
    Some((date(year.value, month.value, day), rest))
}

fn with_unit(rest: &mut Rest<'_>, units: [char; 2]) -> Option<Number> {
    let mut behind = *rest;
    behind.spaces();
    let number = behind.number()?;
    behind.sign(|sign| units.contains(&sign))?;
    *rest = behind;
    Some(number)
}

/// Whether the three numbers are a part of a longer row with the same sign, such as
/// `10.12.10.11`. A period such as `01.02.24-29.02.24` has two dates.
fn is_in_longer_row(before: &str, sign: char, mut rest: Rest<'_>) -> bool {
    let mut before = before.chars().rev();
    let is_same = |own: char| own == sign || is_dash(own) && sign == '-';
    let begins_before =
        before.next().is_some_and(is_same) && before.next().is_some_and(|own| own.is_ascii_digit());
    let goes_on = separator(&mut rest) == Some((sign, false)) && rest.number().is_some();
    begins_before || goes_on
}
