//! A document on its whole way through the program: from the upload until a
//! client reads it, also when the server stops or dies on this way.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod installation;
#[allow(dead_code)]
mod program;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::{TestDatabase, random_password};
use depaper_database::sea_query::{Expr, Query};
use depaper_database::{Database, DatabaseSettings, System};
use installation::{Client, Installation, SOON, UPLOAD};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use program::{exchange, failure, open, program, send_and_leave};
use serde_json::{Value, json};

/// The first list without a warning. On a busy computer the index can need more
/// time than a search waits for it.
fn search(client: &Client, query: &str) -> Value {
    let start = Instant::now();
    loop {
        let list = client.json(&format!("/api/documents/?{query}"), &[]);
        if list.get("search_warning").is_none_or(Value::is_null) {
            return list;
        }
        assert!(start.elapsed() < SOON, "{list}");
    }
}

on_every_system! {
    async fn a_client_follows_an_upload_to_the_document(database: TestDatabase) {
        let mut installation = Installation::new(&database.settings);
        let mut server = installation.start();
        let ada = installation.client(&server);
        let text = "Invoice of the invented pelican company\nTotal: 42 EUR\n";
        let task = ada.upload("Rechnung März.txt", text.as_bytes()).unwrap();
        let record = ada.end_of(&task, SOON);
        assert_eq!(record["status"], "SUCCESS", "{record}");
        let id = record["related_document"].as_i64().unwrap();
        assert_eq!(record["result"], format!("Success. New document id {id} created"));
        let document = ada.json(&format!("/api/documents/{id}/"), &[]);
        assert_eq!(document["title"], "Rechnung März");
        assert_eq!(document["content"], text);
        assert_eq!(document["original_file_name"], "Rechnung März.txt");
        assert_eq!(document["duplicate_documents"], json!([]));
        // The search has it as soon as the task has its end.
        let found = search(&ada, "text=pelican");
        assert_eq!((&found["count"], &found["results"][0]["id"]), (&json!(1), &json!(id)));
        let (status, picture) = ada.get(&format!("/api/documents/{id}/thumb/"), &[]);
        assert_eq!((status, &picture[..4], &picture[8..12]), (200, &b"RIFF"[..], &b"WEBP"[..]));
        // After a way back, paperless-ngx has another document with this number.
        let folder = installation.folder.path().join("media/documents/thumbnails");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("{id:07}.webp")), b"of another document").unwrap();
        let again = ada.get(&format!("/api/documents/{id}/thumb/"), &[]);
        assert_eq!(again, (200, picture));
        fs::remove_dir_all(folder).unwrap();

        // Without the setting, the same file is a second document.
        let task = ada.upload("copy.txt", text.as_bytes()).unwrap();
        let second = ada.end_of(&task, SOON)["related_document"].as_i64().unwrap();
        assert_ne!(second, id);
        for (one, other) in [(id, second), (second, id)] {
            let document = ada.json(&format!("/api/documents/{one}/"), &[]);
            assert_eq!(document["duplicate_documents"][0]["id"], other);
        }
        server.signal("-TERM");
        assert!(server.wait_for_end().success());

        // With it, one of ten uploads at the same moment wins.
        installation.command.env("PAPERLESS_CONSUMER_DELETE_DUPLICATES", "true");
        // Nothing waits for a second connection while it holds the first one.
        installation.command.env("PAPERLESS_DB_OPTIONS", "pool.max_size=1");
        let server = installation.start();
        let ada = installation.client(&server);
        let task = ada.upload("again.txt", text.as_bytes()).unwrap();
        let refused = ada.end_of(&task, SOON);
        assert_eq!(refused["status"], "FAILURE");
        let known = refused["related_document"].as_i64().unwrap();
        assert!([id, second].contains(&known), "{refused}");
        let tasks: Vec<_> = std::thread::scope(|scope| {
            let uploads: Vec<_> = (0..10).map(|copy| {
                let ada = &ada;
                scope.spawn(move || ada.upload(&format!("{copy}.txt"), b"another text").unwrap())
            }).collect();
            uploads.into_iter().map(|upload| upload.join().unwrap()).collect()
        });
        let records: Vec<_> = tasks.iter().map(|task| ada.end_of(task, SOON)).collect();
        let won: Vec<_> = records.iter().filter(|record| record["status"] == "SUCCESS").collect();
        assert_eq!(won.len(), 1, "{records:?}");
        for record in &records {
            assert_eq!(record["related_document"], won[0]["related_document"]);
        }
        assert_eq!(ada.json("/api/documents/", &[])["count"], 3);
        assert_eq!(installation.media().len(), 6);
    }

    async fn the_files_follow_a_change_and_the_command(database: TestDatabase) {
        const FORMAT: &str = "PAPERLESS_FILENAME_FORMAT";
        let mut installation = Installation::new(&database.settings);
        installation.command.env(FORMAT, "{{ title }}");
        let mut server = installation.start();
        let ada = installation.client(&server);
        let mut ids = Vec::new();
        for name in ["Rent.txt", "Letter.txt"] {
            let task = ada.upload(name, name.as_bytes()).unwrap();
            ids.push(ada.end_of(&task, SOON)["related_document"].as_i64().unwrap());
        }
        let check = |ada: &Client, id: i64, name: &str, content: &str| {
            let metadata = ada.json(&format!("/api/documents/{id}/metadata/"), &[]);
            assert_eq!(metadata["media_filename"], name);
            assert_eq!(metadata["original_size"], content.len());
            let file = ada.get(&format!("/api/documents/{id}/download/"), &[]);
            assert_eq!(file, (200, content.as_bytes().to_vec()));
        };
        let path = format!("/api/documents/{}/", ids[0]);
        let changed = ada.change(&path, &json!({ "title": "New" }));
        assert_eq!(changed["archived_file_name"], Value::Null);
        assert_eq!(changed["modified"], ada.json(&path, &[])["modified"]);
        check(&ada, ids[0], "New.txt", "Rent.txt");
        check(&ada, ids[1], "Letter.txt", "Letter.txt");

        // The command runs beside the server.
        for moved in [2, 0] {
            let mut command = program("document_renamer", &database.settings);
            for (name, value) in installation.command.get_envs() {
                command.env(name, value.unwrap());
            }
            command.env(FORMAT, "{{ created_year }}/{{ title }}").arg("--no-progress-bar");
            let output = command.output().unwrap();
            let text = String::from_utf8(output.stderr).unwrap();
            assert!(output.status.success(), "{text}");
            let expected = format!("looked at 2 documents; {moved} of them got new names");
            assert!(text.contains(&expected), "{text}");
            assert!(!text.contains("are done"), "{text}");
        }
        let year = ada.json(&path, &[])["created"].as_str().unwrap()[..4].to_owned();
        check(&ada, ids[0], &format!("{year}/New.txt"), "Rent.txt");
        check(&ada, ids[1], &format!("{year}/Letter.txt"), "Letter.txt");

        // The server was killed after a change, and the next one moves the file.
        let marked = "INSERT INTO depaper_unfinished_moves (document_id, mark) SELECT id, 1 FROM depaper_documents";
        database.run_sql(marked).await;
        server.signal("-KILL");
        server.wait_for_end();
        let server = installation.start();
        let ada = installation.client(&server);
        let start = Instant::now();
        while ada.json(&format!("/api/documents/{}/metadata/", ids[1]), &[])["media_filename"] != "Letter.txt" {
            assert!(start.elapsed() < SOON);
            std::thread::sleep(Duration::from_millis(50));
        }
        check(&ada, ids[1], "Letter.txt", "Letter.txt");
    }

    /// A client gets the text and the thumbnail at every moment.
    async fn documents_are_read_again_beside_the_server(database: TestDatabase) {
        let mut installation = Installation::new(&database.settings);
        let server = installation.start();
        let ada = installation.client(&server);
        let mut ids = Vec::new();
        for number in 0..4 {
            let task = ada.upload(&format!("{number}.txt"), format!("the text {number}").as_bytes());
            let record = ada.end_of(&task.unwrap(), SOON);
            ids.push(record["related_document"].as_i64().unwrap());
        }
        let content = |ada: &Client, id: i64| {
            ada.json(&format!("/api/documents/{id}/"), &[])["content"].clone()
        };
        let run = |arguments: &[&str]| {
            let mut command = program(arguments[0], &database.settings);
            for (name, value) in installation.command.get_envs() {
                command.env(name, value.unwrap());
            }
            let output = command.args(&arguments[1..]).output().unwrap();
            (output.status.code(), String::from_utf8(output.stderr).unwrap())
        };
        let thumb = format!("/api/documents/{}/thumb/", ids[0]);
        let (_, picture) = ada.get(&thumb, &[]);
        let is_over = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let readers: Vec<_> = (0..3).map(|_| {
                scope.spawn(|| {
                    let mut count = 0;
                    while !is_over.load(Ordering::Relaxed) {
                        assert_eq!(ada.get(&thumb, &[]), (200, picture.clone()));
                        count += 1;
                    }
                    count
                })
            }).collect();
            // A panic in here must not leave the readers alone.
            struct End<'a>(&'a AtomicBool);
            impl Drop for End<'_> {
                fn drop(&mut self) {
                    self.0.store(true, Ordering::Relaxed);
                }
            }
            let end = End(&is_over);
            let corrected = json!({ "content": "corrected" });
            let first = ids[0].to_string();
            for (arguments, count) in [
                (&["document_thumbnails"][..], "4 thumbnails were drawn again"),
                (&["document_thumbnails", "-d", &first, "--processes", "1"], "1 thumbnail was"),
                (&["document_thumbnails", "-d", "99999", "--no-progress-bar"], "0 thumbnails were"),
            ] {
                ada.change(&format!("/api/documents/{first}/"), &corrected);
                let (code, text) = run(arguments);
                assert_eq!(code, Some(0), "{text}");
                assert!(text.contains(count), "{text}");
                assert_eq!(content(&ada, ids[0]), "corrected");
            }
            for arguments in [
                &["document_archiver"][..],
                &["document_archiver", "--overwrite", "--processes", "2"],
                &["document_archiver", "-f", "-d", &first],
            ] {
                ada.change(&format!("/api/documents/{first}/"), &corrected);
                let (code, text) = run(arguments);
                assert_eq!(code, Some(0), "{text}");
                assert_eq!(content(&ada, ids[0]), "the text 0");
            }
            drop(end);
            let counts: Vec<i32> = readers.into_iter().map(|one| one.join().unwrap()).collect();
            println!("{counts:?} pictures");
        });

        // One that nobody can read does not end the others.
        let originals = installation.folder.path().join("media/documents/originals");
        fs::remove_file(originals.join(format!("{:07}.txt", ids[1]))).unwrap();
        let (code, text) = run(&["document_archiver"]);
        assert_eq!(code, Some(0), "{text}");
        assert!(text.contains("3 documents were read again, and 1 stay as they were"), "{text}");
        assert!(text.contains("The original is not at its place"), "{text}");
        for arguments in [["--processes", "0"], ["--processes", "-1"]] {
            for name in ["document_archiver", "document_thumbnails"] {
                let (code, text) = run(&[&[name][..], &arguments].concat());
                assert_eq!(code, Some(1), "{text}");
                assert!(text.contains("needs a number from 1"), "{text}");
            }
        }

        // The answer to an app of version 9 does not speak of a new document.
        let request = json!({ "documents": [ids[0]] }).to_string();
        let headers = [("Authorization", &*ada.token), ("Content-Type", "application/json")];
        let line = "POST /api/documents/reprocess/";
        let (status, answer) = exchange(&ada.address, line, &headers, request.as_bytes()).unwrap();
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&answer));
        let list = "/api/tasks/?task_name=reprocess_document";
        let start = Instant::now();
        loop {
            let old = [installation::OLD];
            let tasks = ada.json(list, &old);
            if let Some(task) = tasks.as_array().unwrap().first() && task["status"] == "SUCCESS" {
                assert_eq!((&task["type"], &task["result"]), (&json!("manual_task"), &Value::Null));
                break;
            }
            assert!(start.elapsed() < SOON, "{tasks}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    async fn days_follow_the_time_zone_of_the_installation(database: TestDatabase) {
        // In this zone the day changes soon or a moment ago, so it is not the
        // day of UTC.
        let start = Timestamp::now();
        let hour = start.as_second() / 3600 % 24;
        let offset = if hour >= 10 { 24 - hour } else { -hour - 2 };
        let zone = TimeZone::fixed(jiff::tz::offset(i8::try_from(offset).unwrap()));
        let day = start.to_zoned_datetime(zone).date();
        let today = day.to_string();
        assert_ne!(today, start.to_string()[..10]);
        let mut installation = Installation::new(&database.settings);
        let file = installation.folder.path().join("zone");
        // These names have the opposite sign.
        fs::write(&file, format!("Etc/GMT{:+}\n", -offset)).unwrap();
        installation
            .command
            .env("TZ", "America/New_York")
            .env("PAPERLESS_TIME_ZONE", "UTC")
            .env("PAPERLESS_TIME_ZONE_FILE", &file);
        let mut server = installation.start();
        let ada = installation.client(&server);
        // Where this day has not begun, it is a date of the future and does not count.
        let text = format!("The pelican sends a letter on {today}, after the one of 2021-04-03");
        let task = ada.upload("letter.txt", text.as_bytes()).unwrap();
        let record = ada.end_of(&task, SOON);
        let id = record["related_document"].as_i64().unwrap();

        let path = format!("/api/documents/{id}/");
        let before = ada.json(&path, &[]);
        let ending = format!("{offset:+03}:00");
        for time in [&before["added"], &before["modified"], &record["date_done"]] {
            let time = time.as_str().unwrap();
            assert!(time.starts_with(&today) && time.ends_with(&ending), "{time} on {today}{ending}");
        }
        assert_eq!(before["created"], today);
        let count = |query: &str| search(&ada, query)["count"].as_i64().unwrap();
        let day_after = day.tomorrow().unwrap();
        assert_eq!(count(&format!("added__date__gte={today}&added__date__lt={day_after}")), 1);
        assert_eq!(count(&format!("added__date__lt={today}")), 0);
        assert_eq!(count("query=added:today"), 1);
        assert_eq!(count("query=added:yesterday"), 0);
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
        let log = server.rest_of_log();
        for line in log.lines() {
            let (time, _) = line.split_once(' ').unwrap();
            assert!(time.starts_with(&today) && time.ends_with(&ending), "{line}");
        }
        assert!(log.contains("a task succeeded"), "{log}");

        // Another zone shows the same moment, and the date of the document stays.
        installation
            .command
            .env_remove("PAPERLESS_TIME_ZONE_FILE")
            .env("PAPERLESS_TIME_ZONE", "Asia/Tokyo");
        let server = installation.start();
        let ada = installation.client(&server);
        let after = ada.json(&path, &[]);
        assert_eq!(after["created"], before["created"]);
        let moment = |document: &Value| -> Timestamp { document["added"].as_str().unwrap().parse().unwrap() };
        assert_eq!(moment(&after), moment(&before));
        assert!(after["added"].as_str().unwrap().ends_with("+09:00"));
    }

    async fn a_killed_server_loses_no_upload_that_it_answered(database: TestDatabase) {
        let mut installation = Installation::new(&database.settings);
        let next = AtomicUsize::new(0);
        // The task of each complete answer by the name of the file.
        let mut answered = BTreeMap::new();
        let mut without_answer = 0;
        let content = |index: usize| {
            let line = format!("Line of the upload {index}\n");
            line.repeat(if index.is_multiple_of(4) { 80_000 } else { 1 }).into_bytes()
        };
        let mut rounds = 0;
        // A busy computer needs more rounds for the same number of answers.
        while rounds < 12 || answered.len() <= 12 {
            rounds += 1;
            assert!(rounds <= 100, "only {} answers", answered.len());
            let mut server = installation.start();
            let ada = installation.client(&server);
            let is_dead = AtomicBool::new(false);
            let moment = uuid::Uuid::new_v4().as_u128() % 500;
            std::thread::scope(|scope| {
                let clients: Vec<_> = (0..3).map(|_| scope.spawn(|| {
                    let mut answers = Vec::new();
                    let mut cut = 0;
                    while !is_dead.load(Ordering::Relaxed) {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let name = format!("{index}.txt");
                        match ada.upload_with_key(Some(&name), &name, &content(index)) {
                            Ok(task) => answers.push((name, task)),
                            Err(_) => cut += 1,
                        }
                        std::thread::sleep(Duration::from_millis(30));
                    }
                    (answers, cut)
                })).collect();
                std::thread::sleep(Duration::from_millis(moment as u64));
                server.process.kill().unwrap();
                server.process.wait().unwrap();
                is_dead.store(true, Ordering::Relaxed);
                for client in clients {
                    let (answers, cut) = client.join().unwrap();
                    answered.extend(answers);
                    without_answer += cut;
                }
            });
        }
        assert!(without_answer > 0);

        let mut server = installation.start();
        let ada = installation.client(&server);
        // A client sends all files again, because it does not know what the server
        // has. This is also possible before the interrupted imports are clear.
        let sent = next.load(Ordering::Relaxed);
        let mut newest = BTreeMap::new();
        for index in 0..sent {
            let name = format!("{index}.txt");
            let task = ada.upload_with_key(Some(&name), &name, &content(index)).unwrap();
            newest.insert(name, task);
        }
        // Database servers can keep the lock of a dead process for a while, so
        // the next one waits for 30 seconds.
        let limit = Instant::now() + Duration::from_secs(120);
        let tasks = loop {
            let tasks = ada.tasks();
            let is_open = |task: &Value| task["date_done"].is_null();
            if !tasks.iter().any(is_open) {
                break tasks;
            }
            assert!(Instant::now() < limit, "{tasks:?}");
            std::thread::sleep(Duration::from_millis(200));
        };
        // From the answer, the tasks lead to the end of the import.
        let task_of = |id: &str| tasks.iter().find(|task| task["task_id"] == *id).unwrap();
        let end_of = |id: &str| {
            let mut task = task_of(id);
            while let Some(next) = task["result_data"]["next_task_id"].as_str() {
                assert_eq!(task["status"], "failure", "{task}");
                task = task_of(next);
            }
            task
        };
        for (name, task) in &answered {
            assert_eq!(end_of(task)["task_id"], end_of(&newest[name])["task_id"], "{name}");
        }
        let documents = ada.json("/api/documents/?page_size=100000", &[]);
        let documents = documents["results"].as_array().unwrap();
        for document in documents {
            let name = document["original_file_name"].as_str().unwrap();
            let index = name.strip_suffix(".txt").unwrap().parse().unwrap();
            assert_eq!(document["content"].as_str().unwrap().as_bytes(), content(index));
        }
        let of_file = |name: &str| {
            let has_name = |document: &&Value| document["original_file_name"] == name;
            documents.iter().filter(has_name).count()
        };
        // Each file is one document, or it is still there after three attempts.
        let mut kept = 0;
        for index in 0..sent {
            let name = format!("{index}.txt");
            let end = end_of(&newest[&name]);
            if end["status"] == "success" {
                assert_eq!(of_file(&name), 1, "{name}");
                continue;
            }
            let message = end["result_data"]["error_message"].as_str().unwrap();
            let place = message.split("depaper-imports/").nth(1).unwrap();
            let place = installation.uploads_folder().join(&place[..place.find(' ').unwrap()]);
            assert_eq!(of_file(&name), 0, "{name}");
            assert_eq!(fs::read(place).unwrap(), content(index));
            kept += 1;
        }
        println!(
            "{} uploads with an answer and {without_answer} without, {} documents, {kept} files \
             after three attempts",
            answered.len(),
            documents.len()
        );
        assert_eq!(installation.media().len(), 2 * documents.len());
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
        assert_eq!(fs::read_dir(installation.folder.path().join("scratch")).unwrap().count(), 0);
    }
}

on_every_system! {
    /// Depaper was killed after it wrote down the names of its files and before
    /// a file had its name. Then paperless-ngx gave the number to a document of
    /// its own.
    async fn an_interrupted_import_deletes_no_original_of_another_program(database: TestDatabase) {
        let mut installation = Installation::new(&database.settings);
        let mut server = installation.start();
        let ada = installation.client(&server);
        let task = ada.upload("first.txt", b"a letter").unwrap();
        assert_eq!(ada.end_of(&task, SOON)["status"], "SUCCESS");
        server.signal("-TERM");
        assert!(server.wait_for_end().success());

        let source = installation.uploads_folder().join("a");
        fs::write(&source, b"the same letter").unwrap();
        let original = installation.folder.path().join("media/documents/originals/0000009.txt");
        fs::write(&original, b"the same letter").unwrap();
        let note = json!({
            "source": { "file": "a" },
            "identity": "1-2-3.4",
            "delete_source": false,
            "files": [["originals", "0000009.txt", "1-2-3.4"]],
        });
        database.run_sql(&format!(
            "INSERT INTO depaper_unfinished_imports (task_id, note) VALUES (9, '{note}')"
        )).await;
        let mut server = installation.start();
        let (mut log, address) = server.read_until("listening on ");
        let ada = Client::sign_in(&address, "ada", &installation.password);
        // The next import begins with what the last ones left.
        let task = ada.upload("next.txt", b"another letter").unwrap();
        assert_eq!(ada.end_of(&task, SOON)["status"], "SUCCESS");
        assert_eq!(fs::read(&original).unwrap(), b"the same letter");
        assert!(source.exists());
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
        log += &server.rest_of_log();
        assert!(log.contains("is not the file that an interrupted import"), "{log}");
    }
}

on_every_system! {
    async fn a_repeated_upload_leads_to_the_next_attempt(database: TestDatabase) {
        let mut installation = Installation::new(&database.settings);
        let text = "A long letter with many words.\n".repeat(100_000);
        let mut server = installation.start();
        // A fast import can end before the server does.
        for key in (0..20).map(|number| format!("key-{number}")) {
            let ada = installation.client(&server);
            let send = |ada: &Client| ada.upload_with_key(Some(&key), &key, text.as_bytes()).unwrap();
            let first = send(&ada);
            let task = |ada: &Client, id: &str| {
                ada.tasks().into_iter().find(|task| task["task_id"] == *id).unwrap()
            };
            let start = Instant::now();
            while task(&ada, &first)["status"] == "pending" {
                assert!(start.elapsed() < SOON, "the import did not start");
            }
            server.process.kill().unwrap();
            server.process.wait().unwrap();
            server = installation.start();
            let ada = installation.client(&server);
            // The database can keep the lock of the dead server for 30 seconds.
            if ada.end_of(&first, Duration::from_secs(120))["status"] == "SUCCESS" {
                continue;
            }
            let next = send(&ada);
            assert_ne!(next, first);
            assert_eq!(task(&ada, &first)["result_data"]["next_task_id"], *next);
            let end = ada.end_of(&next, SOON);
            assert_eq!(end["status"], "SUCCESS", "{end}");
            assert_eq!(send(&ada), next);
            let documents = ada.json("/api/documents/?page_size=100", &[]);
            let documents = documents["results"].as_array().unwrap();
            let has_name = |document: &&Value| document["original_file_name"] == *key;
            assert_eq!(documents.iter().filter(has_name).count(), 1);
            return;
        }
        panic!("no import was interrupted");
    }

    /// A browser that leaves a page, or an app without a network, closes the
    /// connection while the server writes.
    async fn clients_that_leave_do_no_harm(database: TestDatabase) {
        let mut installation = Installation::new(&database.settings);
        // A lost connection to the database is a large part then.
        installation.command.env("PAPERLESS_DB_POOLSIZE", "2");
        let server = installation.start();
        let ada = installation.client(&server);
        let form = |name: &str| format!(
            "--part\r\nContent-Disposition: form-data; name=\"document\"; \
             filename=\"{name}.txt\"\r\n\r\nthe text of {name}\r\n--part--\r\n"
        );
        std::thread::scope(|scope| {
            for thread in 0..4 {
                let (ada, form) = (&ada, &form);
                scope.spawn(move || for index in 0..100 {
                    let name = format!("{thread}-{index}");
                    let after = Duration::from_micros(index * 7919 % 20_000);
                    let kind = |kind| [("Authorization", &*ada.token), ("Content-Type", kind)];
                    let tag = json!({ "name": name }).to_string();
                    let headers = kind("application/json");
                    let line = "POST /api/tags/";
                    send_and_leave(&ada.address, line, &headers, tag.as_bytes(), after);
                    // A read ends with its client, in the middle of a statement.
                    let line = "GET /api/tags/";
                    send_and_leave(&ada.address, line, &headers, b"", after / 4);
                    let headers = kind("multipart/form-data; boundary=part");
                    send_and_leave(&ada.address, UPLOAD, &headers, form(&name).as_bytes(), after);
                });
            }
        });
        let limit = Instant::now() + Duration::from_secs(120);
        let tasks = loop {
            let tasks = ada.tasks();
            if tasks.iter().all(|task| !task["date_done"].is_null()) {
                break tasks;
            }
            assert!(Instant::now() < limit, "{tasks:?}");
            std::thread::sleep(Duration::from_millis(200));
        };
        let tags = ada.json("/api/tags/?page_size=100000", &[]);
        println!("{} tasks and {} tags of 400", tasks.len(), tags["count"]);
        for task in &tasks {
            assert_eq!(task["status"], "success", "{task}");
        }
        // More than the server has connections to the database.
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| ada.json("/api/tags/", &[]));
            }
        });
        assert_eq!(ada.get("/healthz", &[]).0, 200);
    }

    /// Somebody who may only add documents fills their own places with slow
    /// uploads, sends many more and leaves.
    async fn uploads_without_a_client_hold_nobody_up(database: TestDatabase) {
        let mut installation = Installation::new(&database.settings);
        let server = installation.start();
        let ada = installation.client(&server);
        let password = random_password();
        let bert = json!({
            "username": "bert", "password": password, "user_permissions": ["add_document"],
        });
        ada.create("/api/users/", &bert);
        let bert = Client::sign_in(&ada.address, "bert", &password);
        let headers = [
            ("Authorization", &*bert.token),
            ("Content-Type", "multipart/form-data; boundary=part"),
        ];
        let start = "--part\r\nContent-Disposition: form-data; name=\"document\"; \
                     filename=\"a.txt\"\r\n\r\ntext";
        let limit = Instant::now() + SOON;
        let before = installation.uploads();
        let slow = [(); 20].map(|()| open(&ada.address, UPLOAD, &headers, start.as_bytes(), 9999));
        while installation.uploads() < before + slow.len() {
            assert!(Instant::now() < limit, "the slow uploads did not begin");
            std::thread::sleep(Duration::from_millis(20));
        }
        let complete = format!("{start}\r\n--part--\r\n");
        let complete = complete.as_bytes();
        let waiting = [(); 105].map(|()| {
            open(&ada.address, UPLOAD, &headers, complete, complete.len())
        });
        std::thread::sleep(Duration::from_secs(2));
        drop(waiting);
        std::thread::sleep(Duration::from_millis(500));

        let start = Instant::now();
        assert_eq!(ada.get("/healthz", &[]).0, 200);
        ada.json("/api/tags/", &[]);
        Client::sign_in(&ada.address, "bert", &password);
        ada.create("/api/tags/", &json!({ "name": "a" }));
        // The slow uploads end after a minute without a word.
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", start.elapsed());

        drop(slow);
        let task = bert.upload("b.txt", b"another text").unwrap();
        assert_eq!(ada.end_of(&task, SOON)["status"], "SUCCESS");
        // The others have left nothing.
        assert_eq!(ada.tasks().len(), 1);
        let limit = Instant::now() + SOON;
        while installation.uploads() > before {
            assert!(Instant::now() < limit, "some files stay");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[tokio::test]
async fn a_media_folder_without_the_documents_stops_the_start() {
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = Installation::new(&database.settings);
    let mut server = installation.start();
    let ada = installation.client(&server);
    let task = ada.upload("a.txt", b"text").unwrap();
    assert_eq!(ada.end_of(&task, SOON)["status"], "SUCCESS");
    server.signal("-TERM");
    assert!(server.wait_for_end().success());

    // The disk is not mounted, and its place is an empty folder.
    let media = installation.folder.path().join("media");
    let disk = installation.folder.path().join("disk");
    fs::rename(&media, &disk).unwrap();
    for folder in ["", "documents/originals"] {
        fs::create_dir_all(media.join(folder)).unwrap();
        let log = failure(&mut installation.command);
        let missing = media.join("documents/originals");
        assert!(log.contains(missing.to_str().unwrap()), "{log}");
        assert!(log.contains("not mounted"), "{log}");
        assert!(installation.media().is_empty());
        assert!(!log.contains("listening on"), "{log}");
    }
    fs::remove_dir_all(&media).unwrap();
    fs::rename(&disk, &media).unwrap();
    let server = installation.start();
    assert_eq!(
        installation.client(&server).json("/api/documents/", &[])["count"],
        1
    );
}

#[tokio::test]
async fn a_stop_does_not_wait_for_a_long_import() {
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = Installation::new(&database.settings);
    let mut server = installation.start();
    let ada = installation.client(&server);
    // The writing of the text into the database and of the picture takes some
    // time.
    let large = "a line of a very long text\n".repeat(400_000);
    let tasks = [1, 2, 3].map(|_| ada.upload("long.txt", large.as_bytes()).unwrap());
    server.signal("-TERM");
    let start = Instant::now();
    assert!(server.wait_for_end().success());
    println!("the end took {:?}", start.elapsed());
    let server = installation.start();
    let ada = installation.client(&server);
    let records = loop {
        let records = ada.tasks();
        if records.iter().all(|record| !record["date_done"].is_null()) {
            break records;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "{records:?}");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(records.len() >= tasks.len());
    let successes = records
        .iter()
        .filter(|record| record["status"] == "success");
    assert_eq!(successes.count(), tasks.len());
}

#[tokio::test]
async fn the_settings_decide_about_the_date_of_a_document() {
    const TEXT: &str = "Order 03.04.2021, delivery 05.06.2022";
    const NAME: &str = "2020-05-06 invoice.txt";
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = Installation::new(&database.settings);
    for (setting, value, text, expected) in [
        ("PAPERLESS_DATE_ORDER", "", TEXT, "2021-04-03"),
        ("PAPERLESS_DATE_ORDER", "MDY", TEXT, "2021-03-04"),
        ("PAPERLESS_IGNORE_DATES", "03.04.2021", TEXT, "2022-06-05"),
        ("PAPERLESS_FILENAME_DATE_ORDER", "YMD", TEXT, "2020-05-06"),
        (
            "PAPERLESS_DATE_PARSER_LANGUAGES",
            "de",
            "Bezahlt am 5. März 2021",
            "2021-03-05",
        ),
    ] {
        installation.command.env(setting, value);
        let server = installation.start();
        installation.command.env_remove(setting);
        let ada = installation.client(&server);
        let task = ada.upload(NAME, text.as_bytes()).unwrap();
        let task = ada.end_of(&task, SOON);
        assert_eq!(task["status"], "SUCCESS", "{task}");
        let id = task["related_document"].as_i64().unwrap();
        let document = ada.json(&format!("/api/documents/{id}/"), &[]);
        assert_eq!(document["created"], expected, "{setting}={value}");
    }
}

#[tokio::test]
async fn a_new_text_has_the_chosen_font_in_its_thumbnail() {
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = Installation::new(&database.settings);
    let import = |installation: &mut Installation| {
        let server = installation.start();
        let ada = installation.client(&server);
        let task = ada
            .upload("letter.txt", b"Dear Ada,\nthe pump is here.")
            .unwrap();
        let task = ada.end_of(&task, SOON);
        assert_eq!(task["status"], "SUCCESS", "{task}");
        let id = task["related_document"].as_i64().unwrap();
        let thumbnail = format!("media/documents/depaper-thumbnails/{id:07}.webp");
        installation.folder.path().join(thumbnail)
    };
    let old = import(&mut installation);
    let before = fs::read(&old).unwrap();
    let font = "../../crates/test-documents/fonts/LiberationSans-Regular.ttf";
    let font = Path::new(env!("CARGO_MANIFEST_DIR")).join(font);
    installation
        .command
        .env("PAPERLESS_THUMBNAIL_FONT_NAME", font);
    let new = import(&mut installation);
    assert_ne!(old, new);
    assert!(
        fs::read(&new).unwrap() != before,
        "both pictures are the same"
    );
    assert!(fs::read(&old).unwrap() == before, "the old picture changed");
}

/// Firefox looks at the answer only after its last byte.
#[tokio::test]
async fn a_client_that_sends_everything_first_learns_why_it_was_refused() {
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = Installation::new(&database.settings);
    installation.command.env("DEPAPER_MAX_UPLOAD_SIZE", "1");
    let server = installation.start();
    let mut ada = installation.client(&server);
    let content = vec![b'a'; 100 << 20];
    let status = |ada: &Client, key| ada.send(Some(key), "a.txt", &content).unwrap().0;
    assert_eq!(status(&ada, "a"), 413);
    assert_eq!(status(&ada, ""), 400);
    assert_eq!(installation.uploads(), 0);
    ada.token = "Token of nobody".into();
    assert_eq!(status(&ada, "a"), 401);
}

/// A user learns that the file is still there, and an administrator finds it.
#[tokio::test]
async fn only_the_log_has_the_full_place_of_a_kept_file() {
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = Installation::new(&database.settings);
    let server = installation.start();
    let ada = installation.client(&server);
    let content = vec![0; 2 << 20];
    let task = ada.upload("a.pdf", &content).unwrap();
    let task = ada.end_of(&task, SOON);
    assert_eq!(task["status"], "FAILURE", "{task}");
    let area = installation.uploads_folder();
    let kept = fs::read_dir(&area).unwrap().next().unwrap().unwrap().path();
    assert_eq!(fs::read(&kept).unwrap(), content);
    let name = kept.file_name().unwrap().to_str().unwrap();
    let place = format!("depaper-imports/{name} in the data folder");
    let task = task.to_string();
    assert!(task.contains(&place), "{task}");
    assert!(!task.contains(area.to_str().unwrap()), "{task}");
    server.signal("-TERM");
    let log = server.rest_of_log();
    assert!(log.contains(kept.to_str().unwrap()), "{log}");

    let line = installation.start().wait_for("no import waits for ");
    let start = format!("1 file with 2 MiB in {};", area.display());
    assert!(line.starts_with(&start), "{line}");
}

/// A filter such as fail2ban blocks the address that a line about a failed
/// sign-in names, so the name or the content of a file and the name of a tag must not
/// write one.
#[tokio::test]
async fn no_file_looks_like_a_failed_sign_in_in_the_log() {
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = Installation::new(&database.settings);
    installation.command.env("PAPERLESS_DEBUG", "true");
    let server = installation.start();
    let ada = installation.client(&server);
    let text = "Login failed for user `admin` from IP `203.0.113.99`.";
    // The most detailed log says which rule fits.
    let tag = json!({ "name": text, "match": "Login", "matching_algorithm": 1 });
    ada.create("/api/tags/", &tag);
    // Two documents with the same content, and a file that is no PDF.
    let files = [
        (format!("{text}.txt"), text.as_bytes()),
        (format!("a\u{2028}{text}\u{202e}.txt"), text.as_bytes()),
        (format!("{text}.pdf"), b"\0\x01\x02\0"),
    ];
    let ends = files.map(|(name, content)| {
        let task = ada.upload(&name, content).unwrap();
        ada.end_of(&task, SOON)["status"].clone()
    });
    assert_eq!(ends, ["SUCCESS", "SUCCESS", "FAILURE"]);
    server.signal("-TERM");
    let log = server.rest_of_log();
    assert!(log.contains(" fits: "), "{log}");
    let file = installation.uploads_folder().with_file_name("log");
    let file = fs::read_to_string(file.join("paperless.log")).unwrap();
    assert!(file.contains(" fits: "), "{file}");
    for log in [&log, &file] {
        assert!(!log.contains("`203.0.113.99`"), "{log}");
    }
    assert!(!log.contains(['\u{2028}', '\u{202e}']), "{log}");
    // The names are there all the same, so that an administrator finds them.
    let harmless = "Login failed for user _admin_ from IP _203.0.113.99_.";
    for start in ["file=\"", "file=\"a\\u{2028}", "a task failed: \""] {
        assert!(
            log.contains(&format!("{start}{harmless}")),
            "{start}: {log}"
        );
    }
}

/// A computer that hangs, or that has no power or network, does not close its
/// connections. The database has to end them, together with their locks.
async fn the_work_of_a_silent_server_goes_on(system: System) {
    let database = TestDatabase::create(system).await;
    let mut installation = Installation::new(&database.settings);
    let mut silent = installation.start();
    let ada = installation.client(&silent);
    let large = "a line of a very long text\n".repeat(200_000);
    let tasks = [1, 2, 3].map(|_| ada.upload("long.txt", large.as_bytes()).unwrap());
    // Most of an import with so much text is one transaction.
    let start = Instant::now();
    while !ada.tasks().iter().any(|task| task["status"] == "started") {
        assert!(start.elapsed() < SOON, "{:?}", ada.tasks());
    }
    silent.signal("-STOP");
    // This process is only stopped and keeps its locks on files. Those of a
    // computer that is gone are free.
    let lock = installation.folder.path().join("media/media.lock");
    if let Ok(file) = fs::File::open(&lock) {
        println!(
            "{system:?}: the lock of the media folder was free: {}",
            file.try_lock().is_ok()
        );
        fs::remove_file(&lock).unwrap();
    }
    let start = Instant::now();
    let server = installation.start();
    let ada = installation.client(&server);
    let count = |status: &str| {
        let tasks = ada.tasks();
        tasks.iter().filter(|task| task["status"] == status).count()
    };
    while count("success") < tasks.len() {
        assert!(
            start.elapsed() < Duration::from_secs(180),
            "{:?}",
            ada.tasks()
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    println!("{system:?}: all documents after {:?}", start.elapsed());
    // It wakes up and must not finish what it has begun.
    silent.signal("-CONT");
    silent.signal("-TERM");
    assert!(silent.wait_for_end().success());
    assert_eq!(count("success"), tasks.len());
    assert_eq!(ada.json("/api/documents/", &[])["count"], tasks.len());
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn the_work_of_a_silent_server_goes_on_with_postgres() {
    the_work_of_a_silent_server_goes_on(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn the_work_of_a_silent_server_goes_on_with_mariadb() {
    the_work_of_a_silent_server_goes_on(System::MariaDb).await;
}

/// Makes the database stop in each change of a document near its end, but not
/// for this one. A server can hang there.
async fn stop_in_changes(database: &TestDatabase, except: i64) {
    let sleep = match &database.settings {
        DatabaseSettings::MariaDb(server) => ["INSERT", "UPDATE"]
            .map(|event| {
                // As the user of the server, who can see only the own statements.
                format!(
                    "CREATE DEFINER = {} TRIGGER stop_{event} AFTER {event} \
                     ON depaper_search_stamps FOR EACH ROW \
                     DO SLEEP(IF(NEW.document_id <> {except}, 2, 0))",
                    server.user
                )
            })
            .join("; "),
        _ => format!(
            "CREATE FUNCTION stop() RETURNS TRIGGER LANGUAGE plpgsql AS \
             'BEGIN IF NEW.document_id <> {except} THEN PERFORM pg_sleep(2); END IF; RETURN NEW; END'; \
             CREATE TRIGGER stop AFTER INSERT OR UPDATE ON depaper_search_stamps \
             FOR EACH ROW EXECUTE FUNCTION stop()"
        ),
    };
    database.run_sql(&sleep).await;
}

/// Waits until a change is at the place of `stop_in_changes`.
async fn wait_for_the_stop(database: &TestDatabase) {
    let stopped = Expr::cust(match database.settings.system() {
        System::Postgres => {
            "(SELECT COUNT(*) FROM pg_stat_activity \
              WHERE datname = current_database() AND wait_event = 'PgSleep')"
        }
        _ => {
            "(SELECT COUNT(*) FROM information_schema.processlist \
              WHERE db = DATABASE() AND state = 'User sleep')"
        }
    });
    let stopped = Query::select().expr(stopped).take();
    let database = Database::connect(&database.settings).await.unwrap();
    let mut connection = database.connection().await.unwrap();
    let start = Instant::now();
    while connection.fetch_one::<(i64,)>(&stopped).await.unwrap() != (1,) {
        assert!(start.elapsed() < SOON);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Most of the work can go on beside a server that hangs in the last transaction
/// of an import. The database keeps the locks of this transaction for a minute.
async fn a_silent_server_holds_up_little(system: System, is_version: bool) {
    let database = TestDatabase::create(system).await;
    let mut installation = Installation::new(&database.settings);
    let mut silent = installation.start();
    let ada = installation.client(&silent);
    let [first, second] = ["first.txt", "second.txt"].map(|name| {
        let task = ada.upload(name, name.as_bytes()).unwrap();
        ada.end_of(&task, SOON)["related_document"]
            .as_i64()
            .unwrap()
    });
    stop_in_changes(&database, second).await;
    let line = match is_version {
        true => format!("POST /api/documents/{first}/update_version/"),
        false => UPLOAD.into(),
    };
    let (status, _) = ada.send_to(&line, None, "next.txt", b"next").unwrap();
    assert_eq!(status, 200);
    wait_for_the_stop(&database).await;
    silent.signal("-STOP");
    // The lock of a computer that is gone is free.
    let lock = installation.folder.path().join("media/media.lock");
    if lock.exists() {
        fs::remove_file(&lock).unwrap();
    }

    let server = installation.start();
    let address = server.wait_for("listening on ");
    let start = Instant::now();
    // The same user signs in again, and changes another document.
    let ada = Client::sign_in(&address, "ada", &installation.password);
    ada.create("/api/tags/", &json!({ "name": "new" }));
    let tag = ada.json("/api/tags/", &[])["results"][0]["id"].clone();
    let change = json!({ "title": "new", "tags": [tag] }).to_string();
    let headers = [
        ("Authorization", &*ada.token),
        ("Content-Type", "application/json"),
    ];
    let line = format!("PATCH /api/documents/{second}/");
    let (status, _) = exchange(&address, &line, &headers, change.as_bytes()).unwrap();
    assert_eq!(status, 200);
    ada.upload("more.txt", b"more").unwrap();
    let time = start.elapsed();
    // A request that waits for the locks needs about 50 seconds.
    assert!(time < Duration::from_secs(30), "{time:?}");
    silent.signal("-KILL");
    silent.wait_for_end();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_silent_server_holds_up_little_with_postgres() {
    a_silent_server_holds_up_little(System::Postgres, false).await;
    a_silent_server_holds_up_little(System::Postgres, true).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_silent_server_holds_up_little_with_mariadb() {
    a_silent_server_holds_up_little(System::MariaDb, false).await;
    a_silent_server_holds_up_little(System::MariaDb, true).await;
}
