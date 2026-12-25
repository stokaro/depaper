//! Dates and times with the attributes and methods that Python gives them.

use std::cmp::Ordering;
use std::fmt;
use std::sync::Arc;

use jiff::civil::{self, Weekday};
use minijinja::value::{DynObject, Enumerator, Object, ObjectRepr, Tuple};
use minijinja::{Error, Value};

use super::args::{Args, whole};
use super::strftime::strftime;
use super::{failed, iso, text};

const DAY: i64 = 24 * 60 * 60;
const MILLION: i64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Date {
    Day(civil::Date),
    /// A point in time. The number of seconds is the distance from UTC, and
    /// without it nobody knows the place.
    Moment(civil::DateTime, Option<i32>),
    Clock(civil::Time),
    /// The time between two others, in microseconds.
    Distance(i64),
}

/// Whether this is a date, and which one.
pub(super) fn of(value: &Value) -> Option<Date> {
    value.downcast_object_ref::<Date>().copied()
}

impl From<Date> for Value {
    fn from(date: Date) -> Self {
        Self::from_object(date)
    }
}

impl Date {
    /// The day and the time. A clock has the first day of 1900, as in Python.
    pub fn parts(self) -> Option<(civil::DateTime, Option<i32>)> {
        match self {
            Self::Day(day) => Some((day.at(0, 0, 0, 0), None)),
            Self::Moment(moment, offset) => Some((moment, offset)),
            Self::Clock(clock) => Some((civil::date(1900, 1, 1).to_datetime(clock), None)),
            Self::Distance(_) => None,
        }
    }

    fn attribute(self, name: &str) -> Option<Value> {
        let has_day = matches!(self, Self::Day(_) | Self::Moment(..));
        let has_time = matches!(self, Self::Clock(_) | Self::Moment(..));
        if let Self::Distance(distance) = self {
            let rest = distance.rem_euclid(DAY * MILLION);
            return Some(match name {
                "days" => distance.div_euclid(DAY * MILLION).into(),
                "seconds" => (rest / MILLION).into(),
                "microseconds" => (rest % MILLION).into(),
                _ => return None,
            });
        }
        let (moment, _) = self.parts()?;
        Some(match name {
            "year" if has_day => moment.year().into(),
            "month" if has_day => moment.month().into(),
            "day" if has_day => moment.day().into(),
            "hour" if has_time => moment.hour().into(),
            "minute" if has_time => moment.minute().into(),
            "second" if has_time => moment.second().into(),
            "microsecond" if has_time => (moment.subsec_nanosecond() / 1000).into(),
            _ => return None,
        })
    }

    pub fn method(self, name: &str, given: &[Value]) -> Result<Value, Error> {
        let unknown = || Err(failed(format!("a date has no method `{name}`")));
        if let Self::Distance(distance) = self {
            return match name {
                "total_seconds" => {
                    Args::bind(given, &[])?;
                    #[expect(clippy::cast_precision_loss, reason = "Python does the same")]
                    let seconds = distance as f64 / MILLION as f64;
                    Ok(seconds.into())
                }
                _ => unknown(),
            };
        }
        if name == "strftime" {
            let args = Args::bind(given, &["format"])?;
            let format = args.text("format")?;
            let format = format.ok_or_else(|| failed("`strftime` needs a format"))?;
            return Ok(strftime(self, format)?.into());
        }
        if name == "isoformat" {
            let args = Args::bind(given, &["sep", "timespec"])?;
            return self.isoformat(&args);
        }
        if name == "replace" {
            return self.replaced(given);
        }
        let Some((moment, offset)) = self.parts().filter(|_| !matches!(self, Self::Clock(_)))
        else {
            return unknown();
        };
        Args::bind(given, &[])?;
        let is_moment = matches!(self, Self::Moment(..));
        let weekday = moment.weekday();
        Ok(match name {
            "weekday" => weekday.to_monday_zero_offset().into(),
            "isoweekday" => weekday.to_monday_one_offset().into(),
            "isocalendar" => Value::from_object(Week(moment.date())),
            "toordinal" => ordinal(moment.date()).into(),
            "ctime" => strftime(self, "%a %b %e %H:%M:%S %Y")?.into(),
            "date" if is_moment => Self::Day(moment.date()).into(),
            "time" if is_moment => Self::Clock(moment.time()).into(),
            "timestamp" if is_moment => {
                let micros = micros(moment) - i64::from(offset.unwrap_or(0)) * MILLION;
                #[expect(clippy::cast_precision_loss, reason = "Python does the same")]
                let seconds = micros as f64 / MILLION as f64;
                seconds.into()
            }
            _ => return unknown(),
        })
    }

    fn isoformat(self, args: &Args) -> Result<Value, Error> {
        let separator = args.text("sep")?;
        let places = args.text("timespec")?;
        let (moment, offset) = self.parts().unwrap_or_default();
        if let Self::Day(day) = self {
            return Ok(day.to_string().into());
        }
        let seconds = format!(
            "{:02}:{:02}:{:02}",
            moment.hour(),
            moment.minute(),
            moment.second()
        );
        let micros = moment.subsec_nanosecond() / 1000;
        let clock = match places.unwrap_or("auto") {
            "auto" if micros == 0 => seconds,
            "auto" | "microseconds" => format!("{seconds}.{micros:06}"),
            "milliseconds" => format!("{seconds}.{:03}", micros / 1000),
            "seconds" => seconds,
            "minutes" => seconds[..5].into(),
            "hours" => seconds[..2].into(),
            _ => return Err(failed("`isoformat` does not know this part of a time")),
        };
        if matches!(self, Self::Clock(_)) {
            return Ok(clock.into());
        }
        let separator = separator.unwrap_or("T");
        let place = offset.map(with_colon).unwrap_or_default();
        Ok(format!("{}{separator}{clock}{place}", moment.date()).into())
    }

    fn replaced(self, given: &[Value]) -> Result<Value, Error> {
        let names: &[&str] = match self {
            Self::Day(_) => &["year", "month", "day"],
            Self::Clock(_) => &["hour", "minute", "second", "microsecond"],
            _ => &[
                "year",
                "month",
                "day",
                "hour",
                "minute",
                "second",
                "microsecond",
                "tzinfo",
            ],
        };
        let args = Args::bind(given, names)?;
        let wrong = || failed("there is no such date");
        let (moment, offset) = self.parts().unwrap_or_default();
        let part =
            |name: &str, old: i64| -> Result<i64, Error> { args.some(name).map_or(Ok(old), whole) };
        let small = |name: &str, old: i8| -> Result<i8, Error> {
            i8::try_from(part(name, old.into())?).map_err(|_| wrong())
        };
        let year = i16::try_from(part("year", moment.year().into())?).map_err(|_| wrong())?;
        let micros = part("microsecond", i64::from(moment.subsec_nanosecond() / 1000))?;
        let nanos = i32::try_from(micros.saturating_mul(1000)).map_err(|_| wrong())?;
        let moment = civil::DateTime::new(
            year,
            small("month", moment.month())?,
            small("day", moment.day())?,
            small("hour", moment.hour())?,
            small("minute", moment.minute())?,
            small("second", moment.second())?,
            nanos,
        );
        let moment = moment.map_err(|_| wrong())?;
        let offset = match args.get("tzinfo") {
            Some(zone) if zone.is_none() => None,
            Some(_) => return Err(failed("time zones cannot be changed here")),
            None => offset,
        };
        Ok(match self {
            Self::Day(_) => Self::Day(moment.date()),
            Self::Clock(_) => Self::Clock(moment.time()),
            _ => Self::Moment(moment, offset),
        }
        .into())
    }

    /// `date + time between`. Python counts only whole days for a date.
    pub fn plus(self, distance: i64) -> Option<Self> {
        let days = distance.div_euclid(DAY * MILLION);
        match self {
            Self::Day(day) => {
                let span = jiff::Span::new().try_days(days).ok()?;
                day.checked_add(span).ok().map(Self::Day)
            }
            Self::Moment(moment, offset) => {
                let span = jiff::Span::new().try_microseconds(distance).ok()?;
                let moment = moment.checked_add(span).ok()?;
                Some(Self::Moment(moment, offset))
            }
            Self::Distance(other) => other.checked_add(distance).map(Self::Distance),
            Self::Clock(_) => None,
        }
    }

    pub fn minus(self, other: Self) -> Option<Self> {
        match (self, other) {
            (_, Self::Distance(distance)) => self.plus(distance.checked_neg()?),
            (Self::Day(_), Self::Day(_)) | (Self::Moment(..), Self::Moment(..)) => {
                let (one, other) = self.comparable(other)?;
                Some(Self::Distance(one - other))
            }
            _ => None,
        }
    }

    pub fn compare(self, other: Self) -> Option<Ordering> {
        let (one, other) = self.comparable(other)?;
        Some(one.cmp(&other))
    }

    /// Python does not compare a day with a moment, and not a moment of a known
    /// place with one of an unknown place.
    fn comparable(self, other: Self) -> Option<(i64, i64)> {
        match (self, other) {
            (Self::Distance(one), Self::Distance(other)) => Some((one, other)),
            (Self::Day(one), Self::Day(other)) => {
                Some((micros(one.at(0, 0, 0, 0)), micros(other.at(0, 0, 0, 0))))
            }
            (Self::Clock(one), Self::Clock(other)) => {
                let day = civil::date(1900, 1, 1);
                Some((micros(day.to_datetime(one)), micros(day.to_datetime(other))))
            }
            (Self::Moment(one, None), Self::Moment(other, None)) => {
                Some((micros(one), micros(other)))
            }
            (Self::Moment(one, Some(east)), Self::Moment(other, Some(other_east))) => Some((
                micros(one) - i64::from(east) * MILLION,
                micros(other) - i64::from(other_east) * MILLION,
            )),
            _ => None,
        }
    }

    /// The form inside a list.
    pub fn shown(self) -> String {
        let time = |time: civil::Time| {
            let micros = time.subsec_nanosecond() / 1000;
            let mut text = format!("{}, {}", time.hour(), time.minute());
            if time.second() != 0 || micros != 0 {
                text += &format!(", {}", time.second());
            }
            if micros != 0 {
                text += &format!(", {micros}");
            }
            text
        };
        let day = |day: civil::Date| format!("{}, {}, {}", day.year(), day.month(), day.day());
        match self {
            Self::Day(date) => format!("datetime.date({})", day(date)),
            Self::Clock(clock) => format!("datetime.time({})", time(clock)),
            Self::Moment(moment, offset) => {
                let place = match offset {
                    None => String::new(),
                    Some(0) => ", tzinfo=datetime.timezone.utc".into(),
                    Some(east) => format!(
                        ", tzinfo=datetime.timezone({})",
                        Self::Distance(i64::from(east) * MILLION).shown()
                    ),
                };
                let (day, time) = (day(moment.date()), time(moment.time()));
                format!("datetime.datetime({day}, {time}{place})")
            }
            Self::Distance(distance) => {
                let rest = distance.rem_euclid(DAY * MILLION);
                let parts = [
                    ("days", distance.div_euclid(DAY * MILLION)),
                    ("seconds", rest / MILLION),
                    ("microseconds", rest % MILLION),
                ];
                let parts = parts.iter().filter(|(_, number)| *number != 0);
                let parts: Vec<_> = parts
                    .map(|(name, number)| format!("{name}={number}"))
                    .collect();
                match parts.is_empty() {
                    true => "datetime.timedelta(0)".into(),
                    false => format!("datetime.timedelta({})", parts.join(", ")),
                }
            }
        }
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::Distance(distance) = *self else {
            let args = [Value::from(" ")];
            let args = match self {
                Self::Moment(..) => &args[..],
                _ => &[],
            };
            let args = Args::bind(args, &["sep", "timespec"]).map_err(|_| fmt::Error)?;
            let text = self.isoformat(&args).map_err(|_| fmt::Error)?;
            return f.write_str(text.as_str().unwrap_or_default());
        };
        let days = distance.div_euclid(DAY * MILLION);
        let rest = distance.rem_euclid(DAY * MILLION);
        if days != 0 {
            let name = if days.abs() == 1 { "day" } else { "days" };
            write!(f, "{days} {name}, ")?;
        }
        let seconds = rest / MILLION;
        let (minutes, second) = (seconds / 60, seconds % 60);
        write!(f, "{}:{:02}:{second:02}", minutes / 60, minutes % 60)?;
        match rest % MILLION {
            0 => Ok(()),
            micros => write!(f, ".{micros:06}"),
        }
    }
}

impl Object for Date {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        self.attribute(key.as_str()?)
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::NonEnumerable
    }

    fn is_true(self: &Arc<Self>) -> bool {
        **self != Self::Distance(0)
    }

    fn custom_cmp(self: &Arc<Self>, other: &DynObject) -> Option<Ordering> {
        self.compare(*other.downcast_ref::<Self>()?)
    }
}

fn micros(moment: civil::DateTime) -> i64 {
    let days = i64::from(ordinal(moment.date()));
    let seconds = days * DAY
        + i64::from(moment.hour()) * 3600
        + i64::from(moment.minute()) * 60
        + i64::from(moment.second());
    seconds * MILLION + i64::from(moment.subsec_nanosecond() / 1000)
}

/// The number of the day, where the first day of the year 1 is 1.
fn ordinal(day: civil::Date) -> i32 {
    let first = civil::date(1, 1, 1);
    first.duration_until(day).as_hours() as i32 / 24 + 1
}

/// The distance from UTC as `+01:00`.
pub(super) fn with_colon(east: i32) -> String {
    let sign = if east < 0 { '-' } else { '+' };
    let (minutes, seconds) = (east.abs() / 60, east.abs() % 60);
    let text = format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60);
    match seconds {
        0 => text,
        _ => format!("{text}:{seconds:02}"),
    }
}

/// The result of `isocalendar()`: year, week and day of the week.
#[derive(Debug)]
struct Week(civil::Date);

impl Week {
    fn parts(&self) -> [i64; 3] {
        let week = self.0.iso_week_date();
        let day = week.weekday().to_monday_one_offset();
        [week.year().into(), week.week().into(), day.into()]
    }
}

impl Object for Week {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Seq
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        let place = match key.as_str() {
            Some("year") => 0,
            Some("week") => 1,
            Some("weekday") => 2,
            Some(_) => return None,
            None => key.as_usize()?,
        };
        self.parts().get(place).map(|part| Value::from(*part))
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::Seq(3)
    }
}

/// Python writes the names of the parts of this one.
pub(super) fn week_text(value: &Value) -> Option<String> {
    let [year, week, day] = value.downcast_object_ref::<Week>()?.parts();
    Some(format!(
        "datetime.IsoCalendarDate(year={year}, week={week}, weekday={day})"
    ))
}

/// A date, or a text with one.
pub(super) fn wanted(value: &Value) -> Result<Date, Error> {
    let date = of(value).filter(|date| !matches!(date, Date::Distance(_)));
    let date = date.or_else(|| iso::parse(text::plain(value)?));
    date.ok_or_else(|| failed("this is no date"))
}

pub(super) const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub(super) fn day_name(day: Weekday) -> &'static str {
    let number = usize::try_from(day.to_sunday_zero_offset()).unwrap_or_default();
    DAYS[number]
}

pub(crate) fn month_name(month: i8) -> &'static str {
    MONTHS[usize::try_from(month - 1).unwrap_or_default()]
}

/// A tuple that the template has paid for.
pub(super) fn tuple(values: Vec<Value>) -> Result<Value, Error> {
    Ok(Tuple::from(values).into())
}
