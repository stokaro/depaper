//! Every start of a server leads to one complete schema.

mod common;

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;
use std::{fs, io};

use common::{TestDatabase, layout, prepare, ptah, ptah_program, run_ptah};
use depaper_database::sea_query::{Alias, Order, Query};
use depaper_database::{
    Database, DatabaseSettings, Encryption, Error, Outcome, Ptah, ServerSettings, SetupLock,
    System, installation,
};
use sqlx::{AssertSqlSafe, Connection, MySqlConnection, PgConnection};
use tokio::io::copy_bidirectional;
use tokio::net::{TcpStream, UnixListener};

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
        &[
            "migrations",
            "hash",
            "--migrations-dir",
            target.to_str().unwrap(),
        ],
    );
    assert!(output.status.success(), "{output:?}");
}

async fn upgrade_schedules(test: &TestDatabase, direct: bool) {
    let directory = layout("layout", test.settings.system());
    let steps = tempfile::tempdir().unwrap();
    for entry in fs::read_dir(&directory).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name
            .to_str()
            .unwrap()
            .split('_')
            .next()
            .unwrap()
            .parse::<u64>()
            .is_ok_and(|version| version <= 20)
        {
            fs::copy(entry.path(), steps.path().join(name)).unwrap();
        }
    }
    let output = run_ptah(
        None,
        &[
            "migrations",
            "hash",
            "--migrations-dir",
            steps.path().to_str().unwrap(),
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let ptah = ptah().await;
    ptah.migrate(&test.settings, steps.path()).await.unwrap();
    test.run_sql("
        INSERT INTO depaper_installation (id, uuid, created_at, created_by_version) VALUES (1, 'sample', 0, 'old');
        INSERT INTO depaper_workflows (id, name, position, is_enabled) VALUES
            (1, 'On import', 1, TRUE), (2, 'Reminder', 2, TRUE), (3, 'With history', 3, TRUE);
        INSERT INTO depaper_workflow_triggers (id, workflow_id, position, kind, sources, match_text,
            match_algorithm, match_ignores_case, schedule_offset_days, schedule_is_recurring, schedule_interval_days, schedule_date_field) VALUES
            (1, 1, 0, 2, '', '', 0, TRUE, 0, FALSE, 1, 'created'),
            (2, 2, 0, 4, '', '', 0, TRUE, 0, FALSE, 1, 'created'),
            (3, 3, 0, 4, '', '', 0, TRUE, 0, FALSE, 1, 'created');
        INSERT INTO depaper_workflow_runs (id, workflow_id, trigger_kind, run_at) VALUES (1, 3, 4, 1);
    ").await;
    if direct {
        test.run_sql("UPDATE depaper_installation SET takeover = 'finished'")
            .await;
    }
    ptah.migrate(&test.settings, &directory).await.unwrap();
    let database = Database::connect(&test.settings).await.unwrap();
    let query = Query::select()
        .columns(["is_enabled", "schedule_needs_review"].map(Alias::new))
        .from(Alias::new("depaper_workflows"))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    let mut connection = database.connection().await.unwrap();
    let flags: Vec<(bool, bool)> = connection.fetch_all(&query).await.unwrap();
    assert_eq!(flags, [(true, false), (direct, !direct), (true, false)]);
}

on_every_system! {
    async fn review_previously_restored_schedules_on_upgrade(test: TestDatabase) {
        upgrade_schedules(&test, false).await;
    }

    async fn an_upgrade_keeps_the_schedule_after_a_direct_takeover(test: TestDatabase) {
        upgrade_schedules(&test, true).await;
    }

    async fn an_upgrade_leaves_old_snapshots_unverified_until_startup(test: TestDatabase) {
        let directory = layout("layout", test.settings.system());
        // Use the application's role for both migrations and reads. The
        // command helper for maintenance tests logs in as the database admin.
        let ptah = ptah().await;
        let steps = tempfile::tempdir().unwrap();
        let migrate_to = async |last: u64| {
            let entries = fs::read_dir(&directory).unwrap();
            for entry in entries {
                let entry = entry.unwrap();
                let name = entry.file_name();
                let number = name.to_str().unwrap().split('_').next().unwrap();
                if number.parse::<u64>().is_ok_and(|version| version <= last) {
                    fs::copy(entry.path(), steps.path().join(name)).unwrap();
                }
            }
            let output = run_ptah(None, &[
                "migrations", "hash", "--migrations-dir", steps.path().to_str().unwrap(),
            ]);
            assert!(output.status.success(), "{output:?}");
            ptah.migrate(&test.settings, steps.path()).await.unwrap();
        };
        migrate_to(19).await;
        test.run_sql("
            INSERT INTO depaper_documents (id, title, title_fold, title_sort, created, added_at,
                modified_at, current_file_id, last_version_number, deleted_at) VALUES
                (1, 'a', 'a', 'a', '2020-01-01', 0, 0, 1, 0, 1),
                (2, 'b', 'b', 'b', '2020-01-01', 0, 0, 2, 0, NULL),
                (3, 'c', 'c', 'c', '2020-01-01', 0, 0, 3, 1, NULL);
            INSERT INTO depaper_document_files (id, document_id, version_number, added_at,
                mime_type, checksum, deleted_at) VALUES
                (1, 1, 0, 0, 'a', 'a', NULL), (2, 2, 0, 0, 'a', 'b', NULL),
                (3, 3, 0, 0, 'a', 'c', NULL), (4, 3, 1, 0, 'a', 'd', 1);
            INSERT INTO depaper_share_link_bundles (id, slug, file_version, created_at, status) VALUES
                (1, 'a', 'archive', 1, 'ready'), (2, 'b', 'archive', 1, 'ready'),
                (3, 'c', 'archive', 1, 'ready');
            INSERT INTO depaper_share_link_bundle_documents (bundle_id, document_id, position) VALUES
                (1, 1, 0), (1, 2, 1), (2, 2, 0), (3, 3, 0);
        ").await;
        migrate_to(20).await;
        let database = Database::connect(&test.settings).await.unwrap();
        let states = Query::select().columns(["status", "packing", "file_checksum"].map(Alias::new))
            .from(Alias::new("depaper_share_link_bundles"))
            .order_by(Alias::new("id"), Order::Asc).take();
        let mut connection = database.connection().await.unwrap();
        let result: Vec<(String, i64, Option<String>)> = connection.fetch_all(&states).await.unwrap();
        assert_eq!(result, vec![("ready".into(), 0, None); 3]);

        // A large snapshot can have more than 64 KiB of version IDs.
        let files = format!("{:?}", (1..=12_000).collect::<Vec<_>>());
        let table = Alias::new("depaper_share_link_bundles");
        let update = Query::update().table(table.clone())
            .value(Alias::new("packed_files"), files.clone()).take();
        connection.execute(&update).await.unwrap();
        let query = Query::select().column(Alias::new("packed_files")).from(table).take();
        let read: Vec<(String,)> = connection.fetch_all(&query).await.unwrap();
        assert_eq!(read, vec![(files,); 3]);
    }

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

    async fn a_setup_lock_stays_when_the_server_ends_idle_connections(test: TestDatabase) {
        let name = match &test.settings {
            DatabaseSettings::Sqlite { .. } => String::new(),
            DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server) => server.name.clone(),
        };
        match test.settings.system() {
            System::Sqlite => {}
            System::Postgres => {
                test.run_sql(&format!("ALTER ROLE {name} SET idle_session_timeout = '1s'")).await;
            }
            // MariaDB has no limit for one user. Only the user of this test
            // gets the short one.
            System::MariaDb => {
                let limit = format!("IF(CURRENT_USER() LIKE ''{name}@%'', 1, @@wait_timeout)");
                test.run_sql(&format!("SET GLOBAL init_connect = 'SET SESSION wait_timeout = {limit}'")).await;
            }
        }
        let mut held = SetupLock::acquire(&test.settings).await.unwrap();
        tokio::time::sleep(Duration::from_secs(3)).await;
        held.check().await.unwrap();
        let wait = Duration::from_millis(700);
        assert!(tokio::time::timeout(wait, SetupLock::acquire(&test.settings)).await.is_err());
        if test.settings.system() == System::MariaDb {
            test.run_sql("SET GLOBAL init_connect = ''").await;
        }
    }

    async fn the_holder_of_a_lost_setup_lock_notices_it(test: TestDatabase) {
        let mut held = SetupLock::acquire(&test.settings).await.unwrap();
        held.check().await.unwrap();
        match &test.settings {
            DatabaseSettings::Sqlite { file, .. } => {
                fs::remove_file(file.with_extension("setup-lock")).unwrap();
            }
            DatabaseSettings::Postgres(server) => {
                let user = &server.user;
                let sql = format!("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE usename = '{user}'");
                test.run_sql(&sql).await;
            }
            DatabaseSettings::MariaDb(server) => test.run_sql(&format!("KILL USER {}", server.user)).await,
        }
        let error = held.check().await.unwrap_err();
        assert!(matches!(error, Error::SetupLockLost { .. }), "{error:?}");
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

    async fn a_migration_that_fails_names_the_reason_and_can_be_corrected(test: TestDatabase) {
        let system = test.settings.system();
        // Ptah handles a failed change of the schema and one of the data in
        // different ways on MariaDB.
        for fails in ["CREATE TABLE model_tags (id BIGINT);", "INSERT INTO model_tags (name) VALUES (NULL);"] {
            let test = TestDatabase::create(system).await;
            test.with_model().await.close().await;
            let changed = tempfile::tempdir().unwrap();
            let first = "CREATE TABLE IF NOT EXISTS model_more (id BIGINT);\n";
            model_with_one_more(changed.path(), system, &format!("{first}{fails}"));
            for _start in 0..2 {
                let error = ptah().await.migrate(&test.settings, changed.path()).await.unwrap_err();
                assert!(error.to_string().contains("model_tags"), "{error}");
            }
            // On MariaDB the first statement took effect and has to stay.
            let first = if system == System::MariaDb { first } else { "CREATE TABLE model_more (name TEXT);\n" };
            let corrected = format!("{first}CREATE TABLE model_other (id BIGINT);");
            model_with_one_more(changed.path(), system, &corrected);
            let outcome = ptah().await.migrate(&test.settings, changed.path()).await.unwrap();
            assert_eq!(outcome, Outcome::Applied, "{fails}");
        }
    }

    async fn a_migration_may_remove_columns_and_tables(test: TestDatabase) {
        let system = test.settings.system();
        test.with_model().await.close().await;
        let changed = tempfile::tempdir().unwrap();
        let mut sql = "ALTER TABLE model_documents DROP COLUMN mime_type; DROP TABLE model_field_values;".to_owned();
        if system == System::Postgres {
            sql += "ALTER TABLE model_documents ALTER COLUMN title DROP NOT NULL;";
        }
        model_with_one_more(changed.path(), system, &sql);
        let outcome = ptah().await.migrate(&test.settings, changed.path()).await.unwrap();
        assert_eq!(outcome, Outcome::Applied);
        // The removed column had to have a value.
        test.run_sql("INSERT INTO model_documents (title, created, added_at) VALUES ('a', '2020-01-01', 1)").await;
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
fn the_document_about_the_tables_is_complete() {
    let read = |path: &str| fs::read_to_string(path).unwrap();
    let schema = read("layout/schema.yaml");
    let tables: BTreeSet<_> = schema
        .lines()
        .filter_map(|line| line.strip_prefix("  depaper_")?.strip_suffix(':'))
        .collect();
    let document = read("../../docs/database-tables.md");
    let described: BTreeSet<_> = document
        .lines()
        .filter_map(|line| line.strip_prefix("| `depaper_")?.split_once("` | "))
        .filter(|(_, rest)| rest.contains(" | #"))
        .map(|(table, _)| table)
        .collect();
    assert!(tables.len() > 40);
    assert_eq!(tables, described);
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

/// Applies each migration two times and returns the tables whose content was
/// different after the second time. The tables have rows, because a statement
/// that moves data does nothing in an empty table.
async fn tables_that_a_second_run_changes(directory: &Path) -> BTreeSet<String> {
    let test = TestDatabase::create(System::MariaDb).await;
    let DatabaseSettings::MariaDb(server) = &test.settings else {
        unreachable!()
    };
    let mut connection = MySqlConnection::connect(&url("mysql", "root", server))
        .await
        .unwrap();
    let mut versions: Vec<u64> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".up.sql"))
        .map(|name| name.split('_').next().unwrap().parse().unwrap())
        .collect();
    versions.sort_unstable();
    let mut changed = BTreeSet::new();
    let mut previous = "0".to_owned();
    for version in versions {
        let version = version.to_string();
        let run = |command: &[&str]| {
            let place = [
                "--migrations-dir",
                directory.to_str().unwrap(),
                "--migrations-table",
                "depaper_schema_migrations",
            ];
            let arguments = [&["migrations"], command, &place].concat();
            let output = run_ptah(Some(&test.settings), &arguments);
            let error = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{error}");
        };
        let up = ["up", "--allow-destructive", "--to-version", &version];
        fill_empty_tables(&mut connection).await;
        run(&up);
        let first = checksums(&mut connection).await;
        run(&["set", "--version", &previous]);
        run(&up);
        let second = checksums(&mut connection).await;
        changed.extend(
            first
                .symmetric_difference(&second)
                .map(|(table, _)| table.clone()),
        );
        previous = version;
    }
    changed
}

/// Writes two rows with invented values into each table without a row.
async fn fill_empty_tables(connection: &mut MySqlConnection) {
    // The values do not have to fit together.
    sqlx::raw_sql("SET SESSION foreign_key_checks = 0, check_constraint_checks = 0")
        .execute(&mut *connection)
        .await
        .unwrap();
    for table in tables(connection).await {
        let sql = "SELECT column_name, data_type FROM information_schema.columns \
                   WHERE table_schema = DATABASE() AND table_name = ? AND is_generated = 'NEVER'";
        let columns: Vec<(String, String)> = sqlx::query_as(sql)
            .bind(&table)
            .fetch_all(&mut *connection)
            .await
            .unwrap();
        let names: Vec<_> = columns
            .iter()
            .map(|(name, _)| format!("`{name}`"))
            .collect();
        let row = |number: u8| {
            let values = columns.iter().map(|(_, kind)| match kind.as_str() {
                "tinyint" | "int" | "bigint" | "double" => number.to_string(),
                "varchar" | "text" | "longtext" => format!("'{number}'"),
                "date" => format!("'2020-01-0{number}'"),
                other => panic!("add a value for the type {other} of the table {table}"),
            });
            values.collect::<Vec<_>>().join(", ")
        };
        let count: i64 =
            sqlx::query_scalar(AssertSqlSafe(format!("SELECT COUNT(*) FROM `{table}`")))
                .fetch_one(&mut *connection)
                .await
                .unwrap();
        if count == 0 {
            let names = names.join(", ");
            let sql = format!(
                "INSERT INTO `{table}` ({names}) VALUES ({}), ({})",
                row(1),
                row(2)
            );
            sqlx::raw_sql(AssertSqlSafe(sql))
                .execute(&mut *connection)
                .await
                .unwrap();
        }
    }
}

/// A number for the content of each table.
async fn checksums(connection: &mut MySqlConnection) -> BTreeSet<(String, Option<i64>)> {
    let mut found = BTreeSet::new();
    for table in tables(connection).await {
        let sql = format!("CHECKSUM TABLE `{table}` EXTENDED");
        let (_, checksum): (String, Option<i64>) = sqlx::query_as(AssertSqlSafe(sql))
            .fetch_one(&mut *connection)
            .await
            .unwrap();
        found.insert((table, checksum));
    }
    found
}

/// All tables except the ones of Ptah.
async fn tables(connection: &mut MySqlConnection) -> Vec<String> {
    let sql = "SELECT table_name FROM information_schema.tables \
               WHERE table_schema = DATABASE() AND table_name NOT LIKE 'depaper_schema_migrations%'";
    sqlx::query_scalar(sql).fetch_all(connection).await.unwrap()
}

/// After a crash MariaDB does not tell whether the last statement took effect,
/// so Depaper starts the migration again from its first statement.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn every_mariadb_migration_can_run_twice() {
    for directory in ["layout", "tests/model"] {
        let directory = layout(directory, System::MariaDb);
        let changed = tables_that_a_second_run_changes(&directory).await;
        assert!(changed.is_empty(), "{changed:?}");
    }
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_move_of_data_that_must_not_run_twice_on_mariadb_is_found() {
    let directory = tempfile::tempdir().unwrap();
    let sql = "UPDATE model_tags SET name = CONCAT(name, 'x');";
    model_with_one_more(directory.path(), System::MariaDb, sql);
    let changed = tables_that_a_second_run_changes(directory.path()).await;
    assert_eq!(changed, BTreeSet::from(["model_tags".to_owned()]));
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
async fn a_file_name_with_special_characters_is_the_one_that_ptah_changes() {
    let test = TestDatabase::create(System::Sqlite).await;
    let directory = test.directory.path().join("my docs?#%41&=ä");
    fs::create_dir(&directory).unwrap();
    let settings = DatabaseSettings::sqlite(directory.join("a?b.sqlite3"));
    prepare(&settings, &ptah().await, "1.0.0").await.unwrap();
    assert_eq!(fs::read_dir(test.directory.path()).unwrap().count(), 1);
}

/// Another program, such as a backup, can write to the file at the start.
#[tokio::test]
async fn ptah_waits_for_another_writer_of_a_sqlite_file() {
    let test = TestDatabase::create(System::Sqlite).await;
    let DatabaseSettings::Sqlite { file, .. } = &test.settings else {
        unreachable!()
    };
    let database = Database::connect(&test.settings).await.unwrap();
    database.close().await;
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(file);
    let mut writer = sqlx::SqliteConnection::connect_with(&options)
        .await
        .unwrap();
    let begin = sqlx::raw_sql("BEGIN IMMEDIATE");
    begin.execute(&mut writer).await.unwrap();

    let ptah = ptah().await;
    let model = layout("tests/model", System::Sqlite);
    let impatient = DatabaseSettings::Sqlite {
        file: file.clone(),
        timeout: Duration::from_millis(100),
    };
    assert!(ptah.migrate(&impatient, &model).await.is_err());
    let (outcome, ()) = tokio::join!(ptah.migrate(&test.settings, &model), async {
        tokio::time::sleep(Duration::from_secs(4)).await;
        writer.close().await.unwrap();
    });
    assert_eq!(outcome.unwrap(), Outcome::Applied);
}

/// The setting for the host can be the directory of a socket.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn postgresql_can_be_behind_a_socket() {
    let test = TestDatabase::create(System::Postgres).await;
    let DatabaseSettings::Postgres(server) = &test.settings else {
        unreachable!()
    };
    let directory = tempfile::tempdir().unwrap();
    let listener = UnixListener::bind(directory.path().join(".s.PGSQL.5432")).unwrap();
    let address = format!("{}:{}", server.host, server.port);
    tokio::spawn(async move {
        loop {
            let (mut client, _) = listener.accept().await.unwrap();
            let mut server = TcpStream::connect(&address).await.unwrap();
            tokio::spawn(async move { copy_bidirectional(&mut client, &mut server).await });
        }
    });
    let settings = test.with_server(|server| {
        server.host = directory.path().to_str().unwrap().into();
        server.port = 5432;
        // A socket has no encryption and needs none.
        server.encryption = Encryption::Verified(None);
    });
    let database = prepare(&settings, &ptah().await, "1.0.0").await.unwrap();
    assert!(installation(&database).await.unwrap().is_some());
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
