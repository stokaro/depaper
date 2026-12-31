//! The rules that every resource gets for free, shown with document types.

mod common;

use axum::http::StatusCode;
use common::{Server, TestDatabase, owned_by, random_password};
use depaper_database::System;
use serde_json::{Value, json};

const TYPES: &str = "/api/document_types/";

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

const VERSION_HEADERS: [&str; 3] = ["x-api-version", "x-version", "x-depaper-version"];

#[tokio::test]
async fn a_client_chooses_the_version() {
    let server = server().await;
    let user = server.superuser("anna").await;
    user.create(TYPES, json!({ "name": "Invoice" })).await;
    let get = async |accept: &str| {
        let request = user.request("GET", TYPES).header("accept", accept);
        request.send().await
    };
    for (accept, has_all) in [
        ("application/json", false),
        ("application/json; version=10", false),
        ("application/json; version=9", true),
        ("application/json, text/plain, */*", false),
        ("text/html,application/xhtml+xml;q=0.9,*/*;q=0.8", false),
    ] {
        let answer = get(accept).await;
        assert_eq!(answer.ok().get("all").is_some(), has_all, "{accept}");
        assert_eq!(answer.header("x-api-version"), "10");
        assert_eq!(answer.header("x-version"), "3.6.3");
        assert_eq!(
            answer.header("x-depaper-version"),
            env!("CARGO_PKG_VERSION")
        );
        assert_eq!(answer.header("content-type"), "application/json");
    }
    for version in ["1", "8", "11", "x"] {
        get(&format!("application/json; version={version}"))
            .await
            .refused(406);
    }
    get("application/xml").await.refused(406);
}

#[tokio::test]
async fn a_stranger_does_not_learn_the_version() {
    let server = server().await;
    let user = server.user("anna", &[]).await;
    let wrong = random_password();
    let token = format!("Token {wrong}");
    let answers = [
        (401, server.get(TYPES)),
        (401, server.get(TYPES).header("authorization", &token)),
        (401, server.get(TYPES).basic("anna", &wrong)),
        (
            406,
            server
                .get(TYPES)
                .header("accept", "application/json; version=8"),
        ),
        (404, server.get("/api/nope/")),
    ];
    for (status, request) in answers {
        let answer = request.send().await;
        answer.refused(status);
        for name in VERSION_HEADERS {
            assert_eq!(answer.header(name), "", "{status} {name}");
        }
    }
    // A user learns it, also without success.
    let answer = user.get(TYPES).await;
    answer.refused(403);
    assert!(
        VERSION_HEADERS
            .iter()
            .all(|name| !answer.header(name).is_empty())
    );
}

#[tokio::test]
async fn a_list_has_pages_with_links() {
    let mut server = server().await;
    for number in 0..30 {
        server
            .test
            .document_type(&format!("Type {number:02}"), owned_by(None))
            .await;
    }
    let token = server.superuser("anna").await.token;
    let get = async |server: &Server, path: &str| {
        let token = format!("Token {token}");
        server
            .get(path)
            .header("authorization", &token)
            .send()
            .await
    };
    let first = get(&server, TYPES).await;
    let list = first.ok();
    assert_eq!((&list["count"], first.names().len()), (&json!(30), 25));
    assert_eq!(list["previous"], Value::Null);
    let next = "http://depaper.test/api/document_types/?page=2";
    assert_eq!(list["next"], next);
    let second = get(&server, next.strip_prefix("http://depaper.test").unwrap()).await;
    assert_eq!(
        second.names(),
        ["Type 25", "Type 26", "Type 27", "Type 28", "Type 29"]
    );
    assert_eq!(
        second.json["previous"],
        "http://depaper.test/api/document_types/"
    );
    assert_eq!(second.json["next"], Value::Null);
    let last = get(&server, "/api/document_types/?page=last&page_size=7").await;
    assert_eq!(last.names(), ["Type 28", "Type 29"]);

    for page in ["3", "0", "-1", "x", "1.0", "LAST", "99999999999999999999"] {
        get(&server, &format!("{TYPES}?page={page}"))
            .await
            .refused(404);
    }
    for (query, length) in [
        ("page_size=100", 30),
        ("page_size=999999999", 30),
        ("page_size=0", 25),
        ("page_size=x", 25),
        ("page_size=-5", 25),
        ("page_size=", 25),
        ("page=", 25),
        ("page_size=3&page_size=4", 4),
    ] {
        let answer = get(&server, &format!("{TYPES}?{query}")).await;
        answer.ok();
        assert_eq!(answer.names().len(), length, "{query}");
    }
    // A link has every parameter, also unknown ones.
    let answer = get(&server, &format!("{TYPES}?x=%C3%BC+%26&page_size=5&page=2")).await;
    let next = "http://depaper.test/api/document_types/?page=3&page_size=5&x=%C3%BC+%26";
    assert_eq!(answer.json["next"], next);

    // Behind a proxy that ends HTTPS.
    server.restart(&[
        (
            "PAPERLESS_PROXY_SSL_HEADER",
            r#"["HTTP_X_FORWARDED_PROTO", "https"]"#,
        ),
        ("PAPERLESS_USE_X_FORWARD_HOST", "true"),
    ]);
    let request = server
        .get(TYPES)
        .header("authorization", format!("Token {token}"));
    let request = request.header("x-forwarded-proto", "https");
    let answer = request
        .header("x-forwarded-host", "docs.example.com")
        .send()
        .await;
    assert_eq!(
        answer.json["next"],
        "https://docs.example.com/api/document_types/?page=2"
    );
}

#[tokio::test]
async fn version_9_has_the_ids_of_all_pages() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let mut ids = Vec::new();
    for name in ["b", "a", "c"] {
        ids.push(server.test.document_type(name, owned_by(None)).await);
    }
    let request = user.request("GET", "/api/document_types/?page_size=1&ordering=-name");
    let answer = request
        .header("accept", "application/json; version=9")
        .send()
        .await;
    assert_eq!(answer.ok()["all"], json!([ids[2], ids[0], ids[1]]));
    assert_eq!(answer.names(), ["c"]);
}

#[tokio::test]
async fn filters_and_orders_come_from_the_parameters() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let mut ids = Vec::new();
    for name in ["Rechnung", "Übersicht", "brief"] {
        ids.push(server.test.document_type(name, owned_by(None)).await);
    }
    let some = format!("id__in={},{},", ids[0], ids[2]);
    let one = format!("id={}", ids[1]);
    for (query, expected) in [
        ("", &["brief", "Rechnung", "Übersicht"][..]),
        ("ordering=-name", &["Übersicht", "Rechnung", "brief"]),
        ("ordering=nope", &["brief", "Rechnung", "Übersicht"]),
        ("ordering=nope,-name", &["Übersicht", "Rechnung", "brief"]),
        ("ordering=match,-name", &["Übersicht", "Rechnung", "brief"]),
        ("ordering=-name,name", &["Übersicht", "Rechnung", "brief"]),
        (
            "ordering=document_count",
            &["Rechnung", "Übersicht", "brief"],
        ),
        (&some, &["brief", "Rechnung"]),
        (&one, &["Übersicht"]),
        ("id=", &["brief", "Rechnung", "Übersicht"]),
        ("name__icontains=%C3%BCBER", &["Übersicht"]),
        ("name__istartswith=re", &["Rechnung"]),
        ("name__iendswith=F", &["brief"]),
        ("name__iexact=BRIEF", &["brief"]),
        ("name__icontains=r&name__icontains=x", &[]),
        ("nope=1", &["brief", "Rechnung", "Übersicht"]),
    ] {
        let answer = user.get(&format!("{TYPES}?{query}")).await;
        answer.ok();
        assert_eq!(answer.names(), expected, "{query}");
        assert_eq!(answer.json["count"], expected.len(), "{query}");
    }
    // A database refuses, or takes very long for, an order with many parts.
    let many = format!("{TYPES}?ordering={}", "document_count,name,".repeat(2000));
    user.get(&many).await.ok();
    user.get(&format!("{TYPES}?id__in=a"))
        .await
        .wrong(&["id__in"]);
    user.get(&format!("{TYPES}?id=a&id__in=1,b"))
        .await
        .wrong(&["id", "id__in"]);
}

#[tokio::test]
async fn unknown_paths_have_json_for_everybody() {
    let server = server().await;
    let user = server.superuser("anna").await;
    for path in [
        "/api/nope/",
        "/api/document_types",
        "/api/document_types/1",
        "/api//",
        "/api/a/b/c",
    ] {
        for method in ["GET", "POST", "PATCH", "DELETE", "OPTIONS", "FOO"] {
            server.request(method, path).send().await.refused(404);
            user.request(method, path).send().await.refused(404);
        }
    }
    let answer = server.get("/documents?x=1").send().await;
    assert_eq!(answer.status, StatusCode::FOUND);
    assert_eq!(
        answer.header("location"),
        "/accounts/login/?next=/documents%3Fx%3D1"
    );
}

#[tokio::test]
async fn an_impossible_method_names_the_possible_ones() {
    let server = server().await;
    let user = server.superuser("anna").await;
    for (path, method, allowed) in [
        (TYPES, "PUT", "GET, POST, HEAD, OPTIONS"),
        (TYPES, "FOO", "GET, POST, HEAD, OPTIONS"),
        (
            "/api/document_types/1/",
            "POST",
            "GET, PUT, PATCH, DELETE, HEAD, OPTIONS",
        ),
        ("/api/token/", "GET", "POST, OPTIONS"),
        ("/api/schema/", "POST", "GET, HEAD, OPTIONS"),
    ] {
        let answer = user.request(method, path).send().await;
        answer.refused(405);
        assert_eq!(answer.header("allow"), allowed);
    }
}

#[tokio::test]
async fn an_answer_to_head_has_no_content() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let answer = user.request("HEAD", TYPES).send().await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.text, "");
    let answer = user.request("HEAD", "/api/document_types/9/").send().await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_wrong_content_has_a_reason() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let send = async |content_type: &str, content: &str| {
        let request = user.request("POST", TYPES).content(content_type, content);
        request.send().await
    };
    let json = "application/json";
    for broken in ["{", "{\"name\": NaN}", "{\"name\": \"a\"} x", "\u{fe}"] {
        send(json, broken).await.refused(400);
    }
    for (content, fields) in [
        ("[]", &["non_field_errors"][..]),
        ("\"name\"", &["non_field_errors"]),
        ("", &["name"]),
        ("{}", &["name"]),
        (
            r#"{"name": "", "match": null, "matching_algorithm": 7, "is_insensitive": "x"}"#,
            &["is_insensitive", "match", "matching_algorithm", "name"],
        ),
    ] {
        send(json, content).await.wrong(fields);
    }
    send("text/plain", "a").await.refused(415);
    send("", r#"{"name": "a"}"#).await.refused(415);
    let without_type = user.request("POST", TYPES).body(r#"{"name": "a"}"#);
    without_type.send().await.refused(415);
    // Without any content, only the fields are missing.
    user.request("POST", TYPES).send().await.wrong(&["name"]);
    send("text/plain", "").await.wrong(&["name"]);
    send("application/xml", "<name>a</name>").await.refused(415);
    send("multipart/form-data", "a").await.refused(400);
    let much = format!(r#"{{"name": "{}"}}"#, "x".repeat(17 * 1024 * 1024));
    send(json, &much).await.refused(413);
    assert_eq!(user.get(TYPES).await.ok()["count"], 0);
}

#[tokio::test]
async fn unknown_and_read_only_fields_are_ignored() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let input = json!({ "name": "a", "id": 99, "slug": "x", "document_count": 5, "nope": [1] });
    let new = user.create(TYPES, input).await;
    let expected = json!({
        "id": new["id"],
        "slug": "a",
        "name": "a",
        "match": "",
        "matching_algorithm": 1,
        "is_insensitive": true,
        "owner": user.id,
        "user_can_change": true,
    });
    assert_eq!(new, expected);
    assert_ne!(new["id"], 99);
}

#[tokio::test]
async fn a_form_is_as_good_as_json() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let send = async |content_type: &str, content: &str| {
        let request = user.request("POST", TYPES).content(content_type, content);
        let answer = request.send().await;
        assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.text);
        answer.json
    };
    let form = "application/x-www-form-urlencoded";
    let new = send(
        form,
        "name=%C3%9C+1&matching_algorithm=3&is_insensitive=off&owner=",
    )
    .await;
    assert_eq!(
        (&new["name"], &new["matching_algorithm"]),
        (&json!("Ü 1"), &json!(3))
    );
    assert_eq!(
        (&new["is_insensitive"], &new["owner"]),
        (&json!(false), &json!(null))
    );
    let parts = "--x\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\nTwo\r\n\
                 --x\r\nContent-Disposition: form-data; name=\"match\"\r\n\r\na b\r\n--x--\r\n";
    let new = send("multipart/form-data; boundary=x", parts).await;
    assert_eq!(
        (&new["name"], &new["match"]),
        (&json!("Two"), &json!("a b"))
    );
    // A page leaves out a box that is not checked.
    assert_eq!(new["is_insensitive"], false);
    let path = format!("{TYPES}{}/", new["id"]);
    user.send("PATCH", &path, json!({ "is_insensitive": true }))
        .await
        .ok();
    for (method, expected) in [("PATCH", true), ("PUT", false)] {
        let answer = user.request(method, &path).content(form, "name=Two");
        assert_eq!(answer.send().await.ok()["is_insensitive"], expected);
    }
}

#[tokio::test]
async fn options_describe_the_fields() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let reader = server.user("bert", &["view_documenttype"]).await;
    let options = async |path: &str| user.request("OPTIONS", path).send().await;
    let answer = options(TYPES).await;
    let fields = &answer.ok()["actions"]["POST"];
    assert_eq!(answer.json["name"], "Document Type List");
    let name = json!({
        "type": "string", "required": true, "read_only": false, "label": "Name",
        "max_length": 128,
    });
    assert_eq!(fields["name"], name);
    assert_eq!(
        fields["matching_algorithm"]["choices"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
    for (field, is_read_only) in [("id", true), ("document_count", true), ("owner", false)] {
        assert_eq!(fields[field]["read_only"], is_read_only, "{field}");
    }
    let users = &fields["set_permissions"]["children"]["view"]["children"]["users"];
    assert_eq!(users["child"]["type"], "integer");

    let id = server.test.document_type("a", owned_by(None)).await;
    let path = format!("{TYPES}{id}/");
    let fields = &options(&path).await.json["actions"]["PUT"];
    assert_eq!(fields["name"], name);
    assert_eq!(fields["document_count"]["read_only"], true);
    // Nothing for somebody who cannot send the fields, or without an object.
    for path in [TYPES, &path] {
        let answer = reader.request("OPTIONS", path).send().await;
        assert!(answer.ok().get("actions").is_none(), "{path}");
    }
    assert!(
        options("/api/document_types/99/")
            .await
            .ok()
            .get("actions")
            .is_none()
    );
    server.request("OPTIONS", TYPES).send().await.refused(401);
    let answer = server.request("OPTIONS", "/api/token/").send().await;
    assert!(answer.ok()["actions"]["POST"]["password"].is_object());
}

#[tokio::test]
async fn the_description_is_open_and_complete() {
    let server = server().await;
    let answer = server.get("/api/").send().await;
    assert_eq!(answer.status, StatusCode::FOUND);
    assert_eq!(answer.header("location"), "schema/view/");
    let page = server
        .get("/api/schema/view/")
        .header("accept", "text/html,*/*;q=0.8");
    assert!(
        page.send()
            .await
            .header("content-type")
            .starts_with("text/html")
    );

    let yaml = server.get("/api/schema/").send().await;
    let content_type = yaml.header("content-type");
    assert!(
        content_type.starts_with("application/vnd.oai.openapi;"),
        "{content_type}"
    );
    assert!(yaml.text.contains("\nopenapi: ") || yaml.text.starts_with("openapi: "));
    let from_yaml: Value = serde_saphyr::from_str(&yaml.text).unwrap();
    let json = "application/json";
    for (format, accept, expected) in [
        ("", json, json),
        ("?format=", json, json),
        ("?format=json", json, json),
        ("?format=json", "*/*", "application/vnd.oai.openapi+json"),
    ] {
        let request = server.get(&format!("/api/schema/{format}"));
        let answer = request.header("accept", accept).send().await;
        assert_eq!(answer.ok(), &from_yaml);
        assert_eq!(answer.header("content-type"), expected);
    }
    for format in ["", "?format=", "?format=yaml"] {
        let request = server.get(&format!("/api/schema/{format}"));
        let request = request.header("accept", "application/yaml");
        let answer = request.send().await;
        assert!(answer.status.is_success(), "{format}: {}", answer.text);
        assert_eq!(answer.text, yaml.text);
        let content_type = answer.header("content-type");
        assert_eq!(content_type, "application/yaml; charset=utf-8");
    }
    for (format, accept, status) in [
        ("", "text/html", 406),
        ("?format=json", "application/yaml", 406),
        ("?format=yaml", json, 406),
        ("?format=xml", json, 404),
    ] {
        let request = server.get(&format!("/api/schema/{format}"));
        let answer = request.header("accept", accept).send().await;
        answer.refused(status);
    }

    let paths = from_yaml["paths"].as_object().unwrap();
    let paths: Vec<_> = paths.keys().collect();
    assert_eq!(
        paths,
        [
            "/api/bulk_edit_objects/",
            "/api/config/",
            "/api/config/{id}/",
            "/api/correspondents/",
            "/api/correspondents/{id}/",
            "/api/custom_fields/",
            "/api/custom_fields/{id}/",
            "/api/document_types/",
            "/api/document_types/{id}/",
            "/api/documents/",
            "/api/documents/bulk_download/",
            "/api/documents/bulk_edit/",
            "/api/documents/chat/",
            "/api/documents/counts/",
            "/api/documents/delete/",
            "/api/documents/edit_pdf/",
            "/api/documents/email/",
            "/api/documents/merge/",
            "/api/documents/merge_as_versions/",
            "/api/documents/next_asn/",
            "/api/documents/post_document/",
            "/api/documents/remove_password/",
            "/api/documents/reprocess/",
            "/api/documents/rotate/",
            "/api/documents/run_zone_ocr/",
            "/api/documents/selection_data/",
            "/api/documents/{id}/",
            "/api/documents/{id}/ai_suggestions/",
            "/api/documents/{id}/download/",
            "/api/documents/{id}/edit_pdf/",
            "/api/documents/{id}/email/",
            "/api/documents/{id}/history/",
            "/api/documents/{id}/metadata/",
            "/api/documents/{id}/notes/",
            "/api/documents/{id}/preview/",
            "/api/documents/{id}/remove_password/",
            "/api/documents/{id}/root/",
            "/api/documents/{id}/run-zone-ocr/",
            "/api/documents/{id}/share_links/",
            "/api/documents/{id}/share_links/create/",
            "/api/documents/{id}/suggestions/",
            "/api/documents/{id}/thumb/",
            "/api/documents/{id}/update_version/",
            "/api/documents/{id}/versions/add/",
            "/api/documents/{id}/versions/{version_id}/",
            "/api/groups/",
            "/api/groups/{id}/",
            "/api/logs/",
            "/api/logs/{id}/",
            "/api/mail_accounts/",
            "/api/mail_accounts/test/",
            "/api/mail_accounts/{id}/",
            "/api/mail_accounts/{id}/process/",
            "/api/mail_rules/",
            "/api/mail_rules/{id}/",
            "/api/oauth/callback/",
            "/api/ocr_templates/",
            "/api/ocr_templates/document-page-image/{doc_id}/{page}/",
            "/api/ocr_templates/test-zone/",
            "/api/ocr_templates/{id}/",
            "/api/processed_mail/",
            "/api/processed_mail/bulk_delete/",
            "/api/processed_mail/{id}/",
            "/api/profile/",
            "/api/profile/disconnect_social_account/",
            "/api/profile/generate_auth_token/",
            "/api/profile/social_account_providers/",
            "/api/profile/totp/",
            "/api/release_notes/",
            "/api/remote_version/",
            "/api/saved_views/",
            "/api/saved_views/{id}/",
            "/api/search/",
            "/api/search/autocomplete/",
            "/api/share_link_bundles/",
            "/api/share_link_bundles/{id}/",
            "/api/share_link_bundles/{id}/rebuild/",
            "/api/share_links/",
            "/api/share_links/{id}/",
            "/api/statistics/",
            "/api/status/",
            "/api/storage_paths/",
            "/api/storage_paths/test/",
            "/api/storage_paths/{id}/",
            "/api/tags/",
            "/api/tags/{id}/",
            "/api/tasks/",
            "/api/tasks/acknowledge/",
            "/api/tasks/active/",
            "/api/tasks/cancel/",
            "/api/tasks/run/",
            "/api/tasks/status_counts/",
            "/api/tasks/summary/",
            "/api/tasks/{id}/",
            "/api/tasks/{id}/original/",
            "/api/token/",
            "/api/trash/",
            "/api/trash/restore/",
            "/api/trash/restore/{id}/",
            "/api/ui_settings/",
            "/api/ui_settings/first_visit/",
            "/api/users/",
            "/api/users/{id}/",
            "/api/users/{id}/deactivate_totp/",
            "/api/workflow_actions/",
            "/api/workflow_actions/{id}/",
            "/api/workflow_triggers/",
            "/api/workflow_triggers/{id}/",
            "/api/workflows/",
            "/api/workflows/schedule_preview/",
            "/api/workflows/{id}/",
        ]
    );
    let request = &from_yaml["components"]["schemas"]["DocumentTypeRequest"];
    assert_eq!(request["required"], json!(["name"]));
    // Every reference has a target.
    let mut rest = yaml.text.as_str();
    while let Some(start) = rest.find("#/components/schemas/") {
        rest = &rest[start + 21..];
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric()).collect();
        assert!(
            from_yaml["components"]["schemas"][&name].is_object(),
            "{name}"
        );
    }
}
