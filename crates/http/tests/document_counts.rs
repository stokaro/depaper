//! `POST /api/documents/counts/`: the numbers of many lists with one request.
//! Only Depaper has it, for the saved views in the sidebar.

mod common;

use common::{NewDocument, NewFile, Server, TestDatabase, User, grants};
use depaper_database::System;
use serde_json::{Value, json};

const PATH: &str = "/api/documents/counts/";

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

async fn counts(user: &User<'_>, filters: Value) -> Value {
    let answer = user.send("POST", PATH, json!({ "filters": filters })).await;
    answer.ok()["counts"].clone()
}

/// Three documents of nobody else than the administrator, and the first one is
/// shared with this user.
async fn fill(server: &Server, admin: &User<'_>, reader: &User<'_>) -> [i64; 3] {
    let mut ids = Vec::new();
    for (title, text) in [
        ("Invoice of May", "Water and gas"),
        ("Invoice of June", "Gas only"),
        ("Letter", "Water"),
    ] {
        let file = NewFile {
            text: text.into(),
            ..Default::default()
        };
        let new = NewDocument {
            file,
            owner: Some(admin.id),
            ..NewDocument::titled(title)
        };
        ids.push(new.insert(&server.test.database).await);
    }
    let shared = json!({ "set_permissions": grants(&[reader.id], &[]) });
    let first = format!("/api/documents/{}/", ids[0]);
    admin.send("PATCH", &first, shared).await.ok();
    // This waits until the index has them.
    let found = admin.get("/api/documents/?text=water").await;
    assert_eq!(found.ok()["count"], 2);
    ids.try_into().unwrap()
}

#[tokio::test]
async fn each_number_is_the_one_of_the_list() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &["view_document"]).await;
    let [one, two, _] = fill(&server, &admin, &anna).await;
    let lists = [
        (json!({}), ""),
        (
            json!({ "title__icontains": "invoice" }),
            "title__icontains=invoice",
        ),
        (json!({ "title_content": "water" }), "title_content=water"),
        (json!({ "text": "gas" }), "text=gas"),
        (
            json!({ "query": "gas NOT water", "ordering": "-created" }),
            "query=gas%20NOT%20water&ordering=-created",
        ),
        (json!({ "id__in": [one, two] }), "id__in=1,2"),
        (json!({ "is_tagged": true }), "is_tagged=true"),
    ];
    let filters: Vec<_> = lists.iter().map(|(filters, _)| filters).collect();
    for (user, expected) in [
        (&admin, json!([3, 2, 2, 2, 1, 2, 0])),
        (&anna, json!([1, 1, 1, 1, 0, 1, 0])),
    ] {
        assert_eq!(counts(user, json!(filters)).await, expected);
        for ((_, query), number) in lists.iter().zip(expected.as_array().unwrap()) {
            let list = user.get(&format!("/api/documents/?{query}")).await;
            assert_eq!(list.ok()["count"], *number, "{query}");
        }
    }
}

#[tokio::test]
async fn a_list_that_nobody_can_count_does_not_stop_the_others() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &["view_document"]).await;
    fill(&server, &admin, &anna).await;
    let filters = json!([
        { "nope": 1 },
        { "title__icontains": "invoice" },
        { "tags__id__all": "abc" },
        { "text": "gas", "title_search": "gas" },
        { "query": "asn:abc" },
        {},
    ]);
    assert_eq!(
        counts(&admin, filters).await,
        json!([null, 2, null, null, null, 3])
    );
    assert_eq!(counts(&admin, json!([])).await, json!([]));
}

#[tokio::test]
async fn counts_for_similar_views_keep_their_place_among_plain_counts() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &["view_document"]).await;
    let [one, two, _] = fill(&server, &admin, &anna).await;
    let filters = json!([
        { "more_like_id": one },
        {},
        { "more_like_id": two },
        { "more_like_id": one, "query": "gas" },
        { "title__icontains": "invoice" },
    ]);
    assert_eq!(
        counts(&admin, filters.clone()).await,
        json!([2, 3, 1, null, 2])
    );
    assert_eq!(counts(&anna, filters).await, json!([0, 1, null, null, 1]));
}

#[tokio::test]
async fn a_wrong_request_is_refused() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let list = |length: usize| json!({ "filters": vec![json!({}); length] });
    admin.send("POST", PATH, list(50)).await.ok();
    for json in [
        json!({}),
        json!({ "filters": {} }),
        json!({ "filters": null }),
        json!({ "filters": ["id=1"] }),
        list(51),
    ] {
        admin.send("POST", PATH, json).await.wrong(&["filters"]);
    }
    let nobody = server.user("nobody", &["view_tag"]).await;
    nobody.send("POST", PATH, list(1)).await.refused(403);
}
