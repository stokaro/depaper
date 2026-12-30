//! Imports: what a file becomes, and what is left of it after a failure.
//!
//! These tests use text files, because they need no engine. `engines.rs` has
//! the ones for PDF files and pictures.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;
#[path = "../../../crates/core/tests/common/log.rs"]
mod log;

use std::collections::BTreeSet;
use std::fs;
use std::future::poll_fn;
use std::pin::pin;
use std::task::Poll;
use std::time::Duration;

use common::{TestDatabase, named, owned_by};
use depaper_core::{
    Actor, Correspondent, Date, Error, ImportValues, Month, SharingInput, Tag, TagInput, Trash,
    User, UserInput,
};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Order, Query};
use depaper_database::{PathColumn, System};
use depaper_storage::{Folder, Identity, MediaStore};
use importer::{Importer, is_gone, upload};
use log::Log;
use serde_json::{Value, json};

const UPLOADER: [&str; 5] = [
    "add_document",
    "view_document",
    "change_document",
    "view_tag",
    "view_correspondent",
];

#[tokio::test]
async fn logo_checks_have_their_own_place() {
    let mut importer = Importer::new(TestDatabase::create(System::Sqlite).await).await;
    let (held, started) = (importer.path("hold-logo"), importer.path("started-logos"));
    fs::write(&held, "").unwrap();
    importer.before_programs(&format!(
        "if [ -f sent ]; then echo >> '{}'; while [ -e '{}' ]; do sleep 0.05; done; fi",
        started.display(),
        held.display(),
    ));
    let (admin, _) = importer
        .test
        .user("logo", &["change_applicationconfiguration"])
        .await;
    let admin = importer.test.actor(admin).await;
    let (uploader, _) = importer.test.user("uploader", &UPLOADER).await;
    let uploader = importer.test.actor(uploader).await;
    let working = importer.start().await;
    let mut logos = tokio::task::JoinSet::new();
    for number in 0..16 {
        let (imports, admin) = (working.imports.clone(), admin.clone());
        logos.spawn(async move {
            let input = depaper_core::ConfigurationInput {
                logo: Some(depaper_core::NewLogo {
                    name: format!("logo-{number}.svg"),
                    content: br#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><rect width="2" height="2"/></svg>"#.to_vec(),
                }),
                ..Default::default()
            };
            imports.change_configuration(&admin, input).await
        });
    }
    tokio::time::timeout(Duration::from_secs(3), async {
        while !started.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let accepted = tokio::time::timeout(
        Duration::from_secs(1),
        working.upload(
            &uploader,
            "a.txt",
            b"Ordinary document",
            ImportValues::default(),
        ),
    )
    .await;
    let ready = if let Ok(Ok(task)) = &accepted {
        tokio::time::timeout(Duration::from_secs(3), importer.end_of(task))
            .await
            .ok()
    } else {
        None
    };
    let starting = fs::read_to_string(&started).unwrap().lines().count();
    fs::remove_file(held).unwrap();
    assert_eq!(starting, 1);
    assert!(
        matches!(ready, Some(record) if record.status == "success"),
        "{accepted:?}"
    );
    while let Some(answer) = logos.join_next().await {
        answer.unwrap().unwrap();
    }
    working.stop().await;
}

fn day(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).unwrap()
}

/// Polls a future a few times and drops it, as the end of the server does.
/// Returns whether it was ready before.
async fn abandon(work: impl Future, polls: usize) -> bool {
    let mut work = pin!(work);
    for _ in 0..polls {
        let poll = poll_fn(|context| Poll::Ready(work.as_mut().poll(context).is_ready()));
        if poll.await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    false
}

on_every_system! {
    /// What an interrupted import has left must not stay because of another one.
    async fn a_note_that_nobody_can_delete_does_not_stop_the_others(database: TestDatabase) {
        const TABLE: &str = "depaper_unfinished_imports";
        let importer = Importer::new(database).await;
        let media = MediaStore::open(&importer.path("media")).unwrap();
        let area = importer.path("data/depaper-imports");
        fs::create_dir_all(&area).unwrap();
        // The files of an import go only while their source is there.
        let source = area.join("source");
        fs::write(&source, "the source").unwrap();
        let source = Identity::of(&fs::metadata(source).unwrap());
        let left = async |task: i64| {
            let name = format!("{task:07}.txt");
            fs::write(media.folder(Folder::Originals).join(&name), format!("left by {task}")).unwrap();
            let (identity, _) = media.read_identity(Folder::Originals, &name).unwrap();
            let note = json!({
                "source": { "file": "source" },
                "identity": source.as_str(),
                "delete_source": false,
                "files": [["originals", name, identity.as_str()]],
            });
            importer.test.sql(&format!(
                "INSERT INTO {TABLE} (task_id, note) VALUES ({task}, '{note}')"
            )).await;
            media.folder(Folder::Originals).join(name)
        };
        let mut files = Vec::new();
        for task in [801, 802, 803] {
            files.push(left(task).await);
        }
        importer.test.refuse("DELETE", TABLE, "OLD.task_id = 801").await;
        let log = Log::start();
        let working = importer.start().await;
        let is_named = || log.lines("the unfinished import 801 now").len();
        // Each import begins with what the last ones left.
        let task = working.consume(&importer.file("first.txt", b"first")).await;
        assert_eq!(importer.end_of(&task).await.status, "success");
        assert!(files.iter().all(|file| !file.exists()));
        assert_eq!(importer.notes().await, [801]);
        assert!(is_named() > 0);
        importer.test.refuse_nothing(TABLE).await;
        let task = working.consume(&importer.file("second.txt", b"second")).await;
        assert_eq!(importer.end_of(&task).await.status, "success");
        assert!(importer.is_tidy().await);
        working.stop().await;
    }

    /// The client does not know whether the file has arrived. But if there is
    /// a task, it has its file.
    async fn an_upload_that_ends_in_the_middle_leaves_no_task_without_its_file(
        database: TestDatabase
    ) {
        let importer = Importer::new(database).await;
        let imports = importer.imports();
        let (mut polls, mut complete) = (0, 0);
        while complete < 3 {
            polls += 1 + polls / 10;
            let content = format!("the file after {polls} polls");
            let name = format!("{polls}.txt");
            let upload = async {
                let (system, values) = (Actor::system(), ImportValues::default());
                let task = upload(&imports, &system, &name, content.as_bytes(), values).await;
                task.unwrap();
            };
            complete += i32::from(abandon(upload, polls).await);
            // The connection to the database comes back.
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let working = importer.start().await;
        let tasks = importer.records().await;
        println!("{} tasks after at most {polls} polls", tasks.len());
        for (task, _) in &tasks {
            let record = importer.end_of(task).await;
            assert_eq!(record.status, "success", "{record:?}");
        }
        assert!(importer.is_tidy().await);
        working.stop().await;
        assert_eq!(importer.files("data"), [""; 0]);
    }
}

on_every_system! {
    async fn a_long_text_keeps_its_original_spelling_and_history(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        // The accents can span any boundary in the write. Folding can make
        // a string longer as well as shorter.
        let line = "Marlowe Street \"Boiler\" Service\tI\u{307} Mu\u{308}ller İ Σς\r\n";
        let text = format!("{}Inspection 🧾", line.repeat(24_000));
        let path = importer.file("inspection.txt", text.as_bytes());
        let task = working.consume(&path).await;
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success", "{record:?}");
        let id = record.result["document_id"].as_i64().unwrap();
        let document = importer.document(&test.system, id).await;
        assert!(document.content == text);
        assert!(importer.original(id).await.1 == text.as_bytes());
        let entries = test.history(id).await;
        assert_eq!(entries[0].action, "create");
        let changes = entries[0].changes();
        assert_eq!(changes["content"][0], "None");
        assert!(changes["content"][1] == text);
        let query = Query::select()
            .column(Alias::new("content_fold"))
            .from(Alias::new("depaper_document_texts"))
            .and_where(Expr::col(Alias::new("file_id")).eq(id))
            .take();
        let mut connection = test.database.connection().await.unwrap();
        let (stored,): (String,) = connection.fetch_one(&query).await.unwrap();
        assert!(stored == depaper_database::folded(&text));
        drop(connection);
        working.stop().await;
    }

    async fn a_file_becomes_a_complete_document(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (user, _) = test.user("ada", &UPLOADER).await;
        let actor = test.actor(user).await;
        let inbox = TagInput {
            label: named("inbox"),
            is_inbox_tag: Some(true),
            ..Default::default()
        };
        let inbox = test.create::<Tag>(inbox).await.object.label.id;
        let parent = test.tag("invoices", None).await;
        let child = test.tag("2024", Some(parent)).await;
        let other = test.create::<Correspondent>(named("Bank")).await.object.label.id;
        let working = importer.start().await;

        let content = "Two  spaces, a\ttab\r\nand a line.\r\n";
        let values = ImportValues {
            title: Some("A letter".into()),
            created: Some(day(2019, Month::May, 6)),
            correspondent_id: Some(other),
            tags: vec![child],
            archive_serial_number: Some(12),
            owner_id: Some(user),
            ..Default::default()
        };
        let task = working.upload(&actor, "../../a/b.txt", content.as_bytes(), values).await.unwrap();
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success", "{record:?}");
        assert_eq!(record.owner, Some(user));
        assert_eq!(record.trigger, "api_upload");
        assert_eq!(record.private_input, None);
        let id = record.result["document_id"].as_i64().unwrap();
        assert_eq!(record.result, json!({ "document_id": id }));

        let document = importer.document(&actor, id).await;
        assert_eq!(document.title, "A letter");
        assert_eq!(document.created, day(2019, Month::May, 6));
        assert_eq!(document.correspondent_id, Some(other));
        assert_eq!(document.archive_serial_number, Some(12));
        assert_eq!(document.content, content);
        assert_eq!(document.page_count, None);
        let mut tags = document.tags.clone();
        tags.sort_unstable();
        assert_eq!(tags, [inbox, parent, child]);
        let file = document.first_file().unwrap();
        assert_eq!(file.id, id);
        assert_eq!(file.mime_type, "text/plain");
        assert_eq!(file.original_name.as_deref(), Some("b.txt"));
        assert_eq!(test.owners("depaper_documents").await, [Some(user)]);
        assert_eq!(test.search_updates().await, [id]);

        let name = format!("documents/originals/{id:07}.txt");
        let thumbnail = format!("documents/depaper-thumbnails/{id:07}.webp");
        assert_eq!(importer.files("media"), [thumbnail.clone(), name.clone()]);
        assert_eq!(fs::read(importer.path("media").join(name)).unwrap(), content.as_bytes());
        let picture = fs::read(importer.path("media").join(thumbnail)).unwrap();
        assert_eq!((&picture[..4], &picture[8..12]), (&b"RIFF"[..], &b"WEBP"[..]));
        assert!(importer.is_tidy().await);
        assert_eq!(importer.files("data"), [""; 0]);
        assert_eq!(importer.files("scratch"), [""; 0]);

        let history = test.history(id).await;
        assert_eq!(history[0].action, "create");
        assert!(history.iter().all(|entry| entry.actor_id.is_none()), "{history:?}");
        assert!(history[1..].iter().all(|entry| entry.action == "update"), "{history:?}");
        working.stop().await;
    }

    /// A search looks into the folded form of texts only. The takeover follows
    /// the same rule.
    async fn custom_fields_have_the_columns_of_their_type(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        for (id, kind) in [(1, "string"), (2, "monetary"), (3, "select"), (4, "integer")] {
            test.sql(&format!(
                "INSERT INTO depaper_custom_fields (id, name, name_sort, name_fold, data_type, \
                 created_at) VALUES ({id}, 'field {id}', 'field {id}', 'field {id}', '{kind}', 0)"
            )).await;
        }
        test.sql(
            r#"UPDATE depaper_custom_fields SET extra_data = '{"select_options": [{"id": "Ab1", "label": "Open"}]}' WHERE id = 3"#
        ).await;
        let values = [(1, json!("Été")), (2, json!("EUR12.50")), (3, json!("Ab1")), (4, json!(7))];
        let values = ImportValues { custom_fields: values.into(), ..Default::default() };
        let working = importer.start().await;
        let task = working.upload(&Actor::system(), "a.txt", b"text", values).await.unwrap();
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success", "{record:?}");
        let columns = ["field_id", "text_value", "text_fold", "text_sort", "number_value"];
        let read = Query::select()
            .columns(columns.map(Alias::new))
            .from(Alias::new("depaper_custom_field_values"))
            .order_by(Alias::new("field_id"), Order::Asc)
            .take();
        let mut connection = test.database.connection().await.unwrap();
        type Row = (i64, Option<String>, Option<String>, Option<String>, Option<f64>);
        let rows: Vec<Row> = connection.fetch_all(&read).await.unwrap();
        let text = |text: &str| Some(text.to_owned());
        assert_eq!(rows, [
            (1, text("Été"), text("été"), text("ete"), None),
            (2, text("EUR12.50"), None, None, Some(12.5)),
            (3, text("Ab1"), None, None, None),
            (4, None, None, None, Some(7.0)),
        ]);
        working.stop().await;
    }

    /// The documents have no tags, because a change of the tags tells the index
    /// too.
    async fn the_index_hears_of_a_new_document_and_of_its_link(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        test.sql(
            "INSERT INTO depaper_custom_fields (id, name, name_sort, name_fold, data_type, \
             created_at) VALUES (1, 'contract', 'contract', 'contract', 'documentlink', 0)"
        ).await;
        let working = importer.start().await;
        let import = async |name: &str, values: ImportValues| {
            let task = working.upload(&Actor::system(), name, name.as_bytes(), values).await;
            let record = importer.end_of(&task.unwrap()).await;
            assert_eq!(record.status, "success", "{record:?}");
            record.result["document_id"].as_i64().unwrap()
        };
        let contract = import("contract.txt", ImportValues::default()).await;
        assert_eq!(test.search_updates().await, [contract]);
        let link = [(1, json!([contract]))];
        let values = ImportValues { custom_fields: link.into(), ..Default::default() };
        let letter = import("letter.txt", values).await;
        assert_eq!(test.search_updates().await, [contract, letter]);
        working.stop().await;
    }

    async fn an_import_without_values_takes_them_from_the_file(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.time_zone = depaper_config::TimeZone::fixed(jiff::tz::offset(10));
        let working = importer.start().await;
        let path = importer.file("2020 Letter.of.May.md", b"text");
        let companion = importer.file("._2020 Letter.of.May.md", b"\0\x05\x16\x07more");
        // 2020-05-31 20:00 in UTC is the next day in the zone of the server.
        let changed = std::time::UNIX_EPOCH + Duration::from_secs(1_590_955_200);
        fs::File::options().write(true).open(&path).unwrap().set_modified(changed).unwrap();

        let record = importer.end_of(&working.consume(&path).await).await;
        assert_eq!(record.status, "success", "{record:?}");
        assert_eq!((record.owner, &*record.trigger), (None, "folder_consume"));
        let id = record.result["document_id"].as_i64().unwrap();
        let document = importer.document(&Actor::system(), id).await;
        assert_eq!(document.title, "2020 Letter.of.May");
        assert_eq!(document.created, day(2020, Month::June, 1));
        assert_eq!(importer.test.owners("depaper_documents").await, [None]);
        assert!(importer.is_tidy().await);
        assert!(is_gone(&path).await && is_gone(&companion).await);
        assert_eq!(importer.files("data"), [""; 0]);
        // The number of the next document is a new one.
        let path = importer.file("b.txt", b"another text");
        let record = importer.end_of(&working.consume(&path).await).await;
        assert_eq!(record.result["document_id"], id + 1);
        working.stop().await;
    }

    async fn the_first_date_on_the_paper_is_the_date_of_the_document(database: TestDatabase) {
        const TEXT: &str = "Order 03.04.2021, delivery 05.06.2022";
        let mut importer = Importer::new(database).await;
        let system = Actor::system();
        let import = async |importer: &Importer, name: &str, text: &str, values: ImportValues| {
            let working = importer.start().await;
            let task = working.upload(&system, name, text.as_bytes(), values).await;
            let record = importer.end_of(&task.unwrap()).await;
            working.stop().await;
            assert_eq!(record.status, "success", "{record:?}");
            let id = record.result["document_id"].as_i64().unwrap();
            let document = importer.document(&system, id).await;
            (document.title.clone(), document.created)
        };
        let none = ImportValues::default;
        let (title, date) = import(&importer, "2020-05-06 invoice.txt", TEXT, none()).await;
        assert_eq!((&*title, date), ("2020-05-06 invoice", day(2021, Month::April, 3)));
        let values = ImportValues {
            title: Some("{{ created }}".into()),
            created: Some(day(2019, Month::January, 2)),
            ..none()
        };
        let (title, date) = import(&importer, "a.txt", TEXT, values).await;
        assert_eq!((&*title, date), ("{{ created }}", day(2019, Month::January, 2)));

        let dates = &mut importer.settings.printed_dates;
        dates.in_file_name = Some(dates.in_text.with_order("YMD".parse().unwrap()));
        let (_, date) = import(&importer, "2020-05-06 invoice.txt", TEXT, none()).await;
        assert_eq!(date, day(2020, Month::May, 6));
        // A name without a date is no reason to stop.
        let (_, date) = import(&importer, "invoice.txt", TEXT, none()).await;
        assert_eq!(date, day(2021, Month::April, 3));
        assert!(importer.is_tidy().await);
    }

    async fn a_failed_import_leaves_no_document(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (user, _) = test.user("ada", &UPLOADER).await;
        let actor = test.actor(user).await;
        let working = importer.start().await;
        let owned = || ImportValues { owner_id: Some(user), ..Default::default() };

        // Bytes that have no known type.
        let bytes = [0x81, 0x9e, 0x03, 0xf5, 0x00, 0xc4].repeat(50);
        let folder = importer.file("x.bin", &bytes);
        let failed = working.consume(&folder).await;
        let good = working.upload(&actor, "good.txt", b"good", owned()).await.unwrap();
        let record = importer.end_of(&failed).await;
        assert_eq!(record.status, "failure");
        let message = record.result["error_message"].as_str().unwrap();
        assert!(message.starts_with("x.bin: "), "{message}");
        assert!(message.contains("application/octet-stream"), "{message}");
        assert_eq!(record.result["error_type"], "ConsumerError");
        assert_eq!(record.private_input, None);
        assert_eq!(importer.end_of(&good).await.status, "success");
        assert!(record.stays_in_its_folder(), "{record:?}");
        assert_eq!(fs::read(&folder).unwrap(), bytes);

        // The number is taken by the good document of this moment.
        let id = importer.document_ids().await[0];
        test.sql(&format!("UPDATE depaper_documents SET archive_serial_number = 7 WHERE id = {id}")).await;
        let values = ImportValues { archive_serial_number: Some(7), ..owned() };
        let failed = working.upload(&actor, "seven.txt", b"seven", values).await.unwrap();
        let record = importer.end_of(&failed).await;
        assert_eq!(record.status, "failure");
        let message = record.result["error_message"].as_str().unwrap();
        assert!(message.starts_with("seven.txt: ") && message.contains("number 7"), "{message}");
        // The sender has perhaps deleted the file after the answer.
        assert_eq!(fs::read(importer.kept_file(&record)).unwrap(), b"seven");
        // Its random name would fit the number of any document.
        let searched = record.searched.as_deref().unwrap();
        assert!(searched.contains("number 7") && !searched.contains("keeps the file"), "{searched}");

        assert!(importer.is_tidy().await);
        assert_eq!(importer.document_ids().await, [id]);
        assert_eq!(importer.files("data").len(), 1);
        assert_eq!(importer.files("scratch"), [""; 0]);
        assert_eq!(importer.files("media").len(), 2);
        working.stop().await;
    }

    async fn what_cannot_be_imported_is_refused_at_once(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (user, _) = test.user("ada", &UPLOADER).await;
        let (reader, _) = test.user("bob", &["view_document"]).await;
        let (actor, reader) = (test.actor(user).await, test.actor(reader).await);
        let hidden = SharingInput { owner: Some(Some(1)), ..owned_by(None) };
        let hidden = test.archive.create::<Tag>(&test.system, TagInput { label: named("secret"), ..Default::default() }, hidden);
        let _ = hidden.await;
        let working = importer.start().await;

        let bytes = [0x81, 0x9e, 0x03, 0xf5, 0x00, 0xc4].repeat(50);
        for (name, content) in [
            ("a.txt", &b""[..]),
            ("x.bin", &bytes),
            ("x.PDF", &bytes),
        ] {
            let refused = working.upload(&actor, name, content, ImportValues::default()).await;
            let Err(Error::Invalid(problems)) = refused else { panic!("{name}: {refused:?}") };
            assert_eq!(problems.into_iter().next().unwrap().field, "document");
        }
        for (field, values) in [
            ("tags", ImportValues { tags: vec![4711], ..Default::default() }),
            ("correspondent", ImportValues { correspondent_id: Some(4711), ..Default::default() }),
            ("document_type", ImportValues { document_type_id: Some(4711), ..Default::default() }),
            ("storage_path", ImportValues { storage_path_id: Some(4711), ..Default::default() }),
            ("custom_fields", ImportValues { custom_fields: vec![(4711, Value::Null)], ..Default::default() }),
        ] {
            let refused = working.upload(&actor, "a.txt", b"text", values).await;
            let Err(Error::Invalid(problems)) = refused else { panic!("{field}: {refused:?}") };
            assert_eq!(problems.into_iter().next().unwrap().field, field);
        }
        let refused = working.upload(&reader, "a.txt", b"text", ImportValues::default()).await;
        assert!(matches!(refused, Err(Error::Forbidden(_))), "{refused:?}");
        assert!(importer.records().await.is_empty());
        assert_eq!(importer.files("data"), [""; 0]);
        working.stop().await;
    }

    async fn a_second_copy_is_a_document_or_refused(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let (user, _) = importer.test.user("ada", &UPLOADER).await;
        let actor = importer.test.actor(user).await;
        let owned = || ImportValues { owner_id: Some(user), ..Default::default() };
        let working = importer.start().await;
        let first = working.upload(&actor, "a.txt", b"text", owned()).await.unwrap();
        let second = working.upload(&actor, "b.txt", b"text", owned()).await.unwrap();
        let first = importer.end_of(&first).await.result["document_id"].as_i64().unwrap();
        let second = importer.end_of(&second).await.result["document_id"].as_i64().unwrap();
        for (id, other) in [(first, second), (second, first)] {
            let duplicates = importer.document(&actor, id).await.duplicates;
            assert_eq!(duplicates.iter().map(|copy| copy.id).collect::<Vec<_>>(), [other]);
        }
        working.stop().await;

        importer.settings.deletes_duplicates = true;
        let working = importer.start().await;
        let path = importer.file("c.txt", b"text");
        let third = importer.end_of(&working.consume(&path).await).await;
        assert_eq!(third.status, "failure");
        assert_eq!(third.result["duplicate_of"], second);
        assert_eq!(third.result["duplicate_in_trash"], false);
        let message = third.result["error_message"].as_str().unwrap();
        assert!(message.starts_with("c.txt: "), "{message}");
        assert!(importer.is_tidy().await);
        assert!(is_gone(&path).await, "the setting says that a duplicate is deleted");
        let fourth = working.upload(&actor, "d.txt", b"text", owned()).await.unwrap();
        let fourth = importer.end_of(&fourth).await;
        assert_eq!(fourth.result["duplicate_of"], second);
        assert!(!fourth.message().contains("keeps"), "{}", fourth.message());
        assert!(importer.is_tidy().await);
        assert_eq!(importer.files("data"), [""; 0]);
        assert_eq!(importer.document_ids().await.len(), 2);
        assert_eq!(importer.files("media").len(), 4);

        for document in [first, second] {
            importer.test.archive.move_to_trash(&Actor::system(), document).await.unwrap();
        }
        let path = importer.file("e.txt", b"text");
        let fifth = importer.end_of(&working.consume(&path).await).await;
        assert_eq!(fifth.result["duplicate_of"], second);
        assert_eq!(fifth.result["duplicate_in_trash"], true);
        assert!(is_gone(&path).await);
        working.stop().await;
    }

    /// Somebody downloads the archive file of a document, and uploads it again.
    async fn the_archive_file_of_a_document_is_a_duplicate(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.deletes_duplicates = true;
        let working = importer.start().await;
        let import = async |name: &str, content: &str| {
            let path = importer.file(name, content.as_bytes());
            importer.end_of(&working.consume(&path).await).await
        };
        let document = import("a.txt", "text").await.result["document_id"].as_i64().unwrap();
        // No engine makes the archive file here.
        let name = format!("{document:07}.pdf");
        fs::write(importer.path("media/documents/archive").join(&name), "readable").unwrap();
        let media = MediaStore::open(&importer.path("media")).unwrap();
        let checksum = media.checksum(Folder::ArchiveFiles, &name).unwrap().sha256;
        let path = PathColumn::Archive.values(Some(&name)).into_iter();
        let update = Query::update()
            .table(Alias::new("depaper_document_files"))
            .values(path.map(|(column, value)| (Alias::new(column), value.into())))
            .value(Alias::new("archive_checksum"), checksum)
            .and_where(Expr::col(Alias::new("id")).eq(document))
            .take();
        importer.test.database.connection().await.unwrap().execute(&update).await.unwrap();

        let refused = import("download.txt", "readable").await;
        assert_eq!(refused.status, "failure");
        assert_eq!(refused.result["duplicate_of"], document);
        // One other byte, and it is another file.
        assert_eq!(import("other.txt", "readable.").await.status, "success");
        assert_eq!(importer.document_ids().await.len(), 2);
        working.stop().await;
    }

    /// The log asks the user to upload a lost file again. Then its copy must not
    /// be deleted because of the document that has lost it.
    async fn a_document_without_its_file_is_no_duplicate(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.deletes_duplicates = true;
        let working = importer.start().await;
        let original = |id: i64| importer.path("media/documents/originals").join(format!("{id:07}.txt"));
        let import = async |name: &str, content: &str| {
            let path = importer.file(name, content.as_bytes());
            let end = importer.end_of(&working.consume(&path).await).await;
            assert!(importer.is_tidy().await);
            assert!(is_gone(&path).await);
            end.result["document_id"].as_i64()
        };
        // Without any original, the media folder would count as missing.
        let other = import("other.txt", "other").await.unwrap();
        // The file is gone, and then it has another content.
        let first = import("a.txt", "text").await.unwrap();
        std::fs::remove_file(original(first)).unwrap();
        let second = import("b.txt", "text").await.unwrap();
        std::fs::write(original(second), "of somebody else").unwrap();
        let third = import("c.txt", "text").await.unwrap();
        let documents = BTreeSet::from_iter(importer.document_ids().await);
        assert_eq!(documents, BTreeSet::from([other, first, second, third]));
        assert_eq!(std::fs::read(original(third)).unwrap(), b"text");

        // This one is there, so the setting counts again.
        assert_eq!(import("d.txt", "text").await, None);
        assert_eq!(importer.document_ids().await.len(), 4);
        working.stop().await;
    }

    /// Somebody empties the trash while the same file arrives again. Then the
    /// file that arrived is the only copy.
    async fn a_duplicate_of_a_removed_document_is_kept(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.deletes_duplicates = true;
        let working = importer.start().await;
        let system = Actor::system();
        let archive = importer.test.archive.clone();
        let media = MediaStore::open(&importer.path("media")).unwrap();
        let trash = Trash::new(archive.clone(), media, None, None);
        let import = async |name: &str, content: &str| {
            let path = importer.file(name, content.as_bytes());
            importer.end_of(&working.consume(&path).await).await
        };
        // Without any original, the media folder would count as missing.
        import("other.txt", "other").await;
        let in_trash = async |content: &str| {
            let id = import("a.txt", content).await.result["document_id"].as_i64().unwrap();
            archive.move_to_trash(&system, id).await.unwrap();
            id
        };

        let finished_at = async |task: &str| {
            let read = Query::select()
                .column(Alias::new("finished_at"))
                .from(Alias::new("depaper_tasks"))
                .and_where(Expr::col(Alias::new("task_id")).eq(task))
                .take();
            let mut connection = importer.test.database.connection().await.unwrap();
            let (time,): (i64,) = connection.fetch_one(&read).await.unwrap();
            time
        };
        let (mut kept, mut refused) = (0, 0);
        for round in 0..24_u64 {
            let content = format!("text {round}");
            let id = in_trash(&content).await;
            let path = importer.file("b.txt", content.as_bytes());
            let after = |rounds: u64| tokio::time::sleep(Duration::from_millis(5 * rounds));
            let (emptied_at, task) = tokio::join!(
                async {
                    after(round.saturating_sub(12)).await;
                    trash.empty(&system, Some(&[id])).await.unwrap();
                    jiff::Timestamp::now().as_microsecond()
                },
                async {
                    after(12_u64.saturating_sub(round)).await;
                    working.consume(&path).await
                }
            );
            let end = importer.end_of(&task).await;
            if end.status == "success" {
                let new = end.result["document_id"].as_i64().unwrap();
                let stored = importer.path("media/documents/originals").join(format!("{new:07}.txt"));
                assert_eq!(std::fs::read(stored).unwrap(), content.as_bytes());
                kept += 1;
            } else {
                // The file was only a second copy at that moment.
                assert!(finished_at(&task).await <= emptied_at, "{}", end.message());
                refused += 1;
            }
            assert!(importer.is_tidy().await);
        }
        println!("{kept} files were kept, and {refused} were refused");
        assert!(kept > 0);

        // The import has seen the document already, and waits for it behind the
        // emptying. Writers on SQLite have no order.
        if importer.test.database.system() != System::Sqlite {
            let id = in_trash("the last text").await;
            let mut first = importer.test.database.begin().await.unwrap();
            let lock = Query::select()
                .column(Alias::new("id"))
                .from(Alias::new("depaper_documents"))
                .and_where(Expr::col(Alias::new("id")).eq(id))
                .lock(LockType::Update)
                .take();
            first.fetch_all::<(i64,)>(&lock).await.unwrap();
            let emptying = trash.clone();
            let emptying = tokio::spawn(async move {
                emptying.empty(&Actor::system(), Some(&[id])).await.unwrap()
            });
            tokio::time::sleep(Duration::from_millis(500)).await;
            let path = importer.file("b.txt", b"the last text");
            let task = working.consume(&path).await;
            tokio::time::sleep(Duration::from_millis(1500)).await;
            assert_eq!(importer.record(&task).await.status, "started");
            first.commit().await.unwrap();
            assert_eq!(emptying.await.unwrap(), [id]);
            let end = importer.end_of(&task).await;
            assert_eq!(end.status, "success", "{}", end.result);
        }
        working.stop().await;
    }

    /// Several imports at once can all pass the first look for duplicates.
    async fn of_many_equal_files_one_becomes_a_document(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.deletes_duplicates = true;
        importer.at_once = 6;
        let working = importer.start().await;
        let mut tasks = Vec::new();
        for index in 0..12 {
            let path = importer.file(&format!("{index}.txt"), b"the same text");
            tasks.push((working.consume(&path).await, path));
        }
        let mut successes = Vec::new();
        let mut refused = Vec::new();
        for (task, _) in &tasks {
            let record = importer.end_of(task).await;
            match &*record.status {
                "success" => successes.push(record.result["document_id"].clone()),
                _ => refused.push(record.result["duplicate_of"].clone()),
            }
        }
        assert_eq!(successes.len(), 1, "{successes:?}");
        assert_eq!(refused, vec![successes[0].clone(); 11]);
        // The last removal can still be checking the folder with a temporary file.
        for (_, path) in tasks {
            assert!(is_gone(&path).await);
        }
        assert!(importer.is_tidy().await);
        let media = importer.files("media");
        assert_eq!(media.len(), 2, "{media:?}");
        assert_eq!(importer.files("data"), [""; 0]);
        working.stop().await;
    }

    async fn a_media_folder_that_does_not_work_is_not_the_fault_of_the_file(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let path = importer.file("a.txt", b"text");
        let upload = b"a file that the sender has no more";
        // The folder for originals is a file, so nobody can store something
        // there. Rights would not stop the administrator who runs the tests.
        let originals = importer.path("media/documents/originals");
        fs::remove_dir(&originals).unwrap();
        fs::write(&originals, "").unwrap();
        let record = importer.end_of(&working.consume(&path).await).await;
        assert_eq!(record.status, "failure", "{record:?}");
        assert_eq!(record.result["error_type"], "InstallationError");
        let message = record.result["error_message"].as_str().unwrap();
        assert!(message.contains("The file is not the reason"), "{message}");
        assert!(record.stays_in_its_folder(), "{record:?}");
        assert!(path.exists());
        let values = ImportValues::default();
        let failed = working.upload(&Actor::system(), "b.txt", upload, values).await.unwrap();
        let failed = importer.end_of(&failed).await;
        assert_eq!(failed.result["error_type"], "InstallationError");
        assert_eq!(fs::read(importer.kept_file(&failed)).unwrap(), upload);
        assert!(importer.document_ids().await.is_empty());

        fs::remove_file(&originals).unwrap();
        fs::create_dir(&originals).unwrap();
        let record = importer.end_of(&working.consume(&path).await).await;
        assert_eq!(record.status, "success", "{record:?}");
        assert!(importer.is_tidy().await);
        // Removing the source briefly puts a marker beside the original.
        assert!(is_gone(&path).await);
        let files = importer.files("media");
        assert_eq!(files.len(), 2, "{files:?}");
        working.stop().await;
        // The next start does not touch the file either.
        let working = importer.start().await;
        assert!(importer.is_tidy().await);
        assert_eq!(fs::read(importer.kept_file(&failed)).unwrap(), upload);
        working.stop().await;
    }

    /// The disk of the media folder is gone, and its place is an empty folder.
    async fn no_import_goes_into_another_media_folder(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let first = importer.file("a.txt", b"first");
        assert_eq!(importer.end_of(&working.consume(&first).await).await.status, "success");
        let (originals, disk) = (importer.path("media/documents/originals"), importer.path("disk"));
        fs::rename(&originals, &disk).unwrap();
        let second = importer.file("b.txt", b"second");
        for has_folder in [false, true] {
            if has_folder {
                fs::create_dir(&originals).unwrap();
            }
            let record = importer.end_of(&working.consume(&second).await).await;
            assert_eq!(record.status, "failure", "{record:?}");
            assert_eq!(record.result["error_type"], "InstallationError");
            assert!(record.message().contains("not mounted"), "{}", record.message());
            assert!(record.stays_in_its_folder() && second.exists(), "{record:?}");
            assert_eq!(fs::read_dir(&originals).map_or(0, Iterator::count), 0);
        }
        fs::remove_dir(&originals).unwrap();
        fs::rename(&disk, &originals).unwrap();
        // One original is enough, because a user can lose some of them.
        let test = &importer.test;
        for id in 100..110 {
            test.sql(&format!(
                "INSERT INTO depaper_documents (id, title, title_fold, title_sort, created, added_at, \
                 modified_at, current_file_id, last_version_number) \
                 VALUES ({id}, 'x', 'x', 'x', '2020-01-01', 1, 1, {id}, 0)"
            )).await;
            test.sql(&format!(
                "INSERT INTO depaper_document_files (id, document_id, version_number, added_at, mime_type, \
                 checksum) VALUES ({id}, {id}, 0, 1, 'text/plain', '{id}')"
            )).await;
        }
        let record = importer.end_of(&working.consume(&second).await).await;
        assert_eq!(record.status, "success", "{record:?}");
        working.stop().await;
    }

    async fn an_import_never_writes_over_a_file_without_a_document(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let old = importer.path("media/documents/originals/0000001.txt");
        fs::write(&old, "from a time that this database does not know").unwrap();
        let path = importer.file("a.txt", b"text");
        let record = importer.end_of(&working.consume(&path).await).await;
        assert_eq!(record.result["document_id"], 2);
        assert_eq!(fs::read(&old).unwrap(), b"from a time that this database does not know");
        working.stop().await;
    }

    /// The import reads the tree of the tags before it assigns them. Each tag
    /// moves only once, because the next move would repair a document that
    /// misses a tag.
    async fn tags_can_move_and_go_while_imports_assign_them(database: TestDatabase) {
        const ROUNDS: u64 = 40;
        const IMPORTS: usize = 6;
        let mut importer = Importer::new(database).await;
        importer.at_once = 4;
        let test = &importer.test;
        let archive = &test.archive;
        let system = Actor::system();
        let working = importer.start().await;
        let below_it = |parent| TagInput { parent_id: Some(Some(parent)), ..Default::default() };
        for round in 0..ROUNDS {
            let parent = test.tag(&format!("parent {round}"), None).await;
            let moving = test.tag(&format!("moving {round}"), None).await;
            let below = test.tag(&format!("below {round}"), Some(moving)).await;
            let gone = test.tag(&format!("gone {round}"), Some(moving)).await;
            // The import finds this one itself, and it moves too.
            let inbox = TagInput {
                label: named(&format!("inbox {round}")),
                is_inbox_tag: Some(true),
                ..Default::default()
            };
            let inbox = test.create::<Tag>(inbox).await.object.label.id;

            let uploads = async {
                let mut tasks = Vec::new();
                for index in 0..IMPORTS {
                    let values = ImportValues { tags: vec![below, gone], ..Default::default() };
                    let content = format!("text {round} {index}");
                    let task = working.upload(&system, "a.txt", content.as_bytes(), values);
                    // The tag can be gone already.
                    tasks.extend(task.await.ok());
                }
                tasks
            };
            let changes = async {
                tokio::time::sleep(Duration::from_millis(round * 2)).await;
                test.change::<Tag>(moving, below_it(parent)).await;
                test.change::<Tag>(inbox, below_it(parent)).await;
                archive.delete::<Tag>(&system, gone).await.unwrap();
            };
            let (tasks, ()) = tokio::join!(uploads, changes);
            for task in tasks {
                let record = importer.end_of(&task).await;
                assert_eq!(record.status, "success", "{record:?}");
                let id = record.result["document_id"].as_i64().unwrap();
                let tags = importer.document(&system, id).await.tags;
                let expected = BTreeSet::from([parent, moving, below, inbox]);
                let tags = tags.into_iter().collect::<BTreeSet<_>>();
                assert_eq!(tags, expected, "round {round}, document {id}");
            }
            let input = TagInput { is_inbox_tag: Some(false), ..Default::default() };
            test.change::<Tag>(inbox, input).await;
        }
        working.stop().await;
    }

    /// The import runs already when a tag moves, or when it goes. Each change
    /// has its own import, because the second one makes the transaction fail
    /// and start again, and this hides a tag in the wrong place.
    async fn an_import_waits_for_a_change_of_its_tags(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let system = Actor::system();
        let parent = test.tag("parent", None).await;
        let inbox = TagInput {
            label: named("inbox"),
            is_inbox_tag: Some(true),
            ..Default::default()
        };
        let inbox = test.create::<Tag>(inbox).await.object.label.id;
        let working = importer.start().await;

        let tags = Alias::new("depaper_tags");
        let id = || Expr::col(Alias::new("id"));
        let moves = Query::update()
            .table(tags.clone())
            .value(Alias::new("parent_id"), parent)
            .and_where(id().eq(inbox))
            .take();
        let goes = Query::delete()
            .from_table(tags.clone())
            .and_where(id().eq(inbox))
            .take();
        for (name, expected) in [("moves", vec![parent, inbox]), ("goes", vec![])] {
            // The change locks all tags first, as the one of the API does.
            let lock = Query::select()
                .expr(id())
                .from(tags.clone())
                .lock(LockType::Update)
                .take();
            let mut change = test.database.begin().await.unwrap();
            change.fetch_all::<(i64,)>(&lock).await.unwrap();
            let change = async {
                tokio::time::sleep(Duration::from_secs(1)).await;
                let done = match name {
                    "moves" => change.execute(&moves).await,
                    _ => change.execute(&goes).await,
                };
                done.unwrap();
                change.commit().await.unwrap();
            };
            let upload = working.upload(&system, "a.txt", name.as_bytes(), ImportValues::default());
            let (task, ()) = tokio::join!(upload, change);
            let record = importer.end_of(&task.unwrap()).await;
            assert_eq!(record.status, "success", "{record:?}");
            let id = record.result["document_id"].as_i64().unwrap();
            let tags = importer.document(&system, id).await.tags;
            let expected = BTreeSet::from_iter(expected);
            assert_eq!(BTreeSet::from_iter(tags), expected, "a tag {name}");
        }
        working.stop().await;
    }

    async fn a_document_gets_the_inbox_tags_that_its_owner_may_see(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        // The right for the tag counts, and not the permission to view tags.
        let (ada, _) = test.user("ada", &["add_document", "view_document"]).await;
        let (bob, _) = test.user("bob", &UPLOADER).await;
        let inbox = async |name: &str, owner, parent: Option<i64>| {
            let input = TagInput {
                label: named(name),
                is_inbox_tag: Some(true),
                parent_id: Some(parent),
                ..Default::default()
            };
            let new = test.archive.create::<Tag>(&test.system, input, owned_by(owner)).await;
            new.unwrap().shown().unwrap().object.label.id
        };
        let parent = test.tag("parent", None).await;
        let of_all = inbox("of all", None, None).await;
        let of_ada = inbox("of Ada", Some(ada), Some(parent)).await;
        let of_bob = inbox("of Bob", Some(bob), None).await;
        let working = importer.start().await;
        for (owner_id, expected) in [
            (Some(ada), vec![parent, of_all, of_ada]),
            (Some(bob), vec![of_all, of_bob]),
            (None, vec![parent, of_all, of_ada, of_bob]),
        ] {
            let values = ImportValues { owner_id, ..Default::default() };
            let content = format!("of {owner_id:?}");
            let task = working.upload(&test.system, "a.txt", content.as_bytes(), values).await;
            let record = importer.end_of(&task.unwrap()).await;
            assert_eq!(record.status, "success", "{record:?}");
            let id = record.result["document_id"].as_i64().unwrap();
            let tags = importer.document(&test.system, id).await.tags;
            assert_eq!(BTreeSet::from_iter(tags), BTreeSet::from_iter(expected), "{owner_id:?}");
        }
        working.stop().await;
    }

    async fn a_document_of_a_deleted_user_goes_to_the_superuser(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let (superuser, _) = importer.test.user("admin", &[]).await;
        let input = UserInput { is_superuser: Some(true), ..Default::default() };
        importer.test.change::<User>(superuser, input).await;
        let (user, _) = importer.test.user("ada", &UPLOADER).await;
        let actor = importer.test.actor(user).await;
        let values = || ImportValues { owner_id: Some(user), ..Default::default() };
        let imports = importer.imports();
        let running = upload(&imports, &actor, "a.txt", b"one", values()).await.unwrap();
        let waiting = upload(&imports, &actor, "b.txt", b"two", values()).await.unwrap();
        importer.programs.file = importer.program("slow", "sleep 2\nexec file \"$@\"");
        let working = importer.start().await;
        while importer.record(&running).await.status != "started" {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let archive = &importer.test.archive;
        archive.delete::<User>(&Actor::system(), user).await.unwrap();
        assert_eq!(importer.record(&running).await.status, "started");
        for task in [running, waiting] {
            let record = importer.end_of(&task).await;
            assert_eq!(record.status, "success", "{record:?}");
            assert_eq!(record.owner, Some(superuser));
        }
        let owners = importer.test.owners("depaper_documents").await;
        assert_eq!(owners, [Some(superuser), Some(superuser)]);
        working.stop().await;
    }

    async fn an_import_ends_at_the_time_limit(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.time = Duration::from_secs(2);
        // This program never says what type the file has.
        let slow = importer.program("slow", "sleep 60");
        let (user, _) = importer.test.user("ada", &UPLOADER).await;
        let actor = importer.test.actor(user).await;
        let values = ImportValues { owner_id: Some(user), ..Default::default() };
        // The upload asks for the type too, so it comes from another server.
        let imports = importer.imports();
        let task = upload(&imports, &actor, "a.txt", b"text", values).await.unwrap();
        importer.programs.file = slow;
        let working = importer.start().await;
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "failure");
        let message = record.result["error_message"].as_str().unwrap();
        assert!(message.starts_with("a.txt: ") && message.contains("2 seconds"), "{message}");
        assert!(importer.is_tidy().await);
        assert_eq!(fs::read(importer.kept_file(&record)).unwrap(), b"text");
        assert_eq!(importer.files("data").len(), 1);
        // The record comes before the end of the program and of its files.
        working.stop().await;
        assert_eq!(importer.files("scratch"), [""; 0]);
    }
}

/// MariaDB closes the connection when a statement is larger than its limit. This
/// must not look like a database that is not there.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_text_that_is_too_long_for_mariadb_does_not_stop_the_queue() {
    let importer = Importer::new(TestDatabase::create(System::MariaDb).await).await;
    let limit = Query::select()
        .expr(Expr::cust("CAST(@@max_allowed_packet AS SIGNED)"))
        .take();
    let mut connection = importer.test.database.connection().await.unwrap();
    let (limit,): (i64,) = connection.fetch_one(&limit).await.unwrap();
    drop(connection);
    let limit = usize::try_from(limit).unwrap();
    let working = importer.start().await;
    let line = b"a line of a very long text\n";
    let path = importer.file("long.txt", &line.repeat(limit * 3 / 4 / line.len()));
    let long = working.consume(&path).await;
    let short = working.consume(&importer.file("short.txt", b"text")).await;
    let record = importer.end_of(&long).await;
    assert_eq!(record.result["error_type"], "InstallationError");
    let message = record.message();
    assert!(
        message.contains("max_allowed_packet") && message.contains(&limit.to_string()),
        "{message}"
    );
    assert!(record.stays_in_its_folder() && path.exists());
    assert_eq!(importer.end_of(&short).await.status, "success");
    assert!(importer.is_tidy().await);
    assert_eq!(importer.files("media").len(), 2);
    working.stop().await;
}
