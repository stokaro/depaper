//! What an update must keep, beyond the answers to the cases: the rows and the values of each
//! table, the files of the documents, and things that no case leaves behind.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;

use crate::reference::System;
use crate::rules::Answer;
use crate::run::Server;
use crate::{Case, Suite, case, totp};

/// What can have fewer rows or values after an update, as `table` with all its columns or as
/// `table.column`, each with the reason. Whoever adds a line says with it that nobody misses
/// the data.
const FEWER: &[(&str, &str)] = &[(
    "depaper_unfinished_moves",
    "a queue of documents whose files perhaps need other names, and the start works on it",
)];

/// The cases in the folder `update`.
pub struct Extra {
    /// They add things to the earlier version.
    pub before: Vec<Case>,
    /// Both versions get these.
    pub questions: Vec<Case>,
}

impl Extra {
    pub fn read(text: impl Fn(&str) -> Result<String>) -> Result<Self> {
        let read = |name: &str| case::read(name, &text(&format!("update/{name}.yaml"))?);
        Ok(Self {
            before: read("before")?,
            questions: read("questions")?,
        })
    }

    pub fn all(&self) -> impl Iterator<Item = &Case> {
        self.before.iter().chain(&self.questions)
    }
}

/// For each table the number of its rows, and for each column how many of them have a value.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tables(BTreeMap<String, Table>);

#[derive(Debug, Default, PartialEq, Eq)]
struct Table {
    rows: u64,
    values: BTreeMap<String, u64>,
}

impl Tables {
    /// `ask` sends SQL and returns one line for each row, with tabs between the cells.
    pub fn read(system: System, ask: impl Fn(&str) -> Result<String>) -> Result<Self> {
        let columns = match system {
            System::Sqlite => {
                "SELECT t.name, c.name FROM sqlite_schema AS t JOIN pragma_table_info(t.name) AS c \
                 WHERE t.type = 'table' AND t.name NOT LIKE 'sqlite!_%' ESCAPE '!' \
                 ORDER BY t.name, c.cid;"
            }
            System::Postgres | System::MariaDb => {
                "SELECT c.table_name, c.column_name FROM information_schema.columns AS c \
                 JOIN information_schema.tables AS t \
                 ON t.table_schema = c.table_schema AND t.table_name = c.table_name \
                 WHERE t.table_type = 'BASE TABLE' \
                 AND t.table_schema NOT IN ('information_schema', 'pg_catalog', 'mysql', 'sys', \
                 'performance_schema') ORDER BY c.table_name, c.ordinal_position;"
            }
        };
        let mut tables: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for line in ask(columns)?.lines() {
            let (table, column) = line.split_once('\t').context("a column has no table")?;
            tables.entry(table.into()).or_default().push(column.into());
        }
        ensure!(!tables.is_empty(), "the database has no table");
        let (quote, text) = match system {
            System::MariaDb => ('`', "CHAR"),
            System::Postgres | System::Sqlite => ('"', "TEXT"),
        };
        let mut counts = String::new();
        for (table, columns) in &tables {
            write!(counts, "SELECT '{table}', COUNT(*)")?;
            for column in columns {
                // An empty text is no value.
                write!(
                    counts,
                    ", COUNT(NULLIF(CAST({quote}{column}{quote} AS {text}), ''))"
                )?;
            }
            write!(counts, " FROM {quote}{table}{quote};")?;
        }
        let mut found = BTreeMap::new();
        for line in ask(&counts)?.lines() {
            let mut cells = line.split('\t');
            let name = cells.next().unwrap_or_default();
            let columns = tables
                .get(name)
                .with_context(|| format!("no table {name}"))?;
            let numbers = cells.map(|cell| Ok(cell.parse()?));
            let numbers: Vec<u64> = numbers.collect::<Result<_>>()?;
            let (rows, values) = numbers.split_first().context("a table has no number")?;
            ensure!(values.len() == columns.len(), "{name} has other columns");
            let values = columns.iter().cloned().zip(values.iter().copied());
            found.insert(
                name.to_owned(),
                Table {
                    rows: *rows,
                    values: values.collect(),
                },
            );
        }
        ensure!(found.len() == tables.len(), "a table gave no answer");
        Ok(Self(found))
    }

    /// The tables without a row. The test says nothing about them.
    pub fn empty(&self) -> Vec<&str> {
        let empty = self.0.iter().filter(|(_, table)| table.rows == 0);
        empty.map(|(name, _)| name.as_str()).collect()
    }

    /// What is less than before. More is no loss: a start adds tasks, for example.
    pub fn losses(&self, after: &Self) -> Vec<String> {
        let is_known = |place: &str| {
            let table = place.split('.').next();
            let mut known = FEWER.iter().map(|(known, _)| *known);
            known.any(|known| known == place || Some(known) == table)
        };
        let mut losses = Vec::new();
        let mut compare = |place: String, before: u64, now: Option<u64>| {
            if before > now.unwrap_or_default() && !is_known(&place) {
                let now = now.map_or("is gone".to_owned(), |now| format!("has {now}"));
                losses.push(format!("{place} had {before} before the update, and {now}"));
            }
        };
        for (name, table) in &self.0 {
            let Some(now) = after.0.get(name) else {
                compare(name.clone(), table.rows, None);
                continue;
            };
            compare(name.clone(), table.rows, Some(now.rows));
            for (column, values) in &table.values {
                let now = now.values.get(column).copied();
                compare(format!("{name}.{column}"), *values, now);
            }
        }
        losses
    }
}

/// The files that are not there anymore, or that have another content.
pub fn lost_files(
    before: &BTreeMap<String, Vec<u8>>,
    after: &BTreeMap<String, Vec<u8>>,
) -> Vec<String> {
    let lost = before.iter().filter_map(|(name, content)| {
        let problem = match after.get(name) {
            None => "is gone",
            Some(now) if now != content => "has another content",
            Some(_) => return None,
        };
        Some(format!("the file {name} {problem} after the update"))
    });
    lost.collect()
}

/// Adds the things that no case leaves behind.
pub fn prepare(suite: &Suite, server: &mut Server) -> Result<()> {
    for (name, answer) in server.ask(suite, &suite.extra.before)? {
        ensure!(
            answer.status < 400,
            "{name}: the earlier version answers {}: {}",
            answer.status,
            answer.body
        );
    }
    Ok(())
}

/// The answers to the questions, by the name of the step.
pub fn answers(suite: &Suite, server: &mut Server) -> Result<BTreeMap<String, Answer>> {
    // The server takes each code of the second factor once, and the last step has used one.
    std::thread::sleep(Duration::from_secs(totp::PERIOD.unsigned_abs()));
    let answers = server.ask(suite, &suite.extra.questions)?;
    Ok(answers.into_iter().collect())
}

/// Each field of an answer before the update must have the same value after it.
pub fn changed(
    before: &BTreeMap<String, Answer>,
    after: &BTreeMap<String, Answer>,
) -> Result<Vec<String>> {
    let mut changes = Vec::new();
    for (name, old) in before {
        if old.status >= 400 {
            bail!("{name}: the earlier version answers {}", old.status);
        }
        let new = after.get(name).context("both versions get each question")?;
        if old.status != new.status {
            changes.push(format!(
                "{name}: the status was {}, and is {}",
                old.status, new.status
            ));
            continue;
        }
        if let Some((place, was, is)) = difference(&old.body, &new.body, "body") {
            changes.push(format!("{name}: {place} was {was}, and is {is}"));
        }
    }
    Ok(changes)
}

/// The first value that is missing or different. A new field is none.
fn difference(old: &Value, new: &Value, place: &str) -> Option<(String, String, String)> {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => old.iter().find_map(|(name, old)| {
            let place = format!("{place}.{name}");
            difference(old, new.get(name).unwrap_or(&Value::Null), &place)
        }),
        (Value::Array(old), Value::Array(new)) if old.len() == new.len() => {
            let pairs = old.iter().zip(new).enumerate();
            let mut pairs =
                pairs.map(|(index, (old, new))| difference(old, new, &format!("{place}[{index}]")));
            pairs.find_map(|found| found)
        }
        _ if old == new => None,
        _ => Some((place.into(), old.to_string(), new.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn tables(rows: &[(&str, &str)]) -> Tables {
        let columns = "paper\tid\npaper\ttitle\nsecret\tid\n";
        let counts: String = rows
            .iter()
            .map(|(name, n)| format!("{name}\t{n}\n"))
            .collect();
        let ask = |sql: &str| {
            let is_list = sql.contains("sqlite_schema");
            Ok(if is_list {
                columns.to_owned()
            } else {
                counts.clone()
            })
        };
        Tables::read(System::Sqlite, ask).unwrap()
    }

    #[test]
    fn less_than_before_is_a_loss() {
        let before = tables(&[("paper", "3\t3\t2"), ("secret", "1\t1")]);
        assert_eq!(before.losses(&before), Vec::<String>::new());
        // A start can add something.
        let more = tables(&[("paper", "4\t4\t3"), ("secret", "1\t1")]);
        assert_eq!(before.losses(&more), Vec::<String>::new());
        let less = tables(&[("paper", "3\t3\t1"), ("secret", "0\t0")]);
        assert_eq!(
            before.losses(&less),
            [
                "paper.title had 2 before the update, and has 1",
                "secret had 1 before the update, and has 0",
                "secret.id had 1 before the update, and has 0",
            ]
        );
        assert_eq!(less.empty(), ["secret"]);
        // The queue of a start can become empty, and its columns with it.
        let queue = |rows| {
            let table = Table {
                rows,
                values: BTreeMap::from([("mark".to_owned(), rows)]),
            };
            Tables(BTreeMap::from([(FEWER[0].0.to_owned(), table)]))
        };
        assert_eq!(queue(3).losses(&queue(0)), Vec::<String>::new());
        let mut gone = tables(&[("paper", "3\t3\t2"), ("secret", "1\t1")]);
        gone.0.remove("secret");
        gone.0.get_mut("paper").unwrap().values.remove("title");
        assert_eq!(
            before.losses(&gone),
            [
                "paper.title had 2 before the update, and is gone",
                "secret had 1 before the update, and is gone",
            ]
        );
    }

    #[test]
    fn a_file_must_stay_as_it_is() {
        let files = |list: &[(&str, &str)]| {
            let list = list.iter();
            list.map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec()))
                .collect()
        };
        let before = files(&[("a.pdf", "a"), ("b.pdf", "b"), ("c.pdf", "c")]);
        let after = files(&[("a.pdf", "a"), ("b.pdf", "B"), ("new.pdf", "n")]);
        assert_eq!(
            lost_files(&before, &after),
            [
                "the file b.pdf has another content after the update",
                "the file c.pdf is gone after the update",
            ]
        );
    }

    #[test]
    fn a_new_field_is_no_change_and_a_lost_value_is_one() {
        let answer = |body: Value| {
            let answer = Answer {
                status: 200,
                body,
                ..Answer::default()
            };
            BTreeMap::from([("x".to_owned(), answer)])
        };
        let old = answer(json!({"title": "A", "files": [{"id": 1}]}));
        let of = |body| changed(&old, &answer(body)).unwrap();
        assert!(of(json!({"title": "A", "files": [{"id": 1, "new": 2}], "more": 1})).is_empty());
        for (body, place) in [
            (
                json!({"title": "A", "files": [{"id": 2}]}),
                "body.files[0].id",
            ),
            (json!({"title": "A", "files": []}), "body.files"),
            (json!({"files": [{"id": 1}]}), "body.title"),
        ] {
            let found = of(body);
            assert!(
                found[0].starts_with(&format!("x: {place} was ")),
                "{found:?}"
            );
        }
    }
}
