//! The length of each text for the statistics: how the server counts the texts of an
//! older version while people work (#493).

mod common;

use std::time::Duration;

use common::{NewDocument, NewFile, Test, TestDatabase, check_lengths};
use depaper_core::{Characters, Document, DocumentDetails, DocumentInput, SharingInput};
use depaper_database::Database;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use tokio::time::{sleep, timeout};

const FILES: &str = "depaper_document_files";

async fn characters(test: &Test) -> Characters {
    let answer = test
        .archive
        .statistics(&test.system, Duration::from_secs(5));
    answer.await.unwrap().characters
}

/// Writes a length for the files with these IDs, or none, as an older version left it.
async fn set_length(database: &Database, ids: &[i64], length: Option<i64>) {
    let update = Query::update()
        .table(Alias::new(FILES))
        .value(Alias::new("character_count"), length)
        .and_where(Expr::col(Alias::new("id")).is_in(ids.iter().copied()))
        .take();
    database
        .writer()
        .await
        .unwrap()
        .execute(&update)
        .await
        .unwrap();
}

async fn change(test: &Test, document: i64, input: DocumentInput) {
    let opened = test.archive.open::<Document>(&test.system, document).await;
    let (sharing, details) = (SharingInput::default(), DocumentDetails::all());
    let changed = opened
        .unwrap()
        .change(&input, &sharing, (details, false))
        .await;
    changed.unwrap();
}

/// So many documents with the texts "ä", "ää" and so on, up to five letters.
async fn fill(database: &Database, number: usize) -> Vec<i64> {
    let mut ids = Vec::new();
    for index in 0..number {
        let file = NewFile {
            text: "ä".repeat(index % 5 + 1),
            ..Default::default()
        };
        let new = NewDocument {
            file,
            ..NewDocument::titled("Bill")
        };
        ids.push(new.insert(database).await);
    }
    ids
}

on_every_system! {
    async fn the_texts_of_an_older_version_are_counted_later(database: TestDatabase) {
        let test = Test::new(database).await;
        let ids = fill(&test.database, 450).await;
        let all = Characters { count: 450 * 3, is_complete: true };
        assert_eq!(characters(&test).await, all);
        assert_eq!(check_lengths(&test.database).await, 0);

        // The server has stopped after some of them.
        set_length(&test.database, &ids[5..], None).await;
        let some = Characters { count: 15, is_complete: false };
        assert_eq!(characters(&test).await, some);
        // It does not begin again with those that have their length.
        set_length(&test.database, &ids[..1], Some(100)).await;
        test.archive.count_characters().await;
        let with_a_wrong_one = Characters { count: 450 * 3 + 99, is_complete: true };
        assert_eq!(characters(&test).await, with_a_wrong_one);
        set_length(&test.database, &ids[..1], Some(1)).await;
        assert_eq!(check_lengths(&test.database).await, 0);
    }

    async fn a_stop_in_the_middle_loses_nothing(database: TestDatabase) {
        let test = Test::new(database).await;
        let ids = fill(&test.database, 450).await;
        set_length(&test.database, &ids, None).await;
        // The end of the server drops this work at any moment, so also in a pause.
        let wait_for_some = async {
            while characters(&test).await.count == 0 {
                sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::select! {
            () = test.archive.count_characters() => panic!("it must have a pause"),
            () = wait_for_some => {}
        }
        let some = characters(&test).await;
        assert!(!some.is_complete, "{some:?}");
        test.archive.count_characters().await;
        assert_eq!(characters(&test).await, Characters { count: 450 * 3, is_complete: true });
        assert_eq!(check_lengths(&test.database).await, 0);
    }

    async fn a_text_that_changes_meanwhile_has_its_new_length(database: TestDatabase) {
        let test = Test::new(database).await;
        let ids = fill(&test.database, 60).await;
        for round in 1..=5 {
            set_length(&test.database, &ids, None).await;
            // Some documents get another text, and others a new version.
            let changes = async {
                for (index, id) in ids.iter().enumerate().skip(round).step_by(3) {
                    if index % 2 == 0 {
                        let content = Some("é".repeat(round * 10 + index));
                        let input = DocumentInput { content, ..Default::default() };
                        change(&test, *id, input).await;
                    } else {
                        let newer = NewFile { text: "ß".repeat(round * 7), ..Default::default() };
                        newer.insert_version(&test.database, *id).await;
                    }
                }
            };
            let work = async { tokio::join!(changes, test.archive.count_characters()) };
            timeout(Duration::from_secs(60), work).await.unwrap();
            assert!(characters(&test).await.is_complete);
            assert_eq!(check_lengths(&test.database).await, 0);
        }
    }
}
