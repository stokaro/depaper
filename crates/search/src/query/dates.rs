//! Dates and times as users write them in a query.

use jiff::civil::{Date, DateTime, Time, Weekday};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp, ToSpan, ZonedDateTime};

/// A period. The end does not belong to it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Period {
    pub start: ZonedDateTime,
    pub end: ZonedDateTime,
    /// Whether the user wrote a month or a day without a year.
    pub lacks_year: bool,
}

impl Period {
    pub fn is_year(&self) -> bool {
        let next = self.start.checked_add(1.year());
        let is_first_day = self.start.day_of_year() == 1;
        is_first_day && next.is_ok_and(|next| next == self.end)
    }

    /// The year of its last moment.
    pub fn last_year(&self) -> i16 {
        let last = self.end.checked_sub(1.microsecond());
        last.map_or(self.end.year(), |last| last.year())
    }

    fn without_year(self) -> Self {
        Self {
            lacks_year: true,
            ..self
        }
    }
}

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

const WEEKDAYS: [(&str, Weekday); 7] = [
    ("monday", Weekday::Monday),
    ("tuesday", Weekday::Tuesday),
    ("wednesday", Weekday::Wednesday),
    ("thursday", Weekday::Thursday),
    ("friday", Weekday::Friday),
    ("saturday", Weekday::Saturday),
    ("sunday", Weekday::Sunday),
];

/// Whether a value without quotes goes on after a space: `previous week`.
pub(super) fn has_two_words(first: &str, second: &str) -> bool {
    let first = first.to_lowercase();
    let is_first = matches!(&*first, "this" | "previous" | "last");
    is_first && Unit::of_calendar(&second.to_lowercase()).is_some()
}

/// The first words of a text without quotes, if they are a date only with
/// them: `december 2026`. The user would not know why he finds nothing.
pub(super) fn without_quotes<'a>(text: &'a str, now: &ZonedDateTime) -> Option<&'a str> {
    let end = text.find(['(', ')']).unwrap_or(text.len());
    let text = &text[..end];
    let ends = text.match_indices(|next: char| next.is_whitespace() || next == ',');
    let ends = ends.map(|(end, _)| end).chain([text.len()]);
    // No date has more parts.
    let mut values: Vec<_> = ends.take(6).map(|end| text[..end].trim_end()).collect();
    values.reverse();
    values.into_iter().find(|value| {
        let words: Vec<_> = value.split_whitespace().collect();
        match &*words {
            [_] | [] => false,
            [first, second] if has_two_words(first, second) => false,
            _ => read(value, now, true).is_some(),
        }
    })
}

/// The first and the last period of a range. An end is nothing if the user left
/// it out. The error is the value that is not a date.
///
/// A start without a year gets the year of the end, and an end without a year
/// gets this year. If the start is later then, the one without a year moves: the
/// start one year back, or the end to the next year that fits. If both have a
/// year, they change places.
pub(super) fn read_range<'a>(
    start: &'a str,
    end: &'a str,
    now: &ZonedDateTime,
) -> Result<[Option<Period>; 2], &'a str> {
    let read = |text: &'a str, year: i16| match text {
        "" => Ok(None),
        text => read_in(year, text, now, true).map(Some).ok_or(text),
    };
    let this_year = read(end, now.year());
    // February 29 without a year depends on the year of an explicit start,
    // even when it happens to be a valid day this year.
    let is_leap_day = |period: &Period| {
        period.lacks_year && period.start.month() == 2 && period.start.day() == 29
    };
    let ends_on_leap_day = match &this_year {
        Ok(period) => period.as_ref().is_some_and(is_leap_day),
        Err(_) => read_in(2000, end, now, true)
            .as_ref()
            .is_some_and(is_leap_day),
    };
    let mut last = if ends_on_leap_day
        && let Ok(Some(first)) = read(start, now.year())
        && !first.lacks_year
    {
        read(end, first.start.year())?
    } else {
        this_year?
    };
    let year_of_start = match &last {
        Some(last) if !last.lacks_year => last.last_year(),
        _ => now.year(),
    };
    let mut first = read(start, year_of_start)?;
    let is_wrong = |first: &Option<Period>, last: &Option<Period>| match (first, last) {
        (Some(first), Some(last)) => first.start >= last.end,
        _ => false,
    };
    if is_wrong(&first, &last) {
        let has_year = |period: &Option<Period>| period.as_ref().is_some_and(|one| !one.lacks_year);
        if !has_year(&first) {
            first = read(start, year_of_start - 1)?;
        } else if !has_year(&last) {
            let year = first
                .as_ref()
                .map_or(now.year(), |first| first.start.year());
            last = read(end, year)?;
            if is_wrong(&first, &last) {
                last = read(end, year + 1)?;
            }
        } else {
            std::mem::swap(&mut first, &mut last);
        }
    }
    Ok([first, last])
}

/// Reads one value. `is_quoted` allows values of several words.
pub(super) fn read(text: &str, now: &ZonedDateTime, is_quoted: bool) -> Option<Period> {
    read_in(now.year(), text, now, is_quoted)
}

/// Reads one value. A month or a day without a year is in this one.
fn read_in(year: i16, text: &str, now: &ZonedDateTime, is_quoted: bool) -> Option<Period> {
    // `2005*` is `2005`.
    let text = text.trim().trim_end_matches('*');
    let reader = Reader { now, year };
    if text.starts_with(|character: char| character.is_ascii_digit())
        && let Some(period) = reader.written(text)
    {
        return Some(period);
    }
    // `M` for months and `m` for minutes are different only here.
    if let Some(amount) = text.get(3..)
        && text[..3].eq_ignore_ascii_case("now")
        && !amount.is_empty()
    {
        return reader.moved(amount, short_unit);
    }
    let text = text.to_lowercase();
    let words: Vec<_> = text.split_whitespace().collect();
    match &*words {
        [word] if word.contains(',') => reader.with_name(&words),
        [word] => reader.word(word),
        [first, second] => match reader.calendar(first, second) {
            Some(period) => Some(period),
            None if is_quoted => reader.words(&words),
            None => None,
        },
        _ if is_quoted => reader.words(&words),
        _ => None,
    }
}

struct Reader<'a> {
    now: &'a ZonedDateTime,
    year: i16,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Unit {
    Second,
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Quarter,
    Year,
}

impl Unit {
    fn of_calendar(name: &str) -> Option<Self> {
        Some(match name {
            "week" => Self::Week,
            "month" => Self::Month,
            "quarter" => Self::Quarter,
            "year" => Self::Year,
            _ => return None,
        })
    }

    fn span(self, count: i64) -> Option<Span> {
        let span = Span::new();
        match self {
            Self::Second => span.try_seconds(count),
            Self::Minute => span.try_minutes(count),
            Self::Hour => span.try_hours(count),
            Self::Day => span.try_days(count),
            Self::Week => span.try_weeks(count),
            Self::Month => span.try_months(count),
            Self::Quarter => span.try_months(count.checked_mul(3)?),
            Self::Year => span.try_years(count),
        }
        .ok()
    }
}

fn short_unit(name: &str) -> Option<Unit> {
    Some(match name {
        "s" => Unit::Second,
        "m" => Unit::Minute,
        "h" => Unit::Hour,
        "d" => Unit::Day,
        "w" => Unit::Week,
        "M" => Unit::Month,
        "y" => Unit::Year,
        _ => return None,
    })
}

fn long_unit(name: &str) -> Option<Unit> {
    Some(match name {
        "s" | "sec" | "secs" | "second" | "seconds" => Unit::Second,
        "m" | "min" | "mins" | "minute" | "minutes" => Unit::Minute,
        "h" | "hr" | "hrs" | "hour" | "hours" => Unit::Hour,
        "d" | "day" | "days" => Unit::Day,
        "w" | "wk" | "wks" | "week" | "weeks" => Unit::Week,
        "mo" | "mon" | "mons" | "month" | "months" => Unit::Month,
        "y" | "yr" | "yrs" | "year" | "years" => Unit::Year,
        _ => return None,
    })
}

fn month(name: &str) -> Option<i8> {
    let name = if name == "sept" { "sep" } else { name };
    let is_it = |month: &&str| **month == *name || name.len() == 3 && month.starts_with(name);
    let position = MONTHS.iter().position(is_it)?;
    i8::try_from(position + 1).ok()
}

/// A number with exactly this many digits.
fn digits<T: std::str::FromStr>(text: &str, lengths: &[usize]) -> Option<T> {
    let is_right = lengths.contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit());
    is_right.then(|| text.parse().ok())?
}

fn year_of(text: &str) -> Option<i16> {
    digits(text, &[4]).filter(|year| *year > 0)
}

/// `5`, `05` and `5th`
fn day_of(text: &str) -> Option<i8> {
    let end = text.find(|character: char| !character.is_ascii_digit());
    let (number, ending) = text.split_at(end.unwrap_or(text.len()));
    let day = digits(number, &[1, 2])?;
    let right = match day {
        1 | 21 | 31 => "st",
        2 | 22 => "nd",
        3 | 23 => "rd",
        _ => "th",
    };
    (ending.is_empty() || ending == right).then_some(day)
}

impl Reader<'_> {
    fn zone(&self) -> &TimeZone {
        self.now.time_zone()
    }

    fn period(&self, start: DateTime, length: Span) -> Option<Period> {
        let at = |time: DateTime| time.to_zoned_datetime(self.zone().clone()).ok();
        // People write 9999 for a time that never comes.
        let last = || Timestamp::MAX.to_zoned_datetime(self.zone().clone());
        let end = start.checked_add(length).ok().and_then(at);
        Some(Period {
            start: at(start)?,
            end: end.unwrap_or_else(last),
            lacks_year: false,
        })
    }

    fn day(&self, day: Date) -> Option<Period> {
        self.period(day.to_datetime(Time::midnight()), 1.day())
    }

    fn moment(&self, moment: ZonedDateTime) -> Option<Period> {
        let end = moment.checked_add(1.microsecond()).ok()?;
        Some(Period {
            start: moment,
            end,
            lacks_year: false,
        })
    }

    /// `2005`, `2005-03`, `20050304`, `2005-03-04 15:30` and so on.
    fn written(&self, text: &str) -> Option<Period> {
        if text.bytes().all(|byte| byte.is_ascii_digit()) {
            let part = |from: usize, to: usize| text.get(from..to);
            return match text.len() {
                4 | 6 | 8 => self.date(&text[..4], part(4, 6), part(6, 8)),
                14 => {
                    let time = [part(8, 10)?, part(10, 12)?, part(12, 14)?];
                    self.time(
                        &text[..4],
                        part(4, 6)?,
                        part(6, 8)?,
                        &time,
                        self.zone().clone(),
                    )
                }
                _ => None,
            };
        }
        let separator = text.chars().find(|character| !character.is_ascii_digit())?;
        if !matches!(separator, '-' | '/' | '.') {
            return None;
        }
        let (date, time) = match text.split_once([' ', 'T', 't']) {
            Some((date, time)) => (date, Some(time.trim_start())),
            None => (text, None),
        };
        let mut parts = date.split(separator);
        let year = parts.next()?;
        let (month, day) = (parts.next(), parts.next());
        if parts.next().is_some() {
            return None;
        }
        let Some(time) = time else {
            return self.date(year, month, day);
        };
        let (time, zone) = match time.strip_suffix(['Z', 'z']) {
            Some(time) => (time, TimeZone::UTC),
            None => (time, self.zone().clone()),
        };
        self.time(
            year,
            month?,
            day?,
            &time.split(':').collect::<Vec<_>>(),
            zone,
        )
    }

    fn date(&self, year: &str, month: Option<&str>, day: Option<&str>) -> Option<Period> {
        let first = Date::new(
            year_of(year)?,
            month.map_or(Some(1), |month| digits(month, &[2]))?,
            day.map_or(Some(1), |day| digits(day, &[2]))?,
        );
        let length = match (month, day) {
            (_, Some(_)) => 1.day(),
            (Some(_), None) => 1.month(),
            (None, None) => 1.year(),
        };
        self.period(first.ok()?.to_datetime(Time::midnight()), length)
    }

    fn time(
        &self,
        year: &str,
        month: &str,
        day: &str,
        time: &[&str],
        zone: TimeZone,
    ) -> Option<Period> {
        let part = |position: usize| match time.get(position) {
            Some(part) => digits(part, &[2]),
            None => Some(0),
        };
        let length = match time.len() {
            2 => 1.minute(),
            3 => 1.second(),
            _ => return None,
        };
        let date = Date::new(year_of(year)?, digits(month, &[2])?, digits(day, &[2])?);
        let time = Time::new(part(0)?, part(1)?, part(2)?, 0);
        let start = date
            .ok()?
            .to_datetime(time.ok()?)
            .to_zoned_datetime(zone)
            .ok()?;
        let end = start.checked_add(length).ok()?;
        Some(Period {
            start,
            end,
            lacks_year: false,
        })
    }

    fn word(&self, word: &str) -> Option<Period> {
        let today = self.now.date();
        match word {
            "now" => self.moment(self.now.clone()),
            "today" => self.day(today),
            "midnight" => self.hour_of_today(0),
            "noon" => self.hour_of_today(12),
            "yesterday" => self.day(today.yesterday().ok()?),
            "tomorrow" => self.day(today.tomorrow().ok()?),
            _ if word.starts_with(['-', '+']) => self.moved(word, long_unit),
            _ => self
                .month(self.year, month(word)?)
                .map(Period::without_year),
        }
    }

    fn hour_of_today(&self, hour: i8) -> Option<Period> {
        let time = self.now.date().at(hour, 0, 0, 0);
        self.moment(time.to_zoned_datetime(self.zone().clone()).ok()?)
    }

    fn month(&self, year: i16, month: i8) -> Option<Period> {
        let first = Date::new(year, month, 1).ok()?;
        self.period(first.to_datetime(Time::midnight()), 1.month())
    }

    /// This moment, moved by an amount such as `-7d`.
    fn moved(&self, amount: &str, unit: fn(&str) -> Option<Unit>) -> Option<Period> {
        let (sign, amount) = match amount.strip_prefix('-') {
            Some(amount) => (-1, amount),
            None => (1, amount.strip_prefix('+')?),
        };
        let amount = amount.trim_start();
        let end = amount.find(|character: char| !character.is_ascii_digit())?;
        let count: i64 = amount[..end].parse().ok()?;
        let span = unit(amount[end..].trim())?.span(sign * count)?;
        self.moment(self.now.checked_add(span).ok()?)
    }

    /// `this month`, `previous week`
    fn calendar(&self, which: &str, unit: &str) -> Option<Period> {
        let unit = Unit::of_calendar(unit)?;
        let back = match which {
            "this" => 0,
            "previous" | "last" => 1,
            _ => return None,
        };
        let today = self.now.date();
        let first = today.first_of_month();
        let first = match unit {
            Unit::Week => {
                let days = i64::from(today.weekday().to_monday_zero_offset());
                today.checked_sub(days.days()).ok()?
            }
            Unit::Quarter => {
                let months = i64::from((today.month() - 1) % 3);
                first.checked_sub(months.months()).ok()?
            }
            Unit::Year => today.first_of_year(),
            _ => first,
        };
        let start = first.checked_sub(unit.span(back)?).ok()?;
        self.period(start.to_datetime(Time::midnight()), unit.span(1)?)
    }

    /// The values that need quotes.
    fn words(&self, words: &[&str]) -> Option<Period> {
        match words {
            [which @ ("last" | "next"), name] => {
                let mut days = WEEKDAYS.iter();
                let (_, weekday) = days.find(|(weekday, _)| {
                    weekday == name || name.len() == 3 && weekday.starts_with(name)
                })?;
                let nth = if *which == "last" { -1 } else { 1 };
                self.day(self.now.date().nth_weekday(nth, *weekday).ok()?)
            }
            [sign, ..] if sign.starts_with(['-', '+']) => self.moved(&words.join(" "), long_unit),
            _ => self.with_name(words),
        }
    }

    /// A day or a month with the name of the month: `december 2025`, `24 dec`,
    /// `december 24, 2025`, `2025 dec 24`.
    fn with_name(&self, words: &[&str]) -> Option<Period> {
        // A comma can stand between two parts, with or without a space.
        let text = words.join(" ").replace(", ", " ");
        let parts: Vec<_> = text.split([' ', ',']).collect();
        let day = |year: i16, one: &str, other: &str| {
            let (month, day) = match month(one) {
                Some(month) => (month, day_of(other)?),
                None => (month(other)?, day_of(one)?),
            };
            self.day(Date::new(year, month, day).ok()?)
        };
        match &*parts {
            [name, year] if year_of(year).is_some() => self.month(year_of(year)?, month(name)?),
            [one, other] => day(self.year, one, other).map(Period::without_year),
            [one, other, last] => match year_of(one) {
                Some(year) => day(year, other, last),
                None => day(year_of(last)?, one, other),
            },
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn period(text: &str, is_quoted: bool) -> Option<String> {
        // A Wednesday.
        let now: ZonedDateTime = "2026-05-06T10:20:30+02:00[Europe/Berlin]".parse().unwrap();
        let period = read(text, &now, is_quoted)?;
        let text = |time: ZonedDateTime| {
            let time = time.datetime();
            match time.time() == Time::midnight() {
                true => time.date().to_string(),
                false => time.to_string(),
            }
        };
        Some(format!("{} {}", text(period.start), text(period.end)))
    }

    #[test]
    fn values_without_quotes() {
        for (text, expected) in [
            ("2005", "2005-01-01 2006-01-01"),
            ("2005-03", "2005-03-01 2005-04-01"),
            ("200503", "2005-03-01 2005-04-01"),
            ("2005/03/04", "2005-03-04 2005-03-05"),
            ("2005.03.04", "2005-03-04 2005-03-05"),
            ("20050304", "2005-03-04 2005-03-05"),
            ("2024-02-29", "2024-02-29 2024-03-01"),
            ("20050304153000", "2005-03-04T15:30:00 2005-03-04T15:30:01"),
            ("today", "2026-05-06 2026-05-07"),
            ("Yesterday", "2026-05-05 2026-05-06"),
            ("tomorrow", "2026-05-07 2026-05-08"),
            ("midnight", "2026-05-06 2026-05-06T00:00:00.000001"),
            ("Noon", "2026-05-06T12:00:00 2026-05-06T12:00:00.000001"),
            ("2005*", "2005-01-01 2006-01-01"),
            ("2005-03**", "2005-03-01 2005-04-01"),
            ("this month", "2026-05-01 2026-06-01"),
            ("this week", "2026-05-04 2026-05-11"),
            ("previous week", "2026-04-27 2026-05-04"),
            ("previous month", "2026-04-01 2026-05-01"),
            ("previous quarter", "2026-01-01 2026-04-01"),
            ("previous year", "2025-01-01 2026-01-01"),
            ("dec", "2026-12-01 2027-01-01"),
            ("December", "2026-12-01 2027-01-01"),
            ("now", "2026-05-06T10:20:30 2026-05-06T10:20:30.000001"),
            ("-7d", "2026-04-29T10:20:30 2026-04-29T10:20:30.000001"),
            ("-10m", "2026-05-06T10:10:30 2026-05-06T10:10:30.000001"),
            ("-10mo", "2025-07-06T10:20:30 2025-07-06T10:20:30.000001"),
            ("now-1M", "2026-04-06T10:20:30 2026-04-06T10:20:30.000001"),
            ("now-1m", "2026-05-06T10:19:30 2026-05-06T10:19:30.000001"),
            ("now+2d", "2026-05-08T10:20:30 2026-05-08T10:20:30.000001"),
        ] {
            assert_eq!(period(text, false).as_deref(), Some(expected), "{text}");
        }
    }

    #[test]
    fn values_with_quotes() {
        for (text, expected) in [
            ("december 2026", "2026-12-01 2027-01-01"),
            ("12 december 2019", "2019-12-12 2019-12-13"),
            ("December 5 2019", "2019-12-05 2019-12-06"),
            ("December 5, 2019", "2019-12-05 2019-12-06"),
            ("December 5,2019", "2019-12-05 2019-12-06"),
            ("5 december, 2019", "2019-12-05 2019-12-06"),
            ("2019 dec 5", "2019-12-05 2019-12-06"),
            ("2019 5 dec", "2019-12-05 2019-12-06"),
            ("5, dec, 2019", "2019-12-05 2019-12-06"),
            ("dec,5", "2026-12-05 2026-12-06"),
            ("dec 1st 2019", "2019-12-01 2019-12-02"),
            ("dec 5", "2026-12-05 2026-12-06"),
            ("5 Dec", "2026-12-05 2026-12-06"),
            ("december 5th", "2026-12-05 2026-12-06"),
            ("sept", "2026-09-01 2026-10-01"),
            ("sept 2023", "2023-09-01 2023-10-01"),
            ("december, 2023", "2023-12-01 2024-01-01"),
            ("december,2023", "2023-12-01 2024-01-01"),
            ("22nd december 2019", "2019-12-22 2019-12-23"),
            ("last monday", "2026-05-04 2026-05-05"),
            ("last wednesday", "2026-04-29 2026-04-30"),
            ("next tuesday", "2026-05-12 2026-05-13"),
            ("-1 week", "2026-04-29T10:20:30 2026-04-29T10:20:30.000001"),
            ("+2 days", "2026-05-08T10:20:30 2026-05-08T10:20:30.000001"),
            (
                "2005-03-04 15:30",
                "2005-03-04T15:30:00 2005-03-04T15:31:00",
            ),
            (
                "2005-03-04T15:30:00Z",
                "2005-03-04T15:30:00 2005-03-04T15:30:01",
            ),
        ] {
            assert_eq!(period(text, true).as_deref(), Some(expected), "{text}");
        }
    }

    #[test]
    fn everything_else_is_wrong() {
        for text in [
            "2005-02-30",
            "*",
            "*2005",
            "200*",
            "20??",
            "2023-02-29",
            "04.03.2005",
            "2005-3-4",
            "200",
            "foo",
            "2 days ago",
            "2st december 2019",
            "december 5,, 2019",
            "december 5, 2019,",
            ",december 2019",
            "december , 2019",
            "feb 29",
            "dec 32",
            "2019 dec",
            "dec 2019 5",
            "septe",
            "next month",
            "0000",
            "0000-01-01",
            ">2005",
            "2005-03-04T15:30:00+02:00",
            "2005-03-04T15:30:00.5",
            "-1",
            "-99999999999999999999d",
            "-99999999y",
            "now7d",
            "now-7days",
            "",
            "*",
            "ноя",
        ] {
            assert_eq!(period(text, true), None, "{text}");
        }
        assert_eq!(period("december 2026", false), None);
        assert_eq!(period("last monday", false), None);
    }
}
