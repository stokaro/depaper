//! A start that ends in the middle of the migrations. MariaDB keeps each statement alone,
//! so the next start can find every state between two statements.

mod common;

use std::collections::BTreeSet;
use std::fs;

use common::{Installation, layout, run_ptah};
use depaper_database::{DatabaseSettings, System};
use depaper_takeover::{Confirmed, Error, check, ignore, report, take_over};

/// A statement of a migration, in the order in which a start runs them.
struct Statement {
    version: u64,
    sql: String,
    /// The table that it changes, if an earlier migration has made it. Only such a table can
    /// have rows, or columns that a start reads before the migrations.
    old_table: Option<String>,
}

/// The first name in the statement that follows one of these words.
fn name_after<'a>(sql: &'a str, words: &[&str]) -> Option<&'a str> {
    let place = words
        .iter()
        .find_map(|word| Some(sql.find(word)? + word.len()))?;
    sql[place..].split('`').nth(1)
}

/// All statements of all migrations for MariaDB, also of those that come later.
fn statements() -> Vec<Statement> {
    let files = fs::read_dir(layout("../database/layout", System::MariaDb)).unwrap();
    let files = files.map(|file| file.unwrap().path());
    let mut files: Vec<_> = files
        .filter(|file| file.to_str().unwrap().ends_with(".up.sql"))
        .collect();
    files.sort();
    let (mut known, mut statements) = (BTreeSet::new(), Vec::new());
    for file in files {
        let name = file.file_name().unwrap().to_str().unwrap();
        let version = name.split('_').next().unwrap().parse().unwrap();
        let mut new = Vec::new();
        for sql in fs::read_to_string(&file).unwrap().split(";\n") {
            let sql = sql.trim();
            if sql.is_empty() {
                continue;
            }
            // A text with a semicolon at the end of a line would be cut in two.
            let start = sql.split(' ').next().unwrap();
            assert!(
                ["ALTER", "CREATE", "DROP", "INSERT", "UPDATE"].contains(&start),
                "{sql}"
            );
            if sql.starts_with("CREATE TABLE") {
                new.push(name_after(sql, &["CREATE TABLE"]).unwrap().to_owned());
            }
            let table = name_after(sql, &["ALTER TABLE", "DROP TABLE", " ON ", "UPDATE"]);
            statements.push(Statement {
                version,
                sql: sql.to_owned(),
                old_table: table
                    .map(str::to_owned)
                    .filter(|table| known.contains(table)),
            });
        }
        known.extend(new);
    }
    assert!(statements.len() > 200);
    statements
}

async fn old() -> Installation {
    Installation::old(System::MariaDb).await
}

/// What the three commands about old data answer.
async fn commands(old: &Installation) -> [Result<(), Error>; 3] {
    let places = &old.places;
    [
        report(places).await.map(drop),
        ignore(places).await,
        take_over(places, Confirmed::default()).await,
    ]
}

/// Before the migrations, a start and the three commands read what is there.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn every_statement_of_a_first_start_can_be_the_last_one_on_mariadb() {
    let old = old().await;
    let before = old.old_content().await;
    for Statement { version, sql, .. } in statements() {
        old.test.run_sql(&sql).await;
        let place = format!("migration {version}: {sql}");
        let checked = check(&old.places).await;
        checked.unwrap_or_else(|error| panic!("{error} after {place}"));
        let answers = commands(&old).await;
        assert!(
            matches!(
                answers,
                [
                    Err(Error::NoTakeover),
                    Err(Error::NothingToDecide),
                    Err(Error::NothingToDecide)
                ]
            ),
            "{answers:?} after {place}"
        );
    }
    assert!(old.old_content().await == before);
}

/// The table with the mark is the only one that a start reads before the migrations. The
/// others are empty until they have ended.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_first_start_goes_on_after_each_change_of_its_mark_on_mariadb() {
    let statements = statements();
    let mut count = 0;
    for (n, last) in statements.iter().enumerate() {
        if last.old_table.as_deref() != Some("depaper_installation") {
            continue;
        }
        let old = old().await;
        for statement in &statements[..=n] {
            old.test.run_sql(&statement.sql).await;
        }
        let started = old.start().await;
        started.unwrap_or_else(|error| panic!("{error} after {}", last.sql));
        let mark = old.rows("takeover", "depaper_installation").await;
        assert_eq!(mark, ["finished"]);
        let documents = old.rows("id", "depaper_documents").await;
        assert!(documents.len() > 5, "{documents:?} after {}", last.sql);
        count += 1;
    }
    assert!(count >= 8, "{count}");
}

/// An update to a new version changes tables with data.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn an_update_can_end_after_each_change_of_a_table_on_mariadb() {
    let old = old().await;
    old.start().await.unwrap().close().await;
    let state = async || {
        let mark = "takeover, takeover_attempt, last_document_id, takeover_last_document_id";
        let mut rows = old.rows(mark, "depaper_installation").await;
        rows.extend(old.rows("id, title", "depaper_documents ORDER BY id").await);
        rows
    };
    let before = state().await;
    assert!(before[0].starts_with("finished|"), "{before:?}");
    let statements = statements();
    let mut count = 0;
    for (n, last) in statements.iter().enumerate() {
        // Before the second migration, no version had documents.
        if last.version < 3 || last.old_table.is_none() {
            continue;
        }
        let earlier = (last.version - 1).to_string();
        let directory = layout("../database/layout", System::MariaDb);
        let output = run_ptah(
            Some(&old.places.database),
            &[
                "migrations",
                "down",
                "--confirm",
                "--target",
                &earlier,
                "--migrations-dir",
                directory.to_str().unwrap(),
                "--migrations-table",
                "depaper_schema_migrations",
            ],
        );
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        for statement in &statements[..=n] {
            if statement.version == last.version {
                old.test.run_sql(&statement.sql).await;
            }
        }
        let place = &last.sql;
        check(&old.places)
            .await
            .unwrap_or_else(|error| panic!("{error} after {place}"));
        let answers = commands(&old).await;
        assert!(
            matches!(
                answers,
                [
                    Err(Error::NotReady { .. }),
                    Err(Error::NotReady { .. }),
                    Err(Error::NotReady { .. })
                ]
            ),
            "{answers:?} after {place}"
        );
        assert_eq!(state().await, before, "{place}");
        let database = old.start().await;
        database
            .unwrap_or_else(|error| panic!("{error} after {place}"))
            .close()
            .await;
        assert_eq!(state().await, before, "{place}");
        report(&old.places).await.unwrap();
        count += 1;
    }
    assert!(count > 10, "{count}");
}

on_every_old_system! {
    /// Nobody knows how this happens, so the message has to say what to do.
    async fn unreadable_tables_have_a_way_out(old: Installation) {
        let system = old.places.database.system();
        if let DatabaseSettings::Sqlite { file, .. } = &old.places.database {
            fs::File::create(file).unwrap();
        }
        let sql = "CREATE TABLE depaper_installation (takeover VARCHAR(16), last_document_id \
                   VARCHAR(9), takeover_last_document_id VARCHAR(9)); \
                   INSERT INTO depaper_installation VALUES ('started', 'x', 'x')";
        match system {
            System::Sqlite => old.test.run_sql(sql).await,
            // On a server, both programs have one user and one database.
            System::Postgres | System::MariaDb => old.run_old(sql).await,
        }
        let what = match system {
            System::Sqlite => "remove this file",
            System::Postgres | System::MariaDb => "begin with \"depaper_\"",
        };
        old.start_fails(&["cannot read its own tables", "no users and no documents", what, "is not compatible"]).await;
        old.test.run_sql("DROP TABLE depaper_installation").await;
        old.start().await.unwrap().close().await;

        let change = match system {
            System::Sqlite => "UPDATE depaper_installation SET last_document_id = 'x'",
            System::Postgres => {
                "ALTER TABLE depaper_installation ALTER COLUMN last_document_id TYPE VARCHAR(9)"
            }
            System::MariaDb => {
                "ALTER TABLE depaper_installation MODIFY last_document_id VARCHAR(9)"
            }
        };
        old.test.run_sql(change).await;
        old.start_fails(&["cannot read its own tables", "Restore the backup"]).await;
    }
}

/// A dump that somebody has restored as another user, for example. Depaper cannot see such
/// a table, and only the migration finds it.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_table_of_another_user_has_a_way_out_on_postgres() {
    let old = Installation::old(System::Postgres).await;
    let before = old.old_content().await;
    for (sql, advice) in [
        (
            "CREATE TABLE depaper_installation (id BIGINT)",
            "no users and no documents",
        ),
        // Nobody knows what is in it.
        (
            "CREATE TABLE depaper_users (id BIGINT)",
            "Restore the backup",
        ),
    ] {
        old.test.run_sql(sql).await;
        old.start_fails(&["could not prepare its own tables", advice, "already exists"])
            .await;
    }
    assert!(old.old_content().await == before);
    let sql = "DROP TABLE depaper_installation; DROP TABLE depaper_users";
    old.test.run_sql(sql).await;
    old.start().await.unwrap();
}
