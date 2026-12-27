//! What a user could fill in for a document: the checks of #105. `apps/depaper` has the tests
//! for the labels that the server has learned, because they need its program.

mod common;

use common::{NewDocument, NewFile, Server, TestDatabase, User, grants};
use serde_json::{Value, json};

const TEXT: &str = "Example Power, invoice for the electricity in May";
const CLERK: [&str; 7] = [
    "view_document",
    "change_document",
    "view_correspondent",
    "add_correspondent",
    "view_tag",
    "view_documenttype",
    "view_storagepath",
];

async fn document(server: &Server, owner: Option<i64>, text: &str) -> i64 {
    let file = NewFile {
        text: text.into(),
        ..Default::default()
    };
    let new = NewDocument {
        owner,
        file,
        ..Default::default()
    };
    new.insert(&server.test.database).await
}

fn path(id: i64) -> String {
    format!("/api/documents/{id}/suggestions/")
}

/// Creates an object with a rule for one of these words, and returns its ID.
async fn rule(user: &User<'_>, kind: &str, name: &str, words: &str, more: Value) -> i64 {
    let mut json = json!({ "name": name, "match": words, "matching_algorithm": 1 });
    json.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    user.create(&format!("/api/{kind}/"), json).await["id"]
        .as_i64()
        .unwrap()
}

on_every_system! {
    async fn all_labels_that_fit_are_there(database: TestDatabase) {
        let server = Server::new(database).await;
        let admin = server.superuser("admin").await;
        let nothing = json!({});
        let zebra = rule(&admin, "correspondents", "Zebra Power", "power", nothing.clone()).await;
        let example = rule(&admin, "correspondents", "Example Power", "example", nothing.clone()).await;
        rule(&admin, "correspondents", "Water", "water", nothing.clone()).await;
        let invoice = rule(&admin, "document_types", "Invoice", "invoice", nothing.clone()).await;
        // Only the program of the server can check the template of a path.
        server.test.sql(
            "INSERT INTO depaper_storage_paths (id, name, name_sort, name_fold, path, match_text, \
             match_algorithm, match_ignores_case) \
             VALUES (7, 'Shelf', 'shelf', 'shelf', 'a', 'may', 1, TRUE)"
        ).await;
        let shelf = 7;
        let tag = rule(&admin, "tags", "Power", "electricity", nothing).await;
        let id = document(&server, None, TEXT).await;
        let answer = admin.get(&path(id)).await;
        let expected = json!({
            "correspondents": [example, zebra],
            "tags": [tag],
            "document_types": [invoice],
            "storage_paths": [shelf],
            "dates": [],
        });
        assert_eq!(answer.ok(), &expected);
        assert_eq!(answer.header("cache-control"), "no-cache");

        // What is on the document already is still there, and nothing has changed.
        let of_document = format!("/api/documents/{id}/");
        let before = admin.get(&of_document).await;
        assert_eq!(before.ok()["tags"], json!([]));
        let labels = json!({ "tags": [tag], "correspondent": zebra });
        admin.send("PATCH", &of_document, labels).await.ok();
        assert_eq!(admin.get(&path(id)).await.ok(), &expected);

        // The newest version counts, because the user sees its text.
        let file = NewFile { text: "water".into(), ..Default::default() };
        file.insert_version(&server.test.database, id).await;
        let answer = admin.get(&path(id)).await;
        assert_eq!(answer.ok()["tags"], json!([]));
        assert_eq!(answer.ok()["correspondents"].as_array().unwrap().len(), 1);
    }

    async fn the_first_dates_are_there_in_their_order(database: TestDatabase) {
        let server = Server::new(database).await;
        let admin = server.superuser("admin").await;
        let text = "Seen 13.02.2024 and 01/03/2024, not yet 2099-01-01, but 5 May 2023. \
                    Before that 7 June 2022, and 13.02.2024 again";
        let id = document(&server, None, text).await;
        let answer = admin.get(&path(id)).await;
        assert_eq!(answer.ok()["dates"], json!(["2023-05-05", "2024-02-13", "2024-03-01"]));
        // Nothing has changed the date of the document.
        let shown = admin.get(&format!("/api/documents/{id}/")).await;
        assert_eq!(shown.ok()["created"], "2024-03-31");
    }

    async fn a_client_never_keeps_an_old_answer(database: TestDatabase) {
        let server = Server::new(database).await;
        let admin = server.superuser("admin").await;
        let tag = rule(&admin, "tags", "Power", "electricity", json!({})).await;
        let id = document(&server, None, TEXT).await;
        let (path, of_document) = (path(id), format!("/api/documents/{id}/"));
        let first = admin.get(&path).await;
        let (mark, time) = (first.header("etag"), first.header("last-modified"));
        let again = async |name: &str, value: &str| {
            admin.request("GET", &path).header(name, value).send().await
        };
        assert_eq!(again("if-none-match", mark).await.status, 304);
        // A rule can be another one now, and the time of the document does not say so.
        assert_eq!(again("if-modified-since", time).await.ok(), first.ok());

        let water = rule(&admin, "tags", "Water", "may", json!({})).await;
        let second = again("if-none-match", mark).await;
        assert_eq!(second.ok()["tags"], json!([tag, water]));
        let text = json!({ "content": "a letter about nothing" });
        admin.send("PATCH", &of_document, text).await.ok();
        for mark in [mark, second.header("etag")] {
            let answer = again("if-none-match", mark).await;
            assert_eq!(answer.ok()["tags"], json!([]));
        }
    }

    async fn everybody_gets_only_the_own_answer(database: TestDatabase) {
        let server = Server::new(database).await;
        let (ada, ben) = (server.user("ada", &CLERK).await, server.user("ben", &CLERK).await);
        let reader = server.user("reader", &CLERK).await;
        let stranger = server.user("stranger", &CLERK).await;
        // The right for this document is enough, without the permission to change any. This one
        // may not look at tags.
        let clerk = server.user("clerk", &["view_document", "view_correspondent"]).await;
        let admin = server.superuser("admin").await;
        let mine = json!({ "owner": ada.id });
        let first = rule(&ada, "correspondents", "First Power", "power", mine.clone()).await;
        let second = rule(&ada, "correspondents", "Second Power", "example", mine).await;
        let tag = rule(&admin, "tags", "Everybody", "may", json!({ "owner": null })).await;
        let id = document(&server, Some(ada.id), TEXT).await;
        let shared = grants(&[reader.id], &[ben.id, clerk.id]);
        let shared = json!({ "set_permissions": shared });
        ada.send("PATCH", &format!("/api/documents/{id}/"), shared).await.ok();

        for _ in 0..2 {
            let answer = ben.get(&path(id)).await;
            assert_eq!(answer.ok()["correspondents"], json!([]));
            assert_eq!(answer.ok()["tags"], json!([tag]));
            let answer = ada.get(&path(id)).await;
            assert_eq!(answer.ok()["correspondents"], json!([first, second]));
        }
        let mut of_ben = ben.get(&path(id)).await.ok().clone();
        assert_eq!(of_ben["tags"], json!([tag]));
        of_ben["tags"] = json!([]);
        assert_eq!(*clerk.get(&path(id)).await.ok(), of_ben);
        // Only somebody who can do something with the answer gets one.
        reader.get(&path(id)).await.refused(403);
        stranger.get(&path(id)).await.refused(404);
        ada.get(&path(4711)).await.refused(404);
    }
}
