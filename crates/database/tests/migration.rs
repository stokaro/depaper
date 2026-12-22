//! Every start of a server leads to one complete schema.

mod common;

use std::path::Path;
use std::time::Duration;
use std::{fs, io};

use common::{TestDatabase, layout, ptah, ptah_program, run_ptah};
use depaper_database::{
    DatabaseSettings, Error, Outcome, Ptah, ServerSettings, SetupLock, System, installation,
    prepare,
};
use sqlx::{AssertSqlSafe, Connection, MySqlConnection, PgConnection};

/// Copies the migrations of the model, and adds one with the given statements.
fn model_with_one_more(target: &Path, system: System, sql: &str) {
    for entry in fs::read_dir(layout("tests/model", system)).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
    }
    fs::write(target.join("0000000002_more.up.sql"), sql).unwrap();
    fs::write(
        target.join("0000000002_more.down.sql"),
        "DROP TABLE model_more;",
    )
    .unwrap();
    let output = run_ptah(
        None,
        &["migrations", "hash", "--dir", target.to_str().unwrap()],
    );
    assert!(output.status.success(), "{output:?}");
}

on_every_system! {
    async fn a_second_start_keeps_the_installation(test: TestDatabase) {
        let database = prepare(&test.settings, &ptah().await, "1.0.0").await.unwrap();
        let first = installation(&database).await.unwrap().unwrap();
        database.close().await;
        let database = prepare(&test.settings, &ptah().await, "2.0.0").await.unwrap();
        assert_eq!(installation(&database).await.unwrap(), Some(first.clone()));
        assert_eq!(first.created_by_version, "1.0.0");
    }

    async fn servers_that_start_together_prepare_one_schema(test: TestDatabase) {
        let starts: Vec<_> = (0..4)
            .map(|_| {
                let settings = test.settings.clone();
                tokio::spawn(async move {
                    let database = prepare(&settings, &ptah().await, "1.0.0").await?;
                    installation(&database).await
                })
            })
            .collect();
        let mut found = Vec::new();
        for start in starts {
            found.push(start.await.unwrap().unwrap().unwrap());
        }
        assert!(found.iter().all(|installation| *installation == found[0]), "{found:?}");
    }

    async fn the_setup_lock_has_one_holder(test: TestDatabase) {
        let held = SetupLock::acquire(&test.settings).await.unwrap();
        let wait = Duration::from_millis(700);
        assert!(tokio::time::timeout(wait, SetupLock::acquire(&test.settings)).await.is_err());
        drop(held);
        let limit = Duration::from_secs(20);
        tokio::time::timeout(limit, SetupLock::acquire(&test.settings)).await.unwrap().unwrap();
    }

    async fn a_schema_of_a_later_version_is_refused(test: TestDatabase) {
        let system = test.settings.system();
        let database = test.with_model().await;
        let later = tempfile::tempdir().unwrap();
        model_with_one_more(later.path(), system, "CREATE TABLE model_more (id BIGINT PRIMARY KEY);");
        let outcome = ptah().await.migrate(&test.settings, later.path()).await.unwrap();
        assert_eq!(outcome, Outcome::Applied);
        let error =
            ptah().await.migrate(&test.settings, &layout("tests/model", system)).await.unwrap_err();
        assert!(matches!(&error, Error::Migration { reason, .. } if reason.contains('2')), "{error}");
        database.ping().await.unwrap();
    }

    /// Without this, `cargo xtask migration` was forgotten after a change of
    /// the schema file, or a migration was changed by hand.
    async fn the_migrations_lead_to_the_schema_file(test: TestDatabase) {
        let system = test.settings.system();
        for directory in ["layout", "tests/model"] {
            let test = TestDatabase::create(system).await;
            ptah().await.migrate(&test.settings, &layout(directory, system)).await.unwrap();
            let mut schema = layout(directory, system).with_file_name("schema.yaml");
            // Ptah 0.44.0 ignores a type that the YAML file sets for one
            // system. In rendered SQL the type is right, but for PostgreSQL 14
            // Ptah cannot compare foreign keys from SQL. The schema files
            // contain PostgreSQL types, so the YAML file is right there.
            if system != System::Postgres {
                let dialect = if system == System::Sqlite { "sqlite" } else { "mariadb" };
                let yaml = schema.to_str().unwrap();
                let arguments = ["schema", "render", "--dialect", dialect, "--schema-file", yaml];
                let rendered = run_ptah(None, &arguments);
                assert!(rendered.status.success(), "{rendered:?}");
                schema = test.directory.path().join("rendered.sql");
                fs::write(&schema, rendered.stdout).unwrap();
            }
            let arguments = [
                "schema",
                "drift",
                "--exclude",
                "depaper_schema_migrations*",
                "--schema-file",
                schema.to_str().unwrap(),
            ];
            let drift = run_ptah(Some(&test.settings), &arguments);
            assert!(drift.status.success(), "{directory}: {}", String::from_utf8_lossy(&drift.stdout));
        }
    }
}

#[test]
fn migrations_do_not_name_a_postgresql_schema() {
    for entry in fs::read_dir(layout("layout", System::Postgres)).unwrap() {
        let file = entry.unwrap().path();
        assert!(
            !fs::read_to_string(&file).unwrap().contains("\"public\"."),
            "{}",
            file.display()
        );
    }
}

/// After a crash MariaDB does not tell whether the last statement took effect,
/// so Depaper starts the migration again from its first statement.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn every_mariadb_migration_can_run_twice() {
    for directory in ["layout", "tests/model"] {
        let test = TestDatabase::create(System::MariaDb).await;
        let directory = layout(directory, System::MariaDb);
        let directory = directory.to_str().unwrap();
        let mut previous = "0".to_owned();
        let mut versions: Vec<_> = fs::read_dir(directory)
            .unwrap()
            .filter_map(|entry| {
                entry
                    .unwrap()
                    .file_name()
                    .into_string()
                    .unwrap()
                    .strip_suffix(".up.sql")
                    .map(str::to_owned)
            })
            .map(|name| name.split('_').next().unwrap().parse::<u64>().unwrap())
            .collect();
        versions.sort_unstable();
        for version in versions {
            let version = version.to_string();
            let place = [
                "--migrations-dir",
                directory,
                "--migrations-table",
                "depaper_schema_migrations",
            ];
            let up = [&["migrations", "up", "--to-version", &version], &place[..]].concat();
            let back = [&["migrations", "set", "--version", &previous], &place[..]].concat();
            for arguments in [&up, &back, &up] {
                let output = run_ptah(Some(&test.settings), arguments);
                assert!(
                    output.status.success(),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            previous = version;
        }
    }
}

const CHANGE: &str = "CREATE TABLE model_before (id BIGINT PRIMARY KEY);
ALTER TABLE model_tags ADD COLUMN color VARCHAR(16);
CREATE TABLE model_more (id BIGINT PRIMARY KEY);";

const REPEATABLE_CHANGE: &str = "CREATE TABLE IF NOT EXISTS model_before (id BIGINT PRIMARY KEY);
ALTER TABLE model_tags ADD COLUMN IF NOT EXISTS color VARCHAR(16);
CREATE TABLE IF NOT EXISTS model_more (id BIGINT PRIMARY KEY);";

/// Starts the migration while another connection holds `model_tags`, and kills
/// Ptah in the middle of its second statement.
async fn kill_in_the_second_statement(
    settings: &DatabaseSettings,
    directory: &Path,
    waits: impl AsyncFnMut() -> bool,
) {
    let mut waits = waits;
    let ptah = ptah().await;
    tokio::select! {
        outcome = ptah.migrate(settings, directory) => panic!("the migration was not blocked: {outcome:?}"),
        () = async { while !waits().await { tokio::time::sleep(Duration::from_millis(50)).await } } => {}
    }
}

fn url(scheme: &str, user: &str, server: &ServerSettings) -> String {
    format!(
        "{scheme}://{user}:depaper@{}:{}/{}",
        server.host, server.port, server.name
    )
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_killed_postgres_migration_is_finished_by_the_next_start() {
    let test = TestDatabase::create(System::Postgres).await;
    let DatabaseSettings::Postgres(server) = &test.settings else {
        unreachable!()
    };
    test.with_model().await.close().await;
    let changed = tempfile::tempdir().unwrap();
    model_with_one_more(changed.path(), System::Postgres, CHANGE);
    let mut blocker = PgConnection::connect(&url("postgres", "postgres", server))
        .await
        .unwrap();
    sqlx::raw_sql("BEGIN; LOCK TABLE model_tags")
        .execute(&mut blocker)
        .await
        .unwrap();
    // The view keeps its first content inside a transaction.
    let mut observer = PgConnection::connect(&url("postgres", "postgres", server))
        .await
        .unwrap();
    let waits = async || {
        let sql = "SELECT COUNT(*) FROM pg_stat_activity WHERE wait_event_type = 'Lock' AND datname = current_database()";
        sqlx::query_scalar::<_, i64>(sql)
            .fetch_one(&mut observer)
            .await
            .unwrap()
            > 0
    };
    kill_in_the_second_statement(&test.settings, changed.path(), waits).await;
    sqlx::raw_sql("ROLLBACK")
        .execute(&mut blocker)
        .await
        .unwrap();

    let outcome = ptah()
        .await
        .migrate(&test.settings, changed.path())
        .await
        .unwrap();
    assert_eq!(outcome, Outcome::Applied);
    sqlx::raw_sql(
        "SELECT model_before.id, color, model_more.id FROM model_before, model_tags, model_more",
    )
    .execute(&mut blocker)
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_killed_mariadb_migration_is_finished_by_the_next_start() {
    let test = TestDatabase::create(System::MariaDb).await;
    let DatabaseSettings::MariaDb(server) = &test.settings else {
        unreachable!()
    };
    test.with_model().await.close().await;
    let changed = tempfile::tempdir().unwrap();
    model_with_one_more(changed.path(), System::MariaDb, REPEATABLE_CHANGE);
    let mut blocker = MySqlConnection::connect(&url("mysql", "root", server))
        .await
        .unwrap();
    sqlx::raw_sql("LOCK TABLES model_tags WRITE")
        .execute(&mut blocker)
        .await
        .unwrap();
    let mut observer = MySqlConnection::connect(&url("mysql", "root", server))
        .await
        .unwrap();
    let waits = async || {
        let sql = "SELECT COUNT(*) FROM information_schema.processlist \
                   WHERE db = DATABASE() AND state LIKE 'Waiting for table metadata lock%' AND info LIKE 'ALTER%'";
        sqlx::query_scalar::<_, i64>(sql)
            .fetch_one(&mut observer)
            .await
            .unwrap()
            > 0
    };
    kill_in_the_second_statement(&test.settings, changed.path(), waits).await;
    sqlx::raw_sql("UNLOCK TABLES")
        .execute(&mut blocker)
        .await
        .unwrap();

    let outcome = ptah()
        .await
        .migrate(&test.settings, changed.path())
        .await
        .unwrap();
    assert_eq!(outcome, Outcome::Applied);
    sqlx::raw_sql(AssertSqlSafe(
        "SELECT model_before.id, color, model_more.id FROM model_before, model_tags, model_more",
    ))
    .execute(&mut blocker)
    .await
    .unwrap();
}

#[tokio::test]
async fn a_migration_that_fails_is_reported_with_its_reason_and_can_be_repeated() {
    let test = TestDatabase::create(System::Sqlite).await;
    test.with_model().await.close().await;
    let changed = tempfile::tempdir().unwrap();
    model_with_one_more(
        changed.path(),
        System::Sqlite,
        "CREATE TABLE model_more (id BIGINT);\nCREATE TABLE model_tags (id BIGINT);",
    );
    let error = ptah()
        .await
        .migrate(&test.settings, changed.path())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("model_tags"), "{error}");
    model_with_one_more(
        changed.path(),
        System::Sqlite,
        "CREATE TABLE model_more (id BIGINT);",
    );
    let outcome = ptah()
        .await
        .migrate(&test.settings, changed.path())
        .await
        .unwrap();
    assert_eq!(outcome, Outcome::Applied);
}

#[tokio::test]
async fn a_file_name_with_special_characters_is_the_one_that_ptah_changes() {
    let test = TestDatabase::create(System::Sqlite).await;
    let directory = test.directory.path().join("my docs?#%41&=ä");
    fs::create_dir(&directory).unwrap();
    let settings = DatabaseSettings::Sqlite {
        file: directory.join("a?b.sqlite3"),
    };
    prepare(&settings, &ptah().await, "1.0.0").await.unwrap();
    assert_eq!(fs::read_dir(test.directory.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[tokio::test]
async fn another_version_of_ptah_is_refused() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir()?;
    let program = directory.path().join("ptah");
    fs::write(&program, "#!/bin/sh\necho 'Version: 0.25.0'\n")?;
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755))?;
    let error = Ptah::find(Some(program)).await.unwrap_err();
    assert!(
        matches!(&error, Error::PtahVersion { found, .. } if found == "0.25.0"),
        "{error}"
    );
    let error = Ptah::find(Some(directory.path().join("missing")))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("DEPAPER_PTAH"), "{error}");
    assert!(ptah_program().exists());
    Ok(())
}
