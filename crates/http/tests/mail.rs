//! Mail accounts, mail rules and the records of mails as a client sees them: the
//! checks of #119, #121 and #124. The stored passwords have their tests in `crates/core/tests`.

mod common;

use common::{Server, TestDatabase, User};
use depaper_database::System;
use serde_json::{Value, json};

const ACCOUNTS: &str = "/api/mail_accounts/";
const RULES: &str = "/api/mail_rules/";
const RECORDS: &str = "/api/processed_mail/";
const FORGET: &str = "/api/processed_mail/bulk_delete/";
const MASK: &str = "**********";
const CLERK: [&str; 8] = [
    "view_mailaccount",
    "add_mailaccount",
    "change_mailaccount",
    "delete_mailaccount",
    "view_mailrule",
    "add_mailrule",
    "change_mailrule",
    "delete_mailrule",
];

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

fn account(name: &str) -> Value {
    json!({
        "name": name,
        "imap_server": "mail.example.org",
        "imap_port": 993,
        "username": "ada",
        "password": "very secret",
    })
}

fn with(mut object: Value, more: Value) -> Value {
    let more = more.as_object().unwrap().clone();
    object.as_object_mut().unwrap().extend(more);
    object
}

fn path(list: &str, object: &Value) -> String {
    format!("{list}{}/", object["id"])
}

async fn rule(user: &User<'_>, account: &Value, more: Value) -> Value {
    let rule = json!({ "name": "Rule", "account": account["id"] });
    user.create(RULES, with(rule, more)).await
}

#[tokio::test]
async fn an_account_has_the_form_of_the_contract() {
    let server = server().await;
    let anna = server.user("anna", &CLERK).await;
    let new = anna.create(ACCOUNTS, account("Box")).await;
    let expected = json!({
        "id": new["id"],
        "name": "Box",
        "imap_server": "mail.example.org",
        "imap_port": 993,
        "imap_security": 2,
        "username": "ada",
        "password": MASK,
        "character_set": "UTF-8",
        "is_token": false,
        "account_type": 1,
        "expiration": null,
        "owner": anna.id,
        "user_can_change": true,
    });
    assert_eq!(new, expected);
    let input = json!({
        "password": "****",
        "name": "New name",
        "expiration": "2030-01-01T12:00:00Z",
        "refresh_token": "x",
    });
    let changed = anna.send("PATCH", &path(ACCOUNTS, &new), input).await;
    assert_eq!(changed.ok()["name"], "New name");
    assert_eq!(changed.json["password"], MASK);
    assert_eq!(changed.json.get("refresh_token"), None);
    let put = with(account("Put"), json!({ "password": MASK }));
    let changed = anna.send("PUT", &path(ACCOUNTS, &new), put).await;
    assert_eq!(
        (&changed.ok()["name"], &changed.json["owner"]),
        (&json!("Put"), &new["owner"])
    );
    let list = anna.get(&format!("{ACCOUNTS}?ordering=name")).await;
    assert_eq!(list.results(), std::slice::from_ref(&changed.json));
    for answer in [&changed, &list] {
        assert!(!answer.text.contains("secret") && !answer.text.contains("sealed"));
    }

    // An owner is not the only one who can have none.
    let free = with(account("Free"), json!({ "owner": null }));
    let free = anna.create(ACCOUNTS, free).await;
    assert_eq!(free["owner"], Value::Null);
    let ids = anna.get(&format!("{ACCOUNTS}?ordering=-id")).await.ids();
    assert_eq!(
        ids,
        [new["id"].as_i64().unwrap(), free["id"].as_i64().unwrap()]
    );
}

#[tokio::test]
async fn wrong_values_of_an_account_have_their_field() {
    let server = server().await;
    let anna = server.user("anna", &CLERK).await;
    let bert = server.user("bert", &CLERK).await;
    let own = anna.create(ACCOUNTS, account("Box")).await;
    for field in ["name", "imap_server", "imap_port", "username", "password"] {
        let mut without = account("Other");
        without.as_object_mut().unwrap().remove(field);
        anna.send("POST", ACCOUNTS, without.clone())
            .await
            .wrong(&[field]);
        anna.send("PUT", &path(ACCOUNTS, &own), without)
            .await
            .wrong(&[field]);
        for wrong in [Value::Null, json!("")] {
            let input = json!({ field: wrong });
            let answer = anna.send("PATCH", &path(ACCOUNTS, &own), input).await;
            answer.wrong(&[field]);
        }
    }
    for (field, wrong) in [
        ("name", json!("x".repeat(257))),
        ("imap_port", json!(0)),
        ("imap_port", json!(65_536)),
        ("imap_port", json!("imap")),
        ("imap_security", json!(4)),
        ("character_set", json!("")),
        ("is_token", Value::Null),
        ("account_type", json!(0)),
        ("expiration", json!("tomorrow")),
        ("expiration", json!("")),
        ("password", json!("   ")),
    ] {
        let input = json!({ field: wrong });
        let answer = anna.send("PATCH", &path(ACCOUNTS, &own), input).await;
        answer.wrong(&[field]);
    }
    // The name of an account that this user cannot see.
    bert.send("POST", ACCOUNTS, account("Box"))
        .await
        .wrong(&["name"]);
    let other = bert.create(ACCOUNTS, account("Other")).await;
    let answer = bert
        .send("PATCH", &path(ACCOUNTS, &other), json!({ "name": "Box" }))
        .await;
    answer.wrong(&["name"]);

    for change in [
        json!({ "imap_server": "new.example.org" }),
        json!({ "imap_port": 143, "password": MASK }),
        json!({ "imap_security": 1, "password": "*" }),
    ] {
        let answer = anna.send("PATCH", &path(ACCOUNTS, &own), change).await;
        answer.wrong(&["password"]);
    }
    assert_eq!(anna.get(&path(ACCOUNTS, &own)).await.ok(), &own);
    let change = json!({ "imap_server": "other.example.org", "password": "x" });
    let answer = anna.send("PATCH", &path(ACCOUNTS, &own), change).await;
    assert_eq!(answer.ok()["imap_server"], "other.example.org");
}

#[tokio::test]
async fn an_account_follows_its_owner_and_its_grants() {
    let server = server().await;
    let anna = server.user("anna", &CLERK).await;
    let bert = server.user("bert", &CLERK).await;
    let own = anna.create(ACCOUNTS, account("Box")).await;
    let shared = json!({
        "set_permissions": common::grants(&[bert.id], &[]),
    });
    let lent = anna.create(ACCOUNTS, with(account("Lent"), shared)).await;
    assert_eq!(
        bert.get(ACCOUNTS).await.ids(),
        [lent["id"].as_i64().unwrap()]
    );
    for method in ["GET", "PATCH", "DELETE"] {
        let answer = bert.send(method, &path(ACCOUNTS, &own), json!({})).await;
        answer.refused(404);
    }
    assert_eq!(
        bert.get(&path(ACCOUNTS, &lent)).await.ok()["user_can_change"],
        false
    );
    for method in ["PATCH", "DELETE"] {
        let answer = bert.send(method, &path(ACCOUNTS, &lent), json!({})).await;
        answer.refused(403);
    }
    let reader = server.user("carl", &["view_mailaccount"]).await;
    reader
        .send("POST", ACCOUNTS, account("x"))
        .await
        .refused(403);
    let nobody = server.user("dora", &[]).await;
    nobody.get(ACCOUNTS).await.refused(403);
    server.get(ACCOUNTS).send().await.refused(401);

    // A rule for an account that only others may change.
    for hidden in [&own, &lent, &json!({ "id": 4711 })] {
        let input = json!({ "name": "x", "account": hidden["id"] });
        bert.send("POST", RULES, input).await.wrong(&["account"]);
    }

    // The rules of an account go with it.
    let gone = rule(&anna, &own, json!({})).await;
    let stays = rule(&anna, &lent, json!({ "name": "Stays" })).await;
    assert_eq!(anna.delete(&path(ACCOUNTS, &own)).await.status, 204);
    anna.get(&path(ACCOUNTS, &own)).await.refused(404);
    anna.get(&path(RULES, &gone)).await.refused(404);
    assert_eq!(anna.get(&path(RULES, &stays)).await.ok(), &stays);
}

#[tokio::test]
async fn a_rule_has_the_form_of_the_contract() {
    let server = server().await;
    let anna = server.superuser("anna").await;
    let box_of_anna = anna.create(ACCOUNTS, account("Box")).await;
    let new = rule(&anna, &box_of_anna, json!({})).await;
    let expected = json!({
        "id": new["id"],
        "name": "Rule",
        "account": box_of_anna["id"],
        "enabled": true,
        "folder": "INBOX",
        "filter_from": null,
        "filter_to": null,
        "filter_subject": null,
        "filter_body": null,
        "filter_attachment_filename_include": null,
        "filter_attachment_filename_exclude": null,
        "maximum_age": 30,
        "action": 3,
        "action_parameter": "",
        "assign_title_from": 1,
        "assign_tags": [],
        "assign_correspondent_from": 1,
        "assign_correspondent": null,
        "assign_document_type": null,
        "assign_owner_from_rule": true,
        "order": 0,
        "attachment_type": 1,
        "consumption_scope": 1,
        "pdf_layout": 0,
        "stop_processing": false,
        "owner": anna.id,
        "user_can_change": true,
    });
    assert_eq!(new, expected);

    let first = anna.create("/api/tags/", json!({ "name": "First" })).await;
    let second = anna
        .create("/api/tags/", json!({ "name": "A second" }))
        .await;
    let correspondent = anna.create("/api/correspondents/", json!({ "name": "Bank" }));
    let correspondent = correspondent.await;
    let document_type = anna.create("/api/document_types/", json!({ "name": "Letter" }));
    let document_type = document_type.await;
    let change = json!({
        "name": "Everything",
        "enabled": false,
        "folder": "Work/Invoices",
        "filter_from": "a@example.org",
        "filter_to": "",
        "filter_subject": "invoice",
        "filter_body": "total",
        "filter_attachment_filename_include": "*.pdf,*.png",
        "filter_attachment_filename_exclude": "*draft*",
        "maximum_age": 0,
        "action": 2,
        "action_parameter": "Done",
        "assign_title_from": 2,
        "assign_tags": [second["id"], first["id"], first["id"]],
        "assign_correspondent_from": 4,
        "assign_correspondent": correspondent["id"],
        "assign_document_type": document_type["id"],
        "assign_owner_from_rule": false,
        "order": -32768,
        "attachment_type": 2,
        "consumption_scope": 3,
        "pdf_layout": 4,
        "stop_processing": true,
    });
    let changed = anna.send("PATCH", &path(RULES, &new), change.clone()).await;
    let tags = json!({ "assign_tags": [first["id"], second["id"]] });
    let expected = with(with(new.clone(), change), tags);
    assert_eq!(changed.ok(), &expected);
    // A `PUT` keeps what it does not have, except for the owner.
    let put = json!({ "name": "Put", "account": box_of_anna["id"] });
    let put = anna.send("PUT", &path(RULES, &new), put).await;
    let expected = with(expected, json!({ "name": "Put", "owner": null }));
    assert_eq!(put.ok(), &expected);

    // The labels go away, and the rule stays.
    for (list, label) in [
        ("/api/tags/", &first),
        ("/api/correspondents/", &correspondent),
        ("/api/document_types/", &document_type),
    ] {
        assert_eq!(anna.delete(&path(list, label)).await.status, 204);
    }
    let labels = json!({
        "assign_tags": [second["id"]],
        "assign_correspondent": null,
        "assign_document_type": null,
    });
    let after = anna.get(&path(RULES, &new)).await;
    assert_eq!(after.ok(), &with(expected, labels));
}

#[tokio::test]
async fn wrong_values_of_a_rule_have_their_field() {
    let server = server().await;
    let anna = server.superuser("anna").await;
    let box_of_anna = anna.create(ACCOUNTS, account("Box")).await;
    let own = rule(
        &anna,
        &box_of_anna,
        json!({ "action": 2, "action_parameter": "Done" }),
    )
    .await;
    for (input, field) in [
        (json!({ "name": "" }), "name"),
        (json!({ "account": null }), "account"),
        (json!({ "account": 4711 }), "account"),
        (json!({ "folder": "" }), "folder"),
        (
            json!({ "filter_subject": "x".repeat(257) }),
            "filter_subject",
        ),
        (json!({ "maximum_age": -1 }), "maximum_age"),
        (json!({ "maximum_age": 32768 }), "maximum_age"),
        (json!({ "order": 40000 }), "order"),
        (json!({ "order": -32769 }), "order"),
        (json!({ "action": 6 }), "action"),
        (json!({ "action": 5 }), "non_field_errors"),
        (json!({ "action": 2 }), "non_field_errors"),
        (
            json!({ "action": 2, "action_parameter": "" }),
            "non_field_errors",
        ),
        (
            json!({ "action": 2, "action_parameter": null }),
            "non_field_errors",
        ),
        (
            json!({ "action_parameter": "x".repeat(257) }),
            "action_parameter",
        ),
        (
            json!({ "action": 5, "action_parameter": "apple:pink" }),
            "action_parameter",
        ),
        (json!({ "assign_title_from": 4 }), "assign_title_from"),
        (
            json!({ "assign_correspondent_from": 0 }),
            "assign_correspondent_from",
        ),
        (json!({ "assign_tags": [4711] }), "assign_tags"),
        (
            json!({ "assign_correspondent": 4711 }),
            "assign_correspondent",
        ),
        (
            json!({ "assign_document_type": 4711 }),
            "assign_document_type",
        ),
        (json!({ "attachment_type": 3 }), "attachment_type"),
        (json!({ "consumption_scope": 0 }), "consumption_scope"),
        (json!({ "pdf_layout": 5 }), "pdf_layout"),
        (json!({ "stop_processing": null }), "stop_processing"),
    ] {
        let answer = anna.send("PATCH", &path(RULES, &own), input).await;
        answer.wrong(&[field]);
    }
    assert_eq!(anna.get(&path(RULES, &own)).await.ok(), &own);
    for color in ["apple:Green", "apple:violet", "apple", "Apple pie"] {
        let input = json!({ "action": 5, "action_parameter": color });
        let answer = anna.send("PATCH", &path(RULES, &own), input).await;
        assert_eq!(answer.ok()["action_parameter"], color);
    }
    // The color counts only for a keyword.
    let input = json!({ "action": 2, "action_parameter": "apple:pink" });
    anna.send("PATCH", &path(RULES, &own), input).await.ok();
}

#[tokio::test]
async fn a_name_of_a_rule_is_unique_for_its_owner() {
    let server = server().await;
    let anna = server.user("anna", &CLERK).await;
    let bert = server.user("bert", &CLERK).await;
    let free = with(account("Free"), json!({ "owner": null }));
    let free = anna.create(ACCOUNTS, free).await;
    let first = rule(&anna, &free, json!({ "order": 5 })).await;
    let twice = json!({ "name": "Rule", "account": free["id"] });
    anna.send("POST", RULES, twice).await.wrong(&["error"]);
    let second = rule(&anna, &free, json!({ "name": "Second", "order": -1 })).await;
    let name = json!({ "name": "Rule" });
    let answer = anna.send("PATCH", &path(RULES, &second), name).await;
    answer.wrong(&["non_field_errors"]);
    let third = rule(&anna, &free, json!({ "name": "Third", "order": 2 })).await;
    let ids = [&second, &third, &first].map(|rule| rule["id"].as_i64().unwrap());
    assert_eq!(anna.get(RULES).await.ids(), ids);
    // Another owner can use the name, and does not see the others.
    let of_bert = rule(&bert, &free, json!({})).await;
    assert_eq!(bert.get(RULES).await.results(), &[of_bert]);
}

/// The account belongs to somebody else now. The owner of the rule still sends
/// back everything that the answer had.
#[tokio::test]
async fn a_rule_keeps_what_its_owner_cannot_choose_anymore() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &CLERK).await;
    let own = anna.create(ACCOUNTS, account("Box")).await;
    let tag = admin
        .create("/api/tags/", json!({ "name": "Private" }))
        .await;
    let new = rule(&anna, &own, json!({})).await;
    let input = json!({ "owner": admin.id });
    admin.send("PATCH", &path(ACCOUNTS, &own), input).await.ok();
    let input = json!({ "assign_tags": [tag["id"]] });
    anna.send("PATCH", &path(RULES, &new), input.clone())
        .await
        .wrong(&["assign_tags"]);
    let with_tag = admin.send("PATCH", &path(RULES, &new), input).await;
    let input = with(with_tag.ok().clone(), json!({ "name": "Still mine" }));
    let changed = anna.send("PUT", &path(RULES, &new), input).await;
    assert_eq!(changed.ok()["assign_tags"], json!([tag["id"]]));
    assert_eq!(changed.json["account"], own["id"]);
    // But no other rule can use it.
    let input = json!({ "name": "New", "account": own["id"] });
    anna.send("POST", RULES, input).await.wrong(&["account"]);
}

/// Writes the record of a mail that this rule has taken, and gives its ID.
async fn record(server: &Server, rule: &Value, number: i64, status: &str) -> i64 {
    let (id, owner) = (&rule["id"], &rule["owner"]);
    let minute = 60_000_000 * number;
    let error = match status {
        "FAILED" => "'letter.pdf is broken'",
        _ => "NULL",
    };
    let insert = format!(
        "INSERT INTO depaper_processed_mails (rule_id, folder, uid, uid_validity, subject, \
         received_at, processed_at, status, error, owner_id) VALUES ({id}, 'INBOX', '{number}', \
         '7', 'Invoice {number}', 1764579600000000, {minute}, '{status}', {error}, {owner})"
    );
    server.test.sql(&insert).await;
    number
}

#[tokio::test]
async fn a_record_says_what_happened_to_a_mail() {
    let server = server().await;
    let anna = server.user("anna", &CLERK).await;
    let reader = [&CLERK[..], &["view_processedmail"]].concat();
    let bert = server.user("bert", &reader).await;
    let own = bert.create(ACCOUNTS, account("Box")).await;
    let first = rule(&bert, &own, json!({})).await;
    let second = rule(&bert, &own, json!({ "name": "Second" })).await;
    record(&server, &first, 1, "SUCCESS").await;
    record(&server, &second, 2, "FAILED").await;
    record(&server, &second, 3, "PROCESSED_WO_CONSUMPTION").await;

    // The newest comes first.
    let list = bert.get(RECORDS).await;
    assert_eq!(list.ids(), [3, 2, 1]);
    let failed = json!({
        "id": 2,
        "owner": bert.id,
        "rule": second["id"],
        "folder": "INBOX",
        "uid": "2",
        "subject": "Invoice 2",
        "received": "2025-12-01T09:00:00Z",
        "processed": "1970-01-01T00:02:00Z",
        "status": "FAILED",
        "error": "letter.pdf is broken",
    });
    assert_eq!(list.results()[1], failed);
    assert_eq!(bert.get("/api/processed_mail/2/").await.ok(), &failed);
    assert_eq!(
        bert.get("/api/processed_mail/1/").await.ok()["error"],
        json!(null)
    );
    let of_second = format!("?rule={}", second["id"]);
    for (query, ids) in [
        (of_second.as_str(), &[3, 2][..]),
        (&format!("{of_second}&status=FAILED"), &[2]),
        ("?status=SUCCESS", &[1]),
        ("?ordering=processed", &[1, 2, 3]),
        ("?ordering=-status", &[1, 3, 2]),
    ] {
        let answer = bert.get(&format!("{RECORDS}{query}")).await;
        assert_eq!(answer.ids(), ids, "{query}");
    }
    let wrong = |name: &str| format!("{RECORDS}?{name}=4711");
    bert.get(&wrong("rule")).await.wrong(&["rule"]);
    assert_eq!(bert.get(&wrong("status")).await.ids(), [0; 0]);

    // Only the server writes records.
    let admin = server.superuser("admin").await;
    for (method, path) in [
        ("POST", RECORDS),
        ("PUT", "/api/processed_mail/1/"),
        ("PATCH", "/api/processed_mail/1/"),
        ("DELETE", "/api/processed_mail/1/"),
        ("GET", FORGET),
    ] {
        let answer = admin.send(method, path, json!({})).await;
        assert_eq!(answer.status.as_u16(), 405, "{method} {path}");
    }
    anna.get(RECORDS).await.refused(403);
}

/// The subject of a mail is as private as the mail.
#[tokio::test]
async fn a_record_is_only_for_the_owner_of_its_rule() {
    let server = server().await;
    let clerk = [&CLERK[..], &["view_processedmail", "delete_processedmail"]].concat();
    let anna = server.user("anna", &clerk).await;
    let bert = server.user("bert", &clerk).await;
    let reader = server.user("reader", &["view_processedmail"]).await;
    let of_anna = anna.create(ACCOUNTS, account("Anna")).await;
    let of_bert = bert.create(ACCOUNTS, account("Bert")).await;
    let of_anna = rule(&anna, &of_anna, json!({})).await;
    let of_bert = rule(&bert, &of_bert, json!({})).await;
    record(&server, &of_anna, 1, "SUCCESS").await;
    record(&server, &of_bert, 2, "SUCCESS").await;
    record(&server, &of_bert, 3, "SUCCESS").await;
    let of_nobody = json!({ "id": of_bert["id"], "owner": null });
    record(&server, &of_nobody, 4, "SUCCESS").await;

    assert_eq!(anna.get(RECORDS).await.ids(), [4, 1]);
    assert_eq!(bert.get(RECORDS).await.ids(), [4, 3, 2]);
    assert_eq!(reader.get(RECORDS).await.ids(), [4]);
    anna.get("/api/processed_mail/2/").await.refused(404);
    // The rule of a visible record is no secret, and any other one looks missing.
    let of_rule = |rule: &Value| format!("{RECORDS}?rule={}", rule["id"]);
    assert_eq!(reader.get(&of_rule(&of_bert)).await.ids(), [4]);
    reader.get(&of_rule(&of_anna)).await.wrong(&["rule"]);
    bert.get(&of_rule(&of_anna)).await.wrong(&["rule"]);

    for ids in ["\"1\"", "1", "[\"a\"]", "[[1]]", "null"] {
        let ids: Value = serde_json::from_str(ids).unwrap();
        let answer = bert.send("POST", FORGET, json!({ "mail_ids": ids }));
        answer.await.wrong(&["mail_ids"]);
    }
    let input = json!({ "mail_ids": [4] });
    reader.send("POST", FORGET, input).await.refused(403);
    // One foreign record refuses all of them.
    let input = json!({ "mail_ids": [2, 1] });
    bert.send("POST", FORGET, input).await.refused(403);
    assert_eq!(bert.get(RECORDS).await.ids(), [4, 3, 2]);
    let input = json!({ "mail_ids": [2, 4711, 4] });
    let answer = bert.send("POST", FORGET, input).await;
    let expected = json!({ "result": "OK", "deleted_mail_ids": [2, 4711, 4] });
    assert_eq!(answer.ok(), &expected);
    assert_eq!(bert.get(RECORDS).await.ids(), [3]);
    let admin = server.superuser("admin").await;
    let answer = admin.send("POST", FORGET, json!({})).await;
    assert_eq!(answer.ok()["deleted_mail_ids"], json!([]));
    assert_eq!(admin.get(RECORDS).await.ids(), [3, 1]);
}
