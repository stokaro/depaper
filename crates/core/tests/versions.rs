//! The versions of a document: their labels, their way to the trash and back,
//! and who may do that. `apps/depaper/tests/versions.rs` adds new ones, because
//! this needs an import.

mod common;
#[path = "common/files.rs"]
mod files;

use common::live::{Browser, reader};
use common::{NewDocument, NewFile, Test, TestDatabase, grants, holders, input};
use depaper_core::{
    Actor, Document, DocumentDetails, Error, LiveMessage, Object, Reading, SharingDetails,
    SharingInput, Trash,
};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use files::Files;
use serde_json::{Value, json};

const USER: [&str; 3] = ["view_document", "change_document", "delete_document"];

struct Versions {
    test: Test,
    trash: Trash,
}

impl Versions {
    async fn new(database: TestDatabase) -> Self {
        let test = Test::new(database).await;
        let trash = Files::new().trash(&test.archive);
        Self { test, trash }
    }

    /// A document with this owner and as many versions. Returns the IDs, the
    /// first file first.
    async fn document(&self, owner: Option<i64>, versions: usize) -> Vec<i64> {
        let database = &self.test.database;
        let document = NewDocument {
            owner,
            ..Default::default()
        };
        let mut ids = vec![document.insert(database).await];
        for number in 1..=versions {
            let file = NewFile {
                text: format!("text {number}"),
                ..Default::default()
            };
            ids.push(file.insert_version(database, ids[0]).await);
        }
        self.test.search_updates().await;
        ids
    }

    async fn get(&self, document: i64) -> Document {
        let archive = &self.test.archive;
        let details = DocumentDetails::all();
        let found = archive.get_details(
            &self.test.system,
            document,
            SharingDetails::default(),
            details,
        );
        found.await.unwrap().object
    }

    /// The numbers of the versions as the API lists them.
    async fn numbers(&self, document: i64) -> Vec<i32> {
        let versions = self.get(document).await.versions.into_iter();
        versions.map(|version| version.version_number).collect()
    }

    async fn label(&self, actor: &Actor, file: i64, version: i64, label: &str) -> Result<(), u16> {
        let label = self
            .test
            .archive
            .label_version(actor, file, version, Some(label));
        label.await.map(drop).map_err(status)
    }

    async fn delete(&self, actor: &Actor, file: i64, version: i64) -> Result<i64, u16> {
        let newest = self
            .test
            .archive
            .move_version_to_trash(actor, file, version);
        newest.await.map_err(status)
    }

    /// The highest number that a version of the document ever had.
    async fn last_number(&self, document: i64) -> i32 {
        let read = Query::select()
            .column(Alias::new("last_version_number"))
            .from(Alias::new("depaper_documents"))
            .and_where(Expr::col(Alias::new("id")).eq(document))
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        connection.fetch_one::<(i32,)>(&read).await.unwrap().0
    }

    async fn changes(&self, document: i64) -> Vec<Value> {
        let history = self.test.history(document).await;
        history.iter().map(common::HistoryEntry::changes).collect()
    }
}

fn status(error: Error) -> u16 {
    match error {
        Error::Invalid(_) => 400,
        Error::Forbidden(_) => 403,
        Error::NotFound => 404,
        error => panic!("{error:?}"),
    }
}

/// The documents whose change the browser has heard of.
async fn heard(browser: &mut Browser, test: &Test) -> Vec<i64> {
    let heard = browser.heard(test).await.into_iter();
    heard
        .map(|message| match message {
            LiveMessage::DocumentChanged { id, .. } => id,
            other => panic!("{other:?}"),
        })
        .collect()
}

on_every_system! {
    async fn a_label_belongs_to_one_version(database: TestDatabase) {
        let versions = Versions::new(database).await;
        let (test, system) = (&versions.test, &versions.test.system);
        let ids = versions.document(None, 2).await;
        let before = versions.get(ids[0]).await;

        let label = |file, version, label| test.archive.label_version(system, file, version, label);
        let changed = label(ids[0], ids[1], Some(" signed ")).await.unwrap();
        assert_eq!((changed.id, changed.version_number), (ids[1], 1));
        assert_eq!(changed.version_label.as_deref(), Some("signed"));
        // A path can also name a version, and the first file has a label too.
        label(ids[2], ids[0], Some("draft")).await.unwrap();
        let after = versions.get(ids[0]).await;
        let labels: Vec<_> = after.versions.iter().map(|v| v.version_label.as_deref()).collect();
        assert_eq!(labels, [None, Some("signed"), Some("draft")]);
        assert_eq!(after.current_file_id, before.current_file_id);
        assert_eq!(after.content, before.content);
        assert!(after.modified_at > before.modified_at);
        assert_eq!(test.search_updates().await, [ids[0]]);

        // The same label again changes nothing.
        label(ids[0], ids[1], Some("signed")).await.unwrap();
        assert_eq!(versions.get(ids[0]).await.modified_at, after.modified_at);
        assert_eq!(label(ids[0], ids[1], Some("  ")).await.unwrap().version_label, None);
        label(ids[0], ids[1], None).await.unwrap();
        let expected = [
            json!({"Version Label": [null, "signed"]}),
            json!({"Version Label": [null, "draft"]}),
            json!({"Version Label": ["signed", null]}),
        ];
        assert_eq!(versions.changes(ids[0]).await, expected);

        let longest = "ü".repeat(64);
        assert_eq!(versions.label(system, ids[0], ids[1], &longest).await, Ok(()));
        let longer = "ü".repeat(65);
        assert_eq!(versions.label(system, ids[0], ids[1], &longer).await, Err(400));
        let stored = versions.get(ids[0]).await.versions[1].version_label.clone();
        assert_eq!(stored, Some(longest));
    }

    async fn the_version_before_counts_after_the_newest_one_is_deleted(database: TestDatabase) {
        let versions = Versions::new(database).await;
        let (test, system) = (&versions.test, &versions.test.system);
        let ids = versions.document(None, 3).await;
        assert_eq!(versions.delete(system, ids[0], ids[3]).await, Ok(ids[2]));
        let found = versions.get(ids[0]).await;
        assert_eq!((found.current_file_id, &*found.content), (ids[2], "text 2"));
        assert_eq!(test.search_updates().await, [ids[0]]);
        // An older one leaves the newest one in its place.
        assert_eq!(versions.delete(system, ids[0], ids[1]).await, Ok(ids[2]));
        assert_eq!(versions.numbers(ids[0]).await, [2, 0]);

        // The first file goes only with its document, whatever the path says.
        for path in [ids[0], ids[2]] {
            assert_eq!(versions.delete(system, path, ids[0]).await, Err(400));
        }
        // It is in the trash already.
        assert_eq!(versions.delete(system, ids[0], ids[3]).await, Err(404));
        assert_eq!(versions.label(system, ids[0], ids[3], "x").await, Err(404));
        let expected = [
            json!({"Version Deleted": ["None", ids[3]]}),
            json!({"Version Deleted": ["None", ids[1]]}),
        ];
        assert_eq!(versions.changes(ids[0]).await, expected);

        assert_eq!(versions.delete(system, ids[0], ids[2]).await, Ok(ids[0]));
        assert_eq!(versions.get(ids[0]).await.current_file_id, ids[0]);
    }

    /// An answer needs several queries, and somebody changes the versions after the
    /// first one. All parts that depend on the version still fit together.
    async fn one_answer_is_about_one_version(database: TestDatabase) {
        let versions = Versions::new(database).await;
        let (test, system) = (&versions.test, &versions.test.system);
        let ids = versions.document(None, 1).await;
        let other = versions.document(None, 0).await[0];
        let rows = async || [versions.get(ids[0]).await, versions.get(other).await];
        let rest = async |mut rows: [Document; 2], version: Option<i64>| {
            let details = DocumentDetails { version, ..DocumentDetails::all() };
            let sharing = SharingDetails::default();
            let reading = Reading { actor: system, order: &[], sharing, details };
            let mut connection = test.database.connection().await.unwrap();
            let rows_of = if version.is_some() { &mut rows[..1] } else { &mut rows[..] };
            Document::complete(&mut connection, &reading, rows_of).await.unwrap();
            let [document, other] = rows;
            assert_eq!((other.page_count, &*other.content), (Some(1), "Text of the letter"));
            let newest = document.versions[0].id;
            (newest, document.current_file_id, document.page_count, document.content)
        };

        let before = rows().await;
        let file = NewFile { text: "text 2".into(), page_count: Some(7), ..Default::default() };
        let new = file.insert_version(&test.database, ids[0]).await;
        assert_eq!(rest(before.clone(), None).await, (new, new, Some(7), "text 2".into()));
        // Somebody has asked for the older one.
        let (newest, _, pages, content) = rest(before, Some(ids[1])).await;
        assert_eq!((newest, pages, &*content), (new, Some(1), "text 1"));

        let before = rows().await;
        versions.delete(system, ids[0], new).await.unwrap();
        assert_eq!(rest(before, None).await, (ids[1], ids[1], Some(1), "text 1".into()));
    }

    async fn a_number_stays_used_after_the_version_is_gone_for_good(database: TestDatabase) {
        let versions = Versions::new(database).await;
        let system = &versions.test.system;
        let ids = versions.document(None, 3).await;
        versions.delete(system, ids[0], ids[3]).await.unwrap();
        assert_eq!(versions.last_number(ids[0]).await, 3);
        versions.trash.empty(system, Some(&[ids[3]])).await.unwrap();
        assert_eq!(versions.numbers(ids[0]).await, [2, 1, 0]);
        assert_eq!(versions.last_number(ids[0]).await, 3);

        // A restored version has its old number, and does not become the newest.
        versions.delete(system, ids[0], ids[1]).await.unwrap();
        versions.trash.restore(system, &[ids[1]]).await.unwrap();
        assert_eq!(versions.numbers(ids[0]).await, [2, 1, 0]);
        assert_eq!(versions.get(ids[0]).await.current_file_id, ids[2]);
        assert_eq!(versions.last_number(ids[0]).await, 3);
    }

    async fn a_version_belongs_to_the_document_in_the_path(database: TestDatabase) {
        let versions = Versions::new(database).await;
        let system = &versions.test.system;
        let one = versions.document(None, 1).await;
        let other = versions.document(None, 1).await;
        for (file, version) in [
            (one[0], other[1]),
            (one[0], other[0]),
            (one[1], other[1]),
            (one[0], 999_999),
            (999_999, one[1]),
        ] {
            assert_eq!(versions.label(system, file, version, "x").await, Err(404));
            assert_eq!(versions.delete(system, file, version).await, Err(404));
            let check = versions.test.archive.check_version(system, file, version).await;
            assert_eq!(check.map_err(status), Err(404));
        }
        versions.test.archive.move_to_trash(system, one[0]).await.unwrap();
        assert_eq!(versions.label(system, one[0], one[1], "x").await, Err(404));
        assert_eq!(versions.delete(system, one[0], one[1]).await, Err(404));
        let target = versions.test.archive.document_for_version(system, one[0]).await;
        assert_eq!(target.map_err(status), Err(404));
        assert_eq!(versions.numbers(other[0]).await, [1, 0]);
    }

    async fn a_version_needs_the_rights_for_its_document(database: TestDatabase) {
        let versions = Versions::new(database).await;
        let test = &versions.test;
        let (anna, _) = test.user("anna", &USER).await;
        let (bert, _) = test.user("bert", &USER).await;
        let (carl, _) = test.user("carl", &["view_document"]).await;
        let (dora, _) = test.user("dora", &["add_document", "view_document"]).await;
        let (eric, _) = test.user("eric", &["add_document", "change_document"]).await;
        let ids = versions.document(Some(anna), 2).await;
        let public = versions.document(None, 1).await;
        let bert = test.actor(bert).await;

        // The document is hidden from Bert.
        assert_eq!(versions.label(&bert, ids[0], ids[1], "x").await, Err(403));
        assert_eq!(versions.delete(&bert, ids[0], ids[1]).await, Err(403));
        // Now he may see it, and later also change it. Only its owner deletes.
        let users = [bert.user_id().unwrap()];
        let (view, change) = (holders(&users, &[]), holders(&[], &[]));
        for (share, label) in [
            (grants(view.clone(), change), Err(403)),
            (grants(view.clone(), view), Ok(())),
        ] {
            let share = SharingInput { owner: None, grants: Some(input(&share)) };
            let opened = test.archive.open::<Document>(&test.system, ids[0]).await.unwrap();
            opened.change(&Default::default(), &share, Default::default()).await.unwrap();
            assert_eq!(versions.label(&bert, ids[0], ids[1], "x").await, label);
            assert_eq!(versions.delete(&bert, ids[0], ids[1]).await, Err(403));
        }
        // The global permissions come first, also for a document of nobody.
        let carl = test.actor(carl).await;
        for version in [public[1], 999_999] {
            assert_eq!(versions.label(&carl, public[0], version, "x").await, Err(403));
            assert_eq!(versions.delete(&carl, public[0], version).await, Err(403));
        }
        // A new version needs two of them, and the right for the document.
        let target = async |user: i64, file: i64| {
            let actor = test.actor(user).await;
            let target = test.archive.document_for_version(&actor, file).await;
            target.map_err(status)
        };
        assert_eq!(target(users[0], public[0]).await, Err(403));
        assert_eq!(target(dora, public[0]).await, Err(403));
        assert_eq!(target(eric, public[1]).await, Ok(public[0]));
        assert_eq!(target(eric, ids[0]).await, Err(403));

        let anna = test.actor(anna).await;
        assert_eq!(versions.delete(&anna, ids[0], ids[2]).await, Ok(ids[1]));
        assert_eq!(versions.numbers(public[0]).await, [1, 0]);
    }

    async fn whoever_sees_the_document_hears_of_its_versions(database: TestDatabase) {
        let versions = Versions::new(database).await;
        let test = &versions.test;
        let mut anna = reader(test, "anna", &USER).await;
        let mut bert = reader(test, "bert", &USER).await;
        let ids = versions.document(Some(anna.user), 2).await;
        let actor = test.actor(anna.user).await;
        versions.label(&actor, ids[0], ids[1], "x").await.unwrap();
        assert_eq!(heard(&mut anna, test).await, [ids[0]]);
        versions.delete(&actor, ids[0], ids[2]).await.unwrap();
        assert_eq!(heard(&mut anna, test).await, [ids[0]]);
        versions.trash.restore(&actor, &[ids[2]]).await.unwrap();
        assert_eq!(heard(&mut anna, test).await, [ids[0]]);
        assert_eq!(heard(&mut bert, test).await, [0; 0]);
    }

    /// Whoever comes first, the newest version that is there counts.
    async fn changes_at_the_same_moment_leave_the_newest_version(database: TestDatabase) {
        let versions = Versions::new(database).await;
        let (test, system) = (&versions.test, &versions.test.system);
        for round in 0..8 {
            let ids = versions.document(None, 4).await;
            versions.delete(system, ids[0], ids[4]).await.unwrap();
            versions.delete(system, ids[0], ids[1]).await.unwrap();
            let (document, trash) = (ids[0], &versions.trash);
            let results = tokio::join!(
                versions.delete(system, document, ids[3]),
                versions.delete(system, document, ids[2]),
                async { trash.restore(system, &[ids[4]]).await.map(|()| 0).map_err(status) },
                async { trash.empty(system, Some(&[ids[1]])).await.map(|_| 0).map_err(status) },
                async { versions.label(system, document, ids[3], "x").await.map(|()| 0) },
                async {
                    let whole = test.archive.move_to_trash(system, document).await;
                    whole.map(|()| 0).map_err(status)
                },
            );
            // What comes after the deletion of the document finds nothing.
            assert_eq!(results.5, Ok(0), "round {round}");
            // The deletion takes the versions with it, and the entries alone in
            // the trash are none until it comes back.
            trash.restore(system, &[document]).await.unwrap();
            let found = versions.get(document).await;
            assert_eq!(found.current_file_id, found.versions[0].id, "round {round}: {results:?}");
            let mut expected = vec![document];
            let kept = [(ids[2], results.1.is_err()), (ids[3], results.0.is_err())];
            expected.extend(kept.iter().filter(|(_, is_kept)| *is_kept).map(|(id, _)| *id));
            expected.extend(results.2.is_ok().then_some(ids[4]));
            let mut there: Vec<_> = found.versions.iter().map(|version| version.id).collect();
            there.sort_unstable();
            assert_eq!(there, expected, "round {round}: {results:?}");
            assert_eq!(versions.last_number(document).await, 4);
        }
    }
}
