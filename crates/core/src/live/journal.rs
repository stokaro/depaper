//! Reads the events of all servers, each of them once.

use std::cmp::max;
use std::collections::BTreeMap;
use std::time::Duration;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use tokio::time::Instant;

use super::{Event, TABLE};
use crate::{Error, escaped};

/// How many events one look reads. Each of them can have a thousand documents.
const AT_ONCE: u64 = 100;

/// How long and how many missing numbers the journal looks for.
const PATIENCE: Duration = Duration::from_secs(60);
const MOST_MISSING: i64 = 1000;

/// The place up to which a server has read the table.
///
/// A transaction gets the number of its event before its commit. So number 7 can
/// appear before number 6. The journal remembers a number that it did not find,
/// and looks for it again, until the transaction has probably failed.
#[derive(Debug)]
pub(super) struct Journal {
    last: i64,
    missing: BTreeMap<i64, Instant>,
}

/// The events of one look, in their order.
pub(super) struct Page {
    numbers: Vec<i64>,
    pub events: Vec<Event>,
}

impl Page {
    /// Whether there are probably more.
    pub fn is_full(&self) -> bool {
        self.numbers.len() as u64 == AT_ONCE
    }
}

impl Journal {
    /// Begins after the newest event. The events before it are not for the
    /// connections that open now.
    pub async fn open(connection: &mut Connection) -> Result<Self, Error> {
        let id = || Alias::new("id");
        let newest = Query::select()
            .column(id())
            .from(Alias::new(TABLE))
            .order_by(id(), Order::Desc)
            .limit(MOST_MISSING.unsigned_abs())
            .take();
        let mut numbers: Vec<(i64,)> = connection.fetch_all(&newest).await?;
        numbers.reverse();
        // A few numbers below can belong to transactions that are still open. In
        // a longer table, they are old events.
        let below = match numbers.len() as u64 == MOST_MISSING.unsigned_abs() {
            true => 1,
            false => 10,
        };
        let mut journal = Self {
            last: numbers.first().map_or(0, |(first,)| first - below),
            missing: BTreeMap::new(),
        };
        journal.note(numbers.into_iter().map(|(number,)| number));
        Ok(journal)
    }

    /// Reads the next events. It reads the same ones again until
    /// [`Journal::turn`].
    pub async fn read(&self, connection: &mut Connection) -> Result<Page, Error> {
        let id = || Expr::col(Alias::new("id"));
        let missing: Vec<_> = self.missing.keys().copied().collect();
        let mut is_new = id().gt(self.last);
        if !missing.is_empty() {
            is_new = is_new.or(connection.system().id_in_set(id(), &missing));
        }
        let read = Query::select()
            .columns(["id", "event"].map(Alias::new))
            .from(Alias::new(TABLE))
            .and_where(is_new)
            .order_by(Alias::new("id"), Order::Asc)
            .limit(AT_ONCE)
            .take();
        let rows: Vec<(i64, String)> = connection.fetch_all(&read).await?;
        let events = rows.iter().filter_map(|(number, text)| {
            let event = serde_json::from_str(text);
            // Another version of Depaper can use this database for a moment.
            let log = |error: &serde_json::Error| {
                tracing::debug!("cannot read the live event {number}: {}", escaped(error));
            };
            event.inspect_err(log).ok()
        });
        Ok(Page {
            events: events.collect(),
            numbers: rows.iter().map(|(number, _)| *number).collect(),
        })
    }

    /// The events of this page are done.
    pub fn turn(&mut self, page: &Page) {
        self.note(page.numbers.iter().copied());
        self.missing.retain(|_, since| since.elapsed() < PATIENCE);
    }

    fn note(&mut self, numbers: impl Iterator<Item = i64>) {
        let now = Instant::now();
        for number in numbers {
            self.missing.remove(&number);
            // After a pause, the table is empty and the numbers go on.
            let first = max(self.last + 1, number.saturating_sub(MOST_MISSING));
            self.missing
                .extend((first..number).map(|missing| (missing, now)));
            self.last = max(self.last, number);
        }
        while self.missing.len() > MOST_MISSING.unsigned_abs() as usize {
            self.missing.pop_first();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn journal(last: i64) -> Journal {
        Journal {
            last,
            missing: BTreeMap::new(),
        }
    }

    fn page(numbers: &[i64]) -> Page {
        Page {
            numbers: numbers.into(),
            events: Vec::new(),
        }
    }

    fn missing(journal: &Journal) -> Vec<i64> {
        journal.missing.keys().copied().collect()
    }

    #[tokio::test(start_paused = true)]
    async fn it_looks_for_a_missing_number_for_a_minute() {
        let mut journal = journal(5);
        journal.turn(&page(&[6, 9]));
        assert_eq!(missing(&journal), [7, 8]);
        journal.turn(&page(&[8, 10]));
        assert_eq!((journal.last, missing(&journal)), (10, vec![7]));
        tokio::time::advance(PATIENCE).await;
        journal.turn(&page(&[]));
        assert_eq!((journal.last, missing(&journal)), (10, vec![]));
    }

    #[tokio::test]
    async fn a_large_step_is_no_long_list() {
        let mut journal = journal(0);
        journal.turn(&page(&[5_000_000]));
        assert_eq!(journal.missing.len(), 1000);
        assert_eq!(journal.missing.first_key_value().unwrap().0, &4_999_000);
        journal.turn(&page(&[5_000_100]));
        assert_eq!(journal.missing.len(), 1000);
        assert_eq!(journal.missing.last_key_value().unwrap().0, &5_000_099);
    }
}
