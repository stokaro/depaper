//! What a day, a month or a year means for points in time. The time zone of the
//! server decides.

use std::ops::Bound;

use depaper_core::{Date, Month, Offsets};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

/// The limits of a filter.
pub(crate) type Limits<V> = (Bound<V>, Bound<V>);

/// The points in time of these days, in microseconds since 1970.
pub(crate) fn times((first, last): Limits<Date>, zone: &TimeZone) -> Limits<i64> {
    // After the last day that exists, there is no time any more.
    let begin = |day: Option<Date>| day.map_or(i64::MAX, |day| midnight(day, zone));
    let first = match first {
        Bound::Included(day) => Bound::Included(begin(Some(day))),
        Bound::Excluded(day) => Bound::Included(begin(day.next_day())),
        Bound::Unbounded => Bound::Unbounded,
    };
    let last = match last {
        Bound::Included(day) => Bound::Excluded(begin(day.next_day())),
        Bound::Excluded(day) => Bound::Excluded(begin(Some(day))),
        Bound::Unbounded => Bound::Unbounded,
    };
    (first, last)
}

/// The first moment of a day.
fn midnight(day: Date, zone: &TimeZone) -> i64 {
    let civil = || {
        let year = i16::try_from(day.year()).ok()?;
        let month = u8::from(day.month()).cast_signed();
        jiff::civil::Date::new(year, month, day.day().cast_signed()).ok()
    };
    let time = civil().and_then(|day| {
        let midnight = day.to_datetime(jiff::civil::Time::midnight());
        midnight.to_zoned_datetime(zone.clone()).ok()
    });
    time.map_or(i64::MAX, |time| time.timestamp().as_microsecond())
}

/// The day that it is now.
pub(super) fn today(zone: &TimeZone) -> Date {
    let now = zone.to_datetime(Timestamp::now());
    let month = Month::try_from(now.month().unsigned_abs());
    let today = month
        .map(|month| Date::from_calendar_date(now.year().into(), month, now.day().unsigned_abs()));
    // Each day of now is a date.
    today.ok().and_then(Result::ok).unwrap_or(Date::MIN)
}

/// The days of a year. A year that no date can have has no days.
pub(crate) fn year(year: i64) -> Limits<Date> {
    let day = |month, day| {
        let year = i32::try_from(year).ok().filter(|year| *year > 0)?;
        Date::from_calendar_date(year, month, day).ok()
    };
    match day(Month::January, 1).zip(day(Month::December, 31)) {
        Some((first, last)) => (Bound::Included(first), Bound::Included(last)),
        None => (Bound::Included(Date::MAX), Bound::Excluded(Date::MAX)),
    }
}

/// The offsets of a time zone since 1970. A document cannot come from the
/// future, so the list ends in one year.
pub(crate) fn offsets(zone: &TimeZone) -> Offsets {
    let now = Timestamp::now();
    let end = now + SignedDuration::from_hours(366 * 24);
    let changes = zone.preceding(end);
    let changes = changes.take_while(|change| change.timestamp() > Timestamp::UNIX_EPOCH);
    let changes = changes.map(|change| {
        let since = change.timestamp().as_microsecond();
        (since, change.offset().seconds())
    });
    let mut offsets: Offsets = changes.collect();
    offsets.push((0, zone.to_offset(Timestamp::UNIX_EPOCH).seconds()));
    offsets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(month: Month, day: u8) -> Date {
        Date::from_calendar_date(2024, month, day).unwrap()
    }

    #[test]
    fn a_day_begins_and_ends_in_the_time_zone() {
        // It has the offset +2 hours all the time.
        let zone = TimeZone::fixed(jiff::tz::offset(2));
        let midnight = 1_704_060_000_000_000;
        let next = midnight + 86_400_000_000;
        let new_year = day(Month::January, 1);
        let one = times(
            (Bound::Included(new_year), Bound::Included(new_year)),
            &zone,
        );
        assert_eq!(one, (Bound::Included(midnight), Bound::Excluded(next)));
        let others = times(
            (Bound::Excluded(new_year), Bound::Excluded(new_year)),
            &zone,
        );
        assert_eq!(others, (Bound::Included(next), Bound::Excluded(midnight)));
        let end = times((Bound::Excluded(Date::MAX), Bound::Unbounded), &zone);
        assert_eq!(end, (Bound::Included(i64::MAX), Bound::Unbounded));
        assert_eq!(offsets(&zone), [(0, 7200)]);
    }

    #[test]
    fn a_year_has_all_its_days() {
        let all = (
            Bound::Included(day(Month::January, 1)),
            Bound::Included(day(Month::December, 31)),
        );
        assert_eq!(year(2024), all);
        for wrong in [0, -1, 99_999, i64::MAX] {
            let none = (Bound::Included(Date::MAX), Bound::Excluded(Date::MAX));
            assert_eq!(year(wrong), none);
        }
    }

    #[test]
    fn a_zone_with_summer_time_has_many_offsets() {
        // The rule of central Europe, written out, so that the test does not
        // need the files of the system.
        let zone = TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
        let offsets = offsets(&zone);
        assert!(offsets.len() > 100, "{offsets:?}");
        assert!(offsets.is_sorted_by(|one, other| one.0 > other.0));
        assert!(
            offsets
                .iter()
                .all(|(_, offset)| [3600, 7200].contains(offset))
        );
        assert_eq!(offsets.last(), Some(&(0, 3600)));
    }
}
