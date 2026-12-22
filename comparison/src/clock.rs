//! Tells the times that a case made from older ones. A server that forgets to
//! set a time, or sets the wrong one, would pass if every time were equal.

use std::fmt::Write;

use anyhow::{Context, Result};
use time::{Date, Duration, OffsetDateTime, Time, UtcOffset};

/// A time in the future is compared as a number of days, up to this one.
const LONGEST_PERIOD: i64 = 366;

/// The clock of a server.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    /// When the run began, by this clock.
    started: OffsetDateTime,
    /// How far it is ahead of the clock of this computer.
    ahead: Duration,
    /// How far `ahead` can be wrong.
    margin: Duration,
}

impl Clock {
    /// The clock of this computer, for a server that runs here.
    pub fn own() -> Self {
        Self {
            started: whole_microseconds(OffsetDateTime::now_utc()),
            ahead: Duration::ZERO,
            margin: Duration::ZERO,
        }
    }

    /// The clock of another computer. `sample` makes the server tell its time.
    /// `started` is a time of this computer.
    pub fn of(
        started: OffsetDateTime,
        mut sample: impl FnMut() -> Result<OffsetDateTime>,
    ) -> Result<Self> {
        let mut best: Option<(Duration, Duration)> = None;
        for _ in 0..5 {
            let before = OffsetDateTime::now_utc();
            let theirs = sample()?;
            let half = (OffsetDateTime::now_utc() - before) / 2;
            if best.is_none_or(|(margin, _)| half < margin) {
                best = Some((half, theirs - (before + half)));
            }
        }
        let (margin, ahead) = best.context("there is no sample")?;
        Ok(Self {
            started: started + ahead,
            ahead,
            margin: margin + Duration::milliseconds(5),
        })
    }

    pub fn now(&self) -> OffsetDateTime {
        whole_microseconds(OffsetDateTime::now_utc() + self.ahead)
    }

    /// How long to wait after a change, so that the next case is surely later.
    pub fn pause(&self) -> std::time::Duration {
        self.margin.unsigned_abs() * 2
    }

    /// The times of a case that begins now.
    pub fn case(&self) -> Period {
        Period {
            clock: *self,
            case: self.now(),
        }
    }
}

/// The run until now, and the case in it.
#[derive(Clone, Copy, Debug)]
pub struct Period {
    clock: Clock,
    case: OffsetDateTime,
}

impl Period {
    /// What is known about a time: nothing more than that it belongs to the run,
    /// or ` of this case`. ` in 30 days` comes after it for a time in the
    /// future. A time from outside of the run gives nothing.
    pub fn describe(&self, time: OffsetDateTime) -> Option<String> {
        let Clock {
            started, margin, ..
        } = self.clock;
        let ahead = time - (self.clock.now() + margin);
        let days = if ahead.is_positive() {
            ahead.whole_days() + 1
        } else {
            0
        };
        let origin = time - Duration::days(days);
        if days > LONGEST_PERIOD || origin < started - margin {
            return None;
        }
        let mut text = String::new();
        if origin >= self.case - margin {
            text += " of this case";
        }
        if days > 0 {
            write!(text, " in {days} days").expect("a text takes all writes");
        }
        Some(text)
    }
}

/// The servers store no smaller parts of a second.
fn whole_microseconds(time: OffsetDateTime) -> OffsetDateTime {
    time - Duration::nanoseconds(i64::from(time.nanosecond() % 1000))
}

/// The time in a text such as `2026-12-22T18:30:00.123456+05:30`. The text can
/// have no offset, so the caller names it.
pub fn read(text: &str, offset: UtcOffset) -> Option<OffsetDateTime> {
    let number = |start: usize, length: usize| text.get(start..start + length)?.parse::<u8>().ok();
    let year = text.get(..4)?.parse().ok()?;
    let month = number(5, 2)?.try_into().ok()?;
    let date = Date::from_calendar_date(year, month, number(8, 2)?).ok()?;
    let time = Time::from_hms(number(11, 2)?, number(14, 2)?, number(17, 2)?).ok()?;
    let fraction: String = fraction(text)?.chars().chain("000000000".chars()).collect();
    let time = time.replace_nanosecond(fraction[..9].parse().ok()?).ok()?;
    Some(date.with_time(time).assume_offset(offset))
}

/// Writes a time in the form of another one.
pub fn write(like: &str, time: OffsetDateTime, offset: UtcOffset) -> Option<String> {
    let time = time.to_offset(offset);
    let digits = fraction(like)?.len();
    let fraction = format!("{:09}", time.nanosecond());
    let point = if digits > 0 { "." } else { "" };
    let end = like.get(19 + point.len() + digits..)?;
    Some(format!(
        "{}{}{:02}:{:02}:{:02}{point}{}{end}",
        time.date(),
        like.get(10..11)?,
        time.hour(),
        time.minute(),
        time.second(),
        fraction.get(..digits)?,
    ))
}

/// The digits after the seconds.
fn fraction(text: &str) -> Option<&str> {
    let rest = text.get(19..)?;
    let Some(rest) = rest.strip_prefix('.') else {
        return Some("");
    };
    let end = rest.find(|c: char| !c.is_ascii_digit());
    rest.get(..end.unwrap_or(rest.len()))
}

/// Reads an offset such as `+05:30`.
pub fn offset(text: &str) -> Option<UtcOffset> {
    let (hours, minutes) = text.split_once(':')?;
    UtcOffset::from_hms(hours.parse().ok()?, minutes.parse().ok()?, 0).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_belongs_to_the_case_or_to_the_run_or_to_neither() {
        let clock = Clock::own();
        std::thread::sleep(std::time::Duration::from_millis(1));
        let case = clock.case();
        let now = clock.now();
        let describe = |time| case.describe(time);
        assert_eq!(describe(clock.started).as_deref(), Some(""));
        assert_eq!(describe(now).as_deref(), Some(" of this case"));
        let later = Duration::days(30);
        assert_eq!(
            describe(now + later).as_deref(),
            Some(" of this case in 30 days")
        );
        assert_eq!(
            describe(clock.started + later).as_deref(),
            Some(" in 30 days")
        );
        for time in [
            OffsetDateTime::UNIX_EPOCH,
            clock.started - Duration::SECOND,
            now + Duration::HOUR,
            now + Duration::days(9999),
        ] {
            assert_eq!(describe(time), None, "{time}");
        }
    }

    #[test]
    fn a_clock_of_another_computer_can_be_wrong() {
        let ahead = Duration::hours(3);
        let start = OffsetDateTime::now_utc();
        let clock = Clock::of(start, || Ok(OffsetDateTime::now_utc() + ahead)).unwrap();
        let case = clock.case();
        let theirs = OffsetDateTime::now_utc() + ahead;
        assert_eq!(case.describe(theirs).as_deref(), Some(" of this case"));
        assert_eq!(case.describe(OffsetDateTime::now_utc()), None);
    }

    #[test]
    fn a_time_keeps_its_form() {
        for (text, zone) in [
            ("2026-12-22T18:30:00.123456+05:30", "+05:30"),
            ("2026-12-22T13:00:00.123456Z", "+00:00"),
            ("2026-12-22 13:00:00", "+00:00"),
        ] {
            let zone = offset(zone).unwrap();
            let time = read(text, zone).unwrap();
            assert_eq!(write(text, time, zone).as_deref(), Some(text));
        }
        assert!(read("2026-13-22T18:30:00", UtcOffset::UTC).is_none());
        assert!(read("today", UtcOffset::UTC).is_none());
    }
}
