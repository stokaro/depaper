use std::str::FromStr;

use jiff::civil::Date;
use jiff::{Timestamp, ZonedDateTime};
use uuid::Uuid;

/// The first three letters of a name are enough.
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
const WEEKDAYS: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];

/// When a regular job runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    Disabled,
    At(Cron),
}

impl Schedule {
    /// Every ten minutes, in minutes that belong to this installation. So not
    /// all installations ask the same mail provider in the same minute. The
    /// number is the one in the table `depaper_installation`, which stays.
    pub fn every_ten_minutes(installation: Uuid) -> Self {
        let offset = installation.as_u128() % 10;
        let expression = format!("{offset}-59/10 * * * *");
        expression.parse().expect("this is a cron expression")
    }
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
    /// The last time until `time`, in the time zone of `time`, which counts
    /// itself. It is nothing for a day that never comes, such as the 30th of
    /// February.
    ///
    /// The clock on the wall decides. A time that a change to summer time leaves
    /// out moves to the hour after it, and a time that comes twice in autumn
    /// counts only the first time.
    pub fn last_until(&self, time: &ZonedDateTime) -> Option<Timestamp> {
        let mut day = time.date();
        for _ in 0..DAYS {
            if self.has_day(day) {
                let hours = (0..24).rev().filter(|hour| has(self.hours, *hour));
                let mut times = hours.flat_map(|hour| {
                    let minutes = (0..60).rev().filter(|minute| has(self.minutes, *minute));
                    minutes.map(move |minute| day.at(hour, minute, 0, 0))
                });
                let last = times.find_map(|last| {
                    let last = last.to_zoned_datetime(time.time_zone().clone()).ok()?;
                    (last <= *time).then(|| last.timestamp())
                });
                if last.is_some() {
                    return last;
                }
            }
            day = day.yesterday().ok()?;
        }
        None
    }

    /// The first time after `time`, with the same rules.
    pub fn next_after(&self, time: &ZonedDateTime) -> Option<Timestamp> {
        let mut day = time.date();
        for _ in 0..DAYS {
            if self.has_day(day) {
                let hours = (0..24).filter(|hour| has(self.hours, *hour));
                let times = hours.flat_map(|hour| {
                    let minutes = (0..60).filter(|minute| has(self.minutes, *minute));
                    minutes.map(move |minute| day.at(hour, minute, 0, 0))
                });
                let next = times.filter_map(|next| {
                    let next = next.to_zoned_datetime(time.time_zone().clone()).ok()?;
                    (next > *time).then(|| next.timestamp())
                });
                // A time that summer time leaves out can come after a later one.
                if let Some(next) = next.min() {
                    return Some(next);
                }
            }
            day = day.tomorrow().ok()?;
        }
        None
    }

    fn has_day(&self, day: Date) -> bool {
        has(self.days, day.day())
            && has(self.months, day.month())
            && has(self.weekdays, day.weekday().to_sunday_zero_offset())
    }
}

fn has(set: u64, number: i8) -> bool {
    set >> number & 1 == 1
}

/// The text is not `disable` and not a cron expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("not a schedule")]
pub struct NotASchedule;

impl FromStr for Schedule {
    type Err = NotASchedule;

    fn from_str(text: &str) -> Result<Self, NotASchedule> {
        if text.trim() == "disable" {
            return Ok(Self::Disabled);
        }
        cron(text).map(Self::At).ok_or(NotASchedule)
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
        let is_text = |name: &str| text.eq_ignore_ascii_case(name);
        let name = names
            .iter()
            .position(|name| is_text(name) || is_text(&name[..3]));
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
    use std::collections::BTreeSet;

    use jiff::SignedDuration;
    use jiff::tz::TimeZone;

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
        let schedule = Schedule::from_str("5/15 1,9-11 * jan,DEC fri-mon");
        assert_eq!(schedule, Ok(Schedule::At(expected)));
        assert_eq!(cron("0 0 * * 7"), cron("0 0 * * sun"));
        assert_eq!(
            cron("0 0 * may,September-DECEMBER sunday,tue-Thursday"),
            cron("0 0 * 5,9-12 0,2-4")
        );
        assert_eq!(cron("0 0 * * *"), cron("0 0 1-31/1 */1 0-6"));
        assert_eq!(Schedule::from_str("disable"), Ok(Schedule::Disabled));
    }

    /// The last time of the expression until this time in Berlin.
    fn last(expression: &str, time: &str) -> Option<String> {
        let berlin = TimeZone::get("Europe/Berlin").unwrap();
        let time: ZonedDateTime = format!("{time}[Europe/Berlin]").parse().unwrap();
        let last = cron(expression).unwrap().last_until(&time);
        last.map(|last| last.to_zoned_datetime(berlin).datetime().to_string())
    }

    #[test]
    fn the_next_time_is_the_first_one_that_comes() {
        let berlin = TimeZone::get("Europe/Berlin").unwrap();
        for (expression, time, expected) in [
            ("0 1 * * *", "2026-12-23T00:59:59", "2026-12-23T01:00:00"),
            // The time itself does not count.
            ("0 1 * * *", "2026-12-23T01:00:00", "2026-12-24T01:00:00"),
            (
                "*/20 3-4 * * *",
                "2026-12-23T04:40:00",
                "2026-12-24T03:00:00",
            ),
            ("5 4 1 jan *", "2026-12-23T03:00:00", "2027-01-01T04:05:00"),
            ("0 0 29 feb *", "2026-12-23T03:00:00", "2028-02-29T00:00:00"),
            // In this night, 2:30 is 3:30.
            (
                "0,30 2-3 * * *",
                "2026-03-29T01:59:00",
                "2026-03-29T03:00:00",
            ),
        ] {
            let time: ZonedDateTime = format!("{time}[Europe/Berlin]").parse().unwrap();
            let next = cron(expression).unwrap().next_after(&time).unwrap();
            let next = next.to_zoned_datetime(berlin.clone()).datetime();
            assert_eq!(next.to_string(), expected, "{expression}");
        }
        let time: ZonedDateTime = "2026-12-23T03:00:00[Europe/Berlin]".parse().unwrap();
        assert_eq!(cron("0 0 30 feb *").unwrap().next_after(&time), None);
    }

    #[test]
    fn the_last_time_follows_the_clock_on_the_wall() {
        let at = |text: &str| Some(text.to_owned());
        // It is a Wednesday.
        let day = "2026-12-23T03:00:00";
        assert_eq!(last("0 3 * * *", day), at(day));
        assert_eq!(
            last("0 3 * * *", "2026-12-23T02:59:59"),
            at("2026-12-22T03:00:00")
        );
        assert_eq!(
            last("*/20 3-4 * * *", "2026-12-23T04:30:00"),
            at("2026-12-23T04:20:00")
        );
        assert_eq!(last("5 4 1 jan *", day), at("2026-01-01T04:05:00"));
        // Both fields of a day must fit.
        assert_eq!(last("0 3 23 * wed", day), at(day));
        assert_eq!(last("0 3 24 * wed", day), at("2026-06-24T03:00:00"));
        assert_eq!(last("0 0 29 feb sun", day), at("2004-02-29T00:00:00"));
        assert_eq!(last("0 0 30 feb *", day), None);
    }

    /// The times of the expression in Berlin, as a server gives them out that
    /// looks once a minute. The clock begins at `from`, which is in UTC.
    fn runs(expression: &str, from: &str, hours: i64) -> Vec<String> {
        let berlin = TimeZone::get("Europe/Berlin").unwrap();
        let cron = cron(expression).unwrap();
        let from: Timestamp = from.parse().unwrap();
        let last_until = |time: Timestamp| cron.last_until(&time.to_zoned_datetime(berlin.clone()));
        let mut given = last_until(from);
        let mut runs = Vec::new();
        for minute in 1..=hours * 60 {
            let last = last_until(from + SignedDuration::from_mins(minute));
            if last > given {
                runs.push(last.unwrap().to_string());
                given = last;
            }
        }
        runs
    }

    #[test]
    fn a_job_at_half_past_two_runs_once_when_the_clock_changes() {
        // 02:30 does not exist on 2027-03-28. It is 03:30 then.
        let expected = [
            "2027-03-27T01:30:00Z",
            "2027-03-28T01:30:00Z",
            "2027-03-29T00:30:00Z",
        ];
        assert_eq!(runs("30 2 * * *", "2027-03-26T12:00:00Z", 72), expected);
        // 02:30 comes twice on 2027-10-31.
        let expected = [
            "2027-10-30T00:30:00Z",
            "2027-10-31T00:30:00Z",
            "2027-11-01T01:30:00Z",
        ];
        assert_eq!(runs("30 2 * * *", "2027-10-29T12:00:00Z", 72), expected);
    }

    #[test]
    fn installations_have_minutes_of_their_own() {
        let first = "6f2c5a52-0c0e-4b57-9a3e-1d2f6f1b7c03".parse().unwrap();
        let Schedule::At(cron) = Schedule::every_ten_minutes(first) else {
            panic!("it has no times");
        };
        let offset = cron.minutes.trailing_zeros();
        assert!(offset < 10);
        assert_eq!(cron.minutes, bits((offset..60).step_by(10)));
        assert_eq!(Schedule::every_ten_minutes(first), Schedule::At(cron));
        let numbers = (0..1000).map(|_| Uuid::new_v4());
        let schedules = numbers.map(Schedule::every_ten_minutes);
        let minutes = schedules.map(|schedule| match schedule {
            Schedule::At(cron) => cron.minutes,
            Schedule::Disabled => 0,
        });
        assert_eq!(minutes.collect::<BTreeSet<_>>().len(), 10);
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
            "* * * janu *",
            "* * * * thurs",
        ] {
            assert_eq!(Schedule::from_str(text), Err(NotASchedule), "{text}");
        }
    }
}
