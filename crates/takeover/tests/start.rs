//! What a start does for each state of the two databases. The table in
//! docs/decisions/takeover.md has all cases.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::iter::successors;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use std::{env, fs};

use common::{Installation, Log, TestDatabase, open_sqlite};
use depaper_database::{Database, DatabaseSettings, System, Takeover, installation};
use depaper_takeover::{Confirmed, check, ignore, take_over};
use sqlx::Connection;

/// The names of the migrations of v2.20.15, in their order.
const VERSION_2: &str = include_str!("data/v2.20.15-migrations.txt");

const DELETE: Confirmed = Confirmed {
    delete_depaper_data: true,
    delete_changes_since_takeover: false,
};

const ADD_DOCUMENT: &str = "
    INSERT INTO depaper_documents (id, title, title_fold, title_sort, created, added_at, modified_at,
        current_file_id, last_version_number) VALUES (1, 'New', 'new', 'new', '2026-12-22', 0, 0, 1, 0)";

async fn mark(old: &Installation) -> Takeover {
    let database = Database::connect(&old.places.database).await.unwrap();
    let mark = installation(&database).await.unwrap().unwrap().takeover;
    database.close().await;
    mark
}

on_every_old_system! {
    async fn an_old_database_is_taken_over_once(old: Installation) {
        let before = old.old_content().await;
        old.start().await.unwrap().close().await;
        assert_eq!(mark(&old).await, Takeover::Finished);
        assert!(old.old_content().await == before, "the old tables have changed");
        let content = old.content().await;

        // The next start takes nothing more.
        old.run_old("DROP TABLE documents_paperlesstask; DELETE FROM documents_note").await;
        old.start().await.unwrap().close().await;
        assert!(old.content().await == content, "the second start changed something");
    }

    async fn the_user_decides_between_two_archives(old: Installation) {
        // The mark is missing, as after a first start without the old database.
        old.start().await.unwrap().close().await;
        old.test.run_sql("UPDATE depaper_installation SET takeover = NULL; DELETE FROM depaper_documents").await;
        let texts = ["depaper old-database ignore", "take-over --delete-depaper-data"];
        old.start_fails(&texts).await;
        old.test.run_sql(ADD_DOCUMENT).await;
        let own = old.content().await;

        // With a document, a start goes on.
        old.start().await.unwrap().close().await;
        assert_eq!(mark(&old).await, Takeover::None);
        let question = take_over(&old.places, Confirmed::default()).await.unwrap_err().to_string();
        assert!(question.contains("1 document "), "{question}");
        assert_eq!(mark(&old).await, Takeover::None);

        ignore(&old.places).await.unwrap();
        assert_eq!(mark(&old).await, Takeover::Declined);
        old.start().await.unwrap().close().await;
        assert!(old.content().await == own, "a decision must not change data");

        // The user can still change the decision.
        take_over(&old.places, DELETE).await.unwrap();
        assert_eq!(mark(&old).await, Takeover::Started);
        assert!(old.content().await == own, "only the next start removes data");
        for refused in [ignore(&old.places).await, take_over(&old.places, DELETE).await] {
            assert!(refused.unwrap_err().to_string().contains("not ended"));
        }
        old.start().await.unwrap().close().await;
        assert_eq!(mark(&old).await, Takeover::Finished);
        assert_eq!(old.rows("title", "depaper_documents WHERE id = 1").await, ["Kontoauszug März 2024"]);

        // This does not hide where the data comes from.
        ignore(&old.places).await.unwrap();
        assert_eq!(mark(&old).await, Takeover::Finished);
    }

    async fn a_second_takeover_needs_a_second_confirmation(old: Installation) {
        old.start().await.unwrap().close().await;
        let first = old.content().await;
        old.test.run_sql(&ADD_DOCUMENT.replace("VALUES (1,", "VALUES (5000,")).await;
        old.test.run_sql("UPDATE depaper_documents SET title = 'Changed' WHERE id = 1").await;
        let changed = old.content().await;
        for confirmed in [Confirmed::default(), DELETE] {
            let refused = take_over(&old.places, confirmed).await.unwrap_err().to_string();
            for text in ["before", "also 1 document that came later", "--delete-changes-since-takeover"] {
                assert!(refused.contains(text), "{refused}");
            }
        }
        assert_eq!(mark(&old).await, Takeover::Finished);
        old.start().await.unwrap().close().await;
        assert!(old.content().await == changed, "a refused command must not change data");

        let confirmed = Confirmed { delete_changes_since_takeover: true, ..DELETE };
        take_over(&old.places, confirmed).await.unwrap();
        old.start().await.unwrap().close().await;
        assert!(old.content().await == first, "the second takeover must be like the first one");
    }

    async fn a_decision_needs_two_archives(old: Installation) {
        for refused in [ignore(&old.places).await, take_over(&old.places, DELETE).await] {
            assert!(refused.unwrap_err().to_string().contains("nothing to decide"));
        }
        assert_eq!(old.content().await, [""; 0]);
    }

    async fn an_interrupted_takeover_begins_again(old: Installation) {
        old.start().await.unwrap().close().await;
        let complete = old.content().await;
        let before = old.old_content().await;
        let begin_again = "UPDATE depaper_installation SET takeover = 'started'";
        old.test.run_sql(begin_again).await;
        let begin = Instant::now();
        old.start().await.unwrap().close().await;
        let mut whole = begin.elapsed();
        // Each attempt stops a little later than the one before.
        let mut stopped = 0;
        for step in 1..=15 {
            old.test.run_sql(begin_again).await;
            let begin = Instant::now();
            match tokio::time::timeout(whole * step / 16, old.start()).await {
                Ok(database) => {
                    database.unwrap().close().await;
                    // The computer has less to do now.
                    whole = begin.elapsed();
                }
                Err(_) => stopped += 1,
            }
        }
        assert!(stopped > 5, "{stopped}");
        old.start().await.unwrap().close().await;
        assert!(old.content().await == complete, "the result is another one");
        assert!(old.old_content().await == before);
        old.check_counters().await;
    }

    async fn an_interrupted_takeover_needs_the_old_database(old: Installation) {
        old.start().await.unwrap().close().await;
        old.test.run_sql("UPDATE depaper_installation SET takeover = 'started'").await;
        let content = old.content().await;
        old.run_old("ALTER TABLE documents_document RENAME TO away").await;
        old.start_fails(&["not ended", "does not find the old data"]).await;
        assert!(old.content().await == content);
        old.run_old("ALTER TABLE away RENAME TO documents_document").await;
        old.start().await.unwrap();
    }

    async fn two_containers_take_the_data_over_once(old: Installation) {
        let (first, second) = tokio::join!(old.start(), old.start());
        let (first, second) = (first.unwrap(), second.unwrap());
        assert_eq!(installation(&first).await.unwrap(), installation(&second).await.unwrap());
        assert_eq!(old.rows("id", "depaper_documents ORDER BY id").await.len(), 7);
    }

    async fn version_2_is_refused(old: Installation) {
        let rows: Vec<_> = (1..)
            .zip(VERSION_2.lines())
            .map(|(id, line)| {
                let (app, name) = line.split_once(' ').unwrap();
                format!("({id}, '{app}', '{name}', '2025-01-01 00:00:00')")
            })
            .collect();
        old.run_old(&format!(
            "DELETE FROM django_migrations; INSERT INTO django_migrations VALUES {}",
            rows.join(", ")
        )).await;
        refused(&old, &[
            "is from paperless-ngx v2.20.15 or a version shortly before it:",
            "1075_workflowaction_order",
            "v3.6.0 to v3.6.3",
            "then paperless-ngx v3.6.3 once",
            "docs/migration.md",
        ]).await;
        old.run_old("DELETE FROM django_migrations WHERE name = '1075_workflowaction_order'").await;
        refused(&old, &["before v2.20.15", "\"1074_", "Start paperless-ngx v2.20.15 once"]).await;
    }

    async fn an_earlier_version_3_is_refused(old: Installation) {
        old.run_old("DELETE FROM django_migrations WHERE app = 'documents' AND name LIKE '003%'").await;
        refused(&old, &["0029_", "between v3.0 and v3.6", "Start paperless-ngx v3.6.3 once"]).await;
        old.run_old("DELETE FROM django_migrations WHERE app = 'documents' AND name > '0026' AND name < '1'").await;
        refused(&old, &["is from paperless-ngx v3.1:", "0025_"]).await;
    }

    async fn a_later_version_is_refused(old: Installation) {
        old.run_old("INSERT INTO django_migrations VALUES (900, 'paperless_mail', '0005_new', '2027-01-01 00:00:00')").await;
        refused(&old, &["does not know", "paperless_mail.0005_new", "restore the backup"]).await;
        old.run_old("UPDATE django_migrations SET app = 'new_part', name = '0001_initial' WHERE id = 900").await;
        refused(&old, &["new_part.0001_initial"]).await;
        // A new installation of a later version has its parts in another order.
        old.run_old("UPDATE django_migrations SET id = -1 WHERE id = 900").await;
        refused(&old, &["new_part.0001_initial"]).await;
        old.run_old("UPDATE django_migrations SET app = 'documents', name = '0033_squashed', id = 900 WHERE id = -1").await;
        refused(&old, &["documents.0033_squashed"]).await;
        // Old installations have parts that later versions do not use anymore.
        for (part, id) in [("django_celery_results", -1), ("django_q", 901)] {
            old.run_old(&format!("UPDATE django_migrations SET app = '{part}', name = '0001_initial', id = {id} WHERE id IN (900, -1)")).await;
            check(&old.places).await.unwrap();
        }
        old.start().await.unwrap().close().await;
    }

    async fn an_incomplete_database_is_refused(old: Installation) {
        old.run_old("DELETE FROM django_migrations WHERE app = 'mfa'").await;
        refused(&old, &["incomplete", "mfa"]).await;
        old.run_old("DELETE FROM django_migrations").await;
        refused(&old, &["is incomplete: each change of the part documents in the table django_migrations is missing"]).await;
    }

    async fn a_missing_table_is_noticed(old: Installation) {
        old.run_old("DROP TABLE documents_workflowaction_assign_tags").await;
        refused(&old, &["incomplete", "documents_workflowaction_assign_tags"]).await;
    }

    /// Everyone may see an object without an owner. An administrator can repair
    /// these objects in the old installation, so the message names them.
    async fn a_missing_owner_is_named(old: Installation) {
        old.drop_foreign_keys().await;
        old.run_old("UPDATE documents_document SET owner_id = 999 WHERE id IN (3, 5, 8);
                     UPDATE documents_storagepath SET owner_id = 999 WHERE id = 2;
                     INSERT INTO documents_correspondent (id, name, \"match\", matching_algorithm, is_insensitive, owner_id)
                        SELECT 100 + id, 'New ' || id, '', 0, is_insensitive, 999 FROM documents_tag WHERE id <= 6;
                     INSERT INTO documents_correspondent (id, name, \"match\", matching_algorithm, is_insensitive, owner_id)
                        SELECT 100 + id, 'New ' || id, '', 0, is_insensitive, 999 FROM documents_correspondent WHERE id > 100;"
        ).await;
        refused(&old, &[
            "documents with the IDs 3, 5; ",
            "correspondents with the IDs 101, 102, 103, 104, 105, 106, 201, 202, 203, 204 and 2 more",
            "storage paths with the ID 2.",
            "PATCH",
            "field \"owner\". Then start",
        ]).await;

        // The web interface of v3.6.3 cannot show its trash then.
        old.run_old("UPDATE documents_document SET owner_id = 999 WHERE id = 6").await;
        refused(&old, &[
            "documents with the IDs 3, 5, 6; ",
            "The documents with the ID 6 are in the trash",
            "POST request to /api/trash/",
            "{\"action\": \"restore\", \"documents\": [6]}",
        ]).await;
    }

    async fn an_old_database_without_its_files_is_refused(old: Installation) {
        let originals = old.original("");
        let elsewhere = originals.with_file_name("elsewhere");
        fs::rename(&originals, &elsewhere).unwrap();
        fs::create_dir_all(originals.join("2025")).unwrap();
        // The file of another installation.
        fs::write(originals.join("2025/other.pdf"), "a").unwrap();
        refused(&old, &[
            "none of their 10 originals",
            &old.places.media_directory.display().to_string(),
            "PAPERLESS_MEDIA_ROOT",
            "backup",
            "To begin an empty archive",
        ]).await;

        fs::remove_dir_all(&originals).unwrap();
        fs::rename(&elsewhere, &originals).unwrap();
        for name in ["1999/A text.txt", "2024/Kontoauszug März 2024_v2.pdf"] {
            fs::remove_file(old.original(name)).unwrap();
        }
        let log = Log::start();
        old.start().await.unwrap();
        let lines = log.lines("originals are missing");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("2 of 10 "), "{lines:?}");
        assert!(lines[0].contains("versions with the IDs 3, 8. "), "{lines:?}");
    }

    async fn files_next_to_an_old_database_without_documents_are_reported(old: Installation) {
        old.drop_foreign_keys().await;
        old.run_old("DELETE FROM documents_document").await;
        let log = Log::start();
        old.start().await.unwrap();
        let lines = log.lines("has no documents, but");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains(&old.places.media_directory.display().to_string()), "{lines:?}");
    }

    /// A document without a name in the database has its number as its name.
    async fn an_original_with_its_number_as_the_name_is_found(old: Installation) {
        old.run_old("UPDATE documents_document SET filename = NULL WHERE id = 3").await;
        fs::rename(old.original("1999/A text.txt"), old.original("0000003.txt")).unwrap();
        let log = Log::start();
        old.start().await.unwrap();
        assert_eq!(log.lines("originals are missing"), [""; 0]);
    }

    /// paperless-ngx v3.6.3 answers 500 to every request about them, so nobody
    /// can give them another owner.
    async fn objects_that_nobody_can_repair_go_to_the_superuser(old: Installation) {
        old.drop_foreign_keys().await;
        let tables = [
            ("documents_sharelink", "depaper_share_links"),
            ("documents_sharelinkbundle", "depaper_share_link_bundles"),
            ("paperless_mail_mailaccount", "depaper_mail_accounts"),
            ("paperless_mail_mailrule", "depaper_mail_rules"),
            ("paperless_mail_processedmail", "depaper_processed_mails"),
            ("documents_paperlesstask", "depaper_tasks"),
        ];
        for (table, _) in tables {
            old.run_old(&format!("UPDATE {table} SET owner_id = 999 WHERE id = 1")).await;
        }
        // Nobody can sign in as one of the two internal accounts.
        old.run_old("UPDATE auth_user SET is_superuser = NOT is_superuser WHERE is_superuser;
                     UPDATE auth_user SET is_superuser = is_active, username = 'AnonymousUser' WHERE id = 1;
                     UPDATE auth_user SET is_superuser = is_active, username = 'consumer', password = '!x' WHERE id = 3").await;
        refused(&old, &["6 share links, mail settings and records", "superuser"]).await;

        // User 5 is not active.
        let yes = "(SELECT is_active FROM auth_user WHERE id = 2)";
        old.run_old(&format!("UPDATE auth_user SET is_superuser = {yes} WHERE id IN (5, 6)")).await;
        // The superuser has a rule with the same name.
        old.run_old("UPDATE paperless_mail_mailrule SET owner_id = 6, \
                     name = (SELECT name FROM paperless_mail_mailrule WHERE id = 1) WHERE id = 2").await;
        // And one with the name that the takeover would give.
        old.run_old("UPDATE paperless_mail_mailrule SET owner_id = 6, \
                     name = (SELECT name || ' (1)' FROM paperless_mail_mailrule WHERE id = 1) WHERE id = 3").await;
        let log = Log::start();
        old.start().await.unwrap();
        for (_, table) in tables {
            assert_eq!(old.rows("owner_id", &format!("{table} WHERE id = 1")).await, ["6"], "{table}");
        }
        let rules = old.rows("name", "depaper_mail_rules WHERE id IN (1, 2) ORDER BY id").await;
        assert_eq!(rules[0], format!("{} (1-2)", rules[1]));
        let text = "(6): objects whose owner does not exist";
        assert_eq!(log.lines(text).len(), 1);
    }

    /// The history in the tables of an update from version 2 ends with the
    /// short forms of old migrations.
    async fn an_updated_database_is_accepted(old: Installation) {
        let last = "SELECT max(id) + 1 FROM django_migrations";
        old.run_old(&format!("UPDATE django_migrations SET id = ({last}) \
            WHERE app = 'documents' AND name = '0001_squashed'")).await;
        old.start().await.unwrap();
    }
}

/// The start fails with these texts, and nothing has changed.
async fn refused(old: &Installation, texts: &[&str]) {
    let before = old.old_content().await;
    // On a server there is no such file.
    let file = old.places.data_directory.join("db.sqlite3");
    let bytes = fs::read(&file).ok();
    old.start_fails(texts).await;
    assert!(fs::read(&file).ok() == bytes, "the old file has changed");
    assert!(old.old_content().await == before);
    assert_eq!(old.content().await, [""; 0]);
    let file = old.places.data_directory.join("depaper.sqlite3");
    assert!(
        !file.exists(),
        "a refused start must not begin an own database"
    );
}

on_every_system! {
    async fn a_new_installation_begins_empty(test: TestDatabase) {
        let new = Installation::with(test);
        for _ in 0..2 {
            new.start().await.unwrap().close().await;
            assert_eq!(mark(&new).await, Takeover::None);
        }
        let content = new.content().await;
        assert_eq!(content, [""; 0]);
    }

    /// Probably a volume is missing.
    async fn documents_without_a_database_stop_the_start(test: TestDatabase) {
        let new = Installation::with(test);
        let originals = new.places.media_directory.join("documents/originals");
        fs::create_dir_all(originals.join("2024/empty")).unwrap();
        fs::write(originals.join("2024/0000001.pdf"), "a").unwrap();
        let media = new.places.media_directory.display().to_string();
        let mut texts = vec![media.as_str()];
        let data = new.places.data_directory.display().to_string();
        if new.places.database.system() == System::Sqlite {
            texts.push(&data);
        }
        new.start_fails(&texts).await;
        assert_eq!(new.content().await, [""; 0]);
        fs::remove_file(originals.join("2024/0000001.pdf")).unwrap();
        // Neither of these is a document.
        fs::write(originals.join(".depaper-tmp-0123456789abcdef0123456789abcdef"), "a").unwrap();
        let lost = originals.join("lost+found");
        fs::create_dir(&lost).unwrap();
        fs::set_permissions(&lost, fs::Permissions::from_mode(0o000)).unwrap();
        let started = new.start().await;
        fs::set_permissions(&lost, fs::Permissions::from_mode(0o700)).unwrap();
        started.unwrap().close().await;
    }

    /// The media folder came after the first start, and the old database did
    /// not.
    async fn documents_next_to_an_empty_archive_stop_the_start(test: TestDatabase) {
        let new = Installation::with(test);
        new.start().await.unwrap().close().await;
        let original = new.places.media_directory.join("documents/originals/0000001.pdf");
        fs::write(&original, "a").unwrap();
        let media = new.places.media_directory.display().to_string();
        for _ in 0..2 {
            new.start_fails(&[&media, "never had a document", "old-database ignore", "docker compose run"]).await;
        }
        assert_eq!(mark(&new).await, Takeover::None);

        // An archive that had a document uses this folder already.
        new.test.run_sql("UPDATE depaper_installation SET last_document_id = 1").await;
        new.start().await.unwrap().close().await;
        new.test.run_sql("UPDATE depaper_installation SET last_document_id = 0").await;

        ignore(&new.places).await.unwrap();
        new.start().await.unwrap();
        assert_eq!(fs::read(original).unwrap(), b"a");
    }

    /// A start that wrote something would find its own empty archive later.
    async fn a_missing_media_folder_stops_the_first_start(test: TestDatabase) {
        let new = Installation::with(test);
        fs::remove_dir_all(&new.places.media_directory).unwrap();
        new.start_fails(&["media folder", &new.places.media_directory.display().to_string()]).await;
        assert_eq!(new.content().await, [""; 0]);
        let entries = fs::read_dir(&new.places.data_directory).unwrap();
        let names: Vec<_> = entries.map(|entry| entry.unwrap().file_name()).collect();
        assert!(names.is_empty(), "{names:?}");
        assert!(!new.places.media_directory.exists());
    }
}

#[tokio::test]
async fn a_damaged_old_file_is_named() {
    let old = Installation::old(System::Sqlite).await;
    fs::write(old.old_file(), "a".repeat(5000)).unwrap();
    let error = check(&old.places).await.unwrap_err();
    let reason = std::error::Error::source(&error).unwrap();
    let error = format!("{error}: {reason}");
    for part in ["db.sqlite3", "restore it from a backup", "not a database"] {
        assert!(error.contains(part), "{error}");
    }
}

/// The other program of the next test. A lock of the own process would not
/// count.
#[tokio::test]
async fn other_program() {
    let Some(file) = env::var_os("DEPAPER_TEST_OPEN") else {
        return;
    };
    let file = Path::new(&file);
    if env::var_os("DEPAPER_TEST_FLOCK").is_some() {
        let file = fs::File::create(file).unwrap();
        file.try_lock().unwrap();
        println!("ready");
        tokio::time::sleep(Duration::from_secs(60)).await;
        return;
    }
    let mut connection = open_sqlite(file).await;
    let query = sqlx::query("SELECT count(*) FROM sqlite_master");
    query.execute(&mut connection).await.unwrap();
    println!("ready");
    tokio::time::sleep(Duration::from_secs(60)).await;
}

/// The scheduler of the reference has this file open all the time. The database
/// is only open while a request or a task needs it.
const SCHEDULE: &str = "celerybeat-schedule.db";

#[tokio::test]
async fn a_program_with_the_old_file_stops_the_start() {
    a_running_program_stops_the_start(System::Sqlite, "db.sqlite3", Lock::OfSqlite).await;
}

#[tokio::test]
async fn an_idle_old_container_with_sqlite_stops_the_start() {
    a_running_program_stops_the_start(System::Sqlite, SCHEDULE, Lock::OfSqlite).await;
}

#[tokio::test]
async fn an_idle_old_container_from_version_2_stops_the_start() {
    a_running_program_stops_the_start(System::Sqlite, SCHEDULE, Lock::Flock).await;
}

#[tokio::test]
#[ignore = "needs database servers, run `cargo xtask check --databases`"]
async fn an_idle_old_container_with_postgresql_stops_the_start() {
    a_running_program_stops_the_start(System::Postgres, SCHEDULE, Lock::OfSqlite).await;
    a_running_program_stops_the_start(System::Postgres, SCHEDULE, Lock::Flock).await;
}

/// The schedule of a new v3.6.3 is an SQLite file. After an update from version
/// 2 it is a file of GDBM, which has the other kind of lock.
#[derive(Clone, Copy)]
enum Lock {
    OfSqlite,
    Flock,
}

/// Another program that has the file open.
fn open_in_another_program(file: &Path, lock: Lock) -> Child {
    let mut other = Command::new(env::current_exe().unwrap());
    if matches!(lock, Lock::Flock) {
        other.env("DEPAPER_TEST_FLOCK", "1");
    }
    let mut other = other
        .args(["--exact", "other_program", "--nocapture"])
        .env("DEPAPER_TEST_OPEN", file)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let output = BufReader::new(other.stdout.take().unwrap());
    let mut lines = output.lines().map(Result::unwrap);
    assert!(lines.any(|line| line.contains("ready")));
    other
}

async fn a_running_program_stops_the_start(system: System, file: &str, lock: Lock) {
    let old = Installation::old(system).await;
    let path = old.places.data_directory.join(file);
    let mut other = open_in_another_program(&path, lock);
    old.start_fails(&["another program", file]).await;
    // A start waits a short time for the end of the old container.
    let (started, ()) = tokio::join!(old.start(), async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        other.kill().unwrap();
        other.wait().unwrap();
    });
    started.unwrap().close().await;

    // Somebody started the old container again after the takeover. Depaper does
    // not need the old database anymore, so a backup may read it.
    let mut other = open_in_another_program(&path, lock);
    if file == SCHEDULE {
        let content = old.content().await;
        old.start_fails(&["another program", file, "paperless-ngx"])
            .await;
        let error = check(&old.places).await.unwrap_err().to_string();
        assert!(error.contains(file), "{error}");
        assert!(old.content().await == content);
    } else {
        old.start().await.unwrap().close().await;
    }
    other.kill().unwrap();
    other.wait().unwrap();
}

/// The reference was killed, so its last changes are only in the write-ahead
/// log.
#[tokio::test]
async fn a_log_that_is_not_merged_is_read() {
    let old = Installation::old(System::Sqlite).await;
    let file = old.old_file();
    let mut connection = open_sqlite(&file).await;
    let change = "UPDATE documents_document SET title = 'Last change' WHERE id = 3";
    sqlx::query(change).execute(&mut connection).await.unwrap();
    // A copy of the files is what a killed program leaves.
    let copy = tempfile::tempdir().unwrap();
    for name in ["db.sqlite3", "db.sqlite3-wal"] {
        fs::copy(file.with_file_name(name), copy.path().join(name)).unwrap();
    }
    connection.close().await.unwrap();
    for name in ["db.sqlite3", "db.sqlite3-wal"] {
        fs::copy(copy.path().join(name), file.with_file_name(name)).unwrap();
    }
    let before = fs::read(&file).unwrap();
    old.start().await.unwrap().close().await;
    let title = old.rows("title", "depaper_documents WHERE id = 3").await;
    assert_eq!(title, ["Last change"]);
    assert!(
        fs::read(&file).unwrap() == before,
        "the old file has changed"
    );
    assert!(fs::exists(file.with_file_name("db.sqlite3-wal")).unwrap());
}

/// Another process begins the takeover after the first one lost its lock. `rows`
/// has the numbers from 1 to 60,000, and `end_lock` a query that ends the connection
/// of the lock.
async fn a_lost_lock_stops_the_takeover(system: System, rows: &str, end_lock: &str) {
    let old = Installation::old(system).await;
    // Enough rows, so that the takeover has many portions.
    old.run_old(&format!(
        "INSERT INTO documents_note (note, created, document_id, format)
         SELECT 'note ' || number, now(), 1, 'plain' FROM {rows}"
    ))
    .await;
    old.start().await.unwrap().close().await;
    old.test
        .run_sql("UPDATE depaper_installation SET takeover = 'started'")
        .await;
    let attempt = async || old.rows("takeover_attempt", "depaper_installation").await;
    let last = attempt().await;
    let end_lock = async {
        while attempt().await == last {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        old.test.run_sql(end_lock).await;
    };
    let (started, ()) = tokio::join!(old.start(), end_lock);
    let error = started.err().unwrap().to_string();
    assert!(error.contains("lock") && error.contains("lost"), "{error}");
    assert_eq!(mark(&old).await, Takeover::Started);
    old.start().await.unwrap();
    assert_eq!(old.rows("count(*)", "depaper_notes").await, ["60003"]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_lost_lock_stops_the_takeover_on_postgresql() {
    // Only the connection of the lock is there without a transaction.
    let end_lock = "SELECT pg_terminate_backend(pid) FROM pg_locks \
                    WHERE locktype = 'advisory' AND granted AND database = \
                    (SELECT oid FROM pg_database WHERE datname = current_database())";
    let rows = "generate_series(1, 60000) AS number";
    a_lost_lock_stops_the_takeover(System::Postgres, rows, end_lock).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_lost_lock_stops_the_takeover_on_mariadb() {
    let end_lock = "KILL CONNECTION IS_USED_LOCK(\
                    CONCAT('depaper_', LEFT(SHA2(DATABASE(), 256), 40)))";
    let rows = "(SELECT seq AS number FROM seq_1_to_60000) AS numbers";
    a_lost_lock_stops_the_takeover(System::MariaDb, rows, end_lock).await;
}

/// Put the destination on the 4 MiB disk from `tools/test-disks.sh mount`.
/// Leave the source on its own disk so migrations and their journal can fit
/// after we reclaim the space from an earlier attempt.
async fn on_the_small_disk() -> (tempfile::TempDir, Installation) {
    let disk = env::temp_dir().join("depaper-test-disks/small");
    assert!(disk.exists(), "run tools/test-disks.sh mount");
    let directory = tempfile::tempdir_in(disk).unwrap();
    let mut old = Installation::empty(System::Sqlite).await;
    old.places.database = DatabaseSettings::sqlite(directory.path().join("depaper.sqlite3"));
    old.add_old_database().await;
    (directory, old)
}

/// Uses the space of the disk until only so many bytes are free.
fn fill(directory: &Path, left: u64) {
    let filler = directory.join("filler");
    if left > 0 {
        let _ = fs::remove_file(&filler);
        let free = depaper_storage::free_space(directory).unwrap();
        let used = free.saturating_sub(left);
        return fs::write(filler, vec![0; used as usize]).unwrap();
    }
    // The takeover writes at the same time, so take what is there.
    let mut filler = fs::File::options().append(true).open(filler).unwrap();
    while filler.write_all(&[0; 4096]).is_ok() {}
}

/// The tests of the disk use one disk, so they are one test.
#[tokio::test]
#[ignore = "needs a small disk, run `cargo xtask check --databases`"]
async fn a_full_disk_never_harms_the_old_data() {
    let (directory, old) = on_the_small_disk().await;
    let size = fs::metadata(old.old_file()).unwrap().len();
    let before = fs::read(old.old_file()).unwrap();

    fill(directory.path(), 200_000);
    refused(&old, &["free space", "MB"]).await;
    assert!(!directory.path().join("depaper.sqlite3").exists());
    assert!(fs::read(old.old_file()).unwrap() == before);

    // The old container was killed, so new rows are only in the second file.
    let log = old.places.data_directory.join("db.sqlite3-wal");
    fs::write(&log, vec![0; 100_000]).unwrap();
    fill(directory.path(), size + 50_000);
    old.start_fails(&["free space"]).await;
    fs::remove_file(log).unwrap();

    // The free space alone must be too little for the check. Together with
    // the space reclaimed from an earlier attempt it must fit all migrations
    // and their journal. Check both cases with the same free space.
    let room = size;
    let reclaim = 2 << 20;
    fill(directory.path(), room);
    let free = depaper_storage::free_space(directory.path()).unwrap();
    old.start_fails(&["free space"]).await;
    fs::remove_file(directory.path().join("filler")).unwrap();
    let log = directory.path().join("depaper.sqlite3-wal");
    fs::write(&log, vec![0; reclaim]).unwrap();
    fill(directory.path(), room);
    assert_eq!(depaper_storage::free_space(directory.path()).unwrap(), free);
    old.start().await.unwrap().close().await;
    assert!(fs::read(old.old_file()).unwrap() == before);

    // Another program fills the disk at different moments after the check.
    let mut failed = 0;
    for step in 0..12 {
        for suffix in ["", "-wal", "-shm"] {
            let _ = fs::remove_file(directory.path().join(format!("depaper.sqlite3{suffix}")));
        }
        fill(directory.path(), room + reclaim as u64);
        let folder = directory.path().to_owned();
        let other_program = std::thread::spawn(move || {
            let begun = Instant::now();
            while !folder.join("depaper.sqlite3").exists() {
                assert!(begun.elapsed() < Duration::from_secs(60));
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(Duration::from_millis(step * 20));
            fill(&folder, 0);
        });
        let started = old.start().await;
        other_program.join().unwrap();
        match started {
            Ok(database) => database.close().await,
            Err(error) => {
                let texts: Vec<_> = successors(Some(&error as &dyn std::error::Error), |error| {
                    error.source()
                })
                .map(ToString::to_string)
                .collect();
                let text = texts.concat();
                // The second one appears when the disk has no space for the file
                // with the locks.
                let reasons = ["disk is full", "disk I/O error"];
                assert!(reasons.iter().any(|reason| text.contains(reason)), "{text}");
                failed += 1;
            }
        }
        assert!(fs::read(old.old_file()).unwrap() == before);
    }
    assert!(failed > 0);
    fs::remove_file(directory.path().join("filler")).unwrap();
    old.start().await.unwrap().close().await;
    assert_eq!(old.rows("id", "depaper_documents").await.len(), 7);
}
