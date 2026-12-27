//! Finds the printed date in the text of a document.
//!
//! An import takes the first date, and a suggestion takes several ones. Both use
//! [`DateSearch::find`]. A document has dates that mean nothing, for example a birthday or
//! the end of a contract, so [`Rules`] says which ones count.

mod languages;
mod scan;

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use scan::Pause;

pub use languages::{Languages, UnknownLanguage};
pub use time::Date;

/// Nobody has a document with a printed date from before, but many have numbers that look
/// like one.
const LAST_YEAR_TOO_EARLY: i32 = 1900;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Day,
    Month,
    Year,
}

/// How to read a date such as `03/04/21`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateOrder([Part; 3]);

impl DateOrder {
    /// The day, the month and the year.
    pub const DMY: Self = Self([Part::Day, Part::Month, Part::Year]);

    fn is_day_before_month(self) -> bool {
        self.place(Part::Day) < self.place(Part::Month)
    }

    fn place(self, part: Part) -> usize {
        self.0.iter().position(|own| *own == part).unwrap_or(0)
    }

    /// The day and the month of a date with its year at the start. Only `YDM` has the day
    /// first. The other orders say nothing about these, and the month comes first then.
    fn is_day_first_after_year(self) -> bool {
        self.0 == [Part::Year, Part::Day, Part::Month]
    }

    /// The day and the month of a date with its year at the end. An order that begins with
    /// the year is read backwards then, so `YMD` has the day first.
    fn is_day_first_before_year(self) -> bool {
        let begins_with_year = self.0[0] == Part::Year;
        self.is_day_before_month() != begins_with_year
    }
}

/// The text is not an order of the letters D, M and Y.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("this is not an order of the letters D, M and Y, for example DMY")]
pub struct NoOrder;

impl FromStr for DateOrder {
    type Err = NoOrder;

    fn from_str(text: &str) -> Result<Self, NoOrder> {
        let parts = text.trim().chars().map(|letter| match letter {
            'D' | 'd' => Some(Part::Day),
            'M' | 'm' => Some(Part::Month),
            'Y' | 'y' => Some(Part::Year),
            _ => None,
        });
        let parts: Option<Vec<_>> = parts.collect();
        let parts = <[Part; 3]>::try_from(parts.ok_or(NoOrder)?).map_err(|_| NoOrder)?;
        let [one, two, three] = parts;
        match one != two && two != three && one != three {
            true => Ok(Self(parts)),
            false => Err(NoOrder),
        }
    }
}

impl fmt::Display for DateOrder {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for part in self.0 {
            formatter.write_str(match part {
                Part::Day => "D",
                Part::Month => "M",
                Part::Year => "Y",
            })?;
        }
        Ok(())
    }
}

/// The text is no date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("this is not a date of the calendar")]
pub struct NoDate;

/// Reads a text that is a date and nothing else, for example `03.04.2021` or `3 April 2021`.
///
/// # Errors
///
/// The text is no such date.
pub fn read(text: &str, order: DateOrder, languages: &Languages) -> Result<Date, NoDate> {
    let reading = scan::Reading { order, languages };
    reading.whole(text.trim()).ok_or(NoDate)
}

/// Which dates count.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// Dates that are in many documents and say nothing about them.
    pub ignored: BTreeSet<Date>,
}

/// Prepare it once, and use it for many texts.
#[derive(Clone, Debug)]
pub struct DateSearch {
    order: DateOrder,
    languages: Languages,
    rules: Rules,
}

impl DateSearch {
    #[must_use]
    pub fn new(order: DateOrder, languages: Languages, rules: Rules) -> Self {
        Self {
            order,
            languages,
            rules,
        }
    }

    /// The same search with another order, for example for the names of files.
    #[must_use]
    pub fn with_order(&self, order: DateOrder) -> Self {
        Self {
            order,
            ..self.clone()
        }
    }

    /// The dates in the order of the text. A date after `today` does not count. The search
    /// asks `is_over` from time to time, and ends then, whatever is left of the text.
    pub fn find<'a>(
        &'a self,
        text: &'a str,
        today: Date,
        is_over: impl Fn() -> bool + 'a,
    ) -> impl Iterator<Item = Date> + 'a {
        let reading = scan::Reading {
            order: self.order,
            languages: &self.languages,
        };
        let mut scan = scan::Scan::new(text, reading);
        std::iter::from_fn(move || {
            loop {
                match scan.go_on() {
                    Pause::Found(date) if self.counts(date, today) => return Some(date),
                    Pause::Found(_) => {}
                    Pause::Question if !is_over() => {}
                    Pause::Question | Pause::End => return None,
                }
            }
        })
    }

    fn counts(&self, date: Date, today: Date) -> bool {
        date.year() > LAST_YEAR_TOO_EARLY && date <= today && !self.rules.ignored.contains(&date)
    }
}
