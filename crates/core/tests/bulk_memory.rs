//! The memory of one change of many documents, see #91. The limit counts for the
//! whole process, so this file has no other test.

#![cfg(target_os = "linux")]

mod common;
#[path = "common/many.rs"]
mod many;

use common::{NewDocument, Test, TestDatabase};
use depaper_core::BulkInput;
use depaper_database::System;
use serde_json::json;

const DOCUMENTS: usize = 2000;
/// Together with the documents, these are 31 MiB.
const LENGTH: usize = 16_000;
/// The new values must not be in memory for all documents at once.
const MOST_MEMORY: u64 = 24 * 1024;

/// A number of kilobytes that the system knows about this process.
fn memory(name: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find_map(|line| line.strip_prefix(name));
    let number = line.unwrap().trim().trim_end_matches(" kB");
    number.parse().unwrap()
}

#[tokio::test]
async fn long_values_do_not_need_memory_for_each_document() {
    let test = Test::new(TestDatabase::create(System::Sqlite).await).await;
    let mut transaction = test.database.begin().await.unwrap();
    let mut ids = Vec::new();
    for number in 0..DOCUMENTS {
        let document = NewDocument::titled(&format!("document {number}"));
        ids.push(document.write(&mut transaction).await);
    }
    transaction.commit().await.unwrap();
    test.sql(
        "INSERT INTO depaper_custom_fields (id, name, name_sort, name_fold, data_type, \
         created_at) VALUES (1, 'Text', 'text', 'text', 'longtext', 0)",
    )
    .await;

    let administrator = &many::administrator(&test).await;
    let value = |sign: &str| BulkInput {
        add_custom_fields: vec![(1, Some(json!(sign.repeat(LENGTH))))],
        ..Default::default()
    };
    // The second value replaces the first one, which is in memory too.
    for input in [value("a"), value("b")] {
        // The highest value starts again from here.
        std::fs::write("/proc/self/clear_refs", "5").unwrap();
        let before = memory("VmRSS:");
        let changed = many::change_documents(&test, administrator, &ids, &input).await;
        changed.unwrap().unwrap();
        let more = memory("VmHWM:").saturating_sub(before);
        assert!(more < MOST_MEMORY, "{more} kB");
    }
}
