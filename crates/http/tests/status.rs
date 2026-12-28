//! `GET /api/status/`: how the server is, for administrators and for programs that watch it
//! (#81).

mod common;

use common::{Answer, Server, TestDatabase, User};
use depaper_core::TaskKind;
use depaper_database::System;
use serde_json::{Value, json};
use tempfile::TempDir;

const PATH: &str = "/api/status/";

/// What an administrator could be harmed by, if everybody who watches the system read it.
const SECRET: &str = "Dr. Winter 4711";

/// A server whose folders are all there. Usually, these tests have no folders.
async fn server(database: TestDatabase) -> (Server, TempDir) {
    server_with(database, false).await
}

async fn server_with(database: TestDatabase, fetches_mails: bool) -> (Server, TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let variables = ["DATA_DIR", "MEDIA_ROOT", "SCRATCH_DIR", "CONSUMPTION_DIR"].map(|name| {
        let path = folder.path().join(name);
        std::fs::create_dir(&path).unwrap();
        let name = format!("PAPERLESS_{name}");
        (name, path.to_str().unwrap().to_owned())
    });
    let mut variables = variables
        .each_ref()
        .map(|(name, path)| (&**name, &**path))
        .to_vec();
    let system = database.settings.system();
    if system != System::Sqlite {
        let engine = if system == System::Postgres {
            "postgresql"
        } else {
            "mariadb"
        };
        variables.extend([
            ("PAPERLESS_DBENGINE", engine),
            ("PAPERLESS_DBHOST", "private-db.example.org"),
            ("PAPERLESS_DBNAME", "archive"),
            ("PAPERLESS_DBUSER", "private-reader"),
        ]);
    }
    let server = Server::with_settings(database, &variables, |settings| {
        settings.installation.fetches_mails = fetches_mails;
        settings.jobs = vec![TaskKind::TrainClassifier, TaskKind::SanityCheck];
    });
    (server.await, folder)
}

async fn status(user: &User<'_>) -> Value {
    user.get(PATH).await.ok().clone()
}

/// A task that ended so many minutes ago, or one that waits since then.
async fn task(server: &Server, id: i64, kind: &str, status: &str, minutes: i64) {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_micros();
    let time = i64::try_from(now).unwrap() - minutes * 60_000_000;
    let end = match status {
        "success" | "failure" => time.to_string(),
        _ => "NULL".into(),
    };
    let result = json!({ "error_message": SECRET, "message": SECRET });
    let sql = format!(
        "INSERT INTO depaper_tasks (id, task_id, kind, trigger_source, status, created_at, \
         started_at, finished_at, input, result, attempt, is_acknowledged) VALUES ({id}, \
         'task-{id}', '{kind}', 'scheduled', '{status}', {time}, {end}, {end}, \
         '{{\"filename\": \"{SECRET}\"}}', '{result}', 1, FALSE)"
    );
    server.test.sql(&sql).await;
}

/// Each state other than a good one says why, and a good one says nothing.
fn check_reasons(status: &Value) {
    let tasks = &status["tasks"];
    let parts = [
        "redis",
        "celery",
        "index",
        "classifier",
        "sanity_check",
        "llmindex",
    ];
    let of_tasks = parts.map(|part| {
        let state = &tasks[format!("{part}_status")];
        (part, state.clone(), tasks[format!("{part}_error")].clone())
    });
    let own = &status["depaper"];
    let folders = own["folders"].as_array().unwrap().iter();
    let programs = own["programs"].as_array().unwrap().iter();
    let others =
        folders
            .chain(programs)
            .chain([&own["mail"], &own["imports"], &status["database"]]);
    let others = others.map(|part| ("", part["status"].clone(), part["error"].clone()));
    for (part, state, error) in of_tasks.into_iter().chain(others) {
        let needs_reason = match state.as_str() {
            Some("OK") => false,
            Some("WARNING" | "ERROR" | "DISABLED") => true,
            other => panic!("{part} has the state {other:?}"),
        };
        assert_eq!(error.is_string(), needs_reason, "{part} {state} {error}");
    }
}

on_every_system! {
    async fn a_new_server_says_what_has_never_run(database: TestDatabase) {
        let system = database.settings.system();
        let (server, folder) = server(database).await;
        let admin = server.superuser("admin").await;
        let status = status(&admin).await;
        check_reasons(&status);
        assert_eq!(status["pngx_version"], "3.6.3");
        assert_eq!(status["depaper_version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(status["install_type"], "bare-metal");
        let os = status["server_os"].as_str().unwrap();
        let machine = rustix::system::uname();
        assert!(os.ends_with(machine.machine().to_string_lossy().as_ref()), "{os}");
        assert!(os.contains(machine.release().to_string_lossy().as_ref()), "{os}");
        assert_eq!(status["database"]["status"], "OK");
        let (engine, name) = match system {
            System::Sqlite => ("sqlite", "depaper.sqlite3"),
            System::Postgres => ("postgresql", "archive"),
            System::MariaDb => ("mysql", "archive"),
        };
        assert_eq!(status["database"]["type"], engine);
        assert_eq!(status["database"]["url"], name);
        assert!(!status.to_string().contains("private-"));
        let expected = json!({
            "latest_migration": depaper_core::latest_migration(system),
            "unapplied_migrations": [],
        });
        assert_eq!(status["database"]["migration_status"], expected);

        let tasks = &status["tasks"];
        for part in ["classifier", "sanity_check"] {
            assert_eq!(tasks[format!("{part}_status")], "WARNING", "{part}");
        }
        assert_eq!(tasks["classifier_last_trained"], Value::Null);
        assert_eq!(tasks["sanity_check_last_run"], Value::Null);
        assert_eq!(tasks["llmindex_status"], "DISABLED");
        // Depaper needs no broker, also if an old setting names one.
        assert_eq!((&tasks["redis_status"], &tasks["redis_url"]), (&json!("OK"), &json!("")));
        let summary = json!({
            "days": 30, "total_count": 0, "pending_count": 0, "success_count": 0,
            "failure_count": 0,
        });
        assert_eq!(tasks["summary"], summary);

        let mail = &status["depaper"]["mail"];
        assert_eq!(mail["status"], "DISABLED");
        assert_eq!(mail["last_run"], Value::Null);
        let imports = json!({ "status": "OK", "error": null, "waiting": 0, "waiting_since": null });
        assert_eq!(status["depaper"]["imports"], imports);
        let names = ["data", "media", "scratch", "consumption"];
        let folders = status["depaper"]["folders"].as_array().unwrap();
        for (folder, name) in folders.iter().zip(names) {
            assert_eq!(folder["name"], name);
            assert!(folder["total"].as_u64() >= folder["available"].as_u64(), "{folder}");
        }
        assert_eq!(status["storage"]["total"], folders[1]["total"]);
        // The place of the folders is no business of a watcher.
        let place = folder.path().to_str().unwrap();
        assert!(!status.to_string().contains(place), "{status}");
    }

    async fn job_status_uses_the_last_finish_even_when_jobs_overlap(database: TestDatabase) {
        let (server, _folder) = server(database).await;
        let admin = server.superuser("admin").await;
        task(&server, 1, "sanity_check", "success", 60).await;
        task(&server, 2, "sanity_check", "failure", 30).await;
        task(&server, 3, "sanity_check", "failure", 10).await;
        server.test.sql("UPDATE depaper_tasks SET finished_at = finished_at + 3300000000 WHERE id = 1").await;
        server.test.sql("UPDATE depaper_tasks SET finished_at = NULL WHERE id = 3").await;
        let status = status(&admin).await;
        assert_eq!(status["tasks"]["sanity_check_status"], "OK");
        assert!(status["tasks"]["sanity_check_last_run"].is_string());
    }

    async fn the_last_tasks_decide_and_their_records_stay_closed(database: TestDatabase) {
        let (server, _folder) = server(database).await;
        let admin = server.superuser("admin").await;
        task(&server, 1, "train_classifier", "success", 100).await;
        task(&server, 2, "train_classifier", "failure", 50).await;
        task(&server, 3, "sanity_check", "failure", 200).await;
        task(&server, 4, "sanity_check", "success", 20).await;
        task(&server, 5, "consume_file", "pending", 90).await;
        task(&server, 6, "consume_file", "pending", 1).await;
        // Older than the time of the summary.
        task(&server, 7, "consume_file", "success", 60 * 24 * 40).await;
        task(&server, 8, "consume_file", "revoked", 5).await;

        let status = status(&admin).await;
        check_reasons(&status);
        let tasks = &status["tasks"];
        assert_eq!(tasks["classifier_status"], "ERROR");
        let error = tasks["classifier_error"].as_str().unwrap();
        assert!(error.contains("Task task-2 "), "{error}");
        assert!(tasks["classifier_last_trained"].is_string(), "the last one with success");
        assert_eq!(tasks["sanity_check_status"], "OK");
        assert!(tasks["sanity_check_last_run"].is_string());
        let summary = json!({
            "days": 30, "total_count": 7, "pending_count": 2, "success_count": 2,
            "failure_count": 2,
        });
        assert_eq!(tasks["summary"], summary);
        let imports = &status["depaper"]["imports"];
        assert_eq!((&imports["waiting"], &imports["status"]), (&json!(2), &json!("WARNING")));
        assert!(imports["waiting_since"].is_string());
        assert!(!status.to_string().contains("Winter"), "{status}");
    }
}

on_every_system! {
    async fn only_the_schedule_decides_about_the_mails(database: TestDatabase) {
        let (server, _folder) = server_with(database, true).await;
        let admin = server.superuser("admin").await;
        // Nobody has an account with a rule yet.
        let status_before = status(&admin).await;
        assert_eq!(status_before["depaper"]["mail"]["status"], "DISABLED");
        let account = json!({
            "name": SECRET, "imap_server": "mail.example.org", "imap_port": 993,
            "username": "a", "password": "x",
        });
        let account = admin.create("/api/mail_accounts/", account).await["id"].clone();
        let rule = json!({ "name": SECRET, "account": account, "folder": "INBOX" });
        admin.create("/api/mail_rules/", rule).await;
        for (id, trigger, result) in [
            (1, "scheduled", json!({ "account_count": 3, "failed_accounts": 1 })),
            // Somebody tries a new account by hand.
            (2, "manual", json!({ "account_count": 1, "failed_accounts": 1 })),
            // It has found another one at work.
            (3, "scheduled", json!({ "message": "This one did nothing." })),
        ] {
            let sql = format!(
                "INSERT INTO depaper_tasks (id, task_id, kind, trigger_source, status, \
                 created_at, finished_at, input, result, attempt, is_acknowledged) VALUES \
                 ({id}, 'mail-{id}', 'mail_fetch', '{trigger}', 'success', {id}, {id}, '{{}}', \
                 '{result}', 1, FALSE)"
            );
            server.test.sql(&sql).await;
        }
        // One look counts for so long.
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        let status = status(&admin).await;
        check_reasons(&status);
        let mail = &status["depaper"]["mail"];
        assert_eq!(mail["status"], "WARNING");
        let error = mail["error"].as_str().unwrap();
        assert!(error.starts_with("1 of 3 mail accounts"), "{error}");
        assert!(error.contains("task mail-1.") && !status.to_string().contains("Winter"), "{status}");
    }
}

async fn on_sqlite() -> (Server, TempDir) {
    server(TestDatabase::create(depaper_database::System::Sqlite).await).await
}

#[tokio::test]
async fn only_who_may_watch_the_system_reads_it() {
    let (server, _folder) = on_sqlite().await;
    let admin = server.superuser("admin").await;
    let watcher = server.user("watcher", &["view_system_monitoring"]).await;
    let staff = server.user("staff", &[]).await;
    let sql = format!(
        "UPDATE depaper_users SET is_staff = TRUE WHERE id = {}",
        staff.id
    );
    server.test.sql(&sql).await;
    let of_admin = status(&admin).await;
    for user in [&watcher, &staff] {
        // One look serves all of them, so nothing in it depends on the reader.
        assert_eq!(status(user).await, of_admin);
    }
    let reader = server
        .user("reader", &["view_document", "view_paperlesstask"])
        .await;
    reader.get(PATH).await.refused(403);
    let nobody: Answer = server.get(PATH).send().await;
    nobody.refused(401);
    // The reader decides only about the language.
    let german = watcher.request("GET", PATH).header("accept-language", "de");
    let german = german.send().await;
    let error = &german.ok()["tasks"]["classifier_error"];
    assert_eq!(error, "Depaper hat noch nicht aus den Dokumenten gelernt.");
}

#[tokio::test]
async fn a_folder_that_is_gone_breaks_only_its_own_part() {
    let (server, folder) = on_sqlite().await;
    let admin = server.superuser("admin").await;
    for name in ["MEDIA_ROOT", "CONSUMPTION_DIR"] {
        std::fs::remove_dir(folder.path().join(name)).unwrap();
    }
    let status = status(&admin).await;
    check_reasons(&status);
    let own = &status["depaper"];
    let states = own["folders"].as_array().unwrap().iter();
    let states: Vec<_> = states.map(|folder| folder["status"] == "ERROR").collect();
    assert_eq!(states, [false, true, false, true]);
    assert_eq!(
        status["storage"],
        json!({ "total": null, "available": null })
    );
    // No file comes from there any more.
    assert_eq!(own["imports"]["status"], "ERROR");
    assert_eq!(status["database"]["status"], "OK");
}
