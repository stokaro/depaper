//! `strftime` with English names, as in the C locale.

use jiff::civil::{Date as Day, DateTime};
use minijinja::Error;

use super::date::{Date, day_name, month_name, with_colon};
use super::failed;
use super::text;

/// What stands between `%` and the letter.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Form {
    /// `-`, `_` or `0`.
    fill: Option<char>,
    is_upper: bool,
    is_swapped: bool,
    width: Option<usize>,
}

pub(super) fn strftime(date: Date, format: &str) -> Result<String, Error> {
    let (moment, offset) = date
        .parts()
        .ok_or_else(|| failed("a time between two others has no format"))?;
    let mut writer = String::new();
    write(&mut writer, moment, offset, format)?;
    Ok(writer)
}

fn write(
    writer: &mut String,
    moment: DateTime,
    offset: Option<i32>,
    format: &str,
) -> Result<(), Error> {
    let mut rest = format;
    while let Some(start) = rest.find('%') {
        writer.push_str(&rest[..start]);
        rest = &rest[start..];
        let (form, after) = Form::read(&rest[1..]);
        let colon = after.strip_prefix(":z");
        let mut letters = colon.map_or(after, |_| ":z").chars();
        let Some(letter) = letters.next() else {
            break;
        };
        let after = colon.unwrap_or(&after[letter.len_utf8()..]);
        let known = match pattern(letter) {
            Some(inner) => {
                let mut whole = String::new();
                write(&mut whole, moment, offset, inner)?;
                let is_swapped = false;
                Form { is_swapped, ..form }.word(writer, &whole)?;
                true
            }
            _ => part(writer, form, moment, offset, letter)?,
        };
        if !known {
            writer.push_str(&rest[..rest.len() - after.len()]);
        }
        rest = after;
    }
    writer.push_str(rest);
    Ok(())
}

impl Form {
    fn read(text: &str) -> (Self, &str) {
        let mut form = Self::default();
        let mut rest = text;
        while let Some(flag @ ('-' | '_' | '0' | '^' | '#')) = rest.chars().next() {
            match flag {
                '^' => form.is_upper = true,
                '#' => form.is_swapped = true,
                _ => form.fill = Some(flag),
            }
            rest = &rest[1..];
        }
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits > 0 {
            form.width = Some(rest[..digits].parse().unwrap_or(usize::MAX));
            rest = &rest[digits..];
        }
        // Other forms of a language, which English does not have.
        let is_other = match rest.as_bytes() {
            [b'E', letter, ..] => b"cCxXyY".contains(letter),
            [b'O', letter, ..] => b"deHImMSuUVwWy".contains(letter),
            _ => false,
        };
        (form, if is_other { &rest[1..] } else { rest })
    }

    fn number(
        self,
        writer: &mut String,
        number: i64,
        width: usize,
        fill: char,
    ) -> Result<(), Error> {
        let fill = match self.fill {
            Some('0') => '0',
            Some(_) => ' ',
            None => fill,
        };
        let digits = number.unsigned_abs().to_string();
        let sign = usize::from(number < 0);
        let width = match (self.fill, self.width) {
            (Some('-'), None) => 0,
            (_, Some(width)) => width,
            (_, None) => width,
        };
        let empty = width.saturating_sub(digits.len() + sign);
        if fill == ' ' {
            text::fill(writer, ' ', empty)?;
        }
        if number < 0 {
            writer.push('-');
        }
        if fill == '0' {
            text::fill(writer, '0', empty)?;
        }
        writer.push_str(&digits);
        Ok(())
    }

    fn word(self, writer: &mut String, word: &str) -> Result<(), Error> {
        if let Some(width) = self.width {
            let fill = if self.fill == Some('0') { '0' } else { ' ' };
            text::fill(writer, fill, width.saturating_sub(word.chars().count()))?;
        }
        match self.is_upper || self.is_swapped {
            true => writer.push_str(&word.to_uppercase()),
            false => writer.push_str(word),
        }
        Ok(())
    }
}

/// Letters that stand for several others.
fn pattern(letter: char) -> Option<&'static str> {
    Some(match letter {
        'c' => "%a %b %e %H:%M:%S %Y",
        'D' | 'x' => "%m/%d/%y",
        'F' => "%Y-%m-%d",
        'r' => "%I:%M:%S %p",
        'R' => "%H:%M",
        'T' | 'X' => "%H:%M:%S",
        _ => return None,
    })
}

fn part(
    writer: &mut String,
    form: Form,
    moment: DateTime,
    offset: Option<i32>,
    letter: char,
) -> Result<bool, Error> {
    let day = moment.date();
    let year = i64::from(moment.year());
    let half = match moment.hour() % 12 {
        0 => 12,
        hour => hour,
    };
    let week = day.iso_week_date();
    let (number, width, fill) = match letter {
        'Y' => (year, 4, '0'),
        'C' => (year.div_euclid(100), 2, '0'),
        'y' => (year.rem_euclid(100), 2, '0'),
        'm' => (moment.month().into(), 2, '0'),
        'd' => (moment.day().into(), 2, '0'),
        'e' => (moment.day().into(), 2, ' '),
        'H' => (moment.hour().into(), 2, '0'),
        'k' => (moment.hour().into(), 2, ' '),
        'I' => (half.into(), 2, '0'),
        'l' => (half.into(), 2, ' '),
        'M' => (moment.minute().into(), 2, '0'),
        'S' => (moment.second().into(), 2, '0'),
        'f' => ((moment.subsec_nanosecond() / 1000).into(), 6, '0'),
        'j' => (day.day_of_year().into(), 3, '0'),
        'U' => (
            week_from(day, day.weekday().to_sunday_zero_offset()),
            2,
            '0',
        ),
        'W' => (
            week_from(day, day.weekday().to_monday_zero_offset()),
            2,
            '0',
        ),
        'V' => (week.week().into(), 2, '0'),
        'G' => (week.year().into(), 4, '0'),
        'g' => (i64::from(week.year()).rem_euclid(100), 2, '0'),
        'u' => (day.weekday().to_monday_one_offset().into(), 1, '0'),
        'w' => (day.weekday().to_sunday_zero_offset().into(), 1, '0'),
        's' => {
            let zone = jiff::tz::Offset::from_seconds(offset.unwrap_or(0));
            let time = zone.and_then(|zone| zone.to_timestamp(moment));
            let time = time.map_err(|_| failed("the time is too far away"))?;
            (time.as_second(), 1, '0')
        }
        _ => {
            let word = match letter {
                'A' => day_name(day.weekday()),
                'a' => &day_name(day.weekday())[..3],
                'B' => month_name(moment.month()),
                'b' | 'h' => &month_name(moment.month())[..3],
                'p' if form.is_swapped => ["am", "pm"][usize::from(moment.hour() >= 12)],
                'p' => ["AM", "PM"][usize::from(moment.hour() >= 12)],
                'P' => ["am", "pm"][usize::from(moment.hour() >= 12)],
                // Python writes the place itself, and only for `%z` alone.
                'z' | 'Z' | ':' if offset.is_none() || form != Form::default() => "",
                'Z' => match offset {
                    None | Some(0) => "UTC",
                    Some(east) => &format!("UTC{}", with_colon(east)),
                },
                'z' => &offset.map(with_colon).unwrap_or_default().replace(':', ""),
                ':' => &offset.map(with_colon).unwrap_or_default(),
                '%' => "%",
                'n' => "\n",
                't' => "\t",
                _ => return Ok(false),
            };
            let form = Form {
                is_swapped: form.is_swapped && !matches!(letter, 'p' | 'P'),
                is_upper: form.is_upper && letter != 'P',
                ..form
            };
            form.word(writer, word)?;
            return Ok(true);
        }
    };
    form.number(writer, number, width, fill)?;
    Ok(true)
}

/// The week of the year. All days before the first Sunday or Monday are in the
/// week 0. `weekday` counts from the first day of the week.
fn week_from(day: Day, weekday: i8) -> i64 {
    (i64::from(day.day_of_year()) + 6 - i64::from(weekday)) / 7
}
