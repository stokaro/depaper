//! Dates and times as texts, such as `2024-03-15` and `2024-03-15T10:11Z`.
//!
//! There are two rules, and a text can follow either. The strict one is that
//! of `datetime.fromisoformat` in Python. The other one allows one digit in
//! place of two.

use jiff::Span;
use jiff::civil::{self, DateTime, ISOWeekDate, Weekday};

use super::date::Date;

const DAY: i32 = 24 * 60 * 60;

pub(super) fn parse(text: &str) -> Option<Date> {
    read(text, true).or_else(|| read(text, false))
}

fn read(text: &str, is_strict: bool) -> Option<Date> {
    let mut rest = Rest(text);
    let day = match is_strict {
        true => rest.strict_day()?,
        false => rest.loose_day()?,
    };
    if rest.0.is_empty() {
        return Some(Date::Day(day));
    }
    let between = rest.0.chars().next()?;
    if !is_strict && !matches!(between, 'T' | ' ') {
        return None;
    }
    rest.0 = &rest.0[between.len_utf8()..];
    let (moment, offset) = match is_strict {
        true => (rest.strict_time()?.on(day)?, rest.strict_offset()?),
        false => (rest.loose_time()?.on(day)?, rest.loose_offset()?),
    };
    rest.0.is_empty().then_some(Date::Moment(moment, offset))
}

#[derive(Default)]
struct Clock {
    hour: i32,
    minute: i32,
    second: i32,
    micros: i32,
}

impl Clock {
    fn on(self, day: civil::Date) -> Option<DateTime> {
        let nanos = self.micros * 1000;
        let part = |number: i32| i8::try_from(number).ok();
        if self.hour == 24 && (self.minute, self.second, nanos) == (0, 0, 0) {
            let next = day.checked_add(Span::new().days(1)).ok()?;
            return Some(next.at(0, 0, 0, 0));
        }
        let (hour, minute) = (part(self.hour)?, part(self.minute)?);
        let time = civil::Time::new(hour, minute, part(self.second)?, nanos);
        // 60 is a second for some calendars, but not for Python.
        (self.second < 60).then_some(day.to_datetime(time.ok()?))
    }
}

struct Rest<'a>(&'a str);

impl Rest<'_> {
    fn takes(&mut self, wanted: &[char]) -> Option<char> {
        let found = self.0.chars().next().filter(|c| wanted.contains(c))?;
        self.0 = &self.0[found.len_utf8()..];
        Some(found)
    }

    /// A number with so many digits, and as many of them as there are.
    fn number(&mut self, least: usize, most: usize) -> Option<i32> {
        let digits = self.0.bytes().take(most);
        let count = digits.take_while(u8::is_ascii_digit).count();
        let (number, rest) = self.0.split_at(count);
        if count < least {
            return None;
        }
        self.0 = rest;
        number.parse().ok()
    }

    fn is_at_digit(&self) -> bool {
        self.0.starts_with(|c: char| c.is_ascii_digit())
    }

    fn strict_day(&mut self) -> Option<civil::Date> {
        let year = self.number(4, 4)?;
        let dash = self.takes(&['-']).is_some();
        if self.takes(&['W']).is_some() {
            let week = self.number(2, 2)?;
            let has_day = match dash {
                true => self.takes(&['-']).is_some(),
                false => self.is_at_digit(),
            };
            let day = if has_day { self.number(1, 1)? } else { 1 };
            let day = Weekday::from_monday_one_offset(i8::try_from(day).ok()?).ok()?;
            let week = i8::try_from(week).ok()?;
            let day = ISOWeekDate::new(i16::try_from(year).ok()?, week, day).ok()?;
            return Some(day.date());
        }
        let month = self.number(2, 2)?;
        if dash {
            self.takes(&['-'])?;
        }
        date(year, month, self.number(2, 2)?)
    }

    fn loose_day(&mut self) -> Option<civil::Date> {
        let year = self.number(4, 4)?;
        self.takes(&['-'])?;
        let month = self.number(1, 2)?;
        self.takes(&['-'])?;
        date(year, month, self.number(1, 2)?)
    }

    fn strict_time(&mut self) -> Option<Clock> {
        let mut clock = Clock {
            hour: self.number(2, 2)?,
            ..Clock::default()
        };
        let colon = self.takes(&[':']).is_some();
        if !colon && !self.is_at_digit() {
            return Some(clock);
        }
        clock.minute = self.number(2, 2)?;
        let more = match colon {
            true => self.takes(&[':']).is_some(),
            false => self.is_at_digit(),
        };
        if more {
            clock.second = self.number(2, 2)?;
            clock.micros = self.fraction()?;
        }
        Some(clock)
    }

    fn loose_time(&mut self) -> Option<Clock> {
        let hour = self.number(1, 2).filter(|hour| *hour < 24)?;
        self.takes(&[':'])?;
        let mut clock = Clock {
            hour,
            minute: self.number(1, 2)?,
            ..Clock::default()
        };
        if self.takes(&[':']).is_some() {
            clock.second = self.number(1, 2)?;
            clock.micros = self.fraction()?;
        }
        Some(clock)
    }

    /// The part of a second, in microseconds. More digits are cut off.
    fn fraction(&mut self) -> Option<i32> {
        if self.takes(&['.', ',']).is_none() {
            return Some(0);
        }
        let start = self.0;
        let mut micros = self.number(1, 6)?;
        for _ in start.len() - self.0.len()..6 {
            micros *= 10;
        }
        self.0 = self.0.trim_start_matches(|c: char| c.is_ascii_digit());
        Some(micros)
    }

    /// The distance from UTC in seconds, or nothing if the text has none.
    #[expect(clippy::option_option, reason = "the outer one is a mistake")]
    fn strict_offset(&mut self) -> Option<Option<i32>> {
        if self.0.is_empty() {
            return Some(None);
        }
        let sign = self.takes(&['Z', '+', '-'])?;
        if sign == 'Z' {
            return Some(Some(0));
        }
        let clock = self.strict_time()?;
        let distance = clock.hour * 3600 + clock.minute * 60 + clock.second;
        east(sign, distance).map(Some)
    }

    #[expect(clippy::option_option, reason = "the outer one is a mistake")]
    fn loose_offset(&mut self) -> Option<Option<i32>> {
        self.0 = self.0.trim_start();
        if self.0.is_empty() {
            return Some(None);
        }
        let sign = self.takes(&['Z', '+', '-'])?;
        if sign == 'Z' {
            return Some(Some(0));
        }
        let hours = self.number(2, 2)?;
        let colon = self.takes(&[':']).is_some();
        let minutes = match colon || self.is_at_digit() {
            true => self.number(2, 2)?,
            false => 0,
        };
        east(sign, hours * 3600 + minutes * 60).map(Some)
    }
}

fn east(sign: char, distance: i32) -> Option<i32> {
    let distance = Some(distance).filter(|distance| *distance < DAY)?;
    Some(if sign == '-' { -distance } else { distance })
}

fn date(year: i32, month: i32, day: i32) -> Option<civil::Date> {
    let year = i16::try_from(year).ok().filter(|year| *year > 0)?;
    let (month, day) = (i8::try_from(month).ok()?, i8::try_from(day).ok()?);
    civil::Date::new(year, month, day).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Observed with paperless-ngx v3.6.3 and the filter `datetime`.
    #[test]
    fn a_text_is_a_date_by_one_of_two_rules() {
        for line in include_str!("../../tests/data/iso.jsonl").lines() {
            let (text, wanted): (String, Option<String>) = serde_json::from_str(line).unwrap();
            let shown = parse(&text).map(|date| {
                let (moment, offset) = date.parts().unwrap();
                let offset = offset.map(|east| {
                    let seconds = east.abs();
                    let sign = if east < 0 { '-' } else { '+' };
                    let mut text = format!("{sign}{:02}{:02}", seconds / 3600, seconds / 60 % 60);
                    if seconds % 60 > 0 {
                        text += &format!("{:02}", seconds % 60);
                    }
                    text
                });
                let day = moment.strftime("%Y-%m-%d %H:%M:%S.%6f");
                format!("{day} {}", offset.unwrap_or_default())
            });
            assert_eq!(shown, wanted, "{text}");
        }
    }
}
