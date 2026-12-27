//! The day of a document, from what is printed on it and from the times that its file has.

use std::collections::BTreeSet;
use std::time::{Duration, Instant, SystemTime};

use depaper_dates::{DateOrder, DateSearch, Languages, Rules};
use depaper_processing::Stop;
use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

use crate::{Date, Month, escaped};

/// No program that writes these formats is older. An earlier date is the first
/// day of a calendar, and stands for no date.
const FIRST_YEAR: i16 = 1980;

/// A usual text of 10 megabytes needs less than a second. A document without a date is
/// better than an import that hangs.
const LONGEST_SEARCH: Duration = Duration::from_secs(10);

/// How to find the dates that are printed on a document. The default is the one of the
/// settings: the day comes first, and the language is English.
#[derive(Clone, Debug)]
pub struct PrintedDates {
    pub in_text: DateSearch,
    /// Without it, the name of the file is not searched.
    pub in_file_name: Option<DateSearch>,
    /// How many dates a user gets as suggestions for a document at most.
    pub suggested: usize,
}

impl Default for PrintedDates {
    fn default() -> Self {
        let english = Languages::of_text_recognition("eng");
        Self {
            in_text: DateSearch::new(DateOrder::DMY, english, Rules::default()),
            in_file_name: None,
            suggested: 3,
        }
    }
}

impl PrintedDates {
    /// The dates in the name of the file and then the ones in the text, in their order. One
    /// date can come several times. The search ends with `stop`, and after
    /// [`LONGEST_SEARCH`] at the latest. So do not call this in the threads that answer
    /// requests.
    pub(crate) fn all<'a>(
        &'a self,
        file_name: &'a str,
        text: &'a str,
        today: Date,
        stop: &'a Stop,
    ) -> impl Iterator<Item = Date> + 'a {
        let end = Instant::now() + LONGEST_SEARCH;
        let is_over = move || stop.is_stopped() || Instant::now() >= end;
        let searches = self.in_file_name.iter();
        let first = searches.flat_map(move |search| search.find(file_name, today, is_over));
        first.chain(self.in_text.find(text, today, is_over))
    }

    /// The first dates in the order of the calendar, each one once.
    pub(crate) fn suggested(
        &self,
        file_name: &str,
        text: &str,
        today: Date,
        stop: &Stop,
    ) -> BTreeSet<Date> {
        let all = self.all(file_name, text, today, stop);
        all.take(self.suggested).collect()
    }

    pub(super) fn first(
        &self,
        file_name: &str,
        text: &str,
        today: Date,
        stop: &Stop,
    ) -> Option<Date> {
        let start = Instant::now();
        let is_over = || stop.is_stopped() || start.elapsed() >= LONGEST_SEARCH;
        let date = self
            .in_file_name
            .as_ref()
            .and_then(|search| search.find(file_name, today, is_over).next())
            .or_else(|| self.in_text.letter_date(text, today, is_over));
        if date.is_none() && start.elapsed() >= LONGEST_SEARCH {
            tracing::warn!(
                "the search for a date in {} took too long, so the document gets the date of its \
                 file",
                escaped(file_name)
            );
        }
        date
    }
}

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
    fn a_suggestion_has_the_first_dates() {
        let today = Date::from_calendar_date(2024, Month::March, 31).unwrap();
        let text = "13.02.2024, 13.02.2024 and 14.02.2024, 01.04.2024, 5 May 2023, 7 June 2022";
        let dates = |printed: &PrintedDates, name| {
            let found = printed.suggested(name, text, today, &Stop::new());
            let found: Vec<_> = found.iter().map(ToString::to_string).collect();
            found.join(" ")
        };
        let mut printed = PrintedDates::default();
        // The second one is the same day, and counts too.
        assert_eq!(dates(&printed, "2021-04-03.pdf"), "2024-02-13 2024-02-14");
        printed.in_file_name = Some(printed.in_text.with_order("YMD".parse().unwrap()));
        assert_eq!(dates(&printed, "2021-04-03.pdf"), "2021-04-03 2024-02-13");
        printed.suggested = 10;
        assert_eq!(
            dates(&printed, ""),
            "2022-06-07 2023-05-05 2024-02-13 2024-02-14"
        );
        printed.suggested = 0;
        assert_eq!(dates(&printed, "2021-04-03.pdf"), "");
    }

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
