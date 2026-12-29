//! Links that show a file to people without an account: the checks of #96.

mod common;

use std::fs;

use common::browser::{Browser, LOGIN};
use common::{Answer, NewDocument, NewFile, Server, TestDatabase, User, grants};
use depaper_database::System;
use serde_json::{Value, json};

const LINKS: &str = "/api/share_links/";
const INVALID: &str = "/accounts/login/?sharelink_notfound=1";
const EXPIRED: &str = "/accounts/login/?sharelink_expired=1";

/// The permissions of a user who gives files to others.
const SHARES: [&str; 7] = [
    "view_document",
    "change_document",
    "delete_document",
    "view_logentry",
    "view_sharelink",
    "add_sharelink",
    "delete_sharelink",
];

async fn server() -> Server {
    server_with(&[]).await
}

async fn server_with(variables: &[(&str, &str)]) -> Server {
    Server::with(TestDatabase::create(System::Sqlite).await, variables).await
}

fn store(server: &Server, name: &str, content: &str) {
    let path = server.folder.path().join("media/documents").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// A document of this user with a file. Its content has the number.
async fn document(server: &Server, title: &str, owner: i64) -> i64 {
    let new = NewDocument {
        owner: Some(owner),
        ..NewDocument::titled(title)
    };
    let id = new.insert(&server.test.database).await;
    store_original(server, id);
    id
}

fn store_original(server: &Server, file: i64) {
    let name = format!("originals/{file:07}.pdf");
    store(server, &name, &format!("original {file}"));
}

async fn version(server: &Server, document: i64) -> i64 {
    let file = NewFile::default();
    let id = file.insert_version(&server.test.database, document).await;
    store_original(server, id);
    id
}

async fn share(user: &User<'_>, document: i64) -> Value {
    user.create(LINKS, json!({ "document": document })).await
}

fn one(link: &Value) -> String {
    format!("{LINKS}{}/", link["id"])
}

fn address(link: &Value) -> String {
    format!("/share/{}", link["slug"].as_str().unwrap())
}

/// What somebody without an account gets.
async fn visit(server: &Server, link: &Value) -> Answer {
    server.get(&address(link)).send().await
}

/// The content of the file, or where the visitor has to go.
async fn seen(server: &Server, link: &Value) -> String {
    let answer = visit(server, link).await;
    match answer.status.as_u16() {
        200 => answer.text,
        302 => answer.header("location").to_owned(),
        status => panic!("{status}: {}", answer.text),
    }
}

async fn ids(user: &User<'_>, path: &str) -> Vec<Value> {
    let answer = user.get(path).await;
    let links = match answer.ok() {
        Value::Array(links) => links,
        page => page["results"].as_array().unwrap(),
    };
    links.iter().map(|link| link["id"].clone()).collect()
}

fn for_version(file: i64) -> String {
    format!("/api/documents/{file}/share_links/create/")
}

fn of_document(document: i64) -> String {
    format!("/api/documents/{document}/share_links/")
}

/// Why a link works or not, for a user who asks for it.
async fn state(user: &User<'_>, link: &Value) -> String {
    let answer = user.get(&format!("{}?link_details=true", one(link))).await;
    let state = &answer.ok()["link_details"]["state"];
    state.as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_visitor_sees_the_file_and_nothing_else() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let id = document(&server, "Rent", anna.id).await;
    let given = json!({ "document": id, "slug": "mine", "id": 7, "created": "2001-01-01" });
    let link = anna.create(LINKS, given).await;
    let slug = link["slug"].as_str().unwrap();
    assert!(slug.len() == 50 && slug.bytes().all(|sign| sign.is_ascii_alphanumeric()));
    let created = link["created"].as_str().unwrap();
    assert!(created > "2026", "{created}");
    let expected = json!({
        "id": 1,
        "created": created,
        "expiration": null,
        "slug": slug,
        "document": id,
        "document_title": "Rent",
        "file_version": "archive",
    });
    assert_eq!(link, expected);
    assert_eq!(anna.get(&one(&link)).await.ok(), &expected);
    assert_ne!(share(&anna, id).await["slug"], slug);

    let path = address(&link);
    for path in [path.clone(), format!("{path}/")] {
        let answer = server.get(&path).send().await;
        assert_eq!((answer.status.as_u16(), &*answer.text), (200, "original 1"));
        let name = "inline; filename=\"2024-03-31 Rent.pdf\"";
        assert!(answer.header("content-disposition").starts_with(name));
        for (header, value) in [
            ("content-type", "application/pdf"),
            ("cache-control", "no-store"),
            ("x-robots-tag", "noindex"),
            ("x-content-type-options", "nosniff"),
        ] {
            assert_eq!(answer.header(header), value, "{header}");
        }
        for header in ["set-cookie", "etag", "last-modified", "depaper-file-mark"] {
            assert!(!answer.headers.contains_key(header), "{header}");
        }
    }
    // A program for messages looks at the address before a person does.
    let head = server.request("HEAD", &path).send().await;
    assert_eq!((head.status.as_u16(), &*head.text), (200, ""));
    let part = server.get(&path).header("range", "bytes=0-3").send().await;
    assert_eq!((part.status.as_u16(), &*part.text), (206, "orig"));
    assert_eq!(anna.get(&one(&link)).await.ok(), &expected);
    // The session of a visitor is not a part of it.
    let wrong = server.get(&path).header("authorization", "Token wrong");
    assert_eq!(wrong.send().await.status, 200);
    assert_eq!(server.request("POST", &path).send().await.status, 405);
}

#[tokio::test]
async fn a_picture_from_a_stranger_stays_in_its_sandbox() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    for (media_type, shown) in [
        ("image/svg+xml", "image/svg+xml"),
        ("text/csv", "text/plain"),
    ] {
        let mut new = NewDocument::titled("Stranger");
        new.file.mime_type = media_type.into();
        let id = new.insert(&server.test.database).await;
        let path = format!(
            "UPDATE depaper_document_files SET original_path = 'file-{id}' WHERE id = {id}"
        );
        server.test.sql(&path).await;
        store(&server, &format!("originals/file-{id}"), "<svg/>");
        let answer = visit(&server, &share(&anna, id).await).await;
        assert_eq!(answer.status, 200);
        assert!(answer.header("content-type").starts_with(shown));
        let policy = answer.header("content-security-policy");
        assert!(policy.ends_with("; sandbox"), "{policy}");
    }
}

#[tokio::test]
async fn a_link_ends_at_its_time() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let id = document(&server, "Rent", anna.id).await;
    let until = async |end: &str| {
        let link = json!({ "document": id, "expiration": end });
        anna.create(LINKS, link).await
    };
    let later = until("2099-01-01T00:00:00Z").await;
    let over = until("2020-01-01T00:00:00+01:00").await;
    assert_eq!(over["expiration"], "2019-12-31T23:00:00Z");
    assert_eq!(seen(&server, &later).await, "original 1");
    assert_eq!(seen(&server, &over).await, EXPIRED);
    // The page has a text for this.
    let page = server.get(EXPIRED).send().await;
    assert!(page.text.contains("link does not work"), "{}", page.text);
    assert_eq!(
        ids(&anna, LINKS).await,
        [later["id"].clone(), over["id"].clone()]
    );
    assert_eq!(ids(&anna, &of_document(id)).await, [later["id"].clone()]);
    assert_eq!(state(&anna, &over).await, "expired");

    for (field, wrong) in [
        ("expiration", json!("tomorrow")),
        ("expiration", json!("")),
        ("file_version", json!("thumbnail")),
        ("file_version", Value::Null),
        ("document", Value::Null),
        ("document", json!("x")),
        ("document", json!(4711)),
    ] {
        let mut link = json!({ "document": id });
        link[field] = wrong;
        anna.send("POST", LINKS, link).await.wrong(&[field]);
    }
    anna.send("POST", LINKS, json!({}))
        .await
        .wrong(&["document"]);
}

#[tokio::test]
async fn a_visitor_does_not_learn_why_a_link_is_not_valid() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let id = document(&server, "Rent", anna.id).await;
    let [link, deleted] = [share(&anna, id).await, share(&anna, id).await];
    assert_eq!(anna.delete(&one(&deleted)).await.status, 204);
    anna.delete(&one(&deleted)).await.refused(404);
    let expected = server.get("/share/nope").send().await;
    assert_eq!(expected.header("location"), INVALID);
    let is_invalid = async |link: &Value| {
        let answer = visit(&server, link).await;
        assert_eq!(
            (answer.status, &answer.text),
            (expected.status, &expected.text)
        );
        assert_eq!(answer.headers, expected.headers);
    };
    is_invalid(&deleted).await;
    for odd in ["%00", "a%2Fb", "%F0%9F%98%80", "a?b", &"a".repeat(3000)] {
        let answer = server.get(&format!("/share/{odd}")).send().await;
        assert_eq!(answer.header("location"), INVALID, "{odd}");
    }
    let page = server.get(INVALID).send().await;
    assert!(page.text.contains("link does not work"), "{}", page.text);

    // A document in the trash comes back with its links.
    let path = format!("/api/documents/{id}/");
    assert_eq!(anna.delete(&path).await.status, 204);
    is_invalid(&link).await;
    assert!(ids(&anna, LINKS).await.is_empty());
    anna.get(&one(&link)).await.refused(404);
    anna.delete(&one(&link)).await.refused(404);
    anna.send("POST", LINKS, json!({ "document": id }))
        .await
        .wrong(&["document"]);
    let back = json!({ "documents": [id], "action": "restore" });
    anna.send("POST", "/api/trash/", back).await.ok();
    assert_eq!(seen(&server, &link).await, "original 1");

    let file = server
        .folder
        .path()
        .join("media/documents/originals/0000001.pdf");
    fs::rename(&file, file.with_extension("away")).unwrap();
    is_invalid(&link).await;
    fs::rename(file.with_extension("away"), &file).unwrap();
    assert_eq!(seen(&server, &link).await, "original 1");

    // Depaper has looked for the file, so also the list says that it is lost.
    let lost = "UPDATE depaper_document_files SET lost_files = 'original'";
    server.test.sql(lost).await;
    is_invalid(&link).await;
    assert_eq!(state(&anna, &link).await, "file_missing");
}

#[tokio::test]
async fn a_link_to_the_first_file_keeps_its_bytes_after_an_upload() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let id = document(&server, "Rent", anna.id).await;
    let input = json!({ "file_version": "original" });
    let pinned = anna.create(&for_version(id), input.clone()).await;
    let follows = share(&anna, id).await;
    let original = format!("original {id}");
    assert_eq!(seen(&server, &pinned).await, original);
    let next = version(&server, id).await;
    assert_eq!(seen(&server, &pinned).await, original);
    assert_eq!(seen(&server, &follows).await, format!("original {next}"));
    assert_eq!(pinned["pinned_version"], id);
    let earlier = anna.create(&for_version(id), input.clone()).await;
    assert_eq!(seen(&server, &earlier).await, original);
    let signed = anna.create(&for_version(next), input).await;
    version(&server, id).await;
    assert_eq!(seen(&server, &signed).await, format!("original {next}"));
    assert_eq!(seen(&server, &earlier).await, original);
    let path = format!("/api/documents/{id}/versions/{next}/");
    anna.delete(&path).await.ok();
    assert_eq!(seen(&server, &signed).await, INVALID);
    assert_eq!(seen(&server, &earlier).await, original);
    let back = json!({ "documents": [next], "action": "restore" });
    anna.send("POST", "/api/trash/", back).await.ok();
    assert_eq!(seen(&server, &signed).await, format!("original {next}"));
}

#[tokio::test]
async fn a_link_sends_the_newest_version_or_always_the_same() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let id = document(&server, "Rent", anna.id).await;
    let of_all = share(&anna, id).await;
    assert_eq!(seen(&server, &of_all).await, "original 1");
    let second = version(&server, id).await;
    let of_second = share(&anna, second).await;
    assert_eq!(of_second["document"], second);
    assert_eq!(of_second["document_title"], "Rent");
    let third = version(&server, id).await;
    assert_eq!(seen(&server, &of_all).await, format!("original {third}"));
    assert_eq!(
        seen(&server, &of_second).await,
        format!("original {second}")
    );
    // The document names all links to it, the newest one first.
    let both = [of_second["id"].clone(), of_all["id"].clone()];
    assert_eq!(ids(&anna, &of_document(id)).await, both);
    assert_eq!(ids(&anna, &of_document(second)).await, both[..1]);

    let path = format!("/api/documents/{id}/versions/{second}/");
    anna.delete(&path).await.ok();
    assert_eq!(seen(&server, &of_second).await, INVALID);
    assert_eq!(seen(&server, &of_all).await, format!("original {third}"));
    assert_eq!(ids(&anna, &of_document(id)).await, both[1..]);
    let entry = |action| json!({ "documents": [second], "action": action });
    anna.send("POST", "/api/trash/", entry("restore"))
        .await
        .ok();
    assert_eq!(
        seen(&server, &of_second).await,
        format!("original {second}")
    );
    anna.delete(&path).await.ok();
    anna.send("POST", "/api/trash/", entry("empty")).await.ok();
    assert_eq!(ids(&anna, LINKS).await, both[1..]);
}

#[tokio::test]
async fn a_link_sends_the_archive_file_or_the_original() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let mut new = NewDocument::titled("Scan");
    new.file.has_archive_file = true;
    new.file.mime_type = "image/png".into();
    let id = new.insert(&server.test.database).await;
    store(&server, "originals/0000001.png", "picture");
    store(&server, "archive/0000001.pdf", "archive file");
    let original = json!({ "document": id, "file_version": "original" });
    let original = anna.create(LINKS, original).await;
    assert_eq!(original["file_version"], "original");
    let archive = share(&anna, id).await;
    for (link, content, media_type, ending) in [
        (&original, "picture", "image/png", ".png\""),
        (&archive, "archive file", "application/pdf", ".pdf\""),
    ] {
        let answer = visit(&server, link).await;
        assert_eq!(answer.text, content);
        assert_eq!(answer.header("content-type"), media_type);
        assert!(answer.header("content-disposition").contains(ending));
    }
    // The original is not what the user has shared.
    let lost = "UPDATE depaper_document_files SET lost_files = 'archive'";
    server.test.sql(lost).await;
    assert_eq!(seen(&server, &archive).await, INVALID);
    assert_eq!(state(&anna, &archive).await, "file_missing");
    assert_eq!(seen(&server, &original).await, "picture");
    assert_eq!(state(&anna, &original).await, "works");
}

/// The rule for this is `Creators::reader_for`.
#[tokio::test]
async fn a_link_gives_no_more_than_its_creator_can_open() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &SHARES).await;
    let berta = server
        .user("berta", &["view_document", "add_sharelink"])
        .await;
    let id = document(&server, "Rent", anna.id).await;
    let path = format!("/api/documents/{id}/");
    let allow = async |users: &[i64]| {
        let change = json!({ "set_permissions": grants(users, &[]) });
        anna.send("PATCH", &path, change).await.ok();
    };
    berta
        .send("POST", LINKS, json!({ "document": id }))
        .await
        .refused(403);
    allow(&[berta.id]).await;
    let link = share(&berta, id).await;
    let works = async || {
        assert_eq!(seen(&server, &link).await, "original 1");
        assert_eq!(state(&admin, &link).await, "works");
    };
    let stops = async || {
        assert_eq!(seen(&server, &link).await, INVALID);
        assert_eq!(state(&admin, &link).await, "creator_without_right");
        // The owner of the document sees why it does not work, and whose it is.
        let answer = anna
            .get(&format!("{}?link_details=1", of_document(id)))
            .await;
        assert_eq!(
            answer.ok()[0]["link_details"]["state"],
            "creator_without_right"
        );
    };
    works().await;

    allow(&[]).await;
    stops().await;
    allow(&[berta.id]).await;
    works().await;

    let of_berta = format!("/api/users/{}/", berta.id);
    let codes = |codes: &[&str]| json!({ "user_permissions": codes });
    for (change, back) in [
        (json!({ "is_active": false }), json!({ "is_active": true })),
        (
            codes(&["add_sharelink"]),
            codes(&["view_document", "add_sharelink"]),
        ),
    ] {
        admin.send("PATCH", &of_berta, change).await.ok();
        stops().await;
        admin.send("PATCH", &of_berta, back).await.ok();
        works().await;
    }
}

/// Nobody can give a link to somebody else, so it does not hold up the deletion of its
/// creator, also if its document is in the trash and nobody sees the link.
#[tokio::test]
async fn a_link_stops_with_the_account_of_its_creator() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &SHARES).await;
    let berta = server
        .user("berta", &["view_document", "add_sharelink"])
        .await;
    let mut links = Vec::new();
    for title in ["Rent", "Water"] {
        let id = document(&server, title, anna.id).await;
        let everybody = json!({ "set_permissions": grants(&[berta.id], &[]) });
        let path = format!("/api/documents/{id}/");
        anna.send("PATCH", &path, everybody).await.ok();
        links.push(share(&berta, id).await);
    }
    let water = links[1]["document"].as_i64().unwrap();
    let trash = async |time: &str| {
        let change = format!("UPDATE depaper_documents SET deleted_at = {time} WHERE id = {water}");
        server.test.sql(&change).await;
    };
    trash("1").await;
    let of_berta = format!("/api/users/{}/", berta.id);
    let tag = json!({ "name": "Home", "owner": berta.id });
    let tag = admin.create("/api/tags/", tag).await["id"].clone();
    let answer = admin.delete(&of_berta).await;
    answer.wrong(&["error"]);
    let problem = answer.json["error"].to_string();
    assert!(
        problem.contains("tag (1)") && !problem.contains("link"),
        "{problem}"
    );
    let tag = admin.delete(&format!("/api/tags/{tag}/")).await;
    assert_eq!(tag.status, 204);
    assert_eq!(admin.delete(&of_berta).await.status, 204);
    // Nobody inherits the links, also not a new account with the same number.
    let next = server.user("next", &SHARES).await;
    assert!(ids(&next, LINKS).await.is_empty());
    trash("NULL").await;
    for link in &links {
        assert_eq!(seen(&server, link).await, INVALID);
        assert_eq!(state(&admin, link).await, "creator_without_right");
        assert_eq!(anna.delete(&one(link)).await.status, 204);
    }
}

/// An old installation has such links after the deletion of a user. Whoever
/// sees one could open the document with it.
#[tokio::test]
async fn a_link_without_a_creator_is_only_for_superusers() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &SHARES).await;
    let berta = server.user("berta", &SHARES).await;
    let id = document(&server, "Rent", anna.id).await;
    let link = share(&anna, id).await;
    server
        .test
        .sql("UPDATE depaper_share_links SET owner_id = NULL")
        .await;
    assert_eq!(seen(&server, &link).await, INVALID);
    for user in [&anna, &berta] {
        assert!(ids(user, LINKS).await.is_empty(), "{}", user.name);
        user.get(&one(&link)).await.refused(404);
    }
    assert_eq!(ids(&admin, LINKS).await, [link["id"].clone()]);
    let details = admin
        .get(&format!("{}?link_details=true", one(&link)))
        .await;
    let expected = json!({
        "state": "creator_without_right", "creator": null, "can_be_deleted": true
    });
    assert_eq!(details.ok()["link_details"], expected);
    berta.get(&of_document(id)).await.refused(403);
    berta.delete(&one(&link)).await.refused(404);
    // The document belongs to this user.
    assert_eq!(ids(&anna, &of_document(id)).await, [link["id"].clone()]);
    assert_eq!(anna.delete(&one(&link)).await.status, 204);
}

#[tokio::test]
async fn others_see_and_end_a_link_only_through_the_document() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &SHARES).await;
    let berta = server.user("berta", &SHARES).await;
    let reader = server
        .user(
            "reader",
            &["view_document", "view_sharelink", "delete_sharelink"],
        )
        .await;
    let weak = server
        .user(
            "weak",
            &["view_document", "change_document", "view_sharelink"],
        )
        .await;
    let id = document(&server, "Rent", anna.id).await;
    let link = share(&anna, id).await;
    // The answer is the same as for a link that does not exist.
    for user in [&berta, &reader] {
        assert!(ids(user, LINKS).await.is_empty(), "{}", user.name);
        user.get(&one(&link)).await.refused(404);
        user.delete(&one(&link)).await.refused(404);
        user.get(&of_document(id)).await.refused(403);
    }
    let change = json!({ "set_permissions": grants(
        &[berta.id, reader.id, weak.id], &[berta.id, reader.id, weak.id]
    ) });
    let path = format!("/api/documents/{id}/");
    anna.send("PATCH", &path, change).await.ok();

    let details = async |user: &User<'_>| {
        let path = format!("{}?link_details=true", of_document(id));
        let answer = user.get(&path).await;
        assert_eq!(answer.ok().as_array().unwrap().len(), 1, "{}", user.name);
        answer.json[0]["link_details"].clone()
    };
    // The name of an account is only for those who may view users.
    let of = |creator: Value, can_be_deleted: bool| json!({ "state": "works", "creator": creator, "can_be_deleted": can_be_deleted });
    let creator = json!({ "id": anna.id, "username": "anna" });
    assert_eq!(details(&admin).await, of(creator.clone(), true));
    assert_eq!(details(&anna).await, of(creator, true));
    assert_eq!(details(&berta).await, of(Value::Null, true));
    assert_eq!(details(&weak).await, of(Value::Null, false));
    // This one has the grant, and no permission to change documents.
    assert_eq!(details(&reader).await, of(Value::Null, false));

    weak.delete(&one(&link)).await.refused(403);
    weak.send("POST", LINKS, json!({ "document": id }))
        .await
        .refused(403);
    reader.delete(&one(&link)).await.refused(404);
    assert_eq!(berta.delete(&one(&link)).await.status, 204);
    assert_eq!(seen(&server, &link).await, INVALID);
    for method in ["PUT", "PATCH"] {
        let link = share(&anna, id).await;
        let answer = admin
            .send(method, &one(&link), json!({ "document": id }))
            .await;
        assert_eq!(answer.status, 405, "{method}");
    }
    let without = server.user("without", &["view_document"]).await;
    for path in [LINKS.to_owned(), of_document(id)] {
        without.get(&path).await.refused(403);
    }
}

/// A link is of no use without its address, so its creator gets it also without
/// the permission to view links.
#[tokio::test]
async fn a_new_link_has_its_address() {
    let server = server().await;
    let anna = server
        .user("anna", &["view_document", "add_sharelink"])
        .await;
    let id = document(&server, "Rent", anna.id).await;
    let link = share(&anna, id).await;
    assert_eq!(seen(&server, &link).await, "original 1");
    let blind = server.user("blind", &["add_sharelink"]).await;
    let path = for_version(id);
    let exact = anna.create(&path, json!({})).await;
    assert_eq!(seen(&server, &exact).await, "original 1");
    blind.send("POST", &path, json!({})).await.refused(403);
    let reader = server
        .user("reader", &["view_document", "view_sharelink"])
        .await;
    reader.send("POST", &path, json!({})).await.refused(403);
    let options = reader.request("OPTIONS", &path).send().await;
    assert!(options.ok()["actions"].is_null());
    blind
        .send("POST", LINKS, json!({ "document": id }))
        .await
        .refused(403);
}

/// The name of a correspondent can be what the document is about.
#[tokio::test]
async fn a_visitor_and_the_creator_learn_no_hidden_name() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let clinic = json!({ "name": "Clinic" });
    let clinic = admin.create("/api/correspondents/", clinic).await;
    let mut shares = SHARES.to_vec();
    shares.push("view_correspondent");
    let anna = server.user("anna", &shares).await;
    let new = NewDocument {
        owner: Some(admin.id),
        correspondent: clinic["id"].as_i64(),
        ..NewDocument::titled("Secret")
    };
    let id = new.insert(&server.test.database).await;
    store_original(&server, id);
    let path = format!("/api/documents/{id}/");
    let allow = async |users: &[i64]| {
        let change = json!({ "set_permissions": grants(users, &[]) });
        admin.send("PATCH", &path, change).await.ok();
    };
    allow(&[anna.id]).await;
    let name = async |link: &Value| {
        let answer = visit(&server, link).await;
        answer.header("content-disposition").to_owned()
    };
    let [of_admin, of_anna] = [share(&admin, id).await, share(&anna, id).await];
    let whole = "inline; filename=\"2024-03-31 Clinic Secret.pdf\"";
    let short = "inline; filename=\"2024-03-31 Secret.pdf\"";
    assert!(name(&of_admin).await.starts_with(whole));
    assert!(name(&of_anna).await.starts_with(short));

    // The own link stays in the list, without the title.
    allow(&[]).await;
    let own = document(&server, "Zebra", anna.id).await;
    let of_own = share(&anna, own).await;
    let list = anna.get(&format!("{LINKS}?ordering=document__title")).await;
    let titles: Vec<_> = list
        .results()
        .iter()
        .map(|link| &link["document_title"])
        .collect();
    assert_eq!(titles, ["Zebra", ""]);
    assert_eq!(
        list.ids(),
        [&of_own, &of_anna].map(|link| link["id"].as_i64().unwrap())
    );
}

/// Whoever reads the history could open the file with the address.
#[tokio::test]
async fn the_history_has_no_address() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let id = document(&server, "Rent", anna.id).await;
    let before = anna.get(&format!("/api/documents/{id}/")).await.json["modified"].clone();
    let link = share(&anna, id).await;
    assert_eq!(anna.delete(&one(&link)).await.status, 204);
    let history = anna.get(&format!("/api/documents/{id}/history/")).await;
    let entries = history.ok().as_array().unwrap();
    let changes: Vec<_> = entries.iter().map(|entry| &entry["changes"]).collect();
    let expected = [
        json!({ "Share Link Deleted": [1, "None"] }),
        json!({ "Share Link Added": ["None", 1] }),
    ];
    assert_eq!(changes, expected.iter().collect::<Vec<_>>());
    assert!(entries.iter().all(|entry| entry["actor"]["id"] == anna.id));
    assert!(!history.text.contains(link["slug"].as_str().unwrap()));
    let document = anna.get(&format!("/api/documents/{id}/")).await;
    assert_eq!(document.ok()["modified"], before);
}

/// Behind some proxies, all visitors have the same address. So nobody can keep
/// the others from a link that works.
#[tokio::test]
async fn only_wrong_addresses_have_a_limit() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let id = document(&server, "Rent", anna.id).await;
    let link = share(&anna, id).await;
    let over = json!({ "document": id, "expiration": "2020-01-01T00:00:00Z" });
    let over = anna.create(LINKS, over).await;
    let from = async |address: &str, path: &str| server.get(path).from(address).send().await;
    for _ in 0..61 {
        assert_eq!(from("192.0.2.1", &address(&link)).await.status, 200);
        assert_eq!(from("192.0.2.1", &address(&over)).await.status, 302);
    }
    for _ in 0..60 {
        let answer = from("192.0.2.1", "/share/wrong").await;
        assert_eq!(answer.header("location"), INVALID);
    }
    let refused = from("192.0.2.1", "/share/wrong").await;
    assert_eq!(refused.status, 429);
    let wait: u64 = refused.header("retry-after").parse().unwrap();
    assert!((1..=60).contains(&wait), "{wait}");
    assert_eq!(from("192.0.2.1", &address(&link)).await.text, "original 1");
    let other = from("192.0.2.2", "/share/wrong").await;
    assert_eq!(other.header("location"), INVALID);
}

#[tokio::test]
async fn the_addresses_follow_the_base_path() {
    let server = server_with(&[
        ("PAPERLESS_URL", "https://docs.example.com"),
        ("PAPERLESS_ALLOWED_HOSTS", "depaper.test"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/paper"),
    ])
    .await;
    let anna = server.user("anna", &SHARES).await;
    let id = document(&server, "Rent", anna.id).await;
    let link = share(&anna, id).await;
    for base in ["", "/paper"] {
        let answer = server
            .get(&format!("{base}{}", address(&link)))
            .send()
            .await;
        assert_eq!(answer.text, "original 1", "{base}");
        let answer = server.get(&format!("{base}/share/nope")).send().await;
        assert_eq!(answer.header("location"), format!("/paper{INVALID}"));
    }
    let berta = server.user("berta", &["view_uisettings"]).await;
    let settings = berta.get("/api/ui_settings/").await;
    let public = &settings.ok()["settings"]["public_address"];
    assert_eq!(public, "https://docs.example.com/paper");
}

#[tokio::test]
async fn a_list_has_filters_and_orders() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let mut links = Vec::new();
    for (title, end) in [
        ("Beta", json!("2030-05-06T12:00:00Z")),
        ("alpha", Value::Null),
        ("Gamma", json!("2031-06-07T12:00:00Z")),
    ] {
        let id = document(&server, title, anna.id).await;
        let link = json!({ "document": id, "expiration": end });
        links.push(anna.create(LINKS, link).await["id"].as_i64().unwrap());
    }
    let created = "UPDATE depaper_share_links SET created_at = (2000 - id) * 1000000";
    server.test.sql(created).await;
    let [beta, alpha, gamma] = links[..] else {
        unreachable!()
    };
    for (query, expected) in [
        ("", vec![beta, alpha, gamma]),
        ("ordering=created", vec![gamma, alpha, beta]),
        ("ordering=-created", vec![beta, alpha, gamma]),
        ("ordering=expiration", vec![beta, gamma, alpha]),
        ("ordering=-expiration", vec![gamma, beta, alpha]),
        ("ordering=document__title", vec![alpha, beta, gamma]),
        ("expiration__year=2031", vec![gamma]),
        ("expiration__month=5", vec![beta]),
        ("expiration__day=7", vec![gamma]),
        ("expiration__gt=2030-05-06T12:00:00Z", vec![gamma]),
        ("expiration__date__lte=2030-05-06", vec![beta]),
        ("created__year=1970", vec![beta, alpha, gamma]),
        ("created__date__gt=1970-01-01", vec![]),
    ] {
        let answer = anna.get(&format!("{LINKS}?{query}")).await;
        assert_eq!(answer.ids(), expected, "{query}");
    }
}

/// The sign-in page sends a visitor with a session on to the start, so nobody would read
/// what is wrong.
#[tokio::test]
async fn a_visitor_with_a_session_learns_that_a_link_does_not_work() {
    let server = server().await;
    let anna = server.user("anna", &["view_uisettings"]).await;
    let browser = Browser::new(&server);
    browser.sign_in(LOGIN, "anna", &anna.password).await;
    let notices = async |page: &str| {
        let answer = browser.get(page).await;
        assert_eq!(answer.leads_to(), "/dashboard");
        answer.cookie("depaper_notice").map(str::to_owned)
    };
    for page in [INVALID, EXPIRED] {
        let notice = notices(page).await.unwrap();
        let expected = "depaper_notice=share-link-missing; ";
        assert!(notice.starts_with(expected), "{notice}");
    }
    assert_eq!(notices(LOGIN).await, None);
}
