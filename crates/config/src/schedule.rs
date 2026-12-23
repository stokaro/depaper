use jiff::ZonedDateTime;

use crate::value::{Refusal, Value};

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// When a regular job runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    Disabled,
    At(Cron),
}

/// The times of a cron expression. In each field, the bit `1 << n` stands for
/// the number n. Sunday is 0.
///
/// A day counts when the day of the month and the day of the week both fit. The
/// reference does the same. Many other programs take a day when one of the two
/// fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cron {
    pub minutes: u64,
    pub hours: u64,
    pub days: u64,
    pub months: u64,
    pub weekdays: u64,
}

/// So many days have every combination of a date and a day of the week. The 29th
/// of February needs the most.
const DAYS: usize = 41 * 366;

impl Cron {
    /// The first time after `time`, in the time zone of `time`. It is nothing
    /// for a day that never comes, such as the 30th of February.
    ///
    /// The clock on the wall decides. A time that a change to summer time leaves
    /// out moves to the hour after it, and a time that comes twice in autumn
    /// counts once.
    pub fn next_after(&self, time: &ZonedDateTime) -> Option<ZonedDateTime> {
        let has = |set: u64, number: i8| set >> number & 1 == 1;
        let mut day = time.date();
        for _ in 0..DAYS {
            let is_day = has(self.days, day.day())
                && has(self.months, day.month())
                && has(self.weekdays, day.weekday().to_sunday_zero_offset());
            if is_day {
                let hours = (0..24).filter(|hour| has(self.hours, *hour));
                let mut times = hours.flat_map(|hour| {
                    let minutes = (0..60).filter(|minute| has(self.minutes, *minute));
                    minutes.map(move |minute| day.at(hour, minute, 0, 0))
                });
                let next = times.find_map(|next| {
                    let next = next.to_zoned_datetime(time.time_zone().clone()).ok()?;
                    (next > *time).then_some(next)
                });
                if next.is_some() {
                    return next;
                }
            }
            day = day.tomorrow().ok()?;
        }
        None
    }
}

impl Value for Schedule {
    fn parse(text: &str) -> Result<Self, Refusal> {
        if text.trim() == "disable" {
            return Ok(Self::Disabled);
        }
        cron(text).map(Self::At).ok_or_else(|| {
            Refusal::Expected(
                "disable or a cron expression with five fields, such as 0 3 * * *".into(),
            )
        })
    }
}

fn cron(text: &str) -> Option<Cron> {
    let fields: Vec<_> = text.split_whitespace().collect();
    let [minute, hour, day, month, weekday] = fields[..] else {
        return None;
    };
    let weekdays = numbers(weekday, 0, 7, &WEEKDAYS)?;
    Some(Cron {
        minutes: numbers(minute, 0, 59, &[])?,
        hours: numbers(hour, 0, 23, &[])?,
        days: numbers(day, 1, 31, &[])?,
        months: numbers(month, 1, 12, &MONTHS)?,
        // Both 0 and 7 are Sunday.
        weekdays: (weekdays | weekdays >> 7) & 0b111_1111,
    })
}

/// The numbers of a field: items with commas between them. An item is `*`, a
/// number or a range, and can have a step.
fn numbers(field: &str, first: u32, last: u32, names: &[&str]) -> Option<u64> {
    let number = |text: &str| {
        let name = names
            .iter()
            .position(|name| text.eq_ignore_ascii_case(name));
        let number = match name {
            Some(position) => first + u32::try_from(position).ok()?,
            None => text.parse().ok()?,
        };
        (first..=last).contains(&number).then_some(number)
    };
    let mut set = 0;
    for item in field.split(',') {
        let (range, step) = match item.split_once('/') {
            Some((range, step)) => (range, Some(step.parse().ok().filter(|step| *step > 0)?)),
            None => (item, None),
        };
        let (from, to) = match range.split_once('-') {
            _ if range == "*" => (first, last),
            Some((from, to)) => (number(from)?, number(to)?),
            None if step.is_some() => (number(range)?, last),
            None => (number(range)?, number(range)?),
        };
        let step = step.unwrap_or(1);
        if from <= to {
            set |= (from..=to).step_by(step).fold(0, |set, n| set | 1 << n);
        } else {
            // From Friday to Monday, for example.
            let around = (from..=last).chain(first..=to);
            set |= around.step_by(step).fold(0, |set, n| set | 1 << n);
        }
    }
    Some(set)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(numbers: impl IntoIterator<Item = u32>) -> u64 {
        numbers.into_iter().fold(0, |set, number| set | 1 << number)
    }

    #[test]
    fn a_cron_expression_selects_times() {
        let expected = Cron {
            minutes: bits([5, 20, 35, 50]),
            hours: bits([1, 9, 10, 11]),
            days: bits(1..=31),
            months: bits([1, 12]),
            weekdays: bits([0, 1, 5, 6]),
        };
        let schedule = Schedule::parse("5/15 1,9-11 * jan,DEC fri-mon");
        assert_eq!(schedule, Ok(Schedule::At(expected)));
        assert_eq!(cron("0 0 * * 7"), cron("0 0 * * sun"));
        assert_eq!(cron("0 0 * * *"), cron("0 0 1-31/1 */1 0-6"));
        assert_eq!(Schedule::parse("disable"), Ok(Schedule::Disabled));
    }

    #[test]
    fn the_next_time_follows_the_clock_on_the_wall() {
        let next = |expression: &str, time: &str| {
            let time: ZonedDateTime = format!("{time}[Europe/Berlin]").parse().unwrap();
            let next = cron(expression).unwrap().next_after(&time);
            next.map(|next| next.datetime().to_string())
        };
        let at = |text: &str| Some(text.to_owned());
        // It is a Wednesday.
        let day = "2026-12-23T03:00:00";
        assert_eq!(next("0 3 * * *", day), at("2026-12-24T03:00:00"));
        assert_eq!(
            next("0 3 * * *", "2026-12-23T02:59:59"),
            at("2026-12-23T03:00:00")
        );
        assert_eq!(next("*/20 3-4 * * *", day), at("2026-12-23T03:20:00"));
        assert_eq!(next("5 4 1 jan *", day), at("2027-01-01T04:05:00"));
        // Both fields of a day must fit.
        assert_eq!(next("0 4 23 * wed", day), at("2026-12-23T04:00:00"));
        assert_eq!(next("0 4 24 * wed", day), at("2027-02-24T04:00:00"));
        assert_eq!(next("0 0 29 feb sun", day), at("2032-02-29T00:00:00"));
        assert_eq!(next("0 0 30 feb *", day), None);
        // 02:30 does not exist on the day when the summer time begins.
        assert_eq!(
            next("30 2 * * *", "2027-03-27T12:00:00"),
            at("2027-03-28T03:30:00")
        );
        assert_eq!(
            next("30 2 * * *", "2027-03-28T03:30:00"),
            at("2027-03-29T02:30:00")
        );
    }

    #[test]
    fn a_wrong_cron_expression_is_refused() {
        for text in [
            "",
            "nonsense",
            "* * * *",
            "* * * * * *",
            "60 * * * *",
            "* * 0 * *",
            "* * * 13 *",
            "* * * * 8",
            "*/0 * * * *",
            "1- * * * *",
            "1,,2 * * * *",
            "* * * mon *",
        ] {
            assert!(Schedule::parse(text).is_err(), "{text}");
        }
    }
}
