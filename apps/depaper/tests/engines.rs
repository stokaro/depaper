//! Imports of PDF files and pictures with the real engines. They need the
//! programs that `tools/install-engine-packages.sh` installs, so `cargo test`
//! leaves them out. Run them with `cargo xtask check --engines`.

mod barcodes;
mod collate;
#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
#[path = "../../../crates/core/tests/common/files.rs"]
mod files;
mod growing_files;
mod importer;
#[allow(dead_code)]
mod installation;
#[allow(dead_code)]
mod killed;
mod mailroom;
mod page_edits;
#[allow(dead_code)]
mod program;
mod remote_ocr;
mod renewals;
mod signed;

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use common::{TestDatabase, random_password};
use depaper_core::{
    Actor, BulkAction, BulkEdit, ConfigurationInput, Document, DocumentSelection, ImportTarget,
    ImportValues, Language, Location, Property, SearchIndex, SearchOrder, SearchText, Trigger,
    Within,
};
use depaper_database::System;
use depaper_processing::{ArchiveFiles, Languages, Pages, Programs};
use depaper_storage::Folder;
use depaper_test_documents::mail;
use depaper_test_documents::office::{self, OfficeDocument, pack};
use depaper_test_documents::{create, old_sheet, open, rich_text};
use image::GrayImage;
use importer::{Importer, Record, Working, is_gone};
use serde_json::{Value, json};

const PDF: &str = "application/pdf";

#[tokio::test]
async fn the_form_editor_tests_the_zone_on_the_shown_file_without_changing_it() {
    use common::{NewDocument, NewFile};
    use depaper_core::OcrZone;

    let importer = importer().await;
    let imports = importer.imports();
    let test = &importer.test;
    let entry = NewDocument {
        file: NewFile {
            mime_type: "image/png".into(),
            has_archive_file: true,
            ..Default::default()
        },
        ..NewDocument::titled("Keep this title")
    };
    let id = entry.insert(&test.database).await;
    let write = |folder, suffix: &str, data: &[u8]| {
        let path = imports
            .media()
            .folder(folder)
            .join(format!("{id:07}.{suffix}"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, data).unwrap();
        path
    };
    let png = depaper_test_documents::barcode_label();
    let pdf = sample("producer-cairo.pdf");
    let first = write(Folder::Originals, "png", &png);
    let shown = write(Folder::ArchiveFiles, "pdf", &pdf);
    let actor = &test.system;
    let page = imports.ocr_page(actor, id, None, 1).await.unwrap();
    assert_eq!(page.media_type, "image/jpeg");
    let zone = OcrZone {
        width: 1150,
        height: 124,
        y: 83,
        source_width: Some(1240),
        source_height: Some(1754),
        transform: "uppercase".into(),
        ocr_language: "eng".into(),
        validation_regex: "OTHER".into(),
        ..OcrZone::default()
    };
    let read = async |zone| imports.test_ocr_zone(actor, id, None, zone).await.unwrap();
    let result = read(zone.clone()).await;
    assert_eq!(
        result.raw_text.as_deref(),
        Some("Marlowe Street Boiler Service")
    );
    assert_eq!(
        result.value.as_deref(),
        Some("MARLOWE STREET BOILER SERVICE")
    );
    assert_eq!(result.regex_match, Some(false));
    let missing = read(OcrZone {
        page: Some(9),
        ..zone
    })
    .await;
    assert!(missing.raw_text.is_none() && missing.value.is_none() && missing.regex_match.is_none());
    assert_eq!(importer.document(actor, id).await.title, entry.title);
    assert_eq!(fs::read(first).unwrap(), png);
    assert_eq!(fs::read(shown).unwrap(), pdf);
}

#[tokio::test]
async fn read_form_values_from_the_archive_when_there_is_one() {
    use depaper_core::{
        CustomField, CustomFieldInput, CustomValue, DataType, LabelInput, OcrTemplate,
        OcrTemplateInput, OcrZone,
    };
    use depaper_processing::Stop;

    let importer = importer().await;
    let imports = importer.imports();
    let test = &importer.test;
    let field = test
        .archive
        .create::<CustomField>(
            &test.system,
            CustomFieldInput {
                name: Some("Report".into()),
                data_type: Some(DataType::String),
                ..Default::default()
            },
            Default::default(),
        )
        .await
        .unwrap()
        .shown()
        .unwrap()
        .object;
    let name = OcrZone {
        name: "Label".into(),
        target: "title".into(),
        x: 0,
        y: 40,
        width: 535,
        height: 57,
        ocr_language: "eng".into(),
        transform: "uppercase".into(),
        validation_regex: "MARLOWE .+ SERVICE".into(),
        ..Default::default()
    };
    let part = OcrZone {
        name: "Text".into(),
        target: "custom_field".into(),
        custom_field_id: Some(field.id),
        transform: "none".into(),
        validation_regex: String::new(),
        ..name.clone()
    };
    let absent = OcrZone {
        name: "Number".into(),
        target: "asn".into(),
        page: Some(9),
        ..name.clone()
    };
    let form = test
        .archive
        .create::<OcrTemplate>(
            &test.system,
            OcrTemplateInput {
                label: LabelInput {
                    name: Some("Letter".into()),
                    ..Default::default()
                },
                source_width: Some(595),
                source_height: Some(842),
                zones: Some(vec![name, part, absent]),
                ..Default::default()
            },
            Default::default(),
        )
        .await
        .unwrap()
        .shown()
        .unwrap()
        .object;
    let pdf = importer.file("letter.pdf", &sample("producer-cairo.pdf"));
    let other = importer.file("letter.txt", b"A different original.");
    let stop = Stop::new();
    let values = form
        .read_zones(&imports, &other, "text/plain", Some(&pdf), &stop)
        .await
        .unwrap();
    assert_eq!(
        values.title.as_deref(),
        Some("MARLOWE STREET BOILER SERVICE")
    );
    assert_eq!(
        values.fields.get(&field.id),
        Some(&CustomValue::Text("Marlowe Street Boiler Service".into()))
    );
    assert_eq!(values.serial, None);
    let from_pdf = form
        .read_zones(&imports, &pdf, PDF, None, &stop)
        .await
        .unwrap();
    assert_eq!(from_pdf, values);
    let from_text = form
        .read_zones(&imports, &other, "text/plain", None, &stop)
        .await
        .unwrap();
    assert_eq!(from_text, Default::default());
    assert_eq!(fs::read(&other).unwrap(), b"A different original.");
    assert_eq!(fs::read(&pdf).unwrap(), sample("producer-cairo.pdf"));
}

async fn boiler_form(importer: &Importer, enabled: bool) -> (i64, i64) {
    use depaper_core::{
        CustomField, CustomFieldInput, DataType, LabelInput, MatchAlgorithm, OcrTemplate,
        OcrTemplateInput, OcrZone,
    };
    let test = &importer.test;
    let field = test
        .create::<CustomField>(CustomFieldInput {
            name: Some("Report".into()),
            data_type: Some(DataType::String),
            ..Default::default()
        })
        .await
        .object
        .id;
    let title = OcrZone {
        name: "Heading".into(),
        target: "title".into(),
        x: 0,
        y: 40,
        width: 535,
        height: 57,
        ocr_language: "eng".into(),
        transform: "uppercase".into(),
        ..Default::default()
    };
    let report = OcrZone {
        name: "Text".into(),
        target: "custom_field".into(),
        custom_field_id: Some(field),
        transform: "none".into(),
        ..title.clone()
    };
    let number = OcrZone {
        name: "Customer".into(),
        target: "asn".into(),
        x: 180,
        y: 94,
        width: 34,
        height: 23,
        transform: "numeric".into(),
        ..title.clone()
    };
    let form = test
        .create::<OcrTemplate>(OcrTemplateInput {
            label: LabelInput {
                name: Some("Boiler".into()),
                match_text: Some("Marlowe".into()),
                match_algorithm: Some(MatchAlgorithm::AnyWord),
                ..Default::default()
            },
            is_enabled: Some(enabled),
            source_width: Some(595),
            source_height: Some(842),
            zones: Some(vec![title, report, number]),
            ..Default::default()
        })
        .await;
    (form.object.label.id, field)
}

const HEADING: &str = "MARLOWE STREET BOILER SERVICE";

#[tokio::test]
async fn form_zones_on_import_fill_only_missing_values() {
    use depaper_core::{
        CustomValue, Workflow, WorkflowActionInput, WorkflowInput, WorkflowTriggerInput,
    };
    let report = "Marlowe Street Boiler Service";
    for (given, value) in [
        (None, None),
        (Some("My title"), None),
        (Some(""), None),
        (None, Some("From the sender")),
    ] {
        let importer = importer().await;
        let (_, field) = boiler_form(&importer, true).await;
        let tag = importer.test.tag("Recognized", None).await;
        let mut trigger = WorkflowTriggerInput::default();
        trigger.kind = Some(2);
        trigger.is_for_every_file = true;
        trigger.filter_custom_field_query = Some(Some(json!([field, "exact", report]).to_string()));
        let mut action = WorkflowActionInput::default();
        action.kind = Some(1);
        action.references = vec![("assign_tags", vec![tag])];
        importer
            .test
            .create::<Workflow>(WorkflowInput {
                name: Some("Tag imports".into()),
                triggers: Some(vec![trigger]),
                actions: Some(vec![action]),
                ..Default::default()
            })
            .await;
        let working = importer.start().await;
        let values = ImportValues {
            title: given.map(str::to_owned),
            custom_fields: vec![(field, json!(value))],
            ..Default::default()
        };
        let task = working
            .upload(
                &Actor::system(),
                "form.pdf",
                &sample("producer-cairo.pdf"),
                values,
            )
            .await
            .unwrap();
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success", "{record:?}");
        let id = record.result["document_id"].as_i64().unwrap();
        let document = importer.document(&Actor::system(), id).await;
        assert_eq!(
            document.title,
            given.filter(|s| !s.is_empty()).unwrap_or(HEADING)
        );
        assert_eq!(document.custom_fields.len(), 1);
        assert_eq!(
            document.custom_fields[0].value,
            Some(CustomValue::Text(value.unwrap_or(report).into()))
        );
        assert_eq!(
            document.tags,
            if value.is_none() { vec![tag] } else { vec![] }
        );
        working.stop().await;
    }
}

#[tokio::test]
async fn form_zones_keep_other_values_if_the_number_is_claimed_before_commit() {
    for race in [false, true] {
        let importer = importer().await;
        let working = importer.start().await;
        let first = import_document(&importer, &working, "other.txt", b"The other document").await;
        boiler_form(&importer, true).await;
        if race {
            // The import reads the form before it reserves an ID for the new file.
            importer.test.sql(&format!(
                "CREATE TRIGGER reserve_number AFTER UPDATE OF last_document_id ON depaper_installation BEGIN
                     UPDATE depaper_documents SET archive_serial_number=40713 WHERE id={};
                 END",first.id
            )).await;
        }
        let after = import_document(
            &importer,
            &working,
            "form.pdf",
            &sample("producer-cairo.pdf"),
        )
        .await;
        assert_eq!(after.archive_serial_number, (!race).then_some(40713));
        assert_eq!(after.title, HEADING);
        assert_eq!(after.custom_fields.len(), 1);
        working.stop().await;
    }
}

#[tokio::test]
async fn form_zones_of_a_new_version_change_the_main_document() {
    let importer = importer().await;
    let working = importer.start().await;
    let before = import_document(&importer, &working, "old.pdf", &sample("text.pdf")).await;
    boiler_form(&importer, true).await;
    assert_ne!(before.title, HEADING);
    let target = ImportTarget::Version {
        document: before.id,
        label: None,
    };
    let task = working
        .upload(
            &Actor::system(),
            "form.pdf",
            &sample("producer-cairo.pdf"),
            target,
        )
        .await
        .unwrap();
    let record = importer.end_of(&task).await;
    assert_eq!(record.status, "success", "{record:?}");
    let after = importer.document(&Actor::system(), before.id).await;
    assert_eq!(after.title, HEADING);
    assert_eq!(after.custom_fields.len(), 1);
    working.stop().await;
}

#[tokio::test]
async fn form_zones_by_hand_can_use_a_disabled_template_and_skip_unchanged_values() {
    let importer = importer().await;
    let (form, _) = boiler_form(&importer, false).await;
    let working = importer.start().await;
    let before = import_document(
        &importer,
        &working,
        "form.pdf",
        &sample("producer-cairo.pdf"),
    )
    .await;
    let permissions = ["change_document"];
    let (user, _) = importer.test.user("clara", &permissions).await;
    let actor = importer.test.actor(user).await;
    let imports = importer.imports();
    let run = async |choice| {
        imports
            .run_zone_ocr(&actor, before.id, None, choice, Trigger::ApiUpload)
            .await
            .unwrap()
    };
    assert!(run(None).await.is_none());
    let mut previous = None;
    for _ in 0..2 {
        let task = run(Some(form)).await.unwrap();
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success", "{record:?}");
        let after = importer.document(&Actor::system(), before.id).await;
        assert_eq!(after.title, HEADING);
        assert_eq!(after.custom_fields.len(), 1);
        if let Some(time) = previous {
            assert_eq!(after.modified_at, time);
        }
        previous = Some(after.modified_at);
    }
    working.stop().await;
}

#[tokio::test]
async fn form_zones_require_an_author_who_can_edit_and_a_reader_who_can_see_the_form() {
    use depaper_core::{Grants, GrantsInput, HoldersInput, OcrTemplate, SharingInput};
    for (share, edit, group) in [
        (false, true, false),
        (true, false, false),
        (true, true, false),
        (true, true, true),
    ] {
        let importer = importer().await;
        let test = &importer.test;
        let (reader, _) = test
            .user(
                "reader",
                &["view_document", "view_ocrtemplate", "add_document"],
            )
            .await;
        let (author, _) = test
            .user("author", &["view_document", "change_document"])
            .await;
        let (id, _) = boiler_form(&importer, true).await;
        let mut grants = Grants::default();
        if group {
            let editors = test.group("editors", &[]).await;
            test.join(author, &[editors]).await;
            grants.change.groups.push(editors);
        } else if edit {
            grants.change.users.push(author);
        } else {
            grants.view.users.push(author);
        }
        let sharing = SharingInput {
            owner: Some(Some(author)),
            grants: share.then_some(GrantsInput {
                view: HoldersInput {
                    users: Some(vec![reader]),
                    ..Default::default()
                },
                ..Default::default()
            }),
        };
        let open = test
            .archive
            .open::<OcrTemplate>(&test.system, id)
            .await
            .unwrap();
        open.save(Default::default(), sharing, Default::default())
            .await
            .unwrap();
        let working = importer.start().await;
        let values = ImportValues {
            owner_id: Some(reader),
            grants,
            ..Default::default()
        };
        let task = working
            .upload(
                &Actor::system(),
                "form.pdf",
                &sample("producer-cairo.pdf"),
                values,
            )
            .await
            .unwrap();
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success", "{record:?}");
        let doc = record.result["document_id"].as_i64().unwrap();
        let document = importer.document(&Actor::system(), doc).await;
        assert_eq!(
            document.title == HEADING,
            share && edit,
            "share {share}, edit {edit}, group {group}"
        );
        working.stop().await;
    }
}

#[tokio::test]
async fn form_zones_that_are_discarded_do_not_redirect_the_import_task() {
    use depaper_core::{Workflow, WorkflowActionInput, WorkflowInput, WorkflowTriggerInput};
    let importer = importer().await;
    let test = &importer.test;
    let (form, field) = boiler_form(&importer, true).await;
    let (other, _) = test.user("other", &["view_document"]).await;
    let mut trigger = WorkflowTriggerInput::default();
    trigger.kind = Some(2);
    trigger.is_for_every_file = true;
    trigger.filter_custom_field_query = Some(Some(
        json!([field, "exact", "Marlowe Street Boiler Service"]).to_string(),
    ));
    let mut action = WorkflowActionInput::default();
    action.kind = Some(1);
    action.references = vec![("assign_owner", vec![other])];
    test.create::<Workflow>(WorkflowInput {
        name: Some("Send reports".into()),
        triggers: Some(vec![trigger]),
        actions: Some(vec![action]),
        ..Default::default()
    })
    .await;
    // Simulate a change between reading the page and the final check.
    test.sql(&format!(
        "CREATE TRIGGER stale AFTER INSERT ON depaper_documents WHEN NEW.owner_id = {other} BEGIN
        UPDATE depaper_ocr_templates SET is_enabled = 0 WHERE id = {form};
        END"
    ))
    .await;
    let working = importer.start().await;
    let file = importer.file("statement.pdf", &sample("producer-cairo.pdf"));
    let record = importer.end_of(&working.consume(&file).await).await;
    assert_eq!(record.status, "success", "{record:?}");
    assert_eq!(test.owners("depaper_documents").await, [None]);
    assert_eq!(record.owner, None);
    let doc = importer
        .document(
            &Actor::system(),
            record.result["document_id"].as_i64().unwrap(),
        )
        .await;
    assert!(doc.custom_fields.is_empty());
    assert_eq!(doc.title, "statement");
    working.stop().await;
}

#[tokio::test]
async fn form_zones_with_a_broken_rule_do_not_report_a_successful_batch() {
    let importer = importer().await;
    let test = &importer.test;
    let (id, _) = boiler_form(&importer, true).await;
    let (editor, _) = test
        .user(
            "editor",
            &["change_document", "view_document", "view_ocrtemplate"],
        )
        .await;
    let actor = test.actor(editor).await;
    test.sql(&format!(
        "UPDATE depaper_ocr_templates SET match_text='(',match_algorithm=4 WHERE id={id}"
    ))
    .await;
    let working = importer.start().await;
    let document = import_document(
        &importer,
        &working,
        "form.pdf",
        &sample("producer-cairo.pdf"),
    )
    .await;
    assert_eq!(document.title, "form");
    let edit = BulkEdit {
        method: "run_zone_ocr",
        action: BulkAction::ReadZones {
            template: None,
            version: None,
        },
        trigger: Trigger::ApiUpload,
    };
    let selection = DocumentSelection::Ids(vec![document.id]);
    let task = test
        .archive
        .start_bulk_edit(&actor, &selection, &edit)
        .await
        .unwrap();
    let record = importer.end_of(&task).await;
    assert_eq!(record.status, "failure", "{record:?}");
    assert_eq!(
        record.result["failed"],
        json!([{ "document_id": document.id, "reason": "ocr_failed" }])
    );
    let one = working
        .imports
        .run_zone_ocr(&actor, document.id, None, None, Trigger::ApiUpload)
        .await
        .unwrap();
    let one = one.expect("no definite answer from the rule");
    assert_eq!(importer.end_of(&one).await.status, "failure");
    working.stop().await;
}

async fn skip_at_start(importer: &Importer, pattern: &str) {
    use depaper_core::{Workflow, WorkflowActionInput, WorkflowInput, WorkflowTriggerInput};

    let mut trigger = WorkflowTriggerInput::default();
    trigger.kind = Some(1);
    trigger.filter_filename = Some(Some(pattern.into()));
    trigger.is_for_every_file = true;
    let mut skip = WorkflowActionInput::default();
    skip.kind = Some(6);
    importer
        .test
        .create::<Workflow>(WorkflowInput {
            name: Some("Leave the second output in its task".into()),
            triggers: Some(vec![trigger]),
            actions: Some(vec![skip]),
            ..WorkflowInput::default()
        })
        .await;
}

async fn importer() -> Importer {
    with_engines(Importer::new(TestDatabase::create(System::Sqlite).await).await)
}

fn with_engines(importer: Importer) -> Importer {
    Importer {
        programs: programs(),
        ..importer
    }
}

fn programs() -> Programs {
    let pdfium = std::env::var_os("DEPAPER_PDFIUM").map_or_else(
        || {
            let name = format!("libpdfium{}", std::env::consts::DLL_SUFFIX);
            let workspace = std::env::current_dir().unwrap().join("../..");
            workspace.join("target/pdfium").join(name)
        },
        PathBuf::from,
    );
    Programs {
        pdfium,
        ..importer::programs()
    }
}

/// See `page_edits::kills`. The copy of this program runs only this test.
#[tokio::test(flavor = "multi_thread")]
async fn the_server_of_page_edits() {
    page_edits::kills::serve().await;
}

/// See `renewals::kills`.
#[tokio::test(flavor = "multi_thread")]
async fn the_server_of_renewals() {
    renewals::kills::serve().await;
}

/// The same with a search index. The task keeps the index up to date.
async fn searching_importer() -> (Importer, tokio::task::JoinHandle<()>) {
    let mut importer = importer().await;
    let index = importer.path("search");
    let index = SearchIndex::new(
        index,
        Some(Language::English),
        depaper_config::TimeZone::UTC,
        None,
    );
    importer.test.archive = importer.test.archive.clone().with_search(index);
    let archive = importer.test.archive.clone();
    let keeper = tokio::spawn(async move { archive.keep_search_index().await });
    (importer, keeper)
}

fn sample(name: &str) -> Vec<u8> {
    create(name).expect(name).content
}

/// Uploads a file as the system, and waits for the end.
async fn import(importer: &Importer, working: &Working, name: &str, content: &[u8]) -> Record {
    let system = Actor::system();
    let task = working.upload(&system, name, content, ImportValues::default());
    importer.end_of(&task.await.unwrap()).await
}

async fn import_document(
    importer: &Importer,
    working: &Working,
    name: &str,
    content: &[u8],
) -> Document {
    let record = import(importer, working, name, content).await;
    assert_eq!(record.status, "success", "{name}: {record:?}");
    let id = record.result["document_id"].as_i64().unwrap();
    importer.document(&Actor::system(), id).await
}

fn has_archive_file(document: &Document) -> bool {
    document.first_file().unwrap().archive_path.is_some()
}

fn failure(record: &Record) -> &str {
    assert_eq!(record.status, "failure", "{record:?}");
    record.result["error_message"].as_str().unwrap()
}

fn stored(importer: &Importer, folder: &str, id: i64, extension: &str) -> Option<Vec<u8>> {
    let path = format!("media/documents/{folder}/{id:07}.{extension}");
    fs::read(importer.path(&path)).ok()
}

fn thumbnail(importer: &Importer, id: i64) -> GrayImage {
    let picture = stored(importer, "depaper-thumbnails", id, "webp").unwrap();
    image::load_from_memory(&picture).unwrap().to_luma8()
}

/// Runs qpdf, which can change a sample.
fn qpdf(importer: &Importer, content: &[u8], arguments: &[&str]) -> Vec<u8> {
    let (input, output) = (importer.path("in.pdf"), importer.path("out.pdf"));
    fs::write(&input, content).unwrap();
    let mut command = Command::new("qpdf");
    let status = command.arg(&input).args(arguments).arg(&output).status();
    assert!(status.unwrap().success());
    fs::read(output).unwrap()
}

/// The log of this test program.
#[derive(Clone)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, text: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(text)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

static LOG: LazyLock<Log> = LazyLock::new(|| {
    let log = Log(Arc::default());
    let writer = log.clone();
    // A timestamp can contain a number from the test sheet by chance.
    let subscriber = tracing_subscriber::fmt().with_ansi(false).without_time();
    subscriber.with_writer(move || writer.clone()).init();
    // Another test can reach a message for the first time while the subscriber
    // starts. This call asks for all messages again.
    tracing::callsite::rebuild_interest_cache();
    log
});

/// The lines about one file.
fn log_of(name: &str) -> String {
    let log = String::from_utf8(LOG.0.lock().unwrap().clone()).unwrap();
    let lines = log.lines().filter(|line| line.contains(name));
    lines.map(|line| format!("{line}\n")).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn each_kind_of_file_gets_its_text_and_its_files() {
    let importer = importer().await;
    let working = importer.start().await;
    // Whether there is an archive file, with the default settings.
    for (name, given_as, extension, has_archive) in [
        ("text.pdf", "text.pdf", "pdf", false),
        ("text.pdf", "x.txt", "pdf", false),
        ("scan-gray.pdf", "scan-gray.pdf", "pdf", true),
        ("page.png", "page.png", "png", true),
        ("photo-turned.jpg", "photo.jpeg", "jpg", true),
        ("damaged-start.pdf", "odd.pdf", "pdf", false),
    ] {
        let facts = create(name).unwrap();
        let document = import_document(&importer, &working, given_as, &facts.content).await;
        let id = document.id;
        let file = document.first_file().unwrap();
        // After a repair, the one with the damaged start is a PDF too.
        let media_type = match facts.media_type {
            "application/octet-stream" => "application/pdf",
            media_type => media_type,
        };
        assert_eq!(file.mime_type, media_type, "{name}");
        assert_eq!(file.original_name.as_deref(), Some(given_as));
        let is_picture = facts.media_type.starts_with("image/");
        let page_count = (!is_picture).then_some(facts.pages.len() as i32);
        assert_eq!(document.page_count, page_count, "{name}");
        assert_eq!(
            stored(&importer, "originals", id, extension).as_ref(),
            Some(&facts.content)
        );
        let archive = stored(&importer, "archive", id, "pdf");
        assert_eq!(archive.is_some(), has_archive, "{name}");
        assert_eq!(has_archive_file(&document), has_archive, "{name}");
        assert!(archive.is_none_or(|archive| archive.starts_with(b"%PDF")));
        let words = facts.pages.iter().flat_map(|page| &page.words);
        let words: Vec<_> = words.map(|word| word.text.as_str()).collect();
        let found = words
            .iter()
            .filter(|word| document.content.contains(**word));
        let share = found.count() as f64 / words.len() as f64;
        assert!(share > 0.9, "{name}: {share}\n{}", document.content);
        thumbnail(&importer, id);
    }
    assert!(importer.is_tidy().await);
    assert_eq!(importer.files("data"), [""; 0]);
    assert_eq!(importer.files("scratch"), [""; 0]);
    working.stop().await;
}

/// What the engines read must be what a user writes, also in a script that runs
/// from right to left.
#[tokio::test(flavor = "multi_thread")]
async fn the_search_finds_an_imported_file_by_its_words() {
    let (importer, keeper) = searching_importer().await;
    let working = importer.start().await;
    // The text recognition can read a word of the scan wrongly.
    for (name, most_missing) in [("producer-chrome-arabic.pdf", 0), ("scan-gray.pdf", 4)] {
        let facts = create(name).unwrap();
        let document = import_document(&importer, &working, name, &facts.content).await;
        let words = facts.pages.iter().flat_map(|page| &page.words);
        let words = words.map(|word| word.text.trim_matches(|sign: char| !sign.is_alphanumeric()));
        let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
        let mut missing = Vec::new();
        for word in &words {
            let part = (word.to_string(), Within::TitleAndContent);
            for (words, query) in [(Some(part), None), (None, Some(word.to_string()))] {
                let search = SearchText { words, query };
                if !found(&importer, &search).await.contains(&document.id) {
                    missing.push(search);
                }
            }
        }
        assert!(
            words.len() > 20 && missing.len() <= most_missing,
            "{name}: {missing:?}"
        );
    }
    working.stop().await;
    keeper.abort();
}

/// Page count, text, thumbnail and search belong to the newest file.
#[tokio::test(flavor = "multi_thread")]
async fn a_short_version_takes_the_place_of_a_long_document() {
    let (importer, keeper) = searching_importer().await;
    let working = importer.start().await;
    let long = qpdf(
        &importer,
        &sample("text.pdf"),
        &["--pages", ".", "1,1,1,1,1", "--"],
    );
    let short = qpdf(
        &importer,
        &sample("text-links.pdf"),
        &["--pages", ".", "1-2", "--"],
    );
    let before = import_document(&importer, &working, "long.pdf", &long).await;
    assert_eq!(before.page_count, Some(5));
    let system = Actor::system();
    let target = ImportTarget::Version {
        document: before.id,
        label: Some("second".into()),
    };
    let task = working.upload(&system, "short.pdf", &short, target).await;
    let record = importer.end_of(&task.unwrap()).await;
    assert_eq!(record.status, "success", "{record:?}");
    let version = record.result["document_id"].as_i64().unwrap();
    let after = importer.document(&system, before.id).await;
    assert_eq!(
        (after.page_count, after.current_file_id),
        (Some(2), version)
    );
    assert!(after.content.contains("canoes") && !after.content.contains("Blythe"));
    let pictures = [before.id, version].map(|id| thumbnail(&importer, id));
    assert_ne!(pictures[0], pictures[1]);
    assert_eq!(importer.original(before.id).await.1, long);
    let (name, content) = importer.original(version).await;
    assert_eq!(name, format!("{:07}_v2.pdf", before.id));
    assert_eq!(content, short);

    let search = async |word: &str| {
        let words = Some((word.to_owned(), Within::TitleAndContent));
        found(&importer, &SearchText { words, query: None }).await
    };
    assert_eq!(search("canoes").await, [before.id]);
    assert_eq!(search("Blythe").await, [0; 0]);
    let archive = &importer.test.archive;
    archive
        .move_version_to_trash(&system, before.id, version)
        .await
        .unwrap();
    assert_eq!(search("canoes").await, [0; 0]);
    assert_eq!(search("Blythe").await, [before.id]);
    working.stop().await;
    keeper.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_details_of_a_file_have_its_properties() {
    let importer = importer().await;
    let working = importer.start().await;
    let (imports, system) = (importer.imports(), Actor::system());
    let read = async |place: Option<Location>, media_type: &str| {
        let Some(Location::At(folder, path)) = place else {
            return None;
        };
        let files = [(folder, &*path, media_type)];
        let read = imports.properties(&system, &files).await;
        Some(read.unwrap().remove(0).map_err(|error| error.to_string()))
    };
    let value = |properties: &[Property], key: &str| {
        let property = properties.iter().find(|property| property.key == key);
        property.map(|property| property.value.clone())
    };
    let file = sample("text-properties.pdf");
    let document = import_document(&importer, &working, "a.pdf", &file).await;
    let facts = imports
        .file_facts(&system, document.id, None)
        .await
        .unwrap();
    let properties = read(Some(facts.stored.original()), PDF)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        value(&properties, "title").as_deref(),
        Some("The green boat")
    );
    assert_eq!(facts.language, "en");
    assert!(read(facts.stored.archive(), PDF).await.is_none());

    let file = sample("text-properties-broken.pdf");
    let document = import_document(&importer, &working, "b.pdf", &file).await;
    let facts = imports
        .file_facts(&system, document.id, None)
        .await
        .unwrap();
    assert!(
        read(Some(facts.stored.original()), PDF)
            .await
            .unwrap()
            .is_err()
    );

    // The archive file is one of Depaper.
    for name in ["scan-gray.pdf", "page.png"] {
        let document = import_document(&importer, &working, name, &sample(name)).await;
        let facts = imports.file_facts(&system, document.id, None);
        let archive = facts.await.unwrap().stored.archive();
        let properties = read(archive, PDF).await.unwrap().unwrap();
        assert_eq!(value(&properties, "part").as_deref(), Some("2"));
    }

    let letter = pack(&office::docx().parts);
    let document = import_document(&importer, &working, "c.docx", &letter).await;
    let facts = imports.file_facts(&system, document.id, None);
    let stored = facts.await.unwrap().stored;
    let properties = read(Some(stored.original()), &stored.mime_type).await;
    let properties = properties.unwrap().unwrap();
    assert_eq!(
        value(&properties, "dc:title").as_deref(),
        Some("Synthetic letter")
    );
    working.stop().await;
}

/// Somebody asks again and again for the properties of a file that takes all of
/// the time.
#[tokio::test(flavor = "multi_thread")]
async fn one_user_does_not_hold_the_others_up_with_slow_files() {
    let mut importer = importer().await;
    let script = "case \"$*\" in *slow*) sleep 60;; esac\nexec qpdf \"$@\"";
    importer.programs.qpdf = importer.program("some-are-slow", script);
    let user = async |name: &str| {
        let (user, _) = importer.test.user(name, &["add_document"]).await;
        importer.test.actor(user).await
    };
    let (ada, ben) = (user("ada").await, user("ben").await);
    let working = importer.start().await;
    let imports = importer.imports();
    let originals = importer.path("media/documents/originals");
    fs::create_dir_all(&originals).unwrap();
    for name in ["slow.pdf", "usual.pdf"] {
        fs::write(originals.join(name), sample("text-properties.pdf")).unwrap();
    }
    let ended = Arc::new(AtomicUsize::new(0));
    let requests: Vec<_> = (0..12)
        .map(|_| {
            let (imports, ada, ended) = (imports.clone(), ada.clone(), Arc::clone(&ended));
            tokio::spawn(async move {
                let read = imports.properties(&ada, &[(Folder::Originals, "slow.pdf", PDF)]);
                assert!(read.await.unwrap()[0].is_err());
                ended.fetch_add(1, Ordering::SeqCst);
            })
        })
        .collect();
    tokio::time::sleep(Duration::from_millis(300)).await;
    for _ in 0..3 {
        let read = imports.properties(&ben, &[(Folder::Originals, "usual.pdf", PDF)]);
        assert_eq!(read.await.unwrap()[0].as_ref().unwrap().len(), 14);
    }
    let task = working.upload(&ben, "a.txt", b"A text", ImportValues::default());
    let record = importer.end_of(&task.await.unwrap()).await;
    assert_eq!(record.status, "success", "{record:?}");
    // Each request of Ada needs five seconds, and only one runs at a time.
    assert_eq!(ended.load(Ordering::SeqCst), 0);
    for request in requests {
        request.abort();
    }
    working.stop().await;
}

async fn found(importer: &Importer, search: &SearchText) -> Vec<i64> {
    let (system, archive) = (Actor::system(), &importer.test.archive);
    let result = archive.search(&system, search).await.unwrap();
    assert_eq!(result.warning, None);
    let all = common::everything::<Document>();
    let list = archive.list_found(&system, &result, SearchOrder::BestFirst, all);
    list.await.unwrap().all_ids.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pdf_with_something_before_its_header_is_a_pdf() {
    let importer = importer().await;
    let working = importer.start().await;
    let pdf = sample("text.pdf");
    let noise: Vec<u8> = (1..21u32).map(|n| (n * 37 % 251) as u8 ^ 0x80).collect();
    let page = b"<html>\nThe mail server put these lines\nbefore the document\n";
    for before in [&noise[..], page] {
        let content = [before, &pdf].concat();
        let document = import_document(&importer, &working, "x.pdf", &content).await;
        assert!(document.content.contains("Blythe"), "{}", document.content);
        let original = stored(&importer, "originals", document.id, "pdf");
        assert_eq!(original, Some(content));
        assert_eq!(thumbnail(&importer, document.id).width(), 500);
    }
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thumbnail_shows_the_first_page() {
    let importer = importer().await;
    let working = importer.start().await;
    // A page of the size A4, and one of the size A5 across.
    for (name, heights) in [("text.pdf", 707..=708), ("text-page-sizes.pdf", 352..=356)] {
        let document = import_document(&importer, &working, name, &sample(name)).await;
        let picture = thumbnail(&importer, document.id);
        assert_eq!(picture.width(), 500, "{name}");
        assert!(
            heights.contains(&picture.height()),
            "{name}: {}",
            picture.height()
        );
    }

    let table: String = (0..200)
        .map(|line| format!("{line};an item;{}\n", line * 7))
        .collect();
    let document = import_document(&importer, &working, "table.csv", table.as_bytes()).await;
    let picture = thumbnail(&importer, document.id);
    assert_eq!(picture.dimensions(), (500, 700));
    let is_dark = |row: u32| (0..500).any(|column| picture.get_pixel(column, row)[0] < 128);
    assert!((0..40).any(is_dark) && (660..700).any(is_dark));

    // A scan of a full page that lies on its head looks like the upright one.
    let scans = sample("scan-turned.pdf");
    let mut pictures = Vec::new();
    for page in ["1", "3"] {
        let scan = qpdf(&importer, &scans, &["--pages", ".", page, "--"]);
        let name = format!("scan-{page}.pdf");
        let document = import_document(&importer, &working, &name, &scan).await;
        pictures.push(thumbnail(&importer, document.id));
    }
    let [upright, turned] = &pictures[..] else {
        unreachable!()
    };
    assert_eq!(upright.dimensions(), turned.dimensions());
    let on_its_head = image::imageops::rotate180(turned);
    let difference = |other: &GrayImage| -> u64 {
        let pixels = upright.pixels().zip(other.pixels());
        pixels
            .map(|(one, other)| u64::from(one[0].abs_diff(other[0])))
            .sum()
    };
    assert!(difference(turned) * 2 < difference(&on_its_head));
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pdf_with_a_password_is_a_document_with_a_neutral_picture() {
    let importer = importer().await;
    let working = importer.start().await;
    let password = random_password();
    let encrypt = ["--encrypt", &password, &password, "256", "--"];
    let locked = qpdf(&importer, &sample("text.pdf"), &encrypt);
    let document = import_document(&importer, &working, "locked.pdf", &locked).await;
    assert_eq!((&*document.content, document.page_count), ("", None));
    assert!(!has_archive_file(&document));
    assert_eq!(
        stored(&importer, "originals", document.id, "pdf"),
        Some(locked)
    );
    let neutral = depaper_processing::neutral_thumbnail().webp;
    assert_eq!(
        stored(&importer, "depaper-thumbnails", document.id, "webp"),
        Some(neutral)
    );
    working.stop().await;
}

/// Neither the settings nor the text recognition change a signed file.
#[tokio::test(flavor = "multi_thread")]
async fn a_signed_pdf_stays_the_only_file_and_its_signature_stays_valid() {
    LazyLock::force(&LOG);
    let mut importer = importer().await;
    importer.settings.processing.archive_files = ArchiveFiles::Always;
    let working = importer.start().await;
    let checks = tempfile::tempdir().unwrap();
    let paragraph = "BT /F 12 Tf 60 700 Td (The members of the rowing club agree to the new \
                     rules for the boathouse.) Tj ET";
    let photo = sample("photo-profile.jpg");
    let size = create("photo-profile.jpg").unwrap().pages[0].clone();
    let pixels = |points: f32| (points * 200.0 / 72.0).round() as u32;
    let scan = (&photo[..], pixels(size.width), pixels(size.height));
    for (name, content, picture, text) in [
        (
            "signed-text.pdf",
            paragraph,
            None,
            "The members of the rowing club",
        ),
        (
            "signed-scan.pdf",
            "q 595 0 0 842 0 0 cm /I Do Q",
            Some(scan),
            "",
        ),
    ] {
        let pdf = depaper_test_documents::signed::signed_pdf(content, picture);
        assert!(signed::is_valid(checks.path(), &pdf), "{name}");
        let document = import_document(&importer, &working, name, &pdf).await;
        assert!(document.content.starts_with(text), "{}", document.content);
        assert_eq!(document.content.is_empty(), text.is_empty(), "{name}");
        assert!(!has_archive_file(&document), "{name}");
        assert_eq!(document.page_count, Some(1), "{name}");
        let original = stored(&importer, "originals", document.id, "pdf").unwrap();
        assert!(original == pdf, "{name}");
        assert!(signed::is_valid(checks.path(), &original), "{name}");
        let log = log_of(name);
        assert!(log.contains("WARN") && log.contains("is signed"), "{log}");
    }
    working.stop().await;
}

/// Everybody can open these files, so a search finds their words.
#[tokio::test(flavor = "multi_thread")]
async fn a_search_finds_a_restricted_pdf_and_the_values_of_a_form() {
    let (mut importer, keeper) = searching_importer().await;
    importer.settings.processing.archive_files = ArchiveFiles::Always;
    let working = importer.start().await;
    let password = random_password();
    let restrict = ["--encrypt", "", &password, "256", "--print=none", "--"];
    let restricted = |name| qpdf(&importer, &sample(name), &restrict);
    for (name, content, query, has_archive) in [
        ("text.pdf", restricted("text.pdf"), "Blythe", false),
        (
            "scan.pdf",
            restricted("scan-gray.pdf"),
            "Quillfeather",
            false,
        ),
        ("form.pdf", sample("form.pdf"), "Thistlewood", true),
    ] {
        let document = import_document(&importer, &working, name, &content).await;
        assert_eq!(has_archive_file(&document), has_archive, "{name}");
        assert!(document.page_count.is_some(), "{name}");
        let query = Some(query.to_owned());
        let search = SearchText { words: None, query };
        let found = found(&importer, &search).await;
        assert!(found.contains(&document.id), "{name}: {found:?}");
        assert!(stored(&importer, "originals", document.id, "pdf") == Some(content));
    }
    working.stop().await;
    keeper.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_pdf_is_read_and_its_file_stays_as_it_is() {
    LazyLock::force(&LOG);
    let importer = importer().await;
    let working = importer.start().await;
    let start = sample("damaged-start.pdf");
    let sum = ring::digest::digest(&ring::digest::SHA256, &start);
    let sum: String = sum
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    // The second name can only come from a folder or a mail.
    for name in ["a.pdf", "A.PDF"] {
        let path = importer.file(name, &start);
        let record = importer.end_of(&working.consume(&path).await).await;
        assert_eq!(record.status, "success", "{name}: {record:?}");
        let id = record.result["document_id"].as_i64().unwrap();
        let document = importer.document(&Actor::system(), id).await;
        assert!(document.content.contains("Blythe"), "{}", document.content);
        let file = document.first_file().unwrap();
        assert_eq!(
            (&*file.mime_type, &*file.checksum),
            ("application/pdf", &*sum)
        );
        assert!(stored(&importer, "originals", id, "pdf").as_ref() == Some(&start));
        // Nothing is lost, so nobody has to compare anything.
        assert_eq!(record.result["missing"], Value::Null);
    }

    let name = "damaged-end.pdf";
    let cut_off = create(name).unwrap();
    let record = import(&importer, &working, name, &cut_off.content).await;
    assert_eq!(record.status, "success", "{record:?}");
    let missing = json!([{ "kind": "end_of_pdf" }]);
    assert_eq!(record.result["missing"], missing);
    let id = record.result["document_id"].as_i64().unwrap();
    let document = importer.document(&Actor::system(), id).await;
    assert_eq!(document.page_count, Some(3));
    for word in cut_off.pages[..2].iter().flat_map(|page| &page.words) {
        assert!(document.content.contains(&word.text), "{word:?}");
    }
    let log = log_of(name);
    assert!(
        log.contains("page 3: it is empty after the repair"),
        "{log}"
    );
    assert!(log.contains("the file was repaired: "), "{log}");
    assert!(stored(&importer, "originals", document.id, "pdf") == Some(cut_off.content));

    // Whoever reads it again hears it again.
    let records = async || importer.records().await.into_iter().map(|(id, _)| id);
    let before: BTreeSet<_> = records().await.collect();
    let again = BulkEdit {
        method: "reprocess",
        action: BulkAction::ReadAgain,
        trigger: Trigger::ApiUpload,
    };
    let selection = DocumentSelection::Ids(vec![id]);
    let permissions = ["view_document", "change_document"];
    let (editor, _) = importer.test.user("editor", &permissions).await;
    let editor = importer.test.actor(editor).await;
    let archive = &importer.test.archive;
    let task = archive.start_bulk_edit(&editor, &selection, &again);
    let task = task.await.unwrap();
    assert_eq!(importer.end_of(&task).await.status, "success");
    let mut new = records()
        .await
        .filter(|id| !before.contains(id) && *id != task);
    let record = importer.end_of(&new.next().unwrap()).await;
    assert_eq!(record.status, "success", "{record:?}");
    assert_eq!(record.result["missing"], missing);
    working.stop().await;
}

/// The end of the file got lost, for example on a full disk of the scanner.
#[tokio::test(flavor = "multi_thread")]
async fn a_cut_scan_is_imported_and_names_the_page_to_compare() {
    LazyLock::force(&LOG);
    let importer = importer().await;
    let working = importer.start().await;
    let mut content = sample("page.png");
    content.truncate(content.len() * 6 / 10);
    let record = import(&importer, &working, "cut-scan.png", &content).await;
    assert_eq!(record.status, "success", "{record:?}");
    let missing = &record.result["missing"];
    let expected = json!([{ "kind": "parts_of_pictures", "count": 1, "names": ["1"] }]);
    assert_eq!(missing, &expected);
    let id = record.result["document_id"].as_i64().unwrap();
    let document = importer.document(&Actor::system(), id).await;
    assert!(!document.content.is_empty() && has_archive_file(&document));
    let original = stored(&importer, "originals", id, "png");
    assert_eq!(original, Some(content));
    let log = log_of("cut-scan.png");
    assert!(
        log.contains("the file ends too early, missing lines"),
        "{log}"
    );
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_log_and_the_reason_explain_a_missing_archive_file() {
    LazyLock::force(&LOG);
    let mut importer = importer().await;
    importer.settings.processing.archive_files = ArchiveFiles::Always;
    let working = importer.start().await;
    let name = "named-georgian.pdf";
    let document = import_document(&importer, &working, name, &sample(name)).await;
    assert!(!has_archive_file(&document));
    let log = log_of(name);
    assert!(log.contains("page 1") && log.contains("Sylfaen"), "{log}");

    let name = "odd-annotations.pdf";
    let document = import_document(&importer, &working, name, &sample(name)).await;
    assert!(has_archive_file(&document));
    let log = log_of(name);
    let losses = log.matches("not in the archive file, page 1: ").count();
    assert!(losses >= 3, "{log}");

    let name = "odd-huge-page.pdf";
    let record = import(&importer, &working, name, &sample(name)).await;
    let reason = failure(&record);
    for word in [
        "odd-huge-page.pdf: ",
        "page 1",
        "PAPERLESS_OCR_OUTPUT_TYPE",
        "PAPERLESS_ARCHIVE_FILE_GENERATION",
    ] {
        assert!(reason.contains(word), "{reason}");
    }
    assert_eq!(importer.document_ids().await.len(), 2);

    // A text never gets one.
    let text = b"Two  spaces, a\ttab\r\n";
    let document = import_document(&importer, &working, "a.txt", text).await;
    assert!(!has_archive_file(&document));
    assert_eq!(
        (document.content.as_bytes(), document.page_count),
        (&text[..], None)
    );
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_does_not_work_is_not_the_fault_of_the_file() {
    let mut importer = importer().await;
    let user = importer.test.user("ada", &["add_document"]).await.0;
    let ada = importer.test.actor(user).await;
    let real = importer.programs.clone();
    let scan = sample("scan-gray.pdf");
    let not_executable = importer.program("no-qpdf", "exit 0");
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o644);
    fs::set_permissions(&not_executable, mode).unwrap();
    // It dies in its work, as after a defect or without memory.
    let dying = importer.program("dying", "kill -9 $$");
    let damaged = sample("damaged-start.pdf");
    for (name, content, change, words) in [
        ("a.pdf", &scan, ("qpdf", &not_executable), "qpdf"),
        ("d.pdf", &damaged, ("qpdf", &not_executable), "qpdf"),
        ("b.pdf", &scan, ("tesseract", &dying), "esseract"),
        ("c.pdf", &scan, ("pdfium", &dying), "PDFium"),
    ] {
        importer.programs = real.clone();
        match change {
            ("qpdf", path) => importer.programs.qpdf.clone_from(path),
            ("tesseract", path) => importer.programs.tesseract.clone_from(path),
            (_, path) => importer.programs.pdfium.clone_from(path),
        }
        let working = importer.start().await;
        let path = importer.file(name, content);
        let stored = importer.files("media");
        let upload = working.upload(&ada, name, content, ImportValues::default());
        for (task, is_upload) in [
            (upload.await.unwrap(), true),
            (working.consume(&path).await, false),
        ] {
            let record = importer.end_of(&task).await;
            let reason = failure(&record);
            assert!(
                reason.contains(words) && !reason.contains("is damaged"),
                "{reason}"
            );
            let place = match is_upload {
                true => importer.kept_file(&record),
                false => path.clone(),
            };
            assert_eq!(&fs::read(place).unwrap(), content);
        }
        assert!(importer.is_tidy().await);
        assert!(path.exists());
        assert_eq!(importer.files("media"), stored);
        assert_eq!(importer.files("scratch"), [""; 0]);
        working.stop().await;
        // After the repair, the same file works.
        importer.programs = real.clone();
        let working = importer.start().await;
        let record = importer.end_of(&working.consume(&path).await).await;
        assert_eq!(record.status, "success", "{record:?}");
        assert!(importer.is_tidy().await && is_gone(&path).await);
        let id = record.result["document_id"].as_i64().unwrap();
        let archive = &importer.test.archive;
        archive.move_to_trash(&Actor::system(), id).await.unwrap();
        working.stop().await;
    }
}

/// Without this, the first scan of a new installation would fail, and nobody
/// would know why.
#[tokio::test]
async fn a_language_without_data_stops_the_start() {
    let database = TestDatabase::create(System::Sqlite).await;
    let mut serve = program::program("serve", &database.settings);
    serve.env("PAPERLESS_OCR_LANGUAGE", "eng+epo+ces");
    let log = program::failure(&mut serve);
    let reason = "PAPERLESS_OCR_LANGUAGE needs data for Tesseract that is not installed: epo, ces;";
    assert!(log.contains(reason), "{log}");
    assert!(!log.contains("listening on"), "{log}");
    serve.env("PAPERLESS_OCR_LANGUAGE", "eng+deu");
    program::Server::run(&mut serve).wait_for("listening on ");
}

/// The check before the start of the container runs before the languages are there.
#[tokio::test]
async fn the_check_of_the_container_knows_which_languages_will_come() {
    let database = TestDatabase::create(System::Sqlite).await;
    let mut check = program::program("check-start", &database.settings);
    check
        .env("DEPAPER_CONTAINER", "yes")
        .env("PAPERLESS_OCR_LANGUAGE", "eng+chi_tra");
    let log = program::failure(&mut check);
    let advice = "not installed: chi_tra; add chi-tra to PAPERLESS_OCR_LANGUAGES";
    assert!(log.contains(advice), "{log}");
    let output = check.env("PAPERLESS_OCR_LANGUAGES", "ces chi-tra").output();
    let output = output.unwrap();
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{log}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scan_in_a_language_without_data_fails_with_its_name() {
    let mut importer = importer().await;
    importer.settings.processing.languages = Languages::parse("pol").unwrap();
    let working = importer.start().await;
    let record = import(&importer, &working, "scan.pdf", &sample("scan-gray.pdf")).await;
    let reason = failure(&record);
    assert!(reason.contains("pol"), "{reason}");
    assert_eq!(importer.document_ids().await, [0; 0]);
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_import_pixel_limit_also_applies_when_no_conversion_is_requested() {
    let mut importer = importer().await;
    importer.settings.processing.mode = depaper_processing::Mode::Off;
    importer.settings.processing.archive_files = ArchiveFiles::Never;
    importer.settings.processing.input_pixels = Some(100_000);
    let working = importer.start().await;
    let data = sample("page.png");
    let record = import(&importer, &working, "raw-page.png", &data).await;
    let reason = failure(&record);
    assert!(reason.contains("PAPERLESS_MAX_IMAGE_PIXELS"), "{reason}");
    assert_eq!(fs::read(importer.kept_file(&record)).unwrap(), data);
    assert!(importer.document_ids().await.is_empty());
    assert!(importer.files("scratch").is_empty());
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_import_pixel_limit_protects_pictures_even_without_an_ocr_limit() {
    let mut importer = importer().await;
    importer.settings.processing.max_image_pixels = Some(0.0);
    importer.settings.processing.input_pixels = Some(100_000);
    let working = importer.start().await;
    let data = sample("page.png");
    let record = import(&importer, &working, "large-page.png", &data).await;
    let reason = failure(&record);
    assert!(reason.contains("PAPERLESS_MAX_IMAGE_PIXELS"), "{reason}");
    assert!(
        !reason.contains("PAPERLESS_OCR_MAX_IMAGE_PIXELS"),
        "{reason}"
    );
    assert_eq!(fs::read(importer.kept_file(&record)).unwrap(), data);
    assert!(importer.document_ids().await.is_empty());
    assert!(importer.files("scratch").is_empty());
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_that_is_too_large_leaves_only_its_file() {
    let mut importer = importer().await;
    importer.settings.processing.max_image_pixels = Some(100_000.0);
    let working = importer.start().await;
    let record = import(&importer, &working, "page.png", &sample("page.png")).await;
    let reason = failure(&record);
    assert!(
        reason.contains("100000") || reason.contains("100,000"),
        "{reason}"
    );
    assert!(
        reason.contains("PAPERLESS_OCR_MAX_IMAGE_PIXELS"),
        "{reason}"
    );
    assert!(importer.is_tidy().await);
    assert_eq!(importer.document_ids().await, [0; 0]);
    // Another limit can be right for this file.
    assert_eq!(
        fs::read(importer.kept_file(&record)).unwrap(),
        sample("page.png")
    );
    for folder in ["media", "scratch"] {
        assert_eq!(importer.files(folder), [""; 0]);
    }
    working.stop().await;
}

/// Also when the scratch folder is not there at the start.
#[tokio::test(flavor = "multi_thread")]
async fn after_many_imports_no_temporary_file_is_left() {
    let mut importer = importer().await;
    importer.at_once = 3;
    fs::remove_dir(importer.path("scratch")).unwrap();
    let working = importer.start().await;
    let mut tasks = Vec::new();
    let noise: Vec<u8> = (0..5000u32)
        .map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    let content = |index| match index % 4 {
        0 => sample("text-51-letters.pdf"),
        1 => sample("page-palette.png"),
        2 => noise.clone(),
        _ => sample("text.pdf")[..700].to_vec(),
    };
    for index in 0..20 {
        let name = format!("{index}.pdf");
        let content = content(index);
        if index < 10 {
            let system = Actor::system();
            let task = working.upload(&system, &name, &content, ImportValues::default());
            tasks.push((task.await.unwrap(), None));
        } else {
            let path = importer.file(&name, &content);
            tasks.push((working.consume(&path).await, Some(path)));
        }
    }
    let mut kept = Vec::new();
    let mut of_folder = Vec::new();
    for (index, (task, path)) in tasks.into_iter().enumerate() {
        let record = importer.end_of(&task).await;
        let is_failure = record.status == "failure";
        if is_failure {
            let place = path.clone().unwrap_or_else(|| importer.kept_file(&record));
            kept.push((index, place));
        }
        of_folder.extend(path.map(|path| (path, is_failure)));
    }
    assert_eq!(kept.len(), 10);
    assert!(importer.is_tidy().await);
    // A file without a document stays where it was.
    for (index, path) in kept {
        assert_eq!(fs::read(path).unwrap(), content(index), "{index}");
    }
    for (path, is_failure) in of_folder {
        let is_right = match is_failure {
            true => path.exists(),
            false => is_gone(&path).await,
        };
        assert!(is_right, "{}", path.display());
    }
    assert_eq!(importer.files("scratch"), [""; 0]);
    // Two kinds of the first ten were uploads that cannot be read.
    assert_eq!(importer.files("data").len(), 4);
    working.stop().await;
}

/// Each folder of an installation can be on a disk of its own.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a small disk, set DEPAPER_SMALL_DISK"]
async fn a_full_disk_leaves_the_file_and_no_document() {
    let disk = std::env::var_os("DEPAPER_SMALL_DISK").expect("DEPAPER_SMALL_DISK is a folder");
    for folder in ["scratch", "media"] {
        let importer = importer().await;
        let small = tempfile::tempdir_in(&disk).unwrap();
        fs::remove_dir(importer.path(folder)).unwrap();
        std::os::unix::fs::symlink(small.path(), importer.path(folder)).unwrap();
        let working = importer.start().await;
        let filler = small.path().join("filler");
        let mut file = fs::File::create(&filler).unwrap();
        while file.write_all(&[0; 1024]).is_ok() {}
        let path = importer.file("scan.pdf", &sample("scan-gray.pdf"));
        let record = importer.end_of(&working.consume(&path).await).await;
        let reason = failure(&record);
        assert!(
            reason.contains("space") || reason.contains("full"),
            "{folder}: {reason}"
        );
        assert!(!reason.contains("is damaged"), "{reason}");
        assert!(path.exists());
        assert_eq!(importer.document_ids().await, [0; 0]);
        // An open file keeps its place on the disk.
        drop(file);
        fs::remove_file(&filler).unwrap();
        assert!(importer.is_tidy().await);
        assert_eq!(importer.files(folder), [""; 0]);
        let record = importer.end_of(&working.consume(&path).await).await;
        assert_eq!(record.status, "success", "{record:?}");
        working.stop().await;
    }
}

/// What an administrator saves counts for the next document, without a restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_saved_setting_wins_over_the_environment() {
    let mut importer = importer().await;
    importer.settings.processing.pages = Pages::first(1);
    importer.settings.processing.archive_files = ArchiveFiles::Always;
    let working = importer.start().await;
    let system = Actor::system();
    let save = async |name: &'static str, value: Value| {
        let input = ConfigurationInput {
            values: [(name, value)].into(),
            logo: None,
        };
        let saved = working.imports.change_configuration(&system, input).await;
        saved.unwrap();
    };
    // Three scans. Each time, the file has other bytes, so it is a new one.
    let scan = sample("scan-black-white.pdf");
    let words = async |number: u8| {
        let mut content = scan.clone();
        content.extend_from_slice(format!("% {number}\n").as_bytes());
        let name = format!("{number}.pdf");
        let document = import_document(&importer, &working, &name, &content).await;
        document.content.split_whitespace().count()
    };
    let one = words(1).await;
    save("pages", json!(2)).await;
    let two = words(2).await;
    assert!(one > 0 && two > one, "{one} and {two} words");
    save("pages", Value::Null).await;
    assert_eq!(words(3).await, one);

    save("language", json!("pol")).await;
    let record = import(&importer, &working, "scan.pdf", &sample("scan-gray.pdf")).await;
    let reason = failure(&record);
    assert!(reason.contains("pol"), "{reason}");

    save("language", Value::Null).await;
    save("max_image_pixels", json!(100_000)).await;
    let record = import(&importer, &working, "page.png", &sample("page.png")).await;
    let reason = failure(&record);
    assert!(
        reason.contains("max_image_pixels in the application configuration"),
        "{reason}"
    );
    working.stop().await;
}

/// The letter was written on this day.
const WRITTEN: &str = "2013-12-23";

// The task UUID can contain the sheet's 4711. Keep the whole event, including its fields.
fn office_event(line: &str) -> &str {
    if let Some(("TRACE" | "DEBUG" | "INFO" | "WARN" | "ERROR", rest)) =
        line.trim_start().split_once(' ')
        && let Some(task) = rest.strip_prefix("task{id=\"")
        && let Some((id, event)) = task.split_once("\"}: ")
        && uuid::Uuid::parse_str(id).is_ok()
    {
        return event;
    }
    line
}

#[test]
fn office_numbers_in_an_event_still_count_when_the_task_id_matches() {
    let prefix = r#" INFO task{id="00000000-0000-4711-8000-000000000000"}: "#;
    for event in [
        "imported a document",
        "text=4711",
        "4711",
        "text=Headingword",
    ] {
        let line = format!("{prefix}{event}");
        assert_eq!(office_event(&line), event);
    }
    let line = r#" WARN task{id="4711"}: imported"#;
    assert_eq!(office_event(line), line);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_embedded_book_is_searchable_under_the_outer_document() {
    let (importer, keeper) = searching_importer().await;
    let working = importer.start().await;
    let mut unreported = Vec::new();
    let mut letter = office::docx().parts;
    let owner = "word/document.xml";
    office::embedded::add(
        &mut letter,
        "word/embeddings/accounts.xlsx",
        pack(&office::xlsx().parts),
        [
            owner,
            "rId93",
            "package",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ],
    );
    office::embedded::change(
        &mut letter,
        owner,
        "<w:sectPr>",
        r#"<w:p><w:r><w:object><w:objectEmbed r:id="rId93"/></w:object></w:r></w:p><w:sectPr>"#,
    );
    for (name, content) in office::embedded::books()
        .into_iter()
        .chain([("accounts.docx", pack(&letter))])
    {
        let record = import(&importer, &working, name, &content).await;
        assert_eq!(record.status, "success", "{name}: {record:?}");
        let id = record.result["document_id"].as_i64().unwrap();
        let document = importer.document(&Actor::system(), id).await;
        let extension = name.rsplit_once('.').unwrap().1;
        assert_eq!(
            stored(&importer, "originals", id, extension).as_ref(),
            Some(&content)
        );
        for word in ["Amountword", "Resultword"] {
            assert!(document.content.contains(word), "{name}: {word}");
            let search = SearchText {
                words: Some((word.to_string(), Within::TitleAndContent)),
                query: None,
            };
            assert!(
                found(&importer, &search).await.contains(&id),
                "{name}: {word}"
            );
        }
        if extension != "rtf" {
            assert!(has_archive_file(&document), "{name}");
            let missing = record.result["missing"].as_array().unwrap();
            if !missing.contains(&json!({"kind": "objects", "count": 1})) {
                unreported.push(format!("{name}: {missing:?}"));
            }
        }
    }
    working.stop().await;
    keeper.abort();
    assert!(unreported.is_empty(), "{unreported:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn office_imports_report_missing_pictures_in_letters_and_talks() {
    use office::embedded::change;
    let importer = importer().await;
    let working = importer.start().await;
    let mut failures = Vec::new();
    for (extension, fixture, picture) in [
        ("odt", open::illustrated_letter(), "Pictures/image1.png"),
        ("pptx", office::pptx().parts, "ppt/media/image1.png"),
    ] {
        for case in ["original", "damaged", "linked"] {
            let name = format!("{case}.{extension}");
            let mut parts = fixture.clone();
            let remote = "https://images.invalid/postcard.png";
            if case == "linked" {
                if extension == "odt" {
                    change(&mut parts, "content.xml", picture, remote);
                } else {
                    change(
                        &mut parts,
                        "ppt/slides/slide1.xml",
                        r#"r:embed="rId3""#,
                        r#"r:link="rId3""#,
                    );
                    change(
                        &mut parts,
                        "ppt/slides/_rels/slide1.xml.rels",
                        r#"Target="../media/image1.png""#,
                        &format!(r#"Target="{remote}" TargetMode="External""#),
                    );
                }
            } else if case == "damaged" {
                let (_, bytes) = parts.iter_mut().find(|(path, _)| path == picture).unwrap();
                bytes.truncate(bytes.len() / 2);
            }
            let bytes = pack(&parts);
            let record = import(&importer, &working, &name, &bytes).await;
            if record.status != "success" {
                failures.push(format!("{name}: {record:?}"));
                continue;
            }
            let id = record.result["document_id"].as_i64().unwrap();
            let document = importer.document(&Actor::system(), id).await;
            assert!(document.content.contains("Headingword"), "{name}");
            assert!(has_archive_file(&document), "{name}");
            assert!(
                stored(&importer, "originals", id, extension).as_ref() == Some(&bytes),
                "{name}"
            );
            let missing = &record.result["missing"];
            let count = missing
                .as_array()
                .into_iter()
                .flatten()
                .filter(|item| item["kind"] == "pictures")
                .map(|item| item["count"].as_i64().unwrap())
                .sum::<i64>();
            assert!(!missing.to_string().contains("images.invalid"), "{name}");
            if count != i64::from(case != "original") {
                failures.push(format!("{name}: {missing}"));
            }
        }
    }
    working.stop().await;
    assert!(failures.is_empty(), "{failures:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn office_imports_report_diagrams_without_a_picture() {
    use office::embedded::{add, change};

    let importer = importer().await;
    let working = importer.start().await;
    let ns = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
    let drawing = format!(
        r#"<a:graphic><a:graphicData uri="{ns}"><dgm:relIds xmlns:dgm="{ns}" r:dm="rId90"/></a:graphicData></a:graphic>"#
    );
    let data = format!(
        r#"<dgm:dataModel xmlns:dgm="{ns}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst><dgm:pt modelId="0" type="doc"/><dgm:pt modelId="1"><dgm:t><a:p><a:r><a:t>Diagramleaf</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst></dgm:dataModel>"#
    );
    let mut failures = Vec::new();
    for (name, mut file, owner, part, anchor, body) in [
        (
            "tree.docx",
            office::docx(),
            "word/document.xml",
            "word/diagrams/data1.xml",
            "<w:sectPr>",
            format!(
                r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="720000" cy="720000"/><wp:docPr id="90" name="Tree"/>{drawing}</wp:inline></w:drawing></w:r></w:p>"#
            ),
        ),
        (
            "tree.pptx",
            office::pptx(),
            "ppt/slides/slide1.xml",
            "ppt/diagrams/data1.xml",
            "</p:spTree>",
            format!(
                r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="90" name="Tree"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="720000" cy="720000"/></p:xfrm>{drawing}</p:graphicFrame>"#
            ),
        ),
    ] {
        add(
            &mut file.parts,
            part,
            data.as_bytes().to_vec(),
            [
                owner,
                "rId90",
                "diagramData",
                "application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml",
            ],
        );
        change(&mut file.parts, owner, anchor, &format!("{body}{anchor}"));
        let bytes = pack(&file.parts);
        let record = import(&importer, &working, name, &bytes).await;
        assert_eq!(record.status, "success", "{name}: {record:?}");
        let id = record.result["document_id"].as_i64().unwrap();
        let document = importer.document(&Actor::system(), id).await;
        assert!(document.content.contains("Headingword"), "{name}");
        assert!(has_archive_file(&document), "{name}");
        let extension = name.rsplit_once('.').unwrap().1;
        assert!(
            stored(&importer, "originals", id, extension).as_ref() == Some(&bytes),
            "{name}"
        );
        let missing = record.result["missing"].as_array().unwrap();
        if !missing.contains(&json!({"kind": "objects", "count": 1}))
            || !missing.contains(&json!({"kind": "words", "count": 1, "names": ["Diagramleaf"]}))
        {
            failures.push(format!("{name}: {missing:?}"));
        }
    }
    working.stop().await;
    assert!(failures.is_empty(), "{failures:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn office_imports_report_losses_in_parts_with_unusual_names_and_in_styles() {
    let importer = importer().await;
    let working = importer.start().await;
    let mut failures = Vec::new();
    for (name, mut file, part, xml, loss) in [
        (
            "endnotes.docx",
            office::docx(),
            "WoRd/Endnotes.XML",
            "<endnotes><t>Lostnote</t></endnotes>",
            json!({"kind": "words", "count": 1, "names": ["Lostnote"]}),
        ),
        (
            "notes.pptx",
            office::pptx(),
            "PPT/NotesSlides/notesslide8.XML",
            "<notes><t>Lostnote</t></notes>",
            json!({"kind": "words", "count": 1, "names": ["Lostnote"]}),
        ),
        (
            "styles.docx",
            office::docx(),
            "word/styles.xml",
            "<styles><style>",
            json!({"kind": "damaged_parts", "count": 1}),
        ),
    ] {
        file.parts.push((part.into(), xml.as_bytes().to_vec()));
        let bytes = pack(&file.parts);
        let record = import(&importer, &working, name, &bytes).await;
        assert_eq!(record.status, "success", "{name}: {record:?}");
        let id = record.result["document_id"].as_i64().unwrap();
        let document = importer.document(&Actor::system(), id).await;
        assert!(document.content.contains("Headingword"), "{name}");
        assert!(has_archive_file(&document), "{name}");
        let extension = name.rsplit_once('.').unwrap().1;
        assert!(
            stored(&importer, "originals", id, extension).as_ref() == Some(&bytes),
            "{name}"
        );
        let missing = record.result["missing"].as_array().unwrap();
        if !missing.contains(&loss) {
            failures.push(format!("{name}: {missing:?}"));
        }
    }
    working.stop().await;
    assert!(failures.is_empty(), "{failures:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn word_import_reports_absent_and_damaged_footers_and_checks_utf16_words() {
    let importer = importer().await;
    let working = importer.start().await;
    let mut failures = Vec::new();
    for (name, change, expected) in [
        (
            "missing.docx",
            "remove",
            json!({"kind":"damaged_parts", "count":1}),
        ),
        (
            "attribute.docx",
            "bad",
            json!({"kind":"damaged_parts", "count":1}),
        ),
        (
            "repeat.docx",
            "twice",
            json!({"kind":"damaged_parts", "count":1}),
        ),
        (
            "little.docx",
            "le",
            json!({"kind":"words","count":1,"names":["Lostnote"]}),
        ),
        (
            "big.docx",
            "be",
            json!({"kind":"words","count":1,"names":["Lostnote"]}),
        ),
    ] {
        let mut file = office::docx();
        let footer = "word/footer1.xml";
        match change {
            "remove" => file.parts.retain(|(part, _)| part != footer),
            "bad" | "twice" => {
                let (_, data) = file
                    .parts
                    .iter_mut()
                    .find(|(part, _)| part == footer)
                    .unwrap();
                let attr = if change == "bad" {
                    "broken"
                } else {
                    "a=\"1\" a=\"2\""
                };
                let original = std::str::from_utf8(data).unwrap();
                *data = original
                    .replacen("<w:ftr ", &format!("<w:ftr {attr} "), 1)
                    .into_bytes();
            }
            _ => {
                let xml = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-16\"?><endnotes><t>Lostnote</t></endnotes>";
                let bytes = xml
                    .encode_utf16()
                    .flat_map(|u| {
                        if change == "le" {
                            u.to_le_bytes()
                        } else {
                            u.to_be_bytes()
                        }
                    })
                    .collect();
                file.parts.push(("word/endnotes.xml".into(), bytes));
            }
        }
        let bytes = pack(&file.parts);
        let record = import(&importer, &working, name, &bytes).await;
        assert_eq!(record.status, "success", "{name}: {record:?}");
        let id = record.result["document_id"].as_i64().unwrap();
        let document = importer.document(&Actor::system(), id).await;
        assert!(document.content.contains("Headingword"), "{name}");
        assert!(has_archive_file(&document), "{name}");
        assert!(
            stored(&importer, "originals", id, "docx").as_ref() == Some(&bytes),
            "{name}"
        );
        let missing = record.result["missing"].as_array().unwrap();
        if !missing.contains(&expected) {
            failures.push(format!("{name}: {missing:?}"));
        }
    }
    working.stop().await;
    assert!(failures.is_empty(), "{failures:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_office_file_gets_its_text_its_pages_and_its_day() {
    LazyLock::force(&LOG);
    let (mut importer, keeper) = searching_importer().await;
    // The browser cannot show the original, so this setting does not count.
    importer.settings.processing.archive_files = ArchiveFiles::Never;
    let working = importer.start().await;
    let packed = |office: OfficeDocument| {
        let words = [office.shown, office.hidden].concat();
        (pack(&office.parts), words)
    };
    let old = old_sheet::table();
    let old = (old.content, [old.shown, old.hidden].concat());
    let rich = rich_text::letter();
    let mut rich = (
        rich.content.into_bytes(),
        [rich.shown, rich.hidden].concat(),
    );
    // The search knows only letters and digits, and not the box with the cross.
    let has_letter = |word: &&str| word.chars().any(char::is_alphanumeric);
    rich.1.retain(has_letter);
    for (name, extension, (content, words), pages) in [
        ("a letter.docx", "docx", packed(office::docx()), 2),
        ("a table.xlsx", "xlsx", packed(office::xlsx()), 2),
        ("an old table.xls", "xls", old, 2),
        ("a rich letter.rtf", "rtf", rich, 2),
        ("a talk.pptx", "pptx", packed(office::pptx()), 2),
        ("a talk.odp", "odp", packed(open::odp()), 2),
        ("a drawing.odg", "odg", packed(open::odg()), 3),
        ("an open table.ods", "ods", packed(open::ods()), 2),
    ] {
        let record = import(&importer, &working, name, &content).await;
        assert_eq!(record.status, "success", "{name}: {record:?}");
        let missing = record.result["missing"].as_array().unwrap();
        // The text has the words of a chart too.
        let is_in_text = |part: &Value| {
            let kind = part["kind"].as_str().unwrap();
            kind.ends_with("_in_text") || kind == "charts"
        };
        assert!(missing.iter().all(is_in_text), "{name}: {missing:?}");
        let id = record.result["document_id"].as_i64().unwrap();
        let document = importer.document(&Actor::system(), id).await;
        for word in &words {
            assert!(document.content.contains(word), "{name}: {word}");
            let part = (word.to_string(), Within::TitleAndContent);
            let search = SearchText {
                words: Some(part),
                query: None,
            };
            let found = found(&importer, &search).await;
            assert!(found.contains(&id), "{name}: {word}");
        }
        assert_eq!(document.created.to_string(), WRITTEN, "{name}");
        assert_eq!(document.page_count, Some(pages), "{name}");
        assert!(has_archive_file(&document), "{name}");
        assert_eq!(
            stored(&importer, "originals", id, extension).as_ref(),
            Some(&content)
        );
        let archive = stored(&importer, "archive", id, "pdf").unwrap();
        let archive = String::from_utf8_lossy(&archive);
        assert!(archive.contains("<pdfaid:part>2</pdfaid:part>"), "{name}");
        // Something is drawn on the first page.
        let thumbnail = thumbnail(&importer, id);
        assert!(thumbnail.pixels().any(|pixel| pixel.0[0] < 128), "{name}");
        // The log can be sent to somebody else.
        let log = log_of(name);
        assert!(log.contains("imported a document"), "{log}");
        for word in &words {
            assert!(
                !log.lines().map(office_event).any(|s| s.contains(word)),
                "{log}"
            );
        }
    }

    let values = ImportValues {
        created: Some(depaper_core::Date::MAX),
        ..ImportValues::default()
    };
    let content = pack(&office::docx().parts);
    let system = Actor::system();
    let task = working.upload(&system, "b.docx", &content, values);
    let record = importer.end_of(&task.await.unwrap()).await;
    let id = record.result["document_id"].as_i64().unwrap();
    let document = importer.document(&Actor::system(), id).await;
    assert_eq!(document.created, depaper_core::Date::MAX);
    assert!(importer.is_tidy().await);
    assert_eq!(importer.files("data"), [""; 0]);
    assert_eq!(importer.files("scratch"), [""; 0]);
    working.stop().await;
    keeper.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mail_gets_its_words_its_pages_and_its_day() {
    LazyLock::force(&LOG);
    let (mut importer, keeper) = searching_importer().await;
    importer.settings.processing.archive_files = ArchiveFiles::Never;
    let working = importer.start().await;
    let content = mail::order();
    let record = import(&importer, &working, "an order.eml", &content).await;
    assert_eq!(record.status, "success", "{record:?}");
    assert_eq!(
        record.result["missing"],
        json!([{ "kind": "pictures_on_servers", "count": 1 }])
    );
    let id = record.result["document_id"].as_i64().unwrap();
    let document = importer.document(&Actor::system(), id).await;
    assert_eq!(document.created.to_string(), "2026-02-03");
    assert_eq!(document.page_count, Some(2));
    assert!(has_archive_file(&document));
    let start = "Subject: Your order 4711\n\nFrom: Bürobedarf Beispiel <shop@example.test>\n\n";
    assert!(document.content.starts_with(start), "{}", document.content);
    for word in [mail::ONLY_PLAIN, mail::ONLY_HTML] {
        let part = (word.to_string(), Within::TitleAndContent);
        let search = SearchText {
            words: Some(part),
            query: None,
        };
        assert!(found(&importer, &search).await.contains(&id), "{word}");
    }
    let original = stored(&importer, "originals", id, "eml");
    assert_eq!(original.as_ref(), Some(&content));
    let archive = stored(&importer, "archive", id, "pdf").unwrap();
    assert!(String::from_utf8_lossy(&archive).contains("<pdfaid:part>2</pdfaid:part>"));
    let thumbnail = thumbnail(&importer, id);
    assert!(thumbnail.pixels().any(|pixel| pixel.0[0] < 128));
    let log = log_of("an order.eml");
    assert!(log.contains("imported a document"), "{log}");
    for word in [mail::ONLY_PLAIN, "4711", "shop.example.test"] {
        assert!(!log.contains(word), "{log}");
    }

    let system = Actor::system();
    let imports = importer.imports();
    let facts = imports.file_facts(&system, id, None).await.unwrap().stored;
    let Location::At(folder, path) = facts.original() else {
        panic!("the original is lost");
    };
    let file = (folder, path.as_str(), facts.mime_type.as_str());
    let read = imports
        .properties(&system, &[file])
        .await
        .unwrap()
        .remove(0);
    let read = read.unwrap();
    let subject = read.iter().find(|line| line.key == "subject").unwrap();
    assert_eq!(
        (&*subject.prefix, &*subject.value),
        ("header", "Your order 4711")
    );
    assert!(importer.is_tidy().await);
    working.stop().await;
    keeper.abort();
}

/// The file of a mail often has the time of a copy, which says nothing about the
/// mail.
#[tokio::test(flavor = "multi_thread")]
async fn a_mail_without_a_date_gets_the_day_of_its_import() {
    let mut importer = importer().await;
    importer.settings.mail_layout = depaper_processing::MailLayout::HtmlFirst;
    let working = importer.start().await;
    let content = b"From: ada@example.test\r\nTo: bob@example.test\r\nSubject: Hello\r\n\
        Received: from a by b\r\n\r\nWords\r\n";
    let path = importer.file("without a date.eml", content);
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let before = jiff::Timestamp::now();
    let record = importer.end_of(&working.consume(&path).await).await;
    let after = jiff::Timestamp::now();
    let id = record.result["document_id"].as_i64().unwrap();
    let created = importer
        .document(&Actor::system(), id)
        .await
        .created
        .to_string();
    let day = |time: jiff::Timestamp| time.to_string()[..10].to_owned();
    assert!([day(before), day(after)].contains(&created), "{created}");
    working.stop().await;
}

/// The setting reaches the pages, and a mail that cannot be imported stays.
#[tokio::test(flavor = "multi_thread")]
async fn the_layout_of_the_settings_decides_about_the_pages_of_a_mail() {
    let mut importer = importer().await;
    importer.settings.mail_layout = depaper_processing::MailLayout::OnlyHtml;
    let working = importer.start().await;
    let record = import(&importer, &working, "order.eml", &mail::order()).await;
    let id = record.result["document_id"].as_i64().unwrap();
    let document = importer.document(&Actor::system(), id).await;
    assert_eq!(document.page_count, Some(1));
    assert!(document.content.contains(mail::ONLY_PLAIN));

    let content =
        b"To: bob@example.test\r\nSubject: Hello\r\nReceived: from a by b\r\n\r\nWords\r\n";
    let path = importer.file("no sender.eml", content);
    let record = importer.end_of(&working.consume(&path).await).await;
    let reason = failure(&record);
    assert!(reason.contains("the mail has no sender"), "{reason}");
    assert_eq!(fs::read(path).unwrap(), content);
    working.stop().await;
}

/// Nobody waits for the answer to a file from a folder, so the task has the
/// reason, and the file stays where it is.
#[tokio::test(flavor = "multi_thread")]
async fn an_office_file_that_cannot_be_imported_stays_in_its_folder() {
    let importer = importer().await;
    let letter = pack(&office::docx().parts);
    let table = "application/vnd.oasis.opendocument.spreadsheet";
    let files = [
        (
            "table.ods",
            pack(&vec![("mimetype".into(), table.into())]),
            "one of its parts is missing",
        ),
        (
            "secret.docx",
            office::compound_file("EncryptedPackage", b""),
            "the office file needs a password",
        ),
        ("cut.docx", letter[..letter.len() / 2].to_vec(), ""),
    ];
    let working = importer.start().await;
    for (name, content, reason) in files {
        let path = importer.file(name, &content);
        let record = importer.end_of(&working.consume(&path).await).await;
        let message = failure(&record);
        assert!(message.contains(reason), "{name}: {message}");
        assert_eq!(fs::read(path).unwrap(), content, "{name}");
    }
    assert!(importer.is_tidy().await);
    assert_eq!(importer.document_ids().await, [0; 0]);
    for folder in ["media", "scratch"] {
        assert_eq!(importer.files(folder), [""; 0]);
    }
    working.stop().await;
}

/// The limit for office files ends this one, so the next file does not wait for
/// the usual limit.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_office_file_ends_at_its_limit() {
    let mut importer = importer().await;
    importer.office_time = std::time::Duration::from_secs(1);
    let mut slow = office::docx();
    let body = slow.parts.iter_mut();
    let (_, body) = body
        .into_iter()
        .find(|(name, _)| name == "word/document.xml")
        .unwrap();
    let text = String::from_utf8(std::mem::take(body)).unwrap();
    let many =
        "<w:p><w:r><w:t>One more line of a very long letter.</w:t></w:r></w:p>".repeat(400_000);
    *body = text
        .replace("<w:sectPr>", &(many + "<w:sectPr>"))
        .into_bytes();
    let working = importer.start().await;
    let path = importer.file("slow.docx", &pack(&slow.parts));
    let slow = working.consume(&path).await;
    let record = import(&importer, &working, "next.txt", b"The next letter").await;
    assert_eq!(record.status, "success");
    let record = importer.end_of(&slow).await;
    let reason = failure(&record);
    assert!(reason.contains("within 1 seconds"), "{reason}");
    assert!(path.exists());
    working.stop().await;
}
