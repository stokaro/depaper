//! The search as clients see it: the checks of #48 and #49. The query language
//! has its tests in `crates/search`, and the index in `crates/core/tests/search.rs`.

mod common;

use common::{NewDocument, NewFile, Server, TestDatabase, User, grants, insert, mark};
use depaper_core::{Date, Month};
use depaper_database::System;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

fn document(title: &str, text: &str) -> NewDocument {
    let file = NewFile {
        text: text.into(),
        ..Default::default()
    };
    NewDocument {
        file,
        ..NewDocument::titled(title)
    }
}

/// The IDs in their order.
async fn found(user: &User<'_>, query: &str) -> Vec<i64> {
    let list = user.get(&format!("/api/documents/?{query}")).await;
    list.ok();
    assert_eq!(list.json["corrected_query"], Value::Null);
    assert_eq!(list.json["count"], list.ids().len());
    list.ids()
}

#[tokio::test]
async fn a_hit_has_the_complete_long_text_and_its_highlights() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let text = format!("Marlowe Street {}Inspection", " ".repeat(300_001));
    let id = document("Service", &text)
        .insert(&server.test.database)
        .await;
    let page = admin
        .get("/api/documents/?query=inspection&fields=id,content")
        .await;
    assert_eq!(page.ids(), [id]);
    assert_eq!(page.json.get("corrected_query"), Some(&Value::Null));
    let hit = &page.results()[0];
    assert_eq!(hit["content"], text);
    assert_eq!(hit["__search_hit__"]["rank"], 1);
    assert!(
        hit["__search_hit__"]["highlights"]
            .as_str()
            .unwrap()
            .contains("Inspection")
    );
}

#[tokio::test]
async fn similar_documents_keep_their_order_across_versions_filters_and_pages() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let db = &server.test.database;
    let bank = "Balance transfer savings deposit monthly interest";
    let bill = "Orchid copper supplier shipment invoice";
    let mut invoices = Vec::new();
    for year in 2006..=2025 {
        let invoice = NewDocument {
            created: Date::from_calendar_date(year, Month::January, 2).unwrap(),
            ..document(&format!("Zinc {year}"), bill)
        };
        invoices.push(invoice.insert(db).await);
        document("Account", bank).insert(db).await;
        document("Other", "timetables station railroads")
            .insert(db)
            .await;
    }
    let source = invoices.remove(0);
    let version = document("unused", bill)
        .file
        .insert_version(db, source)
        .await;
    let similar = format!("more_like_id={source}");
    let result = found(&admin, &similar).await;
    assert!(!result.contains(&source));
    assert!(
        result
            .iter()
            .take(10)
            .filter(|id| invoices.contains(id))
            .count()
            >= 8
    );
    assert_eq!(
        found(&admin, &format!("more_like_id={version}")).await,
        result
    );
    for order in ["title", "score", "-id"] {
        assert_eq!(
            found(&admin, &format!("{similar}&ordering={order}")).await,
            result
        );
    }
    let query = format!("{similar}&created__year=2025");
    assert_eq!(found(&admin, &query).await, invoices[18..]);
    let page = admin
        .get(&format!("/api/documents/?{similar}&page_size=2&page=2"))
        .await;
    assert_eq!(page.ids(), result[2..4]);
    assert_eq!(
        page.results()[0]["__search_hit__"],
        json!({
            "rank": 3, "score": 0.0, "highlights": "", "note_highlights": null
        })
    );
}

#[tokio::test]
async fn similar_documents_refuse_an_invisible_source_and_ignore_invisible_matches() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let reader = server.user("reader", &["view_document", "view_tag"]).await;
    let db = &server.test.database;
    let hidden_tag = admin
        .create("/api/tags/", json!({"name":"Sundial","owner":admin.id}))
        .await["id"]
        .as_i64()
        .unwrap();
    let source = NewDocument {
        tags: vec![hidden_tag],
        ..document("Compasses", "Maritime cargo")
    }
    .insert(db)
    .await;
    let other = NewDocument {
        tags: vec![hidden_tag],
        ..document("", "")
    }
    .insert(db)
    .await;
    let visible = document("Transport", "maritime cargo").insert(db).await;
    let secret = NewDocument {
        owner: Some(admin.id),
        ..document("Compasses", "Maritime cargo")
    }
    .insert(db)
    .await;
    let blank = document("", "").insert(db).await;
    let query = format!("more_like_id={source}");
    assert_eq!(found(&reader, &query).await, [visible]);
    let all = found(&admin, &query).await;
    assert!(all.contains(&other) && all.contains(&secret) && all.contains(&visible));
    assert!(
        found(&admin, &format!("more_like_id={blank}"))
            .await
            .is_empty()
    );
    let path = "/api/documents/?more_like_id=";
    for id in ["", "abc", "999999", &secret.to_string()] {
        let answer = reader.get(&format!("{path}{id}")).await;
        assert_eq!(answer.status, 403);
        assert_eq!(answer.text, "Invalid more_like_id");
    }
    for conflict in ["text=a", "title_search=b", "query=", "query=apple"] {
        let answer = reader.get(&format!("{path}{source}&{conflict}")).await;
        answer.refused(400);
        assert!(answer.json["detail"].is_string());
    }
}

#[tokio::test]
async fn words_find_documents_with_all_of_them() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let database = &server.test.database;
    let invoice = document("heating-invoice", "An invoice for heating with one secret");
    let invoice = invoice.insert(database).await;
    let fox = document("fox", "Der Hund heißt fox*")
        .insert(database)
        .await;
    for (query, expected) in [
        ("text=voice", vec![invoice]),
        ("text=secret+inv", vec![invoice]),
        ("title_search=secret", vec![]),
        ("title_search=VOICE", vec![invoice]),
        ("text=NOT+invoice", vec![]),
        ("text=not+invoice", vec![]),
        ("text=heisst", vec![fox]),
        ("text=ox*", vec![fox]),
        ("title_search=ox*", vec![]),
        ("text=", vec![]),
        ("text=+", vec![]),
        ("query=", vec![]),
        ("text=voice&query=", vec![]),
        ("query=heating+AND+title:invoice", vec![invoice]),
    ] {
        assert_eq!(found(&admin, query).await, expected, "{query}");
    }
    // These have no search, and so no field of one.
    for query in ["", "search=voice", "title_content=voice"] {
        let list = admin.get(&format!("/api/documents/?{query}")).await;
        assert!(list.ok().get("corrected_query").is_none());
        assert!(list.results()[0].get("__search_hit__").is_none());
    }
}

#[tokio::test]
async fn the_best_document_is_the_first_one_without_another_order() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let database = &server.test.database;
    let of = |title: &str, text: &str, year, number| NewDocument {
        created: Date::from_calendar_date(year, Month::March, 5).unwrap(),
        archive_serial_number: number,
        ..document(title, text)
    };
    let in_text = of("One", "Here is a walrus", 2005, Some(9));
    let in_text = in_text.insert(database).await;
    let in_title = of("Walrus", "Nothing", 2006, None).insert(database).await;
    let last = of("Zoo", "Walrus and more about many animals", 2004, Some(3));
    let last = last.insert(database).await;
    let best_first = found(&admin, "text=walrus").await;
    assert_eq!(best_first[0], in_title);
    // The other two are equal, so the newest one comes first in both orders.
    assert_eq!(best_first[1..], [in_text, last]);
    for (order, expected) in [
        ("", &best_first[..]),
        ("-score", &best_first),
        ("score", &[in_text, last, in_title]),
        ("bogus", &[in_title, in_text, last]),
        ("score,title", &[in_text, in_title, last]),
        ("title,-score", &[in_text, in_title, last]),
        ("created", &[last, in_text, in_title]),
        ("title", &[in_text, in_title, last]),
        ("archive_serial_number", &[last, in_text, in_title]),
        ("-archive_serial_number", &[in_text, last, in_title]),
    ] {
        let query = format!("text=walrus&ordering={order}");
        assert_eq!(found(&admin, &query).await, expected, "{order}");
    }
    // `query` narrows the result, and `text` decides about the order.
    let query = "text=walrus&query=created:2005-03";
    assert_eq!(found(&admin, query).await, [in_text]);
    let query = "text=walrus&query=many+OR+here+OR+nothing";
    assert_eq!(found(&admin, query).await, best_first);

    // Pages go on where the last one ended.
    for (page, document) in (1..).zip(&best_first) {
        let path = format!("/api/documents/?text=walrus&page_size=1&page={page}");
        let list = admin.get(&path).await;
        assert_eq!(
            (list.ok()["count"].clone(), list.ids()),
            (json!(3), vec![*document])
        );
        assert_eq!(list.results()[0]["__search_hit__"]["rank"], page);
        assert_eq!(list.json["next"].is_null(), page == 3);
    }
    let last = admin
        .get("/api/documents/?text=walrus&page_size=2&page=last")
        .await;
    assert_eq!(last.ids(), best_first[2..]);
    let hit = &last.results()[0]["__search_hit__"];
    assert_eq!(hit["rank"], 3);
    assert!(hit["score"].as_f64().unwrap() > 0.0);
    admin
        .get("/api/documents/?text=walrus&page=99")
        .await
        .refused(404);
    admin
        .get("/api/documents/?text=nothing+here&page=2")
        .await
        .refused(404);

    let old = admin.request("GET", "/api/documents/?text=walrus&page_size=1");
    let old = old
        .header("accept", "application/json; version=9")
        .send()
        .await;
    assert_eq!(old.ok()["all"], json!(best_first));
}

#[tokio::test]
async fn a_hit_shows_where_the_words_are() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let database = &server.test.database;
    let text = "Before <script>alert(1)</script> & after";
    let one = document("One", text).insert(database).await;
    let note = [
        ("document_id", one.into()),
        ("created_at", 0.into()),
        ("format", "plain".into()),
        ("content", "a zebra & <i>more</i>".into()),
    ];
    let mut connection = database.connection().await.unwrap();
    insert(&mut connection, "depaper_notes", note).await;
    mark(&mut connection, one).await;
    drop(connection);
    let hit = async |user: &User<'_>, query: &str| {
        let list = user.get(&format!("/api/documents/?{query}")).await;
        list.ok();
        assert_eq!(list.ids(), [one], "{query}");
        list.results()[0]["__search_hit__"].clone()
    };
    let shown = hit(&admin, "text=alert(1)").await;
    let html = shown["highlights"].as_str().unwrap();
    assert!(
        html.contains("&lt;script&gt;") && html.contains("<b>alert</b>"),
        "{html}"
    );
    assert!(
        !html.contains("<script") && html.contains(" &amp; after"),
        "{html}"
    );
    assert_eq!((&shown["score"], &shown["rank"]), (&json!(1.0), &json!(1)));
    assert_eq!(shown["note_highlights"], Value::Null);
    // Only a part of the word matches.
    assert_eq!(hit(&admin, "text=aler").await["highlights"], "");
    for more in [
        "fields=id",
        "truncate_content=true",
        "fields=id,title",
        "ordering=added",
    ] {
        assert_eq!(
            hit(&admin, &format!("text=alert(1)&{more}")).await,
            shown,
            "{more}"
        );
    }
    let of_note = hit(&admin, "query=notes:zebra").await;
    let html = "a <b>zebra</b> &amp; &lt;i&gt;more&lt;/i&gt;";
    assert_eq!(of_note["note_highlights"], html);
    let reader = server.user("reader", &["view_document"]).await;
    let of_note = hit(&reader, "query=script+OR+notes:zebra").await;
    assert_eq!(of_note["note_highlights"], Value::Null);
}

/// The passages have the same end time as the search.
#[tokio::test]
async fn long_texts_and_many_words_do_not_block_the_server() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let database = &server.test.database;
    let first = document("Pelican", "A pelican").insert(database).await;
    let long = "aaaaaaaaaaaaaaaaaaaaaaaa ".repeat(12_000) + "pelican";
    for _ in 0..20 {
        document("Long", &long).insert(database).await;
    }
    admin.get("/api/documents/?query=pelican").await.ok();
    // None of the patterns fits, and each word needs a comparison with all.
    let query = format!("pelican{}", "+OR+*aa*b".repeat(450));
    let start = Instant::now();
    let path = format!("/api/documents/?query={query}&fields=id&page_size=100000");
    let list = admin.get(&path).await;
    assert!(
        start.elapsed() < Duration::from_secs(25),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(list.ok()["count"], 21);
    let results = list.results();
    assert_eq!((results.len(), &results[0]["id"]), (21, &json!(first)));
    let hits: Vec<_> = results.iter().map(|one| &one["__search_hit__"]).collect();
    assert_eq!(hits[0]["highlights"], "A <b>pelican</b>");
    assert_eq!(hits[20]["highlights"], "");
    assert_eq!(hits[20]["rank"], 21);
}

#[tokio::test]
async fn filters_counts_and_selections_know_the_search() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let label = async |path: &str, name: &str| {
        let label = admin.create(path, json!({ "name": name })).await;
        label["id"].as_i64().unwrap()
    };
    let tag = label("/api/tags/", "Tax").await;
    let bank = label("/api/correspondents/", "River Bank").await;
    let database = &server.test.database;
    let one = NewDocument {
        tags: vec![tag],
        correspondent: Some(bank),
        ..document("One", "walrus zebra")
    };
    let one = one.insert(database).await;
    let two = document("Two", "walrus").insert(database).await;
    let three = NewDocument {
        tags: vec![tag],
        ..document("Three", "pelican")
    };
    three.insert(database).await;
    let query = format!("text=walrus&tags__id__all={tag}");
    assert_eq!(found(&admin, &query).await, [one]);
    let query = format!("query=walrus&tags__id__none={tag}");
    assert_eq!(found(&admin, &query).await, [two]);
    assert_eq!(found(&admin, "query=correspondent:river").await, [one]);

    let of_tag = |counts: &Value| {
        let counts = counts["selected_tags"].as_array().unwrap();
        counts[0]["document_count"].as_i64().unwrap()
    };
    let list = "/api/documents/?text=walrus&include_selection_data=true&page_size=1";
    assert_eq!(of_tag(&admin.get(list).await.ok()["selection_data"]), 1);
    let count = async |filters: Value| {
        let json = json!({ "all": true, "filters": filters });
        admin
            .send("POST", "/api/documents/selection_data/", json)
            .await
    };
    count(json!({"more_like_id": "invalid"})).await.refused(403);
    count(json!({"more_like_id": 999999})).await.refused(403);
    for (filters, expected) in [
        (json!({ "text": "walrus" }), 1),
        (json!({ "more_like_id": two }), 1),
        (json!({ "query": "walrus OR pelican" }), 2),
        (json!({ "text": "walrus", "query": "zebra" }), 1),
        (json!({ "title_search": "wal" }), 0),
        (json!({ "query": "walrus", "tags__id__none": tag }), 0),
    ] {
        let answer = count(filters.clone()).await;
        assert_eq!(of_tag(answer.ok()), expected, "{filters}");
    }
    count(json!({ "text": "a", "title_search": "b" }))
        .await
        .refused(400);
    count(json!({ "text": "" })).await.wrong(&["text"]);
    count(json!({ "query": "created:[" }))
        .await
        .wrong(&["query"]);
}

#[tokio::test]
async fn a_wrong_search_is_refused() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let longest = "a".repeat(4096);
    let list = "/api/documents/";
    for query in [
        "text=a&title_search=b",
        "text=a&title_search=",
        "title_search=b&text=a&query=c",
        "text=a&more_like_id=1",
    ] {
        admin.get(&format!("{list}?{query}")).await.refused(400);
    }
    for name in ["text", "title_search", "query"] {
        admin.get(&format!("{list}?{name}={longest}")).await.ok();
        let answer = admin.get(&format!("{list}?{name}={longest}a")).await;
        answer.wrong(&["query"]);
        assert!(answer.json["query"][0].as_str().unwrap().contains("4096"));
    }
    for query in [
        "created:[2020 TO",
        "bogus:[",
        "asn:abc",
        "(((",
        "\"",
        "~",
        ":",
        "created:",
    ] {
        let query: String = form_urlencoded(query);
        let answer = admin.get(&format!("{list}?query={query}")).await;
        assert!(
            [200, 400].contains(&answer.status.as_u16()),
            "{query}: {}",
            answer.text
        );
        if answer.status == 400 {
            answer.wrong(&["query"]);
        }
    }
    let nobody = server.user("nobody", &["view_tag"]).await;
    nobody.get("/api/documents/?text=a").await.refused(403);
}

fn form_urlencoded(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

#[tokio::test]
async fn a_change_counts_for_the_next_search() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = document("Letter", "pelican")
        .insert(&server.test.database)
        .await;
    let path = format!("/api/documents/{id}/");
    assert_eq!(found(&admin, "text=pelican").await, [id]);
    admin
        .send("PATCH", &path, json!({ "title": "zork" }))
        .await
        .ok();
    assert_eq!(found(&admin, "title_search=zork").await, [id]);
    assert!(found(&admin, "title_search=letter").await.is_empty());

    // The text has a new state, and the time of the change stays the same.
    admin.delete(&path).await;
    for query in [
        "text=pelican",
        "query=pelican",
        "title_search=zork",
        "query=*",
    ] {
        assert!(found(&admin, query).await.is_empty(), "{query}");
    }
}

#[tokio::test]
async fn permissions_count_at_the_moment_of_the_search() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let bert = server.user("bert", &["view_document"]).await;
    let group = server.test.group("G", &[]).await;
    let one = NewDocument {
        owner: Some(admin.id),
        ..document("One", "pelican")
    };
    let one = one.insert(&server.test.database).await;
    let own = NewDocument {
        owner: Some(bert.id),
        ..document("Two", "pelican")
    };
    let own = own.insert(&server.test.database).await;
    let path = format!("/api/documents/{one}/");
    assert_eq!(found(&bert, "text=pelican").await, [own]);
    let mut shared = grants(&[], &[]);
    shared["view"]["groups"] = json!([group]);
    let json = json!({ "set_permissions": shared });
    admin.send("PATCH", &path, json).await.ok();
    let groups = async |groups: &[i64]| {
        let json = json!({ "groups": groups });
        let path = format!("/api/users/{}/", bert.id);
        admin.send("PATCH", &path, json).await.ok();
    };
    groups(&[group]).await;
    assert_eq!(found(&bert, "text=pelican").await, [own, one]);
    groups(&[]).await;
    assert_eq!(found(&bert, "text=pelican").await, [own]);
    // The score does not tell either that another document has the word.
    let list = bert.get("/api/documents/?text=pelican").await;
    assert_eq!(list.results()[0]["__search_hit__"]["score"], 1.0);
}

/// Somebody deletes the folder, and a file is in its place. The archive works,
/// and the answers say what is wrong.
#[tokio::test]
async fn an_answer_without_a_whole_index_has_a_warning() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = document("One", "pelican")
        .insert(&server.test.database)
        .await;
    assert_eq!(found(&admin, "text=pelican").await, [id]);
    let folder = server.folder.path().join("search");
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::write(&folder, "").unwrap();
    let path = format!("/api/documents/{id}/");
    admin
        .send("PATCH", &path, json!({ "title": "zork" }))
        .await
        .ok();
    let list = admin
        .request("GET", "/api/documents/?title_search=zork")
        .send()
        .await;
    let warning = list.ok()["search_warning"].as_str().unwrap();
    assert!(warning.contains("can miss documents"), "{warning}");
    assert_eq!(list.header("content-language"), "en");
    let german = admin.request("GET", "/api/documents/?title_search=zork");
    let german = german.header("accept-language", "de").send().await;
    let warning = german.ok()["search_warning"].as_str().unwrap();
    assert!(warning.contains("können Dokumente fehlen"), "{warning}");
    assert_eq!(german.header("content-language"), "de");
    assert_eq!(german.json["results"], list.json["results"]);
    let json = json!({ "all": true, "filters": { "text": "zork" } });
    let count = admin
        .send("POST", "/api/documents/selection_data/", json)
        .await;
    count.refused(503);
    admin.get("/api/documents/").await.ok();

    std::fs::remove_file(&folder).unwrap();
    assert_eq!(found(&admin, "title_search=zork").await, [id]);
}

#[tokio::test]
async fn quick_search_uses_type_and_object_permissions() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let reader = server.user("quick-reader", &["view_document"]).await;
    let empty = server.user("quick-empty", &[]).await;
    let database = &server.test.database;
    let invoice = document("Annual statement", "Invoice café")
        .insert(database)
        .await;
    NewDocument {
        owner: Some(admin.id),
        ..document("Private invoice", "Invoice caffè")
    }
    .insert(database)
    .await;
    admin.create("/api/tags/", json!({"name": "Invoice"})).await;

    let answer = reader.get("/api/search/?query=invoice").await;
    let result = answer.ok();
    assert_eq!(result["total"], 1);
    assert_eq!(result["documents"][0]["id"], invoice);
    assert_eq!(result["tags"], json!([]));
    let answer = reader.get("/api/search/?query=invoice&db_only=true").await;
    assert_eq!(answer.ok()["total"], 0);
    let answer = empty.get("/api/search/?query=invoice").await;
    assert_eq!(answer.ok().as_object().unwrap().len(), 13);
    assert_eq!(answer.json["total"], 0);
    let answer = reader.get("/api/search/autocomplete/?term=CAF").await;
    assert_eq!(answer.ok(), &json!(["cafe"]));
}

#[tokio::test]
async fn completion_counts_documents_and_omits_labels_the_reader_cannot_see() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let reader = server
        .user("labels-reader", &["view_document", "view_tag"])
        .await;
    let database = &server.test.database;
    let visible = admin
        .create("/api/tags/", json!({"name": "Café", "owner": reader.id}))
        .await["id"]
        .as_i64()
        .unwrap();
    let hidden = admin
        .create("/api/tags/", json!({"name": "Caffè", "owner": admin.id}))
        .await["id"]
        .as_i64()
        .unwrap();
    NewDocument {
        tags: vec![visible, hidden],
        ..document("Cafe", "cafe café calf")
    }
    .insert(database)
    .await;
    NewDocument {
        tags: vec![visible],
        ..document("Tea", "warm")
    }
    .insert(database)
    .await;
    document("Cab", "cab cab cab calfs").insert(database).await;

    let answer = reader.get("/api/search/autocomplete/?term=ca").await;
    assert_eq!(answer.ok(), &json!(["cafe", "cab", "calf", "calfs"]));
    for query in ["term", "term=ca-f", "term=ca+f"] {
        let answer = reader
            .get(&format!("/api/search/autocomplete/?{query}"))
            .await;
        assert_eq!(answer.ok(), &json!([]));
    }
    for query in ["", "term=ca&limit=0", "term=ca&limit=x"] {
        let answer = reader
            .get(&format!("/api/search/autocomplete/?{query}"))
            .await;
        assert_eq!(answer.status.as_u16(), 400);
        assert_eq!(answer.header("content-type"), "text/plain; charset=utf-8");
    }
    server
        .request("GET", "/api/search/?query=caf")
        .send()
        .await
        .refused(401);
}
