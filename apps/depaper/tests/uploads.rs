//! The upload of a document, and how a client follows its import.

#[path = "../../../crates/http/tests/common/mod.rs"]
mod common;

use common::{Answer, NewDocument, NewFile, Part, Server, TestDatabase, User, file, grants, text};
use depaper_database::sea_query::{Alias, Order, Query};
use depaper_test_documents::mail;
use depaper_test_documents::office::{self, compound_file, pack};
use serde_json::{Value, json};

const PATH: &str = "/api/documents/post_document/";
const TEXT: &[u8] = b"A letter with some words.\n";

async fn upload(user: &User<'_>, parts: &[Part<'_>]) -> Answer {
    user.request("POST", PATH).parts(parts).send().await
}

async fn upload_with_key(user: &User<'_>, key: impl AsRef<[u8]>, parts: &[Part<'_>]) -> Answer {
    let request = user.request("POST", PATH).header("idempotency-key", key);
    request.parts(parts).send().await
}

/// Bytes without any order, so no program knows a type for them.
fn noise() -> Vec<u8> {
    let bytes = (1..600u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 13).to_le_bytes()[0]);
    // The prefix 00 01 02 00 identifies a PNF file to file 5.41.
    [0, 254, 2, 0].into_iter().chain(bytes).collect()
}

/// The records of all tasks, as the queue sees them.
async fn tasks(server: &Server) -> Vec<(String, String, Value)> {
    let read = Query::select()
        .columns(["task_id", "trigger_source", "input"].map(Alias::new))
        .from(Alias::new("depaper_tasks"))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    let mut connection = server.test.database.connection().await.unwrap();
    let rows: Vec<(String, String, String)> = connection.fetch_all(&read).await.unwrap();
    let rows = rows.into_iter();
    rows.map(|(id, trigger, input)| (id, trigger, serde_json::from_str(&input).unwrap()))
        .collect()
}

/// Adds as many imports as can wait for one user.
async fn fill_the_queue(server: &Server, user: i64) {
    // These are 10,000 tasks.
    assert_eq!(depaper_core::MOST_WAITING, 10_000);
    let digits: String = (1..10)
        .map(|digit| format!("UNION ALL SELECT {digit} "))
        .collect();
    let tasks = format!(
        "INSERT INTO depaper_tasks (task_id, kind, trigger_source, status, created_at, input, \
         attempt, is_acknowledged, owner_id) \
         WITH d AS (SELECT 0 AS i {digits}) \
         SELECT CONCAT('waits-', a.i, b.i, c.i, d.i), 'consume_file', 'api_upload', \
         'pending', 0, '{{}}', 1, FALSE, {user} FROM d AS a, d AS b, d AS c, d"
    );
    server.test.sql(&tasks).await;
}

on_every_system! {
    async fn an_upload_waits_for_its_import(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &["add_document"]).await;
        let answer = upload(&ada, &[file("letter.txt", TEXT)]).await;
        let id = answer.ok().as_str().unwrap();
        assert_eq!(uuid::Uuid::parse_str(id).unwrap().to_string(), id);
        assert_eq!(answer.header("allow"), "POST, OPTIONS");
        assert_eq!(server.waiting_files(), [TEXT]);

        let tasks = tasks(&server).await;
        let [(task_id, trigger, input)] = &tasks[..] else {
            panic!("{tasks:?}");
        };
        assert_eq!((task_id.as_str(), trigger.as_str()), (id, "api_upload"));
        let expected = json!({
            "filename": "letter.txt",
            "mime_type": "text/plain",
            "overrides": {
                "filename": "letter.txt",
                "owner_id": ada.id,
                "remote_ocr": false,
                "skip_asn_if_exists": false,
            },
        });
        assert_eq!(*input, expected);
    }

    async fn an_upload_can_have_values(database: TestDatabase) {
        let server = Server::new(database).await;
        let labels = ["view_tag", "add_document", "view_correspondent", "view_customfield"];
        let ada = server.user("ada", &labels).await;
        let mut tags = Vec::new();
        for name in ["paid", "travel"] {
            tags.push(server.test.tag(name, None).await);
        }
        for (id, kind) in [(1, "integer"), (5, "string")] {
            server.test.sql(&format!(
                "INSERT INTO depaper_custom_fields (id, name, name_sort, name_fold, data_type, \
                 created_at) VALUES ({id}, 'field {id}', 'field {id}', 'field {id}', '{kind}', 0)"
            )).await;
        }
        let tag_texts: Vec<_> = tags.iter().map(ToString::to_string).collect();
        let long = "ü".repeat(200);
        // The file does not have to be the last part.
        let answer = upload(&ada, &[
            text("title", &long),
            file("../../a/b.txt", TEXT),
            text("created", "2019-05-06T23:00:00Z"),
            text("tags", &tag_texts[0]),
            text("tags", &tag_texts[1]),
            text("correspondent", ""),
            text("archive_serial_number", "900"),
            text("custom_fields", r#"{"1": 42, "5": null}"#),
            text("from_webui", "true"),
            text("owner", "4711"),
        ]).await;
        answer.ok();
        let (_, trigger, input) = tasks(&server).await.pop().unwrap();
        assert_eq!(trigger, "web_ui");
        assert_eq!(input["filename"], "b.txt");
        let expected = json!({
            "filename": "b.txt",
            "owner_id": ada.id,
            "title": long,
            "created": "2019-05-06",
            "tag_ids": tags,
            "asn": 900,
            "custom_fields": { "1": 42, "5": null },
            "remote_ocr": false,
            "skip_asn_if_exists": false,
        });
        assert_eq!(input["overrides"], expected);

        let other_file = vec![b'x'; 3 * 1024 * 1024];
        let other_file = Part { name: "something", file: Some("large.bin"), content: &other_file };
        upload(&ada, &[other_file, file("d.txt", TEXT), text("custom_fields", "null")]).await.ok();
        upload(&ada, &[file("c.txt", TEXT), text("custom_fields", "[5, 1]")]).await.ok();
        let (_, _, input) = tasks(&server).await.pop().unwrap();
        assert_eq!(input["overrides"]["custom_fields"], json!({ "1": null, "5": null }));
    }

    async fn a_refused_upload_leaves_nothing(database: TestDatabase) {
        let mut server = Server::new(database).await;
        {
            let ada = server.user("ada", &["add_document", "view_tag", "view_customfield"]).await;
            let good = file("letter.txt", TEXT);
            let noise = noise();
            for (parts, field) in [
                (vec![], "document"),
                (vec![text("title", "no file")], "document"),
                (vec![text("document", "a text and no file")], "document"),
                (vec![good, good], "document"),
                (vec![file("empty.txt", b"")], "document"),
                (vec![file("", b"")], "document"),
                (vec![file("", TEXT)], "document"),
                (vec![file("x.bin", &noise)], "document"),
                (vec![file("x.PDF", &noise)], "document"),
                (vec![good, text("tags", "4711")], "tags"),
                (vec![good, text("correspondent", "4711")], "correspondent"),
                (vec![good, text("document_type", "abc")], "document_type"),
                (vec![good, text("storage_path", "4711")], "storage_path"),
                (vec![good, text("created", "garbage")], "created"),
                (vec![good, text("archive_serial_number", "-1")], "archive_serial_number"),
                (vec![good, text("archive_serial_number", "4294967296")], "archive_serial_number"),
                (vec![good, text("custom_fields", "[4711]")], "custom_fields"),
                (vec![good, text("custom_fields", "[\"a\"]")], "custom_fields"),
                (vec![good, text("custom_fields", "{")], "custom_fields"),
                (vec![good, text("custom_fields", "7")], "custom_fields"),
            ] {
                upload(&ada, &parts).await.wrong(&[field]);
            }
            let json = json!({ "title": "no form" });
            ada.send("POST", PATH, json).await.refused(415);
            ada.request("POST", PATH).send().await.wrong(&["document"]);
            let cut = "--x\r\nContent-Disposition: form-data; name=\"document\"; filename=\"a\"\r\n\r\nabc";
            let cut = ada.request("POST", PATH).content("multipart/form-data; boundary=x", cut);
            cut.send().await.refused(400);
            let no_border = ada.request("POST", PATH).content("multipart/form-data", "a");
            no_border.send().await.refused(400);
            let large = "x".repeat(1024 * 1024 + 1);
            upload(&ada, &[good, text("title", &large)]).await.refused(413);
            // Names need memory too, and so does an empty field without one.
            let name = "x".repeat(1000);
            upload(&ada, &vec![text(&name, ""); 1100]).await.refused(413);
            upload(&ada, &vec![Part { name: "a", file: Some(&name), content: b"" }; 1100]).await.refused(413);
            upload(&ada, &vec![text("", ""); 11_000]).await.refused(413);
            let no_border = ada.request("POST", PATH).content("multipart/form-data; boundary=x", &large);
            no_border.send().await.refused(413);

            let bert = server.user("bert", &["view_document"]).await;
            upload(&bert, &[good]).await.refused(403);
            server.request("POST", PATH).parts(&[good]).send().await.refused(401);
        }
        server.limit_uploads(TEXT.len() as u64 - 1);
        {
            let carl = server.user("carl", &["add_document"]).await;
            upload(&carl, &[file("letter.txt", TEXT)]).await.refused(413);
            upload(&carl, &[file("letter.txt", &TEXT[1..])]).await.ok();
        }
        assert_eq!(tasks(&server).await.len(), 1);
        assert_eq!(server.waiting_files(), [&TEXT[1..]]);
    }

    async fn a_file_that_can_be_a_damaged_pdf_is_accepted(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &["add_document"]).await;
        let noise = noise();
        upload(&ada, &[file("x.pdf", &noise)]).await.ok();
        let (_, _, input) = tasks(&server).await.pop().unwrap();
        assert_eq!(input["mime_type"], "application/octet-stream");
        // The name does not decide what a file is.
        upload(&ada, &[file("y.pdf", TEXT)]).await.ok();
        let (_, _, input) = tasks(&server).await.pop().unwrap();
        assert_eq!(input["mime_type"], "text/plain");
    }

    /// A person finds out at once, and not later from the list of the tasks.
    async fn an_office_file_that_cannot_be_imported_is_refused_with_its_reason(
        database: TestDatabase
    ) {
        let mut server = Server::new(database).await;
        let letter = pack(&office::docx().parts);
        {
            let ada = server.user("ada", &["add_document"]).await;
            let secret = compound_file("EncryptedPackage", b"");
            let answer = upload(&ada, &[file("secret.docx", &secret)]).await;
            answer.wrong(&["document"]);
            assert!(answer.text.contains("needs a password."), "{}", answer.text);
            upload(&ada, &[file("letter.docx", &letter)]).await.ok();
        }
        assert_eq!(tasks(&server).await.len(), 1);
        server.refuse_office_files();
        let bert = server.user("bert", &["add_document"]).await;
        let answer = upload(&bert, &[file("letter.docx", &letter)]).await;
        answer.wrong(&["document"]);
        assert!(answer.text.contains("wordprocessingml.document.\""), "{}", answer.text);
    }

    async fn a_mail_is_accepted_whatever_the_setting_for_office_files_says(database: TestDatabase) {
        let mut server = Server::new(database).await;
        server.refuse_office_files();
        let ada = server.user("ada", &["add_document"]).await;
        upload(&ada, &[file("order.eml", &mail::order())]).await.ok();
        let (_, _, input) = tasks(&server).await.pop().unwrap();
        assert_eq!(input["mime_type"], "message/rfc822");
    }

    async fn the_queue_of_one_user_has_an_end(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &["add_document"]).await;
        let bert = server.user("bert", &["add_document"]).await;
        fill_the_queue(&server, ada.id).await;
        let refused = upload(&ada, &[file("letter.txt", TEXT)]).await;
        refused.refused(429);
        assert!(!refused.header("retry-after").is_empty());
        upload(&bert, &[file("letter.txt", TEXT)]).await.ok();
        assert_eq!(server.waiting_files(), [TEXT]);
    }

    async fn a_repeated_upload_adds_nothing(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &["add_document"]).await;
        let bert = server.user("bert", &["add_document"]).await;
        let letter = [file("letter.txt", TEXT)];
        let first = upload_with_key(&ada, "a", &letter).await.ok().clone();
        // The file counts, and not its name or the values.
        for parts in [&letter[..], &[file("What now?.txt", TEXT), text("tags", "4711")]] {
            assert_eq!(*upload_with_key(&ada, "a", parts).await.ok(), first);
        }
        assert_eq!(server.waiting_files(), [TEXT]);

        // Another key, no key and another user are independent.
        let mut all = vec![first.clone()];
        for (user, key) in [(&ada, Some("A")), (&ada, None), (&ada, None), (&bert, Some("a"))] {
            let answer = match key {
                Some(key) => upload_with_key(user, key, &letter).await,
                None => upload(user, &letter).await,
            };
            assert!(!all.contains(answer.ok()));
            all.push(answer.ok().clone());
        }
        assert_eq!(tasks(&server).await.len(), all.len());
        assert_eq!(server.waiting_files().len(), all.len());

        // The import has ended, with a success or a failure.
        for status in ["success", "failure"] {
            server.test.sql(&format!("UPDATE depaper_tasks SET status = '{status}'")).await;
            assert_eq!(*upload_with_key(&ada, "a", &letter).await.ok(), first);
        }
    }

    async fn a_key_belongs_to_one_file(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &["add_document"]).await;
        let first = upload_with_key(&ada, "a", &[file("letter.txt", TEXT)]).await.ok().clone();
        for other in [&TEXT[1..], b"Another letter."] {
            let answer = upload_with_key(&ada, "a", &[file("letter.txt", other)]).await;
            answer.refused(422);
        }
        assert_eq!(server.waiting_files(), [TEXT]);
        // A refused upload does not use up its key.
        let noise = noise();
        upload_with_key(&ada, "b", &[file("x.bin", &noise)]).await.wrong(&["document"]);
        let second = upload_with_key(&ada, "b", &[file("letter.txt", TEXT)]).await.ok().clone();
        assert_ne!(first, second);
        assert_eq!(tasks(&server).await.len(), 2);
    }

    async fn uploads_with_one_key_at_the_same_moment_are_one(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &["add_document"]).await;
        for round in 0..10 {
            let key = format!("key-{round}");
            let content = format!("Letter {round}.");
            let letter = [file("letter.txt", content.as_bytes())];
            let uploads = (0..8).map(|_| upload_with_key(&ada, &key, &letter));
            let answers = futures_util::future::join_all(uploads).await;
            let first = answers[0].ok();
            assert!(answers.iter().all(|answer| answer.ok() == first), "{round}");
        }
        assert_eq!(tasks(&server).await.len(), 10);
        assert_eq!(server.waiting_files().len(), 10);
    }

    async fn a_repeated_upload_needs_no_place(database: TestDatabase) {
        let mut server = Server::new(database).await;
        let letter = [file("letter.txt", TEXT)];
        {
            let ada = server.user("ada", &["add_document"]).await;
            let first = upload_with_key(&ada, "a", &letter).await.ok().clone();
            fill_the_queue(&server, ada.id).await;
            upload_with_key(&ada, "b", &letter).await.refused(429);
            assert_eq!(*upload_with_key(&ada, "a", &letter).await.ok(), first);
        }
        // The limit holds for a known key too. The content cannot be the same.
        server.limit_uploads(TEXT.len() as u64);
        let carl = server.user("carl", &["add_document"]).await;
        upload_with_key(&carl, "a", &letter).await.ok();
        let large = [TEXT, b"."].concat();
        upload_with_key(&carl, "a", &[file("letter.txt", &large)]).await.refused(413);
    }

    /// A browser can lose the bytes of a file and send the rest of the form.
    async fn a_file_that_is_not_complete_is_refused_before_its_key(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &["add_document"]).await;
        let size = TEXT.len().to_string();
        let whole = [file("letter.txt", TEXT), text("file_size", &size)];
        let with_size = |content| [text("file_size", &size), file("letter.txt", content)];
        let longer = [TEXT, b"."].concat();
        let wrong = [b"", &TEXT[..9], &longer];

        for content in wrong {
            let answer = upload_with_key(&ada, "a", &with_size(content)).await;
            let problem = format!("The file has {} bytes and not {size}.", content.len());
            answer.wrong(&["file_size"]);
            assert_eq!(answer.json["file_size"], json!([problem]));
        }
        assert!(tasks(&server).await.is_empty());
        assert!(server.waiting_files().is_empty());

        let first = upload_with_key(&ada, "a", &whole).await.ok().clone();
        for content in wrong {
            upload_with_key(&ada, "a", &with_size(content)).await.wrong(&["file_size"]);
        }
        assert_eq!(*upload_with_key(&ada, "a", &whole).await.ok(), first);
        assert_eq!(server.waiting_files(), [TEXT]);

        upload(&ada, &whole).await.ok();
        for size in ["-1", "many", "1.5"] {
            let parts = [file("letter.txt", TEXT), text("file_size", size)];
            upload(&ada, &parts).await.wrong(&["file_size"]);
        }
        assert_eq!(tasks(&server).await.len(), 2);
    }

    async fn a_wrong_key_has_a_clear_answer(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &["add_document"]).await;
        let letter = [file("letter.txt", TEXT)];
        let (longest, too_long) = ("x".repeat(255), "x".repeat(256));
        for key in ["", " ", "a b", "ü", "a\tb", &too_long] {
            let answer = upload_with_key(&ada, key, &letter).await;
            answer.refused(400);
            assert!(answer.text.contains("Idempotency-Key"), "{key:?}: {}", answer.text);
        }
        let twice = ada.request("POST", PATH).header("idempotency-key", "a");
        let twice = twice.header("idempotency-key", "a").parts(&letter);
        twice.send().await.refused(400);
        assert!(tasks(&server).await.is_empty());
        assert!(server.waiting_files().is_empty());
        for key in [&*longest, "\"8e03978e-40d5-43e8-bc93-6894a57f9324\""] {
            upload_with_key(&ada, key, &letter).await.ok();
        }
    }

    async fn an_upload_can_require_the_document_it_started_with(database: TestDatabase) {
        let server = Server::new(database).await;
        let rights = ["add_document", "change_document", "view_document"];
        let ada = server.user("ada", &rights).await;
        let root = NewDocument::default().insert(&server.test.database).await;
        // A document joined into another one keeps its number as a file.
        let moved = NewFile::default().insert_version(&server.test.database, root).await;
        let upload = async |document: i64| {
            let path = format!("/api/documents/{document}/versions/add/");
            ada.request("POST", &path).parts(&[file("a.txt", TEXT)]).send().await
        };
        upload(moved).await.refused(404);
        assert!(tasks(&server).await.is_empty());
        assert!(server.waiting_files().is_empty());
        upload(root).await.ok();
        assert_eq!(tasks(&server).await.len(), 1);
        assert_eq!(server.waiting_files(), [TEXT]);
    }

    async fn a_file_becomes_a_version_of_a_document(database: TestDatabase) {
        let server = Server::new(database).await;
        let rights = ["add_document", "change_document", "view_document"];
        let ada = server.user("ada", &rights).await;
        let main = NewDocument::default().insert(&server.test.database).await;
        let second = NewFile::default().insert_version(&server.test.database, main).await;
        let upload = async |document: i64, parts: &[Part<'_>]| {
            let path = format!("/api/documents/{document}/update_version/");
            ada.request("POST", &path).parts(parts).send().await
        };
        // A path with a version stands for the document.
        for (document, label) in [(main, Some("  third  ")), (second, None), (main, Some(" "))] {
            let label = label.map(|label| text("version_label", label));
            let parts: Vec<_> = [file("a.txt", TEXT)].into_iter().chain(label).collect();
            let answer = upload(document, &parts).await;
            uuid::Uuid::parse_str(answer.ok().as_str().unwrap()).unwrap();
        }
        assert_eq!(server.waiting_files(), [TEXT; 3]);
        let tasks = tasks(&server).await;
        for ((_, trigger, input), label) in tasks.iter().zip([json!("third"), json!(null), json!(null)]) {
            assert_eq!(trigger, "web_ui");
            assert_eq!(input["overrides"]["version_label"], label, "{input}");
            assert_eq!(input["overrides"]["actor_id"], ada.id, "{input}");
        }

        let long = "x".repeat(65);
        upload(main, &[file("a.txt", TEXT), text("version_label", &long)]).await.wrong(&["version_label"]);
        upload(main, &[text("version_label", "x")]).await.wrong(&["document"]);
        upload(main, &[file("a.bin", &noise())]).await.wrong(&["document"]);
        upload(99, &[file("a.txt", TEXT)]).await.refused(404);
        assert_eq!(server.waiting_files().len(), 3);
    }

    async fn a_version_needs_two_permissions_and_the_right_for_the_document(database: TestDatabase) {
        let server = Server::new(database).await;
        let owner = server.user("anna", &[]).await;
        let new = NewDocument { owner: Some(owner.id), ..Default::default() };
        let id = new.insert(&server.test.database).await;
        let path = format!("/api/documents/{id}/update_version/");
        let parts = [file("a.txt", TEXT)];
        server.request("POST", &path).parts(&parts).send().await.refused(401);
        let admin = server.superuser("admin").await;
        for (name, rights, status) in [
            ("bert", &["change_document", "view_document"][..], 403),
            ("carl", &["add_document", "view_document"], 403),
            ("dora", &["add_document", "change_document", "view_document"], 200),
        ] {
            let user = server.user(name, rights).await;
            let send = async || user.request("POST", &path).parts(&parts).send().await;
            send().await.refused(403);
            let share = json!({ "set_permissions": grants(&[], &[user.id]) });
            admin.send("PATCH", &format!("/api/documents/{id}/"), share).await.ok();
            assert_eq!(send().await.status, status, "{name}");
        }
        let nameless = [file("", TEXT)];
        admin.request("POST", &path).parts(&nameless).send().await.wrong(&["document"]);
        assert_eq!(server.waiting_files().len(), 1);
    }
}
