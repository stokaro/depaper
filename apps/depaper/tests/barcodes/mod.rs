//! Read labels separately from OCR and keep the last complete result.

use depaper_core::{Actor, ConfigurationInput, ImportTarget, SearchText, WhatAgain};
use depaper_processing::Mode;
use depaper_test_documents::barcodes::samples;
use serde_json::{Value, json};

use crate::importer::Working;
use crate::{found, import_document, importer, renewals, searching_importer};

async fn save(working: &Working, name: &'static str, value: Value) {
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
