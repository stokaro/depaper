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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cron {
    pub minutes: u64,
    pub hours: u64,
    pub days: u64,
    pub months: u64,
    pub weekdays: u64,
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
