//! What the browsers hear while a file is imported.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;

use std::fs;
use std::time::Duration;

use common::TestDatabase;
use common::live::{Browser, browser, next, reader, superuser};
use depaper_core::{Actor, Date, ImportStep, ImportValues, LiveMessage, Month};
use importer::{Importer, consume, upload};

const UPLOADER: [&str; 2] = ["add_document", "view_document"];

/// The steps of the imports that a browser has heard of, with the number of the
/// task and the document.
type Steps = Vec<(String, ImportStep, Option<i64>)>;

fn steps(heard: Vec<LiveMessage>) -> Steps {
    let step = |message| match message {
        LiveMessage::Import(import) => (import.task_id, import.step, import.document_id),
        other => panic!("{other:?}"),
    };
    heard.into_iter().map(step).collect()
}

/// The steps of one import with their numbers. Nothing follows the last one.
fn of_task(task: &str, steps: &[ImportStep], document: Option<i64>) -> Steps {
    let last = steps.len() - 1;
    let steps = steps.iter().enumerate();
    let steps = steps.map(|(index, step)| {
        let document = document.filter(|_| index == last);
        (task.to_owned(), *step, document)
    });
    steps.collect()
}

fn owned_by(user: i64) -> ImportValues {
    ImportValues {
        owner_id: Some(user),
        ..Default::default()
    }
}

/// The browser hears that the import has failed, and nothing after it.
async fn refused(importer: &Importer, browser: &mut Browser, task: &str, step: ImportStep) {
    let record = importer.end_of(task).await;
    assert_eq!(record.status, "failure", "{record:?}");
    let expected = of_task(task, &[ImportStep::NewFile, step], None);
    assert_eq!(steps(browser.heard(&importer.test).await), expected);
}

on_every_system! {
    async fn an_import_tells_its_steps_to_its_owner_only(database: TestDatabase) {
        use ImportStep::*;
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let mut anna = reader(test, "anna", &UPLOADER).await;
        let mut ben = reader(test, "ben", &UPLOADER).await;
        let mut root = superuser(test).await;
        let actor = test.actor(anna.user).await;
        let working = importer.start().await;

        let values = owned_by(anna.user);
        let task = working.upload(&actor, "a.txt", b"text", values).await.unwrap();
        let mut heard = Vec::new();
        let document = loop {
            let message = next(&mut anna.listener).await.unwrap();
            let LiveMessage::Import(import) = &message else {
                panic!("{message:?}");
            };
            assert_eq!(import.file_name, "a.txt");
            assert_eq!(import.audience.owner, Some(anna.user));
            let id = import.document_id;
            heard.push(message);
            if let Some(id) = id {
                break id;
            }
        };
        // The document is there when the message arrives.
        assert_eq!(importer.document(&actor, document).await.title, "a");
        let all = [NewFile, ParsingDocument, GeneratingThumbnail, ParseDate, SaveDocument, Finished];
        let expected = of_task(&task, &all, Some(document));
        assert_eq!(steps(heard), expected);
        assert_eq!(steps(anna.heard(test).await), []);
        assert_eq!(steps(root.heard(test).await), expected);
        assert_eq!(steps(ben.heard(test).await), []);

        // Nobody looks for a date that the sender has given.
        let created = Date::from_calendar_date(2020, Month::May, 1).ok();
        let values = ImportValues { created, ..owned_by(anna.user) };
        let task = working.upload(&actor, "b.txt", b"other", values).await.unwrap();
        let document = importer.end_of(&task).await.result["document_id"].as_i64();
        let some = [NewFile, ParsingDocument, GeneratingThumbnail, SaveDocument, Finished];
        assert_eq!(steps(anna.heard(test).await), of_task(&task, &some, document));

        // Everybody can see the document of a file without an owner.
        let task = working.consume(&importer.file("c.txt", b"third")).await;
        let document = importer.end_of(&task).await.result["document_id"].as_i64();
        for browser in [&mut anna, &mut ben] {
            assert_eq!(steps(browser.heard(test).await), of_task(&task, &all, document));
        }
        working.stop().await;
    }

    async fn a_refused_file_has_one_last_message_with_the_reason(database: TestDatabase) {
        use ImportStep::*;
        let mut importer = Importer::new(database).await;
        importer.settings.deletes_duplicates = true;
        let mut anna = reader(&importer.test, "anna", &UPLOADER).await;
        let mut root = superuser(&importer.test).await;
        let actor = importer.test.actor(anna.user).await;
        let working = importer.start().await;
        let system = Actor::system();

        let bytes = [0x81, 0x9e, 0x03, 0xf5, 0x00, 0xc4].repeat(50);
        let task = working.consume(&importer.file("x.bin", &bytes)).await;
        importer.end_of(&task).await;
        let expected = of_task(&task, &[NewFile, ParsingDocument, UnsupportedType], None);
        assert_eq!(steps(root.heard(&importer.test).await), expected);
        assert_eq!(steps(anna.heard(&importer.test).await), expected);

        let missing = importer.file("gone.txt", b"gone");
        let values = ImportValues { archive_serial_number: Some(7), ..owned_by(anna.user) };
        let first = working.upload(&actor, "a.txt", b"text", values.clone()).await.unwrap();
        let first = importer.end_of(&first).await.result["document_id"].as_i64().unwrap();
        assert_eq!(anna.heard(&importer.test).await.len(), 6);

        let second = working.upload(&actor, "b.txt", b"text", owned_by(anna.user)).await.unwrap();
        refused(&importer, &mut anna, &second, DocumentAlreadyExists).await;
        let third = working.upload(&actor, "c.txt", b"new", values.clone()).await.unwrap();
        refused(&importer, &mut anna, &third, AsnAlreadyExists).await;
        importer.test.archive.move_to_trash(&system, first).await.unwrap();
        anna.heard(&importer.test).await;
        let second = working.upload(&actor, "b.txt", b"text", owned_by(anna.user)).await.unwrap();
        refused(&importer, &mut anna, &second, DocumentAlreadyExistsInTrash).await;
        let third = working.upload(&actor, "c.txt", b"new", values).await.unwrap();
        refused(&importer, &mut anna, &third, AsnAlreadyExistsInTrash).await;

        // Another user cannot see the document, and does not hear where it is.
        let (ben, _) = importer.test.user("ben", &UPLOADER).await;
        let mut ben = browser(&importer.test, ben).await;
        let actor = importer.test.actor(ben.user).await;
        let values = ImportValues { archive_serial_number: Some(7), ..owned_by(ben.user) };
        let second = working.upload(&actor, "b.txt", b"text", owned_by(ben.user)).await.unwrap();
        refused(&importer, &mut ben, &second, DocumentAlreadyExists).await;
        let third = working.upload(&actor, "c.txt", b"new", values).await.unwrap();
        refused(&importer, &mut ben, &third, AsnAlreadyExists).await;
        working.stop().await;

        // The file and the number can go wrong while the import waits.
        let imports = importer.imports();
        let gone = consume(&imports, &missing).await;
        fs::remove_file(&missing).unwrap();
        let working = importer.start().await;
        refused(&importer, &mut ben, &gone, FileNotFound).await;
        working.stop().await;
    }

    async fn a_number_that_is_too_large_has_its_own_message(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let mut anna = reader(&importer.test, "anna", &UPLOADER).await;
        let actor = importer.test.actor(anna.user).await;
        let values = ImportValues { archive_serial_number: Some(8), ..owned_by(anna.user) };
        let imports = importer.imports();
        let task = upload(&imports, &actor, "a.txt", b"text", values).await.unwrap();
        // The answer to an upload refuses such a number. A barcode can have one.
        importer.test.sql(
            "UPDATE depaper_tasks SET input = REPLACE(input, '\"asn\":8', '\"asn\":4294967296')",
        ).await;
        let working = importer.start().await;
        refused(&importer, &mut anna, &task, ImportStep::AsnValueOutOfRange).await;
        working.stop().await;
    }

    async fn nothing_follows_the_last_message_of_an_import(database: TestDatabase) {
        use ImportStep::*;
        let mut importer = Importer::new(database).await;
        let signal = importer.path("signal");
        // The first program of an import waits for the test, but not for ever.
        let wait = format!(
            "for _ in $(seq 300); do [ -e '{}' ] && break; sleep 0.1; done\nexec file \"$@\"",
            signal.display(),
        );
        let mut anna = reader(&importer.test, "anna", &UPLOADER).await;
        let actor = importer.test.actor(anna.user).await;
        let imports = importer.imports();
        let values = owned_by(anna.user);
        let task = upload(&imports, &actor, "a.txt", b"text", values).await.unwrap();
        importer.programs.file = importer.program("slow", &wait);
        let working = importer.start().await;
        for step in of_task(&task, &[NewFile, ParsingDocument], None) {
            let message = next(&mut anna.listener).await.unwrap();
            assert_eq!(steps(vec![message]), [step]);
        }
        // Another server has ended the task, and this one does not know it yet.
        importer.test.sql("UPDATE depaper_tasks SET status = 'failure', finished_at = 1").await;
        fs::write(&signal, "").unwrap();
        working.stop().await;
        assert_eq!(steps(anna.heard(&importer.test).await), []);
    }

    async fn an_import_that_the_queue_ends_has_one_last_message(database: TestDatabase) {
        use ImportStep::*;
        let mut importer = Importer::new(database).await;
        importer.time = Duration::from_secs(2);
        let slow = importer.program("slow", "sleep 60");
        let mut anna = reader(&importer.test, "anna", &UPLOADER).await;
        let mut ben = reader(&importer.test, "ben", &UPLOADER).await;
        let actor = importer.test.actor(anna.user).await;
        let imports = importer.imports();
        let user = anna.user;
        let owned = || owned_by(user);
        let task = upload(&imports, &actor, "a.txt", b"text", owned()).await.unwrap();
        importer.programs.file = slow;
        let working = importer.start().await;
        assert_eq!(importer.end_of(&task).await.status, "failure");
        working.stop().await;
        let expected = of_task(&task, &[NewFile, ParsingDocument, Failed], None);
        assert_eq!(steps(anna.heard(&importer.test).await), expected);

        // The server stops three times. Only the last attempt is the end.
        importer.time = Duration::from_secs(60);
        let task = upload(&imports, &actor, "b.txt", b"other", owned()).await.unwrap();
        let mut attempts = vec![task];
        for attempt in 1..=3 {
            let working = importer.start().await;
            let started = [NewFile, ParsingDocument];
            for step in of_task(attempts.last().unwrap(), &started, None) {
                let message = next(&mut anna.listener).await.unwrap();
                assert_eq!(steps(vec![message]), [step], "attempt {attempt}");
            }
            working.stop().await;
            let record = importer.record(attempts.last().unwrap()).await;
            attempts.extend(record.result["next_task_id"].as_str().map(str::to_owned));
        }
        assert_eq!(attempts.len(), 3);
        let expected = of_task(&attempts[2], &[Failed], None);
        assert_eq!(steps(anna.heard(&importer.test).await), expected);
        assert_eq!(steps(ben.heard(&importer.test).await), []);
    }
}
