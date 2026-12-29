//! Two passes of a scanner may be separated by a server restart.

use depaper_core::{Actor, ImportValues, Offered};
use depaper_processing::Mode;
use depaper_test_documents::barcodes::samples;
use serde_json::json;

use crate::barcodes::save;
use crate::importer;
use crate::importer::{Importer, STILL, Working, folder_file};

#[tokio::test(flavor = "multi_thread")]
async fn two_sided_scans_keep_the_workflow_path_on_every_part() {
    use depaper_core::{
        Document, Error, Workflow, WorkflowActionInput, WorkflowInput, WorkflowTriggerInput,
    };
    for parent in ["Bills/double-sided", "double-sided/Bills"] {
        let mut importer = importer().await;
        importer.settings.processing.mode = Mode::Off;
        let test = &importer.test;
        let (owner, _) = test.user("anna", &["view_document"]).await;
        let (viewer, _) = test.user("other", &["view_document"]).await;
        let mut trigger = WorkflowTriggerInput::default();
        trigger.kind = Some(1);
        trigger.is_for_every_file = true;
        trigger.filter_path = Some(Some(format!(
            "{}/Bills/*",
            importer.path("consume").display()
        )));
        let mut action = WorkflowActionInput::default();
        action.kind = Some(1);
        action.references = vec![("assign_owner", vec![owner])];
        test.create::<Workflow>(WorkflowInput {
            name: Some("Private bills".into()),
            triggers: Some(vec![trigger]),
            actions: Some(vec![action]),
            ..Default::default()
        })
        .await;
        let working = importer.start().await;
        save(&working, "barcodes_enabled", json!(true)).await;
        let [_, _, _, scan, ..] = samples();
        for file in ["front.tiff", "back.tiff"] {
            let path = format!("{parent}/{file}");
            let task = side(&importer, &working, &path, &scan.content, true).await;
            let done = importer.end_of(&task).await;
            assert_eq!(done.status, "success", "{done:?}");
        }
        let ids = importer.document_ids().await;
        assert_eq!(ids.len(), 2);
        let other = test.actor(viewer).await;
        for id in ids {
            let doc = test
                .archive
                .get::<Document>(&Actor::system(), id, false)
                .await
                .unwrap();
            assert_eq!(doc.sharing.unwrap().owner, Some(owner), "{parent}");
            assert!(matches!(
                test.archive.get::<Document>(&other, id, false).await,
                Err(Error::NotFound)
            ));
        }
        working.stop().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_sided_scans_use_the_first_arrival_time_on_retry() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let [_, _, front, _, back, ..] = samples();
    let working = importer.start().await;
    let task = side(
        &importer,
        &working,
        "double-sided/a.pdf",
        &front.content,
        false,
    )
    .await;
    assert_eq!(importer.end_of(&task).await.status, "success");
    // The backs arrive just before the deadline. The worker only gets
    // through the file on the second attempt, after that deadline.
    importer
        .test
        .sql(
            "CREATE TRIGGER delayed AFTER INSERT ON depaper_scan_sides BEGIN
        UPDATE depaper_tasks SET created_at=created_at+1860000000, attempt=2 WHERE id=NEW.task_id;
        END",
        )
        .await;
    let task = side(
        &importer,
        &working,
        "double-sided/b.pdf",
        &back.content,
        false,
    )
    .await;
    let done = importer.end_of(&task).await;
    assert_eq!(done.status, "success", "{done:?}");
    assert_eq!(importer.document_ids().await.len(), 1);
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_sided_scans_start_over_after_a_bad_back_file() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let [_, _, front, _, back, ..] = samples();
    let working = importer.start().await;
    let first = side(
        &importer,
        &working,
        "double-sided/a.pdf",
        &front.content,
        false,
    )
    .await;
    assert_eq!(importer.end_of(&first).await.status, "success");
    let bad = side(&importer, &working, "double-sided/b.txt", b"Willow", false).await;
    assert_eq!(importer.end_of(&bad).await.status, "failure");
    working.stop().await;
    let working = importer.start().await;
    let next = side(
        &importer,
        &working,
        "double-sided/c.pdf",
        &front.content,
        false,
    )
    .await;
    assert_eq!(importer.end_of(&next).await.status, "success");
    assert!(importer.document_ids().await.is_empty());
    let last = side(
        &importer,
        &working,
        "double-sided/d.pdf",
        &back.content,
        false,
    )
    .await;
    assert_eq!(importer.end_of(&last).await.status, "success");
    assert_eq!(importer.document_ids().await.len(), 1);
    working.stop().await;
}

async fn side(
    importer: &Importer,
    working: &Working,
    name: &str,
    bytes: &[u8],
    tiff: bool,
) -> String {
    let path = importer.path("consume").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let path = importer.file(name, bytes);
    let mut file = folder_file(&path);
    file.folder = importer.path("consume");
    file.name = name.into();
    let files = working
        .imports
        .folder_files()
        .with_two_sided(Some("double-sided".into()), tiff);
    let values = || async { Ok(ImportValues::default()) };
    let Offered::Taken(id) = files.offer(&file, values, true, STILL).await.unwrap() else {
        panic!("no task for {name}");
    };
    id
}

#[tokio::test(flavor = "multi_thread")]
async fn two_sided_scans_wait_by_folder_after_a_restart() {
    use depaper_core::LiveMessage;

    let mut importer = importer().await;
    let mut admin = crate::common::live::superuser(&importer.test).await;
    importer.settings.processing.mode = Mode::Off;
    let [_, _, front, _, back, single, _] = samples();
    let working = importer.start().await;
    for name in ["A/double-sided/a.pdf", "double-sided/B/b.pdf"] {
        let task = side(&importer, &working, name, &front.content, false).await;
        let done = importer.end_of(&task).await;
        assert_eq!(done.status, "success", "{done:?}");
        assert!(done.result["reason"].is_string());
        assert!(done.result["document_id"].is_null());
        assert!(importer.document_ids().await.is_empty());
        let mut words = Vec::new();
        for event in admin.heard(&importer.test).await {
            if let LiveMessage::Import(progress) = event
                && progress.task_id == task
                && progress.step.success().is_some()
            {
                assert_eq!(progress.step.success(), Some(true));
                assert_eq!(progress.step.progress(), 100);
                assert_eq!(progress.document_id, None);
                words.push(json!(progress.step));
            }
        }
        assert_eq!(words, [done.result["reason"].clone()]);
    }
    working.stop().await;
    let working = importer.start().await;
    for (name, bytes, title, pages) in [
        (
            "double-sided/B/short.pdf",
            single.content,
            "short-collated",
            4,
        ),
        (
            "A/double-sided/backs.pdf",
            back.content,
            "backs-collated",
            5,
        ),
    ] {
        let task = side(&importer, &working, name, &bytes, false).await;
        let done = importer.end_of(&task).await;
        assert_eq!(done.status, "success", "{done:?}");
        let ids = importer.document_ids().await;
        let document = importer
            .document(&Actor::system(), *ids.last().unwrap())
            .await;
        assert_eq!(document.page_count, Some(pages));
        assert_eq!(document.title, title);
    }
    assert_eq!(importer.document_ids().await.len(), 2);
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_sided_scans_refuse_extra_backs_without_reusing_them_after_a_restart() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    let [_, _, _, _, two, one, _] = samples();
    let first = side(
        &importer,
        &working,
        "double-sided/a.pdf",
        &one.content,
        false,
    )
    .await;
    assert_eq!(importer.end_of(&first).await.status, "success");
    let name = "double-sided/b.pdf";
    let second = side(&importer, &working, name, &two.content, false).await;
    let failed = importer.end_of(&second).await;
    assert_eq!(failed.status, "failure", "{failed:?}");
    assert!(
        failed
            .message()
            .contains("Start again with the front pages"),
        "{failed:?}"
    );
    for (task, bytes) in [(first, one.content), (second, two.content)] {
        let original = importer.path("media/documents/depaper-scans").join(task);
        assert_eq!(std::fs::read(original).unwrap(), bytes);
    }
    assert!(importer.document_ids().await.is_empty());
    working.stop().await;

    let working = importer.start().await;
    let mut file = folder_file(&importer.path("consume").join(name));
    file.folder = importer.path("consume");
    file.name = name.into();
    let files = working
        .imports
        .folder_files()
        .with_two_sided(Some("double-sided".into()), false);
    let offered = files
        .offer(&file, || async { Ok(ImportValues::default()) }, true, STILL)
        .await
        .unwrap();
    assert!(matches!(offered, Offered::Known(_)), "{offered:?}");
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_sided_scans_leave_unsupported_files_and_keep_expired_fronts() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    let [_, _, front, tiff, back, ..] = samples();
    for (name, bytes) in [
        ("double-sided/letter.txt", &b"Willow"[..]),
        ("double-sided/no.tiff", &tiff.content),
    ] {
        let id = side(&importer, &working, name, bytes, false).await;
        assert_eq!(importer.end_of(&id).await.status, "failure");
        assert_eq!(
            std::fs::read(importer.path("consume").join(name)).unwrap(),
            bytes
        );
    }
    let first = side(
        &importer,
        &working,
        "double-sided/a.pdf",
        &front.content,
        false,
    )
    .await;
    assert_eq!(importer.end_of(&first).await.status, "success");
    importer
        .test
        .sql("UPDATE depaper_scan_sides SET waits_until=1 WHERE waits_until IS NOT NULL")
        .await;
    let second = side(
        &importer,
        &working,
        "double-sided/b.pdf",
        &back.content,
        false,
    )
    .await;
    assert_eq!(importer.end_of(&second).await.status, "success");
    assert!(importer.document_ids().await.is_empty());
    let expired = importer.end_of(&first).await;
    assert!(
        expired.result["reason"]
            .as_str()
            .unwrap()
            .contains("No back pages"),
        "{expired:?}"
    );
    assert_eq!(
        std::fs::read(importer.path("media/documents/depaper-scans").join(first)).unwrap(),
        front.content
    );
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_sided_scans_collate_before_splitting_at_a_tiff_separator() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    save(&working, "barcodes_enabled", json!(true)).await;
    let [_, _, _, scan, ..] = samples();
    for file in ["double-sided/front.tiff", "double-sided/back.tiff"] {
        let id = side(&importer, &working, file, &scan.content, true).await;
        let done = importer.end_of(&id).await;
        assert_eq!(done.status, "success", "{done:?}");
    }
    let ids = importer.document_ids().await;
    assert_eq!(ids.len(), 2);
    for id in ids {
        let document = importer.document(&Actor::system(), id).await;
        assert_eq!(document.page_count, Some(2));
        assert!(document.title.starts_with("back-collated_document_"));
    }
    working.stop().await;
}
