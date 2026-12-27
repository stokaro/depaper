//! The filter `localize_date`: a date in the words and in the order of a
//! language.
//!
//! The names and patterns are in `data/dates.txt`, see `data/README.md`. The
//! existing names of files were made with the same table, so it must not follow
//! a newer version of the Unicode data by itself: the files would move.
//!
//! The fields of a pattern, the choice of a name and the numbers of the weeks
//! follow the Python library Babel 2.18.0, which is under the BSD-3-Clause
//! License, see `data/LICENSE-BABEL`. Copyright (c) 2013-2026 by the Babel Team.

use std::collections::HashMap;
use std::sync::LazyLock;

use jiff::civil::{Date, DateTime};
use minijinja::Error;

use super::failed;
use super::text;

static TABLE: LazyLock<Table> = LazyLock::new(|| Table::new(include_str!("../../data/dates.txt")));

const HOUR: i32 = 60 * 60;

struct Table {
    /// The lines of each locale.
    locales: HashMap<&'static str, &'static str>,
    /// Other names of locales.
    others: HashMap<&'static str, &'static str>,
}

impl Table {
    fn new(source: &'static str) -> Self {
        let (locales, others) = source.split_once("\n=\n").unwrap_or((source, ""));
        let mut table = Self {
            locales: HashMap::new(),
            others: others
                .lines()
                .filter_map(|line| line.split_once(' '))
                .collect(),
        };
        let mut rest = locales;
        while let Some((name, lines)) = rest.split_once('\n') {
            // The lines of values begin with a space.
            let mut ends = lines.match_indices('\n').map(|(place, _)| place + 1);
            let end = match lines.starts_with(' ') {
                true => ends.find(|end| !lines[*end..].starts_with(' ')),
                false => Some(0),
            };
            let (values, next) = lines.split_at(end.unwrap_or(lines.len()));
            if !name.starts_with('#') {
                table.locales.insert(name, values);
            }
            rest = next;
        }
        table
    }

    fn known(&self, name: &str) -> Option<&'static str> {
        let known = self.locales.get_key_value(name).map(|(name, _)| *name);
        known.or_else(|| self.others.get(name).copied())
    }

    /// The locale for a name such as `de`, `de_DE` or `de_DE.UTF-8`.
    fn find(&self, name: &str) -> Option<Locale> {
        let name = name.split(['.', '@']).next().unwrap_or_default();
        let mut parts = name.split('_').peekable();
        let is_word = |part: &str| part.bytes().all(|byte| byte.is_ascii_alphabetic());
        let language = parts.next().filter(|part| is_word(part))?;
        let language = language.to_ascii_lowercase();
        let script = parts.next_if(|part| part.len() == 4 && is_word(part));
        let script = script.map(|part| part[..1].to_ascii_uppercase() + &part[1..].to_lowercase());
        let is_number = |part: &str| part.len() == 3 && part.parse::<u16>().is_ok();
        let territory = parts.next_if(|part| part.len() == 2 && is_word(part) || is_number(part));
        let territory = territory.map(str::to_ascii_uppercase);
        // `ZZ` stands for an unknown country.
        let territory = territory.filter(|territory| territory != "ZZ");
        let is_variant = |part: &&str| match part.as_bytes() {
            part if !part.iter().all(u8::is_ascii_alphanumeric) => false,
            [first, rest @ ..] => first.is_ascii_digit() && rest.len() == 3 || rest.len() >= 4,
            [] => false,
        };
        let variant = parts.next_if(is_variant).map(str::to_ascii_uppercase);
        if parts.next().is_some() {
            return None;
        }
        let joined = |language: &str, parts: &[&Option<String>]| {
            let parts = parts.iter().filter_map(|part| part.as_deref());
            let parts: Vec<_> = std::iter::once(language).chain(parts).collect();
            parts.join("_")
        };
        let find = |language: &str| {
            let forms: [&[_]; 3] = [
                &[&script, &territory, &variant],
                &[&script, &territory],
                &[&territory],
            ];
            let mut forms = forms.into_iter().map(|parts| joined(language, parts));
            forms.find_map(|name| self.known(&name))
        };
        let found = find(&language).or_else(|| {
            // An old name of the language.
            let newer = self.others.get(language.as_str())?;
            find(newer.split('_').next()?)
        });
        found.map(Locale)
    }
}

/// The words of a language around a month. The search for dates in texts uses them.
#[derive(Clone, Debug)]
pub struct DateWords {
    /// The names of each month: in full and short, in a date and alone.
    pub months: [Vec<&'static str>; 12],
    /// The words in a long date, such as `de` in `3 de abril de 2021`.
    pub between: Vec<&'static str>,
}

/// Nothing if the table has no names of months for this language.
#[must_use]
pub fn date_words(language: &str) -> Option<DateWords> {
    let locale = TABLE.find(language)?;
    let names = locale.value("M4")?;
    if Some(names) == Locale("root").value("M4") {
        return None;
    }
    let mut months: [Vec<_>; 12] = Default::default();
    for key in ["M4", "M3", "L4", "L3"] {
        let names = locale.value(key).unwrap_or_default().split('|');
        for (month, name) in months.iter_mut().zip(names) {
            month.push(name);
        }
    }
    // A pattern has its words in quotes.
    let pattern = locale.value("dl").unwrap_or_default();
    let between = pattern.split('\'').skip(1).step_by(2).collect();
    Some(DateWords { months, between })
}

#[derive(Clone, Copy)]
struct Locale(&'static str);

impl Locale {
    fn value(self, key: &str) -> Option<&'static str> {
        match self.entry(key) {
            // The same as inside a date.
            Some("=") => {
                let (kind, width) = key.split_at(1);
                let inside = match kind {
                    "L" => "M",
                    "c" => "E",
                    "q" => "Q",
                    _ => "B",
                };
                self.entry(&(inside.to_owned() + width))
            }
            entry => entry,
        }
    }

    fn entry(self, key: &str) -> Option<&'static str> {
        let mut name = self.0;
        loop {
            let mut lines = TABLE
                .locales
                .get(name)
                .into_iter()
                .flat_map(|own| own.lines());
            let value = lines.find_map(|line| {
                let value = line.strip_prefix(' ')?.strip_prefix(key)?;
                value.strip_prefix(' ')
            });
            if value.is_some() || name == "root" {
                return value.filter(|value| *value != "-");
            }
            // `de_AT` has only what is not in `de`.
            name = loop {
                name = name.rsplit_once('_').map_or("root", |(name, _)| name);
                if TABLE.locales.contains_key(name) {
                    break name;
                }
            };
        }
    }

    /// One of the names in a list, such as the third month.
    fn name(self, key: &str, number: usize) -> Option<&'static str> {
        self.value(key)?.split('|').nth(number)
    }

    /// The first day of the week, where Monday is 0, and the number of days
    /// that a week needs in a year to belong to it.
    fn week(self) -> (i32, i32) {
        let numbers = self.value("w").and_then(|week| {
            let (first, least) = week.split_once(' ')?;
            Some((first.parse().ok()?, least.parse().ok()?))
        });
        numbers.unwrap_or((0, 4))
    }

    /// The part of the day, such as `night1`.
    fn period(self, moment: DateTime) -> &'static str {
        let minute = i32::from(moment.hour()) * 60 + i32::from(moment.minute());
        let rules = self.value("r").unwrap_or_default();
        let found = rules.split('|').find_map(|rule| {
            let (name, times) = rule.split_once(' ')?;
            let fits = match times.split_once('-') {
                // The moment has no seconds either.
                None => times.parse() == Ok(minute) && moment.second() == 0,
                Some((from, before)) => {
                    let (from, before) = (from.parse().ok()?, before.parse().ok()?);
                    match from < before {
                        true => (from..before).contains(&minute),
                        // Over midnight.
                        false => minute >= from || minute < before,
                    }
                }
            };
            fits.then_some(name)
        });
        found.unwrap_or(half(moment))
    }

    fn period_name(self, kind: char, width: char, period: &str) -> Option<&'static str> {
        [width, '4', '5', '3'].into_iter().find_map(|width| {
            let names = self.value(&format!("{kind}{width}"))?;
            let mut names = names.split('|').filter_map(|name| name.split_once(' '));
            names
                .find(|(name, _)| *name == period)
                .map(|(_, name)| name)
        })
    }
}

fn half(moment: DateTime) -> &'static str {
    if moment.hour() < 12 { "am" } else { "pm" }
}

/// A date with its locale.
struct Localized {
    locale: Locale,
    /// Midnight if there is no time.
    moment: DateTime,
    /// The distance from UTC in seconds. A day has none.
    offset: Option<i32>,
}

/// Writes a date with one of the four lengths or with a pattern.
pub(super) fn write(
    writer: &mut String,
    date: super::Date,
    format: &str,
    locale: &str,
) -> Result<(), Error> {
    use super::Date;

    let (moment, offset) = match date {
        Date::Day(day) => (day.at(0, 0, 0, 0), None),
        Date::Moment(moment, offset) => (moment, Some(offset.unwrap_or(0))),
        Date::Clock(_) | Date::Distance(_) => return Err(failed("this is no date")),
    };
    let known = TABLE.find(locale);
    let unknown = || failed(format!("the locale `{locale}` is unknown, one is `de_DE`"));
    let date = Localized {
        locale: known.ok_or_else(unknown)?,
        moment,
        offset,
    };
    if !["full", "long", "medium", "short"].contains(&format) {
        return date.write(writer, format);
    }
    let pattern = |kind: char| {
        let key = format!("{kind}{}", &format[..1]);
        date.locale.value(&key).unwrap_or_default()
    };
    if offset.is_none() {
        return date.write(writer, pattern('d'));
    }
    let mut both = pattern('j');
    while let Some((before, rest)) = both.split_once('{') {
        writer.push_str(&before.replace('\'', ""));
        let is_day = rest.starts_with('1');
        date.write(writer, pattern(if is_day { 'd' } else { 't' }))?;
        both = rest.split_once('}').map_or("", |(_, rest)| rest);
    }
    writer.push_str(&both.replace('\'', ""));
    Ok(())
}

impl Localized {
    fn write(&self, writer: &mut String, pattern: &str) -> Result<(), Error> {
        let mut rest = pattern;
        let mut is_quoted = false;
        let mut quoted = String::new();
        while let Some(first) = rest.chars().next() {
            let mut size = first.len_utf8();
            if rest.starts_with("''") {
                size = 2;
            }
            if first == '\'' && size == 1 {
                // Text behind a quote without an end is not shown.
                is_quoted = !is_quoted;
                writer.push_str(&std::mem::take(&mut quoted));
            } else if is_quoted {
                quoted.push(first);
            } else if "GyYuQqMLwWdDFgEecabBhHKkmsSAzZOvVxX".contains(first) {
                size = rest.len() - rest.trim_start_matches(first).len();
                self.field(writer, first, size)?;
            } else {
                writer.push_str(&rest[..first.len_utf8()]);
            }
            rest = &rest[size..];
        }
        Ok(())
    }

    /// Writes one field, such as `MMMM` for the name of the month.
    fn field(&self, writer: &mut String, letter: char, count: usize) -> Result<(), Error> {
        let most = match letter {
            'W' | 'F' => 1,
            'w' | 'd' | 'h' | 'H' | 'K' | 'k' | 'm' | 's' => 2,
            'D' => 3,
            'z' | 'O' => 4,
            'E' | 'e' | 'c' => 6,
            'y' | 'Y' | 'u' | 'S' | 'A' => usize::MAX,
            'g' | 'v' | 'V' => 0,
            _ => 5,
        };
        let is_time = "abBhHKkmsSAz".contains(letter);
        let has_gap = letter == 'c' && count == 2 || letter == 'O' && matches!(count, 2 | 3);
        if count > most || has_gap {
            let field: String = std::iter::repeat_n(letter, count.min(10)).collect();
            return Err(failed(format!("`{field}` is no part of a date")));
        }
        if is_time && self.offset.is_none() {
            return Err(failed(format!(
                "`{letter}` needs a time, and a day has none"
            )));
        }
        if let Some(number) = self.number(letter, count) {
            let digits = number.to_string();
            text::fill(writer, '0', count.saturating_sub(digits.len()))?;
            writer.push_str(&digits);
            return Ok(());
        }
        if letter == 'S' {
            return self.fraction(writer, count);
        }
        let text = match letter {
            'z' | 'Z' | 'O' | 'x' | 'X' => self.zone(letter, count),
            _ => self.name(letter, count).map(str::to_owned),
        };
        writer.push_str(&text.ok_or_else(|| failed("this language has no name for this"))?);
        Ok(())
    }

    fn number(&self, letter: char, count: usize) -> Option<i32> {
        let (moment, day) = (self.moment, self.moment.date());
        let hour = i32::from(moment.hour());
        let (first, least) = self.locale.week();
        let weekday = i32::from(day.weekday().to_monday_zero_offset());
        Some(match letter {
            'y' | 'u' if count == 2 => i32::from(day.year()) % 100,
            'y' | 'u' => day.year().into(),
            'Y' if count == 2 => week_of_year(day, first, least).0 % 100,
            'Y' => week_of_year(day, first, least).0,
            'Q' | 'q' if count < 3 => i32::from(day.month() - 1) / 3 + 1,
            'M' | 'L' if count < 3 => day.month().into(),
            'w' => week_of_year(day, first, least).1,
            'W' => week(day.day().into(), weekday, first, least),
            'd' => day.day().into(),
            'D' => day.day_of_year().into(),
            'F' => i32::from(day.day() - 1) / 7 + 1,
            'e' | 'c' if count < 3 => (weekday - first).rem_euclid(7) + 1,
            'h' => (hour + 11) % 12 + 1,
            'H' => hour,
            'K' => hour % 12,
            'k' if hour == 0 => 24,
            'k' => hour,
            'm' => moment.minute().into(),
            's' => moment.second().into(),
            'A' => {
                let seconds = hour * HOUR + i32::from(moment.minute()) * 60;
                (seconds + i32::from(moment.second())) * 1000
                    + moment.subsec_nanosecond() / 1_000_000
            }
            _ => return None,
        })
    }

    fn name(&self, letter: char, count: usize) -> Option<&'static str> {
        let day = self.moment.date();
        let width = match count {
            0..=3 => '3',
            4 => '4',
            5 => '5',
            _ => '6',
        };
        let from = |kind: char, number: i8| {
            let number = usize::try_from(number).ok()?;
            self.locale.name(&format!("{kind}{width}"), number)
        };
        match letter {
            'G' => from('G', 1),
            'Q' | 'q' => from(letter, (day.month() - 1) / 3),
            'M' | 'L' => from(letter, day.month() - 1),
            'E' | 'e' => from('E', day.weekday().to_monday_zero_offset()),
            'c' => from('c', day.weekday().to_monday_zero_offset()),
            'a' => self.locale.period_name('B', width, half(self.moment)),
            _ => {
                let period = self.locale.period(self.moment);
                self.locale.period_name(letter, width, period)
            }
        }
    }

    /// The part of a second, rounded to so many digits.
    fn fraction(&self, writer: &mut String, count: usize) -> Result<(), Error> {
        let micros = self.moment.subsec_nanosecond() / 1000;
        let part = f64::from(micros) / 1_000_000.0;
        let digits = format!("{part:.0$}", count.min(6)).replace('.', "");
        // It can round up to a whole second, as in `10` for 0.95.
        let digits = digits.strip_prefix('0').unwrap_or(&digits);
        writer.push_str(digits);
        text::fill(writer, '0', count.saturating_sub(6))
    }

    fn zone(&self, letter: char, count: usize) -> Option<String> {
        let offset = self.offset.unwrap_or(0);
        // This is one hour too much for an offset such as -05:30. The name of
        // a file must stay the same, so the mistake stays too.
        let (hours, minutes) = (offset.div_euclid(HOUR), offset.rem_euclid(HOUR) / 60);
        let short = format!("{hours:+03}{minutes:02}");
        let long = format!("{hours:+03}:{minutes:02}");
        let from_gmt = || Some(self.locale.value("Z")?.replace("{0}", &long));
        Some(match (letter, count) {
            ('z', _) => {
                let key = if count == 4 { "z4" } else { "z3" };
                let name = self.locale.value(key).filter(|_| offset == 0);
                let other = || if count == 4 { from_gmt() } else { Some(short) };
                return name.map(str::to_owned).or_else(other);
            }
            ('O', 1) => "None".into(),
            ('O', _) | ('Z', 4) => return from_gmt(),
            ('X', _) | ('Z', 5) if offset == 0 => "Z".into(),
            ('x' | 'X', 1) if offset % HOUR == 0 => format!("{hours:+03}"),
            ('x' | 'X', 3 | 5) | ('Z', 5) => long,
            _ => short,
        })
    }
}

/// The number of the week that has the day with the number `day` of a month or
/// a year. It is 0 if the week belongs to the time before.
fn week(day: i32, weekday: i32, first: i32, least: i32) -> i32 {
    let start = (weekday - first - day + 1).rem_euclid(7);
    let number = (day + start - 1) / 7;
    number + i32::from(7 - start >= least)
}

/// The year and the number of the week.
fn week_of_year(day: Date, first: i32, least: i32) -> (i32, i32) {
    let weekday = i32::from(day.weekday().to_monday_zero_offset());
    let (year, of_year) = (i32::from(day.year()), i32::from(day.day_of_year()));
    let number = week(of_year, weekday, first, least);
    if number == 0 {
        let before = of_year
            + if day.year() > 1 && is_leap(year - 1) {
                366
            } else {
                365
            };
        return (year - 1, week(before, weekday, first, least));
    }
    // The last days of a year can belong to the first week of the next one.
    let after = of_year - if is_leap(year) { 366 } else { 365 };
    let rest = (weekday - first).rem_euclid(7) - (after - 1);
    let start = rest.rem_euclid(7);
    let begins = 1 - start;
    if after >= begins && 7 - start >= least {
        return (year + 1, 1);
    }
    (year, number)
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}
