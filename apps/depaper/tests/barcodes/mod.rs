//! Read labels separately from OCR and keep the last complete result.

use depaper_core::{Actor, ConfigurationInput, ImportTarget, SearchText, WhatAgain};
use depaper_processing::Mode;
use depaper_test_documents::barcodes::samples;
use serde_json::{Value, json};

use crate::importer::Working;
use crate::{found, import_document, importer, renewals, searching_importer};

pub(super) async fn save(working: &Working, name: &'static str, value: Value) {
    let input = ConfigurationInput {
        values: [(name, value)].into(),
        logo: None,
    };
    working
        .imports
        .change_configuration(&Actor::system(), input)
        .await
        .unwrap();
}

async fn labels(working: &Working, document: i64) -> Vec<(i32, String, String)> {
    let facts = working
        .imports
        .file_facts(&Actor::system(), document, None)
        .await
        .unwrap();
    facts
        .barcodes
        .into_iter()
        .map(|code| (code.page, code.value, code.format))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn replace_barcodes_only_after_a_complete_reading() {
    let (mut importer, keeper) = searching_importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    let sample = samples()
        .into_iter()
        .find(|s| s.name == "labels.pdf")
        .unwrap();
    save(&working, "barcode_store_values", json!(true)).await;
    save(&working, "barcode_max_pages", json!(1)).await;
    let id = import_document(&importer, &working, sample.name, &sample.content)
        .await
        .id;
    let first = vec![
        (1, "ASN00123".to_owned(), "Code128".to_owned()),
        (1, "TAG:invoice".to_owned(), "QRCode".to_owned()),
    ];
    assert_eq!(labels(&working, id).await, first);
    let search = async |query: &str| {
        found(
            &importer,
            &SearchText {
                words: None,
                query: Some(query.into()),
            },
        )
        .await
    };
    assert!(search("barcodes:meter").await.is_empty());
    let read = async || {
        assert_eq!(
            renewals::read(&working, vec![id], WhatAgain::Everything).await,
            1
        );
        labels(&working, id).await
    };
    save(&working, "barcode_max_pages", Value::Null).await;
    save(&working, "barcode_store_values", json!(false)).await;
    assert_eq!(read().await, first);
    save(&working, "barcode_store_values", json!(true)).await;
    save(&working, "barcode_dpi", json!(2_000_000)).await;
    assert_eq!(read().await, first);
    save(&working, "barcode_dpi", json!(300)).await;
    let mut all = first;
    all.push((2, "TAG:meter".to_owned(), "DataMatrix".to_owned()));
    assert_eq!(read().await, all);
    assert_eq!(search("barcodes:meter").await, [id]);
    assert_eq!(importer.original(id).await.1, sample.content);

    let next = samples()
        .into_iter()
        .find(|s| s.name == "stock.pdf")
        .unwrap();
    let target = ImportTarget::Version {
        document: id,
        label: None,
    };
    let task = working
        .upload(&Actor::system(), next.name, &next.content, target)
        .await
        .unwrap();
    let record = importer.end_of(&task).await;
    assert_eq!(record.status, "success", "{record:?}");
    assert_eq!(
        labels(&working, id).await,
        [(1, "ASN00124".into(), "Code39".into())]
    );
    let previous = working
        .imports
        .file_facts(&Actor::system(), id, Some(id))
        .await
        .unwrap();
    assert_eq!(previous.barcodes.len(), 3);
    assert_eq!(previous.barcodes[2].value, "TAG:meter");
    assert!(search("barcodes:meter").await.is_empty());
    assert_eq!(search("barcodes:ASN00124").await, [id]);
    working.stop().await;
    keeper.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn read_barcodes_in_tiff_only_when_requested() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    let sample = samples()
        .into_iter()
        .find(|s| s.name == "scanner.tiff")
        .unwrap();
    save(&working, "barcode_store_values", json!(true)).await;
    let id = import_document(&importer, &working, sample.name, &sample.content)
        .await
        .id;
    assert!(labels(&working, id).await.is_empty());
    save(&working, "barcode_enable_tiff_support", json!(true)).await;
    assert_eq!(
        renewals::read(&working, vec![id], WhatAgain::Everything).await,
        1
    );
    let codes = labels(&working, id).await;
    assert_eq!(codes, [(2, "PATCHT".to_owned(), "Code39".to_owned())]);
    save(&working, "barcode_max_pages", json!(1)).await;
    assert_eq!(
        renewals::read(&working, vec![id], WhatAgain::Everything).await,
        1
    );
    assert!(labels(&working, id).await.is_empty());
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn storing_labels_does_not_assign_a_number_or_split_pages() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    let [pair, mixed] = depaper_test_documents::barcodes::readings();
    let document = import_document(&importer, &working, pair.name, &pair.content).await;
    assert!(labels(&working, document.id).await.is_empty());
    save(&working, "barcode_store_values", json!(true)).await;
    assert_eq!(
        renewals::read(&working, vec![document.id], WhatAgain::Everything).await,
        1
    );
    let again = importer.document(&Actor::system(), document.id).await;
    assert_eq!(again.page_count, Some(2));
    assert_eq!(again.archive_serial_number, None);
    assert_eq!(
        labels(&working, document.id).await,
        [
            (1, "ASN5".into(), "QRCode".into()),
            (2, "hello".into(), "QRCode".into())
        ]
    );
    let other = import_document(&importer, &working, mixed.name, &mixed.content).await;
    assert_eq!(other.archive_serial_number, None);
    assert!(other.tags.is_empty());
    assert_eq!(
        labels(&working, other.id).await,
        [
            (1, "ASN00123".into(), "Code128".into()),
            (1, "2000000000015".into(), "EAN13".into()),
            (1, "TAG:meter".into(), "DataMatrix".into()),
        ]
    );
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn labels_supply_numbers_and_tags_without_storage_or_splitting() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    let system = Actor::system();
    let archive = working.imports.archive();
    let own = archive.tag_named(&system, "Mine").await.unwrap();
    let invoice = archive.tag_named(&system, "INVOICE").await.unwrap();
    save(&working, "barcode_enable_asn", json!(true)).await;
    save(&working, "barcode_enable_tag", json!(true)).await;
    save(
        &working,
        "barcode_tag_mapping",
        json!(r#"{"TAG:(.*)":"\\g<1>",".*":"other"}"#),
    )
    .await;
    let [_, mixed] = depaper_test_documents::barcodes::readings();
    let given = depaper_core::ImportValues {
        archive_serial_number: Some(9),
        tags: vec![own],
        ..Default::default()
    };
    let task = working
        .upload(&system, mixed.name, &mixed.content, given)
        .await
        .unwrap();
    let done = importer.end_of(&task).await;
    assert_eq!(done.status, "success", "{done:?}");
    let id = done.result["document_id"].as_i64().unwrap();
    let document = importer.document(&system, id).await;
    assert_eq!(document.archive_serial_number, Some(123));
    let meter = archive.tag_named(&system, "METER").await.unwrap();
    let other = archive.tag_named(&system, "other").await.unwrap();
    assert_eq!(document.tags.len(), 3);
    for id in [own, meter, other] {
        assert!(document.tags.contains(&id));
    }
    assert!(labels(&working, id).await.is_empty());

    let sample = samples()
        .into_iter()
        .find(|s| s.name == "labels.pdf")
        .unwrap();
    let refused = crate::import(&importer, &working, sample.name, &sample.content).await;
    assert!(crate::failure(&refused).contains("123"));
    assert_eq!(
        std::fs::read(importer.kept_file(&refused)).unwrap(),
        sample.content
    );
    save(&working, "barcode_asn_prefix", json!("asn")).await;
    save(&working, "barcode_tag_mapping", Value::Null).await;
    let next = import_document(&importer, &working, sample.name, &sample.content).await;
    assert_eq!(next.archive_serial_number, None);
    assert_eq!(
        next.tags.len(),
        2,
        "found {:?}, expected {invoice} and {meter}, other={other}",
        next.tags
    );
    assert!(next.tags.contains(&invoice));
    assert!(next.tags.contains(&meter));
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stack_counts_a_skipped_part_separately() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    crate::skip_at_start(&importer, "*_document_2.pdf").await;
    save(&working, "barcodes_enabled", json!(true)).await;
    let [stack, ..] = samples();
    let task = working
        .upload(
            &Actor::system(),
            stack.name,
            &stack.content,
            depaper_core::ImportValues::default(),
        )
        .await
        .unwrap();
    let done = importer.end_of(&task).await;
    assert_eq!(done.status, "success", "{done:?}");
    assert_eq!(importer.document_ids().await.len(), 2);
    assert_eq!(done.result["parts"], 3);
    assert_eq!(done.result["imported"], 2);
    assert_eq!(done.result["skipped"], 1);
    assert!(
        done.result["reason"]
            .as_str()
            .unwrap()
            .contains("Skipped 1")
    );
    assert_eq!(done.result["scan_original"], true);
    assert!(importer.is_tidy().await);
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stack_keeps_its_original_and_waits_for_each_document() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    save(&working, "barcodes_enabled", json!(true)).await;
    save(&working, "barcode_enable_tiff_support", json!(true)).await;
    let [stack, keep, lower, tiff, _, _, card] = samples();
    let mut total = 0;
    for (sample, expected) in [
        (card, vec![]),
        (stack, vec![1, 1, 1]),
        (tiff, vec![1, 1]),
        (keep, vec![2, 2]),
    ] {
        if sample.name == "keep.pdf" {
            save(&working, "barcode_retain_split_pages", json!(true)).await;
        }
        let task = working
            .upload(
                &Actor::system(),
                sample.name,
                &sample.content,
                depaper_core::ImportValues::default(),
            )
            .await
            .unwrap();
        let done = importer.end_of(&task).await;
        assert_eq!(done.result["scan_original"], true, "{done:?}");
        assert_eq!(
            done.status,
            if expected.is_empty() {
                "failure"
            } else {
                "success"
            },
            "{done:?}"
        );
        assert!(done.result["document_id"].is_null());
        assert!(done.result["reason"].is_string(), "{done:?}");
        assert_eq!(
            std::fs::read(importer.path("media/documents/depaper-scans").join(&task)).unwrap(),
            sample.content
        );
        let ids = importer.document_ids().await;
        assert_eq!(ids.len(), total + expected.len(), "{done:?}");
        let stem = sample.name.split_once('.').unwrap().0;
        for (index, id) in ids[total..].iter().enumerate() {
            let doc = importer.document(&Actor::system(), *id).await;
            assert_eq!(doc.title, format!("{stem}_document_{index}"));
            assert_eq!(doc.page_count, Some(expected[index]));
        }
        total = ids.len();
    }
    let one = import_document(&importer, &working, lower.name, &lower.content).await;
    assert_eq!(one.title, "lower");
    assert_eq!(importer.original(one.id).await.1, lower.content);
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stack_reports_a_refused_part_and_keeps_the_other_labels_local() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    let archive = working.imports.archive();
    let system = Actor::system();
    save(&working, "barcode_enable_asn", json!(true)).await;
    let [_, mixed] = depaper_test_documents::barcodes::readings();
    let existing = import_document(&importer, &working, mixed.name, &mixed.content).await;
    assert_eq!(existing.archive_serial_number, Some(123));

    for key in [
        "barcode_enable_tag",
        "barcode_tag_split",
        "barcodes_enabled",
        "barcode_store_values",
    ] {
        save(&working, key, json!(true)).await;
    }
    let [_, _, _, _, sample, _, _] = samples();
    let task = working
        .upload(
            &system,
            sample.name,
            &sample.content,
            depaper_core::ImportValues::default(),
        )
        .await
        .unwrap();
    let done = importer.end_of(&task).await;
    assert!(crate::failure(&done).contains("Some parts"), "{done:?}");
    assert_eq!(done.result["scan_original"], true);
    assert_eq!(done.result["parts"], 2);
    assert_eq!(done.result["imported"], 1);
    assert_eq!(
        std::fs::read(importer.path("media/documents/depaper-scans").join(&task)).unwrap(),
        sample.content
    );
    let ids = importer.document_ids().await;
    assert_eq!(ids.len(), 2);
    let kept = importer.document(&system, ids[1]).await;
    assert_eq!(kept.title, "labels_document_1");
    assert_eq!(kept.archive_serial_number, None);
    assert_eq!(
        kept.tags,
        [archive.tag_named(&system, "meter").await.unwrap()]
    );
    assert_eq!(
        labels(&working, kept.id).await,
        [(1, "TAG:meter".into(), "DataMatrix".into())]
    );
    working.stop().await;
}
#[tokio::test(flavor = "multi_thread")]
async fn a_stack_does_not_repeat_saved_parts_when_a_post_script_fails() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    importer.scripts(
        None,
        Some(
            r#"
test -s "$DOCUMENT_SOURCE_PATH"
case "$DOCUMENT_ORIGINAL_FILENAME" in
    *_document_1.pdf) exit 4 ;;
esac"#,
        ),
    );
    let working = importer.start().await;
    save(&working, "barcodes_enabled", json!(true)).await;
    let [stack, ..] = samples();
    let path = importer.file("watch.pdf", &stack.content);
    let task = working.consume(&path).await;
    let done = importer.end_of(&task).await;
    let records = importer.records().await;
    let failed: Vec<_> = records
        .iter()
        .filter(|(id, record)| *id != task && record.status == "failure")
        .collect();
    assert_eq!(failed.len(), 1, "{records:?}");
    assert_eq!(failed[0].1.result["stored"], true);
    assert_eq!(done.status, "success", "{done:?}");
    assert_eq!(done.result["imported"], 3);
    assert!(crate::importer::is_gone(&path).await);
    let ids = importer.document_ids().await;
    assert_eq!(ids.len(), 3);
    working.stop().await;
    let restarted = importer.start().await;
    assert_eq!(importer.document_ids().await, ids);
    assert_eq!(importer.records().await.len(), 4);
    restarted.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stack_only_releases_its_input_after_success() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    save(&working, "barcodes_enabled", json!(true)).await;
    let [stack, keep, _, _, _, _, _] = samples();
    let done = crate::import(&importer, &working, keep.name, &keep.content).await;
    assert_eq!(done.status, "success", "{done:?}");
    assert!(importer.is_tidy().await);
    assert!(importer.files("data/depaper-imports").is_empty());
    let path = importer.file("watch.pdf", &stack.content);
    let task = working.consume(&path).await;
    let done = importer.end_of(&task).await;
    assert_eq!(done.status, "success", "{done:?}");
    assert!(crate::importer::is_gone(&path).await);
    assert_eq!(
        std::fs::read(importer.path("media/documents/depaper-scans").join(&task)).unwrap(),
        stack.content
    );
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stack_gives_each_part_the_sender_and_reports_each_finished_task_once() {
    use depaper_core::{Document, ImportStep, ImportValues, LiveMessage};

    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let test = &importer.test;
    let rights = ["add_document", "view_document", "view_tag"];
    let mut browser = crate::common::live::reader(test, "anna", &rights).await;
    let actor = test.actor(browser.user).await;
    let tag = test
        .archive
        .tag_named(&test.system, "Office")
        .await
        .unwrap();
    let working = importer.start().await;
    save(&working, "barcodes_enabled", json!(true)).await;
    let [stack, ..] = samples();
    let values = ImportValues {
        tags: vec![tag],
        owner_id: Some(browser.user),
        ..Default::default()
    };
    let task = working
        .upload(&actor, stack.name, &stack.content, values)
        .await
        .unwrap();
    let done = importer.end_of(&task).await;
    assert_eq!(done.status, "success", "{done:?}");
    let ids = importer.document_ids().await;
    assert_eq!(ids.len(), 3);
    for id in &ids {
        let part = test
            .archive
            .get::<Document>(&actor, *id, false)
            .await
            .unwrap();
        assert_eq!(part.sharing.unwrap().owner, Some(browser.user));
        assert_eq!(part.object.tags, [tag]);
    }
    let mut ends = Vec::new();
    for message in browser.heard(test).await {
        if let LiveMessage::Import(import) = message
            && import.step == ImportStep::Finished
        {
            assert_eq!(import.document_id.is_none(), import.task_id == task);
            ends.push(import.document_id);
        }
    }
    ends.sort_unstable();
    let mut expected = vec![None];
    expected.extend(ids.into_iter().map(Some));
    assert_eq!(ends, expected);
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stack_is_not_split_past_the_page_limit() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    save(&working, "barcodes_enabled", json!(true)).await;
    save(&working, "barcode_max_pages", json!(1)).await;
    let [stack, ..] = samples();
    let doc = import_document(&importer, &working, stack.name, &stack.content).await;
    assert_eq!(doc.page_count, Some(6));
    assert_eq!(importer.original(doc.id).await.1, stack.content);
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stack_survives_a_failure_while_saving_the_second_task() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    save(&working, "barcodes_enabled", json!(true)).await;
    importer
        .test
        .sql(
            "CREATE TRIGGER stop_part BEFORE INSERT ON depaper_tasks \
         WHEN NEW.input LIKE '%stack_document_1.pdf%' \
         BEGIN SELECT RAISE(ABORT, 'cannot save the second part'); END",
        )
        .await;
    let [stack, ..] = samples();
    let path = importer.file(stack.name, &stack.content);
    let task = working.consume(&path).await;
    let done = importer.end_of(&task).await;
    assert_eq!(done.status, "failure", "{done:?}");
    assert_eq!(done.result["scan_original"], true);
    assert_eq!(done.result["imported"], 0);
    assert!(importer.document_ids().await.is_empty());
    assert_eq!(std::fs::read(path).unwrap(), stack.content);
    assert_eq!(
        std::fs::read(importer.path("media/documents/depaper-scans").join(&task)).unwrap(),
        stack.content
    );
    working.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stack_keeps_embedded_files_only_with_the_original() {
    let mut importer = importer().await;
    importer.settings.processing.mode = Mode::Off;
    let working = importer.start().await;
    save(&working, "barcodes_enabled", json!(true)).await;
    let [_, keep, _, _, _, _, _] = samples();
    let extra = importer.path("annex.txt");
    std::fs::write(&extra, b"Willow").unwrap();
    let bytes = crate::qpdf(
        &importer,
        &keep.content,
        &["--add-attachment", extra.to_str().unwrap(), "--"],
    );
    let task = working
        .upload(
            &Actor::system(),
            keep.name,
            &bytes,
            depaper_core::ImportValues::default(),
        )
        .await
        .unwrap();
    let done = importer.end_of(&task).await;
    assert_eq!(done.status, "success", "{done:?}");
    let ids = importer.document_ids().await;
    assert_eq!(ids.len(), 2);
    for id in ids {
        let pdf = importer.path("part.pdf");
        std::fs::write(&pdf, importer.original(id).await.1).unwrap();
        let answer = std::process::Command::new("qpdf")
            .arg("--list-attachments")
            .arg(pdf)
            .output()
            .unwrap();
        assert!(answer.status.success());
        assert!(!String::from_utf8_lossy(&answer.stdout).contains("annex.txt"));
    }
    assert_eq!(
        std::fs::read(importer.path("media/documents/depaper-scans").join(&task)).unwrap(),
        bytes
    );
    working.stop().await;
}
