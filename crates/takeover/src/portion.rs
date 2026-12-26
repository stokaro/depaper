use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Query, Value};
use depaper_database::{Attempt, Database, SetupLock, Transaction};

use crate::Error;

/// The size of one transaction. Small devices have only 1 GB of memory, and a
/// text can have several megabytes.
const ROWS: usize = 2000;
const BYTES: usize = 4 << 20;

/// SQLite allows 32,766 values in one statement.
const VALUES: usize = 30_000;

/// MariaDB refuses a statement that is larger than its `max_allowed_packet`. So
/// a statement has several rows only up to this size, and a larger row is alone.
const STATEMENT: usize = 512 << 10;

/// What a value needs beside its text on the way to MariaDB, or a bit more.
const VALUE: usize = 16;

/// Rows for several tables that get into the database together. The tables are
/// written in the order in which they got their first row.
#[derive(Default)]
pub struct Portion {
    inserts: Vec<Insert>,
    rows: usize,
    bytes: usize,
}

struct Insert {
    table: &'static str,
    columns: Vec<&'static str>,
    rows: Vec<Vec<Value>>,
}

impl Portion {
    /// All rows of a table must have the same columns.
    pub fn add(
        &mut self,
        table: &'static str,
        row: impl IntoIterator<Item = (&'static str, Value)>,
    ) {
        let (columns, values): (Vec<_>, Vec<_>) = row.into_iter().unzip();
        self.rows += 1;
        self.bytes += values.iter().map(size).sum::<usize>();
        match self.inserts.iter_mut().find(|insert| insert.table == table) {
            Some(insert) => {
                debug_assert_eq!(insert.columns, columns);
                insert.rows.push(values);
            }
            None => self.inserts.push(Insert {
                table,
                columns,
                rows: vec![values],
            }),
        }
    }

    pub fn is_full(&self) -> bool {
        self.rows >= ROWS || self.bytes >= BYTES
    }
}

fn size(value: &Value) -> usize {
    match value {
        Value::String(Some(text)) => text.len(),
        _ => 8,
    }
}

/// The rows for each statement, at most `most` in one.
fn statements(rows: Vec<Vec<Value>>, most: usize) -> impl Iterator<Item = Vec<Vec<Value>>> {
    let bytes = |row: &Vec<Value>| row.iter().map(|value| size(value) + VALUE).sum::<usize>();
    let mut rows = rows.into_iter().peekable();
    std::iter::from_fn(move || {
        let first = rows.next()?;
        let mut size = bytes(&first);
        let mut statement = vec![first];
        while statement.len() < most
            && let Some(row) = rows.next_if(|row| size + bytes(row) <= STATEMENT)
        {
            size += bytes(&row);
            statement.push(row);
        }
        Some(statement)
    })
}

/// Writes portions as long as this process is the only one that does it.
pub struct Writer<'a> {
    database: &'a Database,
    lock: SetupLock,
    attempt: Attempt,
    /// The number of new rows of each table.
    rows: BTreeMap<&'static str, usize>,
}

impl<'a> Writer<'a> {
    pub fn new(database: &'a Database, lock: SetupLock, attempt: Attempt) -> Self {
        Self {
            database,
            lock,
            attempt,
            rows: BTreeMap::new(),
        }
    }

    /// Begins a transaction. Until its end, no other attempt can begin.
    pub async fn begin(&mut self) -> Result<Transaction, Error> {
        self.lock.check().await?;
        let mut transaction = self.database.begin().await?;
        self.attempt.hold(&mut transaction).await?;
        Ok(transaction)
    }

    pub async fn write(&mut self, portion: Portion) -> Result<(), Error> {
        if portion.inserts.is_empty() {
            return Ok(());
        }
        let mut transaction = self.begin().await?;
        for insert in portion.inserts {
            *self.rows.entry(insert.table).or_default() += insert.rows.len();
            for rows in statements(insert.rows, VALUES / insert.columns.len()) {
                let mut statement = Query::insert();
                statement
                    .into_table(Alias::new(insert.table))
                    .columns(insert.columns.iter().copied().map(Alias::new));
                for row in rows {
                    statement.values_panic(row.into_iter().map(Into::into));
                }
                transaction.execute(&statement).await?;
            }
        }
        transaction.commit().await?;
        Ok(())
    }

    /// The number of rows of each table, for the log.
    pub fn summary(&self) -> String {
        let rows = self.rows.iter().map(|(table, count)| {
            let name = table.trim_start_matches("depaper_").replace('_', " ");
            format!("{name} {count}")
        });
        rows.collect::<Vec<_>>().join(", ")
    }

    /// Writes the mark "takeover finished".
    pub async fn finish(mut self) -> Result<(), Error> {
        self.lock.check().await?;
        let mut connection = self.database.writer().await?;
        self.attempt.finish(&mut connection).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_row_goes_alone() {
        let row = |length: usize| vec![Value::from(1), Value::from("a".repeat(length))];
        let sizes = |lengths: &[usize], most| -> Vec<usize> {
            let rows = lengths.iter().map(|length| row(*length)).collect();
            statements(rows, most).map(|rows| rows.len()).collect()
        };
        assert_eq!(sizes(&[1, 1, STATEMENT, 1, 1], 10), [2, 1, 2]);
        assert_eq!(sizes(&[STATEMENT / 2; 4], 10), [1; 4]);
        assert_eq!(sizes(&[STATEMENT / 3; 5], 10), [2, 2, 1]);
        assert_eq!(sizes(&[1; 7], 3), [3, 3, 1]);
        assert_eq!(sizes(&[], 3), [0; 0]);
    }
}
