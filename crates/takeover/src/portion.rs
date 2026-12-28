use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Query, Value};
use depaper_database::{Attempt, Database, SetupLock, Snapshot, Transaction};

use crate::Error;
use crate::replace::{self, Others};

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

pub struct Insert {
    pub table: &'static str,
    pub columns: Vec<&'static str>,
    pub rows: Vec<Vec<Value>>,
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

/// Writes portions into the tables of Depaper.
pub struct Writer<'a> {
    database: &'a Database,
    way: Way,
    replace_documents: bool,
    /// The rows that an import does not touch.
    pub others: Others,
    /// The number of new rows of each table.
    rows: BTreeMap<&'static str, usize>,
}

enum Way {
    /// A takeover: the tables are empty, and each portion is a transaction. This process is the
    /// only one that does it. After a crash, the next start begins again.
    Portions { lock: SetupLock, attempt: Attempt },
    /// An import: all of it or nothing, and over what is there.
    Together(Box<Transaction>),
}

impl<'a> Writer<'a> {
    /// Only an export restore lacks the original history of scheduled runs.
    pub(crate) fn is_restore(&self) -> bool {
        matches!(&self.way, Way::Together(_))
    }

    pub fn new(database: &'a Database, lock: SetupLock, attempt: Attempt) -> Self {
        Self {
            database,
            way: Way::Portions { lock, attempt },
            replace_documents: false,
            others: Others::default(),
            rows: BTreeMap::new(),
        }
    }

    /// For an import. Nobody else sees a row before [`Self::finish`].
    pub async fn together(
        database: &'a Database,
        records: &mut Snapshot,
        data_only: bool,
    ) -> Result<Self, Error> {
        let mut transaction = database.begin().await?;
        transaction.expect_growing_tables().await?;
        let others = replace::make_room(records, &mut transaction, data_only).await?;
        Ok(Self {
            database,
            way: Way::Together(Box::new(transaction)),
            replace_documents: data_only,
            others,
            rows: BTreeMap::new(),
        })
    }

    /// Does something in the transaction of an import, or in one of its own.
    pub async fn change<T>(
        &mut self,
        work: impl AsyncFnOnce(&mut Transaction, bool) -> Result<T, Error>,
    ) -> Result<T, Error> {
        match &mut self.way {
            Way::Together(transaction) => work(transaction, true).await,
            Way::Portions { lock, attempt } => {
                lock.check().await?;
                let mut transaction = self.database.begin().await?;
                // Until its end, no other attempt can begin.
                attempt.hold(&mut transaction).await?;
                let done = work(&mut transaction, false).await?;
                transaction.commit().await?;
                Ok(done)
            }
        }
    }

    pub async fn write(&mut self, portion: Portion) -> Result<(), Error> {
        if portion.inserts.is_empty() {
            return Ok(());
        }
        for insert in &portion.inserts {
            *self.rows.entry(insert.table).or_default() += insert.rows.len();
        }
        let replace_documents = self.replace_documents;
        self.change(async |transaction, is_over_others| {
            for mut insert in portion.inserts {
                // A concurrent upload can finish after the empty archive check.
                // Let the primary key reject a collision and roll back the restore.
                let document =
                    matches!(insert.table, "depaper_documents" | "depaper_document_files");
                if is_over_others && (replace_documents || !document) {
                    replace::replace(transaction, &mut insert).await?;
                }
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
            Ok(())
        })
        .await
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
    pub async fn finish(self) -> Result<(), Error> {
        let Way::Portions { mut lock, attempt } = self.way else {
            unreachable!("an import ends with its transaction")
        };
        lock.check().await?;
        let mut connection = self.database.writer().await?;
        attempt.finish(&mut connection).await?;
        Ok(())
    }

    /// The transaction of an import, which nobody has ended yet.
    pub async fn settle(self) -> Result<Transaction, Error> {
        let Way::Together(mut transaction) = self.way else {
            unreachable!("a takeover has no transaction for everything")
        };
        replace::settle(&mut transaction).await?;
        Ok(*transaction)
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
