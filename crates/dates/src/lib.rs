//! Finds the printed date in the text of a document.
//!
//! An import chooses the date of the letter, and a suggestion takes several ones. Both use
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
    let reading = scan::Reading {
        order,
        languages,
        needs_day: false,
    };
    reading.whole(text.trim()).ok_or(NoDate)
}

/// Read a complete printed date in an OCR zone. A future date is meaningful
/// here. A month without a day, or a short year in prose, is too ambiguous.
/// Callers try any explicit format before using this fallback.
#[must_use]
pub fn in_zone(text: &str, order: DateOrder, languages: &Languages) -> Option<Date> {
    let end = text.char_indices().nth(256).map_or(text.len(), |(i, _)| i);
    let text = text[..end].trim();
    if let Some(date) = scan::year_first_in_zone(text) {
        return Some(date);
    }
    let reading = scan::Reading {
        order,
        languages,
        needs_day: true,
    };
    let mut scan = scan::Scan::new(text, reading);
    while let Pause::Found(date, start, end) = scan.go_on() {
        let span = &text[start..end];
        let full_year = span
            .split(|c: char| !c.is_ascii_digit())
            .any(|part| part.len() == 4);
        if date.year() >= 1900 && (full_year || span == text) {
            return Some(date);
        }
    }
    None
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
    /// Use the same numeric order for a date in an OCR zone as for the whole page.
    #[must_use]
    pub fn order(&self) -> DateOrder {
        self.order
    }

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
            needs_day: false,
        };
        let mut scan = scan::Scan::new(text, reading);
        std::iter::from_fn(move || {
            loop {
                match scan.go_on() {
                    Pause::Found(date, ..) if self.counts(date, today) => return Some(date),
                    Pause::Found(..) => {}
                    Pause::Question if !is_over() => {}
                    Pause::Question | Pause::End => return None,
                }
            }
        })
    }

    /// Prefer the heading among the first three usable dates. Leave the
    /// order of suggestions and the interpretation of file names alone.
    pub fn letter_date(&self, text: &str, today: Date, is_over: impl Fn() -> bool) -> Option<Date> {
        let reading = scan::Reading {
            order: self.order,
            languages: &self.languages,
            needs_day: false,
        };
        let mut scan = scan::Scan::new(text, reading);
        let mut best = None;
        let mut seen = 0;
        let mut previous_end = 0;
        while seen < 3 {
            match scan.go_on() {
                Pause::Found(date, start, end) => {
                    let after = previous_end;
                    previous_end = end;
                    if !self.counts(date, today) {
                        continue;
                    }
                    let rank = self.rank(text, after, start, end);
                    if rank == 2 {
                        return Some(date);
                    }
                    if best.is_none_or(|(old, _)| old < rank) {
                        best = Some((rank, date));
                    }
                    seen += 1;
                }
                Pause::Question if !is_over() => {}
                Pause::Question | Pause::End => break,
            }
        }
        best.map(|(_, date)| date)
    }

    fn rank(&self, text: &str, after: usize, start: usize, end: usize) -> u8 {
        // Only inspect the nearby words, even in a file with no line breaks.
        let from = text.ceil_char_boundary(start.saturating_sub(160));
        let before = text[from..start]
            .rsplit(['\r', '\n'])
            .next()
            .unwrap_or_default();
        // A label belongs to the date that follows it, even when two dates share a line.
        let from = (start - before.len()).max(after.min(start));
        let lower = text[from..start].to_lowercase();
        let prefix = lower.trim_end_matches(|c: char| !c.is_alphabetic() && c != ',');
        let mut known = false;
        for code in &self.languages.codes {
            let (label, other) = match code.as_str() {
                "de" => (
                    "datum",
                    "geb geboren geburt geburtsdatum bestellung lieferung gesetz verordnung version kapitel gültig zahlbar",
                ),
                "en" => (
                    "date",
                    "birth birthday order delivery law act version chapter valid payment payable due",
                ),
                "fr" => (
                    "date",
                    "né née naissance commande livraison loi version chapitre validité paiement payer",
                ),
                "es" => (
                    "fecha",
                    "nacimiento pedido entrega ley versión capítulo validez pago",
                ),
                "it" => (
                    "data",
                    "nascita ordine consegna legge versione capitolo validità pagamento",
                ),
                "pt" => (
                    "data",
                    "nascimento pedido entrega lei versão capítulo validade pagamento",
                ),
                "nl" => (
                    "datum",
                    "geboorte bestelling levering wet versie hoofdstuk geldig betaling",
                ),
                "ru" => (
                    "дата",
                    "рождения заказа доставки закона версия глава оплаты",
                ),
                _ => continue,
            };
            known = true;
            let words = prefix
                .rsplit(|c: char| !c.is_alphabetic())
                .filter(|w| !w.is_empty());
            if words
                .clone()
                .take(6)
                .any(|w| other.split_whitespace().any(|o| o == w))
            {
                return 0;
            }
            if words.clone().next() == Some(label) {
                return 2;
            }
        }
        if !known {
            return 1;
        }
        let place = prefix.rsplit_once(',').is_some_and(|(city, article)| {
            !city.is_empty()
                && city
                    .chars()
                    .all(|c| c.is_alphabetic() || " -'.".contains(c))
                && matches!(article.trim(), "" | "den" | "le" | "el" | "il")
        });
        let after = text[end..].trim_start_matches([' ', '\t']);
        let alone = start < 1500
            && before.trim().is_empty()
            && (after.is_empty() || after.starts_with(['\n', '\r']));
        if place || alone { 2 } else { 1 }
    }

    fn counts(&self, date: Date, today: Date) -> bool {
        date.year() > LAST_YEAR_TOO_EARLY && date <= today && !self.rules.ignored.contains(&date)
    }
}
