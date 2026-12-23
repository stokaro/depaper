//! Changes that several clients send at the same moment. Each of them gets an
//! answer that is not an error of the server, and none breaks a rule.

mod common;

use common::{NewDocument, Server, TestDatabase, User};
use futures_util::future::join_all;
use serde_json::{Value, json};

async fn document_with(server: &Server, tags: &[i64]) -> i64 {
    let tags = tags.into();
    let document = NewDocument {
        tags,
        ..Default::default()
    };
    document.insert(&server.test.database).await
}

async fn change_document(user: &User<'_>, document: i64, change: Value) -> Value {
    let path = format!("/api/documents/{document}/");
    user.send("PATCH", &path, change).await.ok().clone()
}

async fn move_tag(user: &User<'_>, tag: i64, parent: Option<i64>) {
    let path = format!("/api/tags/{tag}/");
    let moved = user.send("PATCH", &path, json!({ "parent": parent })).await;
    assert_eq!(moved.ok()["parent"], json!(parent));
}

on_every_system! {
    async fn a_document_never_has_a_tag_without_the_one_above(test: TestDatabase) {
        let server = Server::new(test).await;
        let admin = server.superuser("admin").await;
        for round in 0..20 {
            let q = server.test.tag(&format!("Q {round}"), None).await;
            let x = server.test.tag(&format!("X {round}"), None).await;
            let document = document_with(&server, &[q, x]).await;
            tokio::join!(
                change_document(&admin, document, json!({ "tags": [x] })),
                move_tag(&admin, x, Some(q)),
            );
            let after = admin.get(&format!("/api/documents/{document}/")).await;
            let tags = &after.ok()["tags"];
            // If the tag moves first, the client removes Q and with it X.
            assert!(*tags == json!([q, x]) || *tags == json!([]), "round {round}: {tags}");
        }
    }

    async fn a_tag_moves_while_others_change_its_documents(test: TestDatabase) {
        let server = Server::new(test).await;
        let admin = server.superuser("admin").await;
        let p = server.test.tag("P", None).await;
        for round in 0..10 {
            let x = server.test.tag(&format!("X {round}"), None).await;
            let mut documents = Vec::new();
            for _ in 0..4 {
                documents.push(document_with(&server, &[x]).await);
            }
            let title = |edit: usize| json!({ "title": format!("title {round} {edit}") });
            let edits = documents.iter().map(async |document| {
                for edit in 0..5 {
                    let after = change_document(&admin, *document, title(edit)).await;
                    assert_eq!(after["title"], title(edit)["title"]);
                }
            });
            tokio::join!(join_all(edits), move_tag(&admin, x, Some(p)));
            for document in documents {
                let after = admin.get(&format!("/api/documents/{document}/")).await;
                assert_eq!(after.ok()["tags"], json!([p, x]));
                assert_eq!(after.json["title"], title(4)["title"]);
            }
        }
    }
}
