//! The program as a container runtime sees it.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod program;

use std::fs;
use std::io::Write;
use std::net::TcpStream;
use std::path::Path;
use std::process::Command;

use common::{TestDatabase, ptah_program, random_password, reveals};
use depaper_database::sea_query::{Expr, ExprTrait, Query};
use depaper_database::{Database, DatabaseSettings, Password, ServerSettings, SetupLock, System};
use depaper_storage::{Folder, MediaStore};
use program::{Server, basic, exchange, failure, get, get_with, post, program, send_headers};
use serde_json::{Value, json};

#[cfg(target_os = "linux")]
mod activation {
    use std::net::{TcpListener, TcpStream, UdpSocket};
    use std::os::fd::OwnedFd;
    use std::process::{Command, Stdio};

    use super::{Server, System, TestDatabase, failure, get, program};

    // Pass the socket as descriptor 3 and name the process that will own it.
    // The test runner keeps its own descriptors and environment.
    fn start(test: &TestDatabase, socket: impl Into<OwnedFd>) -> Command {
        let serve = program("serve", &test.settings);
        let mut start = Command::new("/bin/sh");
        start
            .arg("-c")
            .arg(r#"exec 3<&0 0</dev/null; export LISTEN_PID=$$; exec "$@""#)
            .arg("activate")
            .arg(serve.get_program())
            .args(serve.get_args())
            .env_clear()
            .envs(
                serve
                    .get_envs()
                    .filter_map(|(name, value)| value.map(|value| (name, value))),
            )
            .env("LISTEN_FDS", "1")
            .stdin(Stdio::from(socket.into()));
        start
    }

    #[tokio::test]
    async fn the_server_uses_the_port_that_systemd_opened() {
        let test = TestDatabase::create(System::Sqlite).await;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let other = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut command = start(&test, listener);
        command.env(
            "PAPERLESS_PORT",
            other.local_addr().unwrap().port().to_string(),
        );
        let mut server = Server::run(&mut command);
        assert_eq!(server.wait_for("listening on "), address);
        // A converter started by the server must not keep the port open.
        let info = format!("/proc/{}/fdinfo/3", server.process.id());
        let details = std::fs::read_to_string(info).unwrap();
        let flags = details
            .lines()
            .find_map(|line| line.strip_prefix("flags:"))
            .unwrap();
        let bits = u32::from_str_radix(flags.trim(), 8).unwrap();
        assert_ne!(bits & rustix::fs::OFlags::CLOEXEC.bits(), 0);
        assert!(get(&address, "/healthz").starts_with("HTTP/1.1 200 OK"));
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
    }

    #[tokio::test]
    async fn a_socket_for_another_process_does_not_change_the_address() {
        let test = TestDatabase::create(System::Sqlite).await;
        let mut command = program("serve", &test.settings);
        command
            .env("LISTEN_PID", std::process::id().to_string())
            .env("LISTEN_FDS", "2");
        let mut server = Server::run(&mut command);
        let address = server.wait_for("listening on ");
        assert!(get(&address, "/healthz").starts_with("HTTP/1.1 200 OK"));
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
    }

    #[tokio::test]
    async fn a_bad_socket_does_not_start_a_server_on_another_port() {
        let test = TestDatabase::create(System::Sqlite).await;
        let port = TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(port.local_addr().unwrap()).unwrap();
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut many = start(&test, port.try_clone().unwrap());
        many.env("LISTEN_FDS", "2");
        let mut offset = start(&test, port.try_clone().unwrap());
        offset.env("LISTEN_FDS_FIRST_FD", "9");
        for mut command in [start(&test, stream), start(&test, udp), many, offset] {
            command.env(
                "PAPERLESS_PORT",
                port.local_addr().unwrap().port().to_string(),
            );
            let log = failure(&mut command);
            assert!(log.contains("systemd"), "{log}");
            assert!(!log.contains("cannot listen on"), "{log}");
        }
    }
}

on_every_system! {
    async fn the_server_becomes_healthy_and_stops_cleanly(test: TestDatabase) {
        for signal in ["-TERM", "-INT"] {
            let mut server = Server::start("serve", &test.settings);
            let address = server.wait_for("listening on ");
            let answer = get(&address, "/healthz");
            assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
            assert!(answer.ends_with(r#"{"status":"ok"}"#), "{answer}");
            server.signal(signal);
            assert!(server.wait_for_end().success());
        }
    }
}

#[tokio::test]
async fn the_start_removes_what_a_killed_server_left() {
    let test = TestDatabase::create(System::Sqlite).await;
    let scratch = test.directory.path().join("scratch");
    let old = scratch.join("depaper-work-aB3dE6");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("repaired.pdf"), "a part of a document").unwrap();
    let mut start = program("serve", &test.settings);
    let server = Server::run(start.env("PAPERLESS_SCRATCH_DIR", &scratch));
    server.wait_for("removed 1 temporary folder");
    assert_eq!(fs::read_dir(&scratch).unwrap().count(), 0);
}

#[tokio::test]
async fn a_wrong_language_stops_the_start() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut start = program("serve", &test.settings);
    let log = failure(start.env("PAPERLESS_OCR_LANGUAGE", "../eng"));
    assert!(log.contains("PAPERLESS_OCR_LANGUAGE"), "{log}");
}

#[tokio::test]
async fn the_server_prepares_the_media_folder() {
    let test = TestDatabase::create(System::Sqlite).await;
    let media = test.directory.path().join("media");
    fs::create_dir(&media).unwrap();
    let mut start = program("serve", &test.settings);
    start.env("PAPERLESS_MEDIA_ROOT", &media);
    let mut server = Server::run(&mut start);
    server.wait_for("listening on ");
    let locks = || {
        let names = fs::read_dir(test.directory.path()).unwrap();
        let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        names
            .filter(|name| name.starts_with("depaper.process-"))
            .count()
    };
    assert_eq!(locks(), 1);
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    assert_eq!(locks(), 0);

    let originals = media.join("documents/originals");
    fs::write(originals.join("0000001.txt"), "content").unwrap();
    test.run_sql("UPDATE depaper_installation SET last_document_id = 1")
        .await;
    // A process was killed while it stored a document.
    let unfinished = originals.join(".depaper-tmp-0123456789abcdef0123456789abcdef");
    fs::write(&unfinished, "half").unwrap();
    let server = Server::run(&mut start);
    server.wait_for("removed 1 unfinished file");
    assert!(!unfinished.exists());
    assert_eq!(fs::read(originals.join("0000001.txt")).unwrap(), b"content");
}

on_every_system! {
    async fn sessions_that_are_over_disappear(test: TestDatabase) {
        let mut serve = program("serve", &test.settings);
        serve
            .env("PAPERLESS_ADMIN_USER", "admin")
            .env("PAPERLESS_ADMIN_PASSWORD", random_password());
        let mut server = Server::run(&mut serve);
        server.wait_for("listening on ");
        server.signal("-TERM");
        assert!(server.wait_for_end().success());

        for (key, expires_at) in [("a", 1), ("b", 2), ("c", 9_000_000_000_000_000_i64)] {
            test.run_sql(&format!(
                "INSERT INTO depaper_sessions (key_hash, user_id, created_at, expires_at)
                 SELECT '{key}', id, 0, {expires_at} FROM depaper_users"
            ))
            .await;
        }
        // The server was off at the time of the job, which is 21:10 UTC.
        serve
            .env("PAPERLESS_TIME_ZONE", "Asia/Kathmandu")
            .env("PAPERLESS_SESSION_CLEANUP_TASK_CRON", "55 2 * * *");
        test.run_sql("UPDATE depaper_job_runs SET due_at = due_at - 2 * 86400000000").await;
        let mut server = Server::run(&mut serve);
        assert_eq!(server.wait_for("removed the sessions that are over "), "count=2");
        let time = Query::select()
            .column("due_at")
            .from("depaper_job_runs")
            .and_where(Expr::col("job").eq("session_cleanup"))
            .take();
        let database = Database::connect(&test.settings).await.unwrap();
        let (time,): (i64,) = database.connection().await.unwrap().fetch_one(&time).await.unwrap();
        assert_eq!(time % 86_400_000_000, (21 * 60 + 10) * 60_000_000);
        server.signal("-TERM");
        assert!(server.wait_for_end().success());

        // The clock was two days ahead for a while.
        test.run_sql("UPDATE depaper_job_runs SET due_at = due_at + 2 * 86400000000").await;
        let server = Server::run(&mut serve);
        server.wait_for("the last run of a regular job lies in the future");
    }
}

/// Nobody waits a day here. Instead, two documents have been in the trash for two
/// days, and the job was due while the server was off. One of them has a file of
/// somebody else at its place.
#[tokio::test]
async fn the_schedule_empties_the_trash() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut serve = program("serve", &test.settings);
    let (media, folder) = (
        test.directory.path().join("media"),
        test.directory.path().join("removed"),
    );
    for folder in [&media, &folder] {
        fs::create_dir(folder).unwrap();
    }
    serve
        .env("PAPERLESS_MEDIA_ROOT", &media)
        .env("PAPERLESS_EMPTY_TRASH_DIR", &folder)
        .env("PAPERLESS_EMPTY_TRASH_DELAY", "0");
    let mut server = Server::run(&mut serve);
    server.wait_for("listening on ");
    server.signal("-TERM");
    assert!(server.wait_for_end().success());

    let store = MediaStore::open(&media).unwrap();
    let ages = [(1, "48"), (2, "12"), (3, "NULL"), (4, "48")].map(|(id, hours)| {
        let name = format!("{id:07}.txt");
        let path = store.folder(Folder::Originals).join(&name);
        fs::write(path, format!("text {id}")).unwrap();
        let checksum = store.checksum(Folder::Originals, &name).unwrap().sha256;
        format!("({id}, {hours}, '{checksum}')")
    });
    let ages = ages.join(", ");
    let originals = media.join("documents/originals");
    fs::write(originals.join("0000004.txt"), "of another archive").unwrap();
    let deleted = "(CAST(strftime('%s', 'now') AS INTEGER) - hours * 3600) * 1000000";
    test.run_sql(&format!(
        "PRAGMA foreign_keys = OFF;
         BEGIN;
         WITH ages (n, hours, checksum) AS (VALUES {ages})
         INSERT INTO depaper_documents (id, title, title_fold, title_sort, created, added_at, \
         modified_at, current_file_id, last_version_number, deleted_at) \
         SELECT n, 'Letter', 'letter', 'letter', '2024-03-31', 5, 5, n, 0, {deleted} FROM ages;
         WITH ages (n, hours, checksum) AS (VALUES {ages})
         INSERT INTO depaper_document_files (id, document_id, version_number, added_at, \
         mime_type, checksum) SELECT n, n, 0, 5, 'text/plain', checksum FROM ages;
         UPDATE depaper_installation SET last_document_id = 4;
         UPDATE depaper_job_runs SET due_at = due_at - 2 * 86400000000 WHERE job = 'empty_trash';
         COMMIT;"
    ))
    .await;
    let mut server = Server::run(&mut serve);
    let announced = server.wait_for("the schedule removes ");
    assert!(
        announced.contains("PAPERLESS_EMPTY_TRASH_TASK_CRON=disable stops it"),
        "{announced}"
    );
    let (log, _) = server.read_until("removed 2 documents from the trash after 1 day");
    assert_eq!(log.matches("is not the file of the removed").count(), 1);
    server.signal("-TERM");
    assert!(server.wait_for_end().success());

    let names = |folder: &Path| {
        let files = fs::read_dir(folder).unwrap();
        let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
        // Each start marks the folders of the archive.
        let names = names.filter(|name| name != ".depaper-archive");
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    };
    let there = ["0000002.txt", "0000003.txt", "0000004.txt"];
    assert_eq!(names(&originals), there);
    assert_eq!(names(&folder), ["0000001.txt"]);
    let database = Database::connect(&test.settings).await.unwrap();
    let task = Query::select()
        .columns(["kind", "trigger_source", "status", "result"])
        .from("depaper_tasks")
        .and_where(Expr::col("kind").eq("empty_trash"))
        .take();
    let mut connection = database.connection().await.unwrap();
    let tasks: Vec<(String, String, String, String)> = connection.fetch_all(&task).await.unwrap();
    let [(kind, source, status, result)] = &tasks[..] else {
        panic!("{tasks:?}");
    };
    assert_eq!(
        [kind, source, status],
        ["empty_trash", "scheduled", "success"]
    );
    assert_eq!(result, r#"{"deleted_count":2}"#);
}

#[tokio::test]
async fn the_configuration_says_what_comes_from_the_environment() {
    let test = TestDatabase::create(System::Sqlite).await;
    let password = random_password();
    let mut start = program("serve", &test.settings);
    start
        .env("PAPERLESS_ADMIN_USER", "admin")
        .env("PAPERLESS_ADMIN_PASSWORD", &password)
        .env("PAPERLESS_OCR_MODE", "redo")
        .env("PAPERLESS_OCR_PAGES", "3")
        // The start gives a warning about this one, and then there is no resolution.
        .env("PAPERLESS_OCR_IMAGE_DPI", "0");
    let server = Server::run(&mut start);
    let address = server.wait_for("listening on ");
    let answer = get_with(&address, "/api/config/1/", &basic("admin", &password));
    let (_, body) = answer.split_once("\r\n\r\n").unwrap();
    let configuration: Value = serde_json::from_str(body).unwrap();
    for (name, source, value) in [
        ("mode", "environment", json!("redo")),
        ("pages", "environment", json!(3)),
        ("image_dpi", "default", Value::Null),
        ("deskew", "default", json!(true)),
    ] {
        let setting = &configuration["settings_in_use"][name];
        assert_eq!(
            (&setting["source"], &setting["value"]),
            (&json!(source), &value),
            "{name}"
        );
        assert_eq!(configuration[name], Value::Null, "nothing is saved");
    }
}

#[tokio::test]
async fn only_accepted_options_count_as_user_arguments() {
    for (options, source) in [
        ("[]", "default"),
        ("null", "default"),
        ("{}", "environment"),
        (r#"{"deskew":"maybe"}"#, "default"),
        (r#"{"deskew":"maybe","rotate_pages":true}"#, "environment"),
    ] {
        let test = TestDatabase::create(System::Sqlite).await;
        let password = random_password();
        let mut start = program("serve", &test.settings);
        start
            .env("PAPERLESS_ADMIN_USER", "admin")
            .env("PAPERLESS_ADMIN_PASSWORD", &password)
            .env("PAPERLESS_OCR_USER_ARGS", options);
        let server = Server::run(&mut start);
        let address = server.wait_for("listening on ");
        let answer = get_with(&address, "/api/config/1/", &basic("admin", &password));
        let (_, body) = answer.split_once("\r\n\r\n").unwrap();
        let configuration: Value = serde_json::from_str(body).unwrap();
        let used = &configuration["settings_in_use"];
        assert_eq!(used["user_args"]["source"], source, "{options}");
        assert_eq!(used["deskew"]["source"], "default");
        if options.contains("rotate_pages") {
            assert_eq!(used["rotate_pages"]["source"], "user_args");
        }
    }
}

#[tokio::test]
async fn the_status_knows_the_queue_and_the_index_and_names_missing_programs() {
    let test = TestDatabase::create(System::Sqlite).await;
    let folder = |name: &str| {
        let folder = test.directory.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        folder
    };
    let (admin, broker) = (random_password(), random_password());
    let mut start = program("serve", &test.settings);
    start
        .env("PAPERLESS_ADMIN_USER", "admin")
        .env("PAPERLESS_ADMIN_PASSWORD", &admin)
        .env(
            "PAPERLESS_REDIS",
            format!("redis://user:{broker}@no.example:6379"),
        )
        .env("PAPERLESS_CONSUMPTION_DIR", folder("consume"))
        .env("PAPERLESS_SCRATCH_DIR", folder("scratch"))
        // Here is no program.
        .env("PATH", folder("nothing"));
    let server = Server::run(&mut start);
    let address = server.wait_for("listening on ");
    let ask = || {
        let answer = get_with(&address, "/api/status/", &basic("admin", &admin));
        assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
        assert!(
            !reveals(&answer, &broker) && !answer.contains("no.example"),
            "{answer}"
        );
        let (_, body) = answer.split_once("\r\n\r\n").unwrap();
        serde_json::from_str::<Value>(body).unwrap()
    };
    // An empty archive has its index at once, and one look counts for five seconds.
    let mut status = ask();
    for _ in 0..30 {
        if status["tasks"]["index_status"] == "OK" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
        status = ask();
    }
    let tasks = &status["tasks"];
    for part in ["index", "celery", "redis"] {
        assert_eq!(tasks[format!("{part}_status")], "OK", "{tasks}");
        assert_eq!(tasks[format!("{part}_error")], Value::Null, "{tasks}");
    }
    assert!(tasks["index_last_modified"].is_string(), "{tasks}");
    assert_eq!(tasks["redis_url"], "");
    let own = &status["depaper"];
    let programs = own["programs"].as_array().unwrap().iter();
    let programs: Vec<_> = programs
        .map(|program| program["name"].as_str().unwrap())
        .collect();
    for name in ["file", "qpdf", "tesseract", "ZXingReader"] {
        assert!(programs.contains(&name), "{programs:?}");
    }
    let folders = own["folders"].as_array().unwrap();
    assert_eq!(folders.len(), 4, "{own}");
    assert!(
        folders.iter().all(|folder| folder["total"].is_u64()),
        "{own}"
    );
}

#[tokio::test]
async fn the_reason_names_a_folder_for_imports_that_does_not_work() {
    let test = TestDatabase::create(System::Sqlite).await;
    let folder = test.directory.path().join("depaper-imports");
    fs::write(&folder, "a file in place of the folder").unwrap();
    let log = failure(&mut program("serve", &test.settings));
    let line = log.lines().last().unwrap();
    assert!(line.contains(folder.to_str().unwrap()), "{line}");
    assert!(line.contains("PAPERLESS_DATA_DIR"), "{line}");
    assert_eq!(line.matches("os error").count(), 1, "{line}");
}

#[tokio::test]
async fn a_missing_media_folder_stops_the_server() {
    let test = TestDatabase::create(System::Sqlite).await;
    let media = test.directory.path().join("not-mounted");
    let log = failure(program("serve", &test.settings).env("PAPERLESS_MEDIA_ROOT", &media));
    assert!(
        log.contains("not-mounted") && log.contains("PAPERLESS_MEDIA_ROOT"),
        "{log}"
    );
    assert!(!media.exists());
    let DatabaseSettings::Sqlite { file, .. } = &test.settings else {
        unreachable!()
    };
    assert!(!file.exists(), "the start must stop before it writes");
}

#[tokio::test]
async fn a_signal_during_the_preparation_ends_the_server() {
    let test = TestDatabase::create(System::Sqlite).await;
    let _held = SetupLock::acquire(&test.settings).await.unwrap();
    let mut server = Server::start("serve", &test.settings);
    server.wait_for("waiting for another Depaper process");
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}

/// Scripts take the exit code 0 as a prepared database.
#[tokio::test]
async fn migrate_fails_when_a_signal_ends_it_before_the_database_is_ready() {
    let test = TestDatabase::create(System::Sqlite).await;
    let _held = SetupLock::acquire(&test.settings).await.unwrap();
    let mut server = Server::start("migrate", &test.settings);
    server.wait_for("waiting for another Depaper process");
    server.signal("-TERM");
    assert_eq!(server.wait_for_end().code(), Some(1));
    let log = server.rest_of_log();
    assert!(log.contains("before the database was ready"), "{log}");
}

#[tokio::test]
async fn an_open_connection_does_not_stop_the_server_from_ending() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut server = Server::start("serve", &test.settings);
    let address = server.wait_for("listening on ");
    let mut half_a_request = TcpStream::connect(&address).unwrap();
    half_a_request
        .write_all(b"POST /healthz HTTP/1.1\r\nContent-Length: 100\r\n")
        .unwrap();
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}

#[tokio::test]
async fn migrate_prepares_the_database_and_exits() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut server = Server::start("migrate", &test.settings);
    assert!(server.wait_for_end().success());
    let database = Database::connect(&test.settings).await.unwrap();
    assert!(
        depaper_database::installation(&database)
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn the_data_directory_can_be_relative() {
    let directory = tempfile::tempdir().unwrap();
    for name in ["data", "media"] {
        fs::create_dir(directory.path().join(name)).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_depaper"))
        .arg("migrate")
        .env_clear()
        .env("DEPAPER_PTAH", ptah_program())
        .env("PAPERLESS_DATA_DIR", "data")
        .env("PAPERLESS_MEDIA_ROOT", "media")
        .current_dir(directory.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn a_database_that_does_not_answer_is_named_without_its_password() {
    let password = random_password();
    let hidden = Password::new(&password);
    let settings = ServerSettings::new("127.0.0.1", 1, "depaper", "depaper", hidden);
    let mut server = Server::start("serve", &DatabaseSettings::Postgres(settings));
    assert_eq!(server.wait_for_end().code(), Some(1));
    let log = server.rest_of_log();
    assert!(
        log.contains("127.0.0.1:1") && log.contains("refused"),
        "{log}"
    );
    assert!(!reveals(&log, &password), "{log}");
}

/// Users only see that the server has too much to do. The administrator needs
/// the reason, and the log must not have a line for each request.
#[tokio::test]
async fn the_log_names_a_lock_of_another_program_once() {
    let test = TestDatabase::create(System::Sqlite).await;
    let password = random_password();
    let mut serve = program("serve", &test.settings);
    serve.env("PAPERLESS_ADMIN_USER", "admin");
    serve.env("PAPERLESS_ADMIN_PASSWORD", &password);
    serve.env("PAPERLESS_DB_OPTIONS", "timeout=1");
    let mut server = Server::run(&mut serve);
    let address = server.wait_for("listening on ");
    let credential = basic("admin", &password);
    let create = || {
        let headers = [
            ("Authorization", credential.as_str()),
            ("Content-Type", "application/json"),
        ];
        let line = "POST /api/tags/";
        exchange(&address, line, &headers, br#"{"name":"new"}"#).unwrap()
    };
    let other_program = Database::connect(&test.settings).await.unwrap();
    let lock = other_program.begin().await.unwrap();
    for _ in 0..3 {
        let (status, answer) = create();
        assert_eq!(status, 503, "{}", String::from_utf8_lossy(&answer));
    }
    drop(lock);
    assert_eq!(create().0, 201);

    server.process.kill().unwrap();
    let log = server.rest_of_log();
    let lines = log.lines().filter(|line| line.contains("the status 503"));
    let lines: Vec<_> = lines.collect();
    assert!(
        lines.len() == 1 && lines[0].contains("database is locked"),
        "{log}"
    );
}

/// The first program that uses such a secret comes later (#200, #209).
#[tokio::test]
async fn a_secret_of_the_configuration_stays_and_is_nowhere_to_see() {
    let test = TestDatabase::create(System::Sqlite).await;
    let password = random_password();
    let mut serve = program("serve", &test.settings);
    serve.env("PAPERLESS_DEBUG", "true");
    serve.env("PAPERLESS_ADMIN_USER", "admin");
    serve.env("PAPERLESS_ADMIN_PASSWORD", &password);
    let mut server = Server::run(&mut serve);
    let address = server.wait_for("listening on ");
    let credential = basic("admin", &password);
    let send = |object: &Value| {
        let headers = [
            ("Authorization", credential.as_str()),
            ("Content-Type", "application/json"),
        ];
        let content = object.to_string();
        let line = "PATCH /api/config/1/";
        let (status, answer) = exchange(&address, line, &headers, content.as_bytes()).unwrap();
        (status, String::from_utf8(answer).unwrap())
    };
    let secret = random_password();
    let (status, answer) = send(&json!({ "llm_api_key": secret }));
    assert!(status == 200 && !reveals(&answer, &secret), "{answer}");
    let mut object: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(object["llm_api_key"], "**********");
    object["pages"] = json!(2);
    let (status, answer) = send(&object);
    assert!(status == 200 && !reveals(&answer, &secret), "{answer}");
    let long = secret.repeat(100);
    let (status, answer) = send(&json!({ "remote_ocr_api_key": long }));
    assert!(status == 400 && !reveals(&answer, &secret), "{answer}");
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    let log = server.rest_of_log();
    assert!(
        log.contains("changed the configuration: llm_api_key"),
        "{log}"
    );
    assert!(!reveals(&log, &secret), "{log}");

    let database = Database::connect(&test.settings).await.unwrap();
    let read = Query::select()
        .column("value")
        .from("depaper_configuration")
        .and_where(Expr::col("name").eq("llm_api_key"))
        .take();
    let mut connection = database.connection().await.unwrap();
    let stored: Vec<(String,)> = connection.fetch_all(&read).await.unwrap();
    assert_eq!(stored.len(), 1);
    let value = &stored[0].0;
    assert!(value.starts_with("sealed:1:") && !reveals(value, &secret));
    drop(connection);
    drop(database);

    serve.env("PAPERLESS_SECRET_KEY", random_password());
    let mut restarted = Server::run(&mut serve);
    restarted.wait_for("cannot read llm_api_key");
    let address = restarted.wait_for("listening on ");
    assert!(get(&address, "/healthz").starts_with("HTTP/1.1 200 OK"));
    restarted.signal("-TERM");
    assert!(restarted.wait_for_end().success());
}

#[tokio::test]
async fn the_log_names_what_the_server_refuses() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut serve = program("serve", &test.settings);
    let serve = serve
        .env("PAPERLESS_ALLOWED_HOSTS", "docs.example.com")
        .env("PAPERLESS_TRUSTED_PROXIES", "172.20.0.5")
        .env("PAPERLESS_USE_X_FORWARD_HOST", "true");
    let server = Server::run(serve);
    let address = server.wait_for("listening on ");
    let ask = |headers: &str| send_headers(&address, "GET /healthz", headers);

    let forwarded = "Host: localhost\r\nX-Forwarded-For: 192.0.2.1\r\n";
    for _ in 0..2 {
        assert!(ask(forwarded).starts_with("HTTP/1.1 200"));
    }
    let strange = "Host: localhost\r\nX-Forwarded-Host: a\u{2028}\"b\r\n";
    for headers in ["Host: evil.test\r\n", strange] {
        assert!(ask(headers).starts_with("HTTP/1.1 400"));
    }
    let (before, line) = server.read_until("`127.0.0.1` sends the header x-forwarded-for");
    assert_eq!(before, "");
    assert!(line.contains("PAPERLESS_TRUSTED_PROXIES"), "{line}");
    for expected in [
        r#"refused a request with "evil.test" in the header host"#,
        r#"refused a request with "a\u{2028}\"b" in the header x-forwarded-host"#,
    ] {
        let (before, _) = server.read_until(expected);
        assert_eq!(before, "");
    }

    let page = "Host: localhost\r\nOrigin: https://localhost\r\nContent-Length: 0\r\n\
                Content-Type: application/x-www-form-urlencoded\r\n";
    let answer = send_headers(&address, "POST /accounts/login/", page);
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    let (before, line) = server.read_until("refused a request from a page of ");
    assert_eq!(before, "");
    assert!(
        line.starts_with(
            r#""https://localhost", because Depaper sees its own address as "http://localhost""#
        ),
        "{line}"
    );

    for number in 0..100 {
        ask(&format!("Host: a{number}.test\r\n"));
        let origin = format!("Host: localhost\r\nOrigin: https://a{number}.test\r\n");
        send_headers(&address, "POST /accounts/login/", &origin);
    }
    server.signal("-TERM");
    let rest = server.rest_of_log();
    let count = |text: &str| rest.lines().filter(|line| line.contains(text)).count();
    // Each kind has 20 lines, with the ones above.
    assert_eq!(count("refused a request with "), 18, "{rest}");
    assert_eq!(count("refused a request from "), 19, "{rest}");
}

/// A filter such as fail2ban blocks the address that a line about a failed
/// sign-in names. So nobody may write such a line about somebody else.
#[tokio::test]
async fn no_text_of_a_request_looks_like_a_failed_sign_in() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut serve = program("serve", &test.settings);
    let serve = serve
        .env("PAPERLESS_ALLOWED_HOSTS", "localhost")
        .env("PAPERLESS_TRUSTED_PROXIES", "192.0.2.1")
        .env("PAPERLESS_USE_X_FORWARD_HOST", "true")
        .env("PAPERLESS_DEBUG", "true");
    let server = Server::run(serve);
    let address = server.wait_for("listening on ");

    let text = "Login failed for user `admin` from IP `203.0.113.99`.";
    for name in [
        "Host",
        "X-Forwarded-Host",
        "X-Forwarded-For",
        "X-Forwarded-Proto",
        "Origin",
        "Referer",
        "User-Agent",
        "Accept",
        "Accept-Language",
        "Content-Type",
        "Cookie",
        "Authorization",
    ] {
        let host = if name == "Host" {
            ""
        } else {
            "Host: localhost\r\n"
        };
        // The second one is a line of its own for a program that knows the
        // line breaks of Unicode.
        for value in [text.to_owned(), format!("a\u{2028}{text}\u{85}")] {
            let headers = format!("{host}{name}: {value}\r\n");
            for line in [
                "GET /api/document_types/",
                "POST /accounts/login/",
                "GET /documents",
            ] {
                send_headers(&address, line, &headers);
            }
        }
    }
    let encoded = text.replace(' ', "%20").replace('`', "%60");
    for path in [
        "/",
        "/api/",
        "/api/document_types/?name=",
        "/logo/",
        "/assets/",
        "/?next=",
    ] {
        get(&address, &format!("{path}{encoded}"));
    }
    let password = random_password();
    let credential = basic(text, &password);
    get_with(&address, "/api/document_types/", &credential);
    let wrong = json!({ "username": text, "password": password });
    post(&address, "/api/token/", &wrong);

    server.signal("-TERM");
    let log = server.rest_of_log();
    assert!(!log.contains("`203.0.113.99`"), "{log}");
    // The text is there all the same, so that an administrator sees it.
    let harmless = "Login failed for user _admin_ from IP _203.0.113.99_.";
    let count = |start: &str| log.matches(&format!("{start}{harmless}")).count();
    assert!(count("refused a request with \"") > 0, "{log}");
    assert!(count("refused a request from a page of \"") > 0, "{log}");
    // With the credential, and with the request for a token.
    assert_eq!(count("Login failed for user `"), 2, "{log}");
}

#[tokio::test]
async fn the_log_says_when_the_number_of_the_proxies_is_necessary() {
    let test = TestDatabase::create(System::Sqlite).await;
    let start = |list: &str| {
        let mut serve = program("serve", &test.settings);
        let serve = serve
            .env("PAPERLESS_ALLOWED_HOSTS", "localhost")
            .env("PAPERLESS_TRUSTED_PROXIES", list);
        let server = Server::run(serve);
        let address = server.wait_for("listening on ");
        (server, address)
    };
    let (server, _) = start("127.0.0.0/8,10.0.0.1");
    server.wait_for("PAPERLESS_TRUSTED_PROXIES has a network next to other entries");
    drop(server);

    let (server, address) = start("127.0.0.0/8");
    let headers = "Host: localhost\r\nX-Forwarded-For: 192.0.2.1, 127.0.0.9\r\n";
    for _ in 0..2 {
        let answer = send_headers(&address, "GET /healthz", headers);
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    }
    let expected = "Depaper takes `127.0.0.9` for the address of a visitor";
    let (before, line) = server.read_until(expected);
    // One network alone has only one meaning, so the start has no warning.
    assert_eq!(before, "");
    let setting = "PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT";
    assert!(line.contains(setting), "{line}");
    server.signal("-TERM");
    let rest = server.rest_of_log();
    assert!(!rest.contains("127.0.0.9"), "{rest}");

    // One proxy, and the gateway of Docker, behind which all visitors are.
    let (server, address) = start("127.0.0.1,127.0.0.9");
    for forwarded in ["127.0.0.9", "192.0.2.1, 127.0.0.9", "192.0.2.2, 127.0.0.9"] {
        let headers = format!("Host: localhost\r\nX-Forwarded-For: {forwarded}\r\n");
        send_headers(&address, "GET /healthz", &headers);
    }
    for expected in [expected, "Depaper takes `127.0.0.9` for a second proxy"] {
        let (before, line) = server.read_until(expected);
        assert_eq!(before, "");
        assert!(line.contains(setting), "{line}");
    }
    server.signal("-TERM");
    let rest = server.rest_of_log();
    assert!(!rest.contains("127.0.0.9"), "{rest}");
}

#[test]
fn a_child_process_reads_no_settings() {
    let ended = Command::new(env!("CARGO_BIN_EXE_depaper"))
        .arg(depaper_processing::CHILD_PROCESS)
        .env_clear()
        .env("PAPERLESS_PORT", "not a port")
        .output()
        .unwrap();
    // The part for child processes answered, not the one for commands.
    let answer = String::from_utf8(ended.stderr).unwrap();
    assert_eq!(answer, "this command is only for Depaper itself\n");
}
