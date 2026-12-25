//! The day of a document, from the times that its file has.

use std::time::SystemTime;

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

use crate::{Date, Month};

/// No program that writes these formats is older. An earlier date is the first
/// day of a calendar, and stands for no date.
const FIRST_YEAR: i16 = 1980;

/// The day of a point in time, in the time zone of the server.
pub fn day_of(time: SystemTime, zone: &TimeZone) -> Date {
    let time = Timestamp::try_from(time).unwrap_or_else(|_| Timestamp::now());
    day(zone.to_datetime(time))
}

/// The day of a creation date in an office file. A time without a time zone
/// counts in the one of the server.
pub fn day_of_text(text: &str, zone: &TimeZone) -> Option<Date> {
    let text = text.trim();
    let time = match text.parse::<Timestamp>() {
        Ok(time) => zone.to_datetime(time),
        Err(_) => text.parse::<DateTime>().ok()?,
    };
    (time.year() >= FIRST_YEAR).then(|| day(time))
}

fn day(time: DateTime) -> Date {
    let month = Month::try_from(time.month().unsigned_abs()).unwrap_or(Month::January);
    let date = Date::from_calendar_date(time.year().into(), month, time.day().unsigned_abs());
    date.unwrap_or(Date::MIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_zone_decides_about_the_day() {
        let east = TimeZone::fixed(jiff::tz::offset(9));
        let day = |text| day_of_text(text, &east).map(|day| day.to_string());
        let expected = |day: &str| Some(day.to_owned());
        assert_eq!(day("2013-12-23T10:15:00Z"), expected("2013-12-23"));
        assert_eq!(day("2013-12-23T20:15:00Z"), expected("2013-12-24"));
        assert_eq!(day("2013-12-23T23:15:00+01:00"), expected("2013-12-24"));
        // LibreOffice writes no time zone.
        assert_eq!(day("2013-12-23T20:15:00.123456789"), expected("2013-12-23"));
        assert_eq!(day("2013-12-23"), expected("2013-12-23"));
    }

    #[test]
    fn a_text_without_a_real_date_gives_none() {
        for text in [
            "",
            "yesterday",
            "1601-01-01T00:00:00Z",
            "1904-01-01T00:00:00",
            "2013-13-23T10:15:00Z",
        ] {
            assert_eq!(day_of_text(text, &TimeZone::UTC), None, "{text}");
        }
    }
}
