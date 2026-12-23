//! The permissions as a client sees them: the checks of #26 and #27, shown
//! with document types. `crates/core/tests/permissions.rs` has the complete
//! table of rights on every system.

mod common;

use axum::http::StatusCode;
use common::{Server, TestDatabase, grants};
use depaper_database::System;
use serde_json::{Value, json};

const TYPES: &str = "/api/document_types/";
const ALL: [&str; 4] = [
    "view_documenttype",
    "add_documenttype",
    "change_documenttype",
    "delete_documenttype",
];

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

fn path(object: &Value) -> String {
    format!("{TYPES}{}/", object["id"])
}

#[tokio::test]
async fn each_method_needs_its_permission() {
    let server = server().await;
    let owner = server.user("owner", &ALL).await;
    for (method, right) in ALL.iter().enumerate() {
        let user = server.user(&format!("only-{right}"), &[right]).await;
        // The user is the owner, and still needs the global permission.
        let json = json!({ "name": right, "owner": user.id });
        let object = path(&owner.create(TYPES, json).await);
        let rename = |name: &str| json!({ "name": format!("{right} {name}") });
        let answers = [
            [user.get(TYPES).await, user.get(&object).await],
            [
                user.send("POST", TYPES, rename("1")).await,
                user.send("POST", TYPES, rename("2")).await,
            ],
            [
                user.send("PATCH", &object, rename("3")).await,
                user.send("PUT", &object, rename("4")).await,
            ],
            // The last one: the object is gone afterward.
            [
                user.delete(&object).await,
                user.delete("/api/document_types/999/").await,
            ],
        ];
        for (index, [one, other]) in answers.into_iter().enumerate() {
            if index == method {
                assert!(one.status.is_success(), "{right} {}", one.text);
                assert_ne!(other.status, StatusCode::FORBIDDEN, "{right}");
            } else {
                one.refused(403);
                other.refused(403);
            }
        }
    }
}

#[tokio::test]
async fn a_change_shows_nothing_without_the_permission_to_view() {
    let server = server().await;
    let owner = server.user("owner", &ALL).await;
    let rights = ["change_documenttype", "change_user"];
    let user = server.user("changer", &rights).await;
    let secret = json!({
        "name": "Secret",
        "owner": null,
        "set_permissions": grants(&[owner.id], &[]),
    });
    let object = owner.create(TYPES, secret).await;
    let of_type = path(&object);
    let of_user = format!("/api/users/{}/", user.id);
    for (path, id, content) in [
        (&of_type, &object["id"], json!({ "match": "new" })),
        (&of_user, &json!(user.id), json!({ "first_name": "New" })),
    ] {
        user.get(path).await.refused(403);
        for path in [path.clone(), format!("{path}?full_perms=true")] {
            for content in [&json!({}), &content] {
                let answer = user.send("PATCH", &path, content.clone()).await;
                assert_eq!(answer.ok(), &json!({ "id": id }));
            }
        }
    }
    let creator = server.user("creator", &["add_documenttype"]).await;
    let created = creator.create(TYPES, json!({ "name": "Own" })).await;
    let id = &created["id"];
    assert_eq!(created, json!({ "id": id }));
    let path_of_new = format!("{TYPES}{id}/");
    creator.get(&path_of_new).await.refused(403);
    let admin = server.superuser("admin").await;
    let new = admin.get(&path_of_new).await;
    assert_eq!(new.ok()["name"], "Own");
    assert_eq!(new.json["owner"], creator.id);

    let answer = user.send("PUT", &of_type, json!({ "name": "Other" })).await;
    assert_eq!(answer.ok(), &json!({ "id": object["id"] }));
    let changed = owner.get(&of_type).await;
    assert_eq!(changed.ok()["name"], "Other");
    assert_eq!(changed.json["match"], "new");
}

#[tokio::test]
async fn a_hidden_object_is_like_a_missing_one() {
    let server = server().await;
    let anna = server.user("anna", &ALL).await;
    let bert = server.user("bert", &ALL).await;
    let object = path(&anna.create(TYPES, json!({ "name": "Invoice" })).await);
    let missing = "/api/document_types/999/";
    let rename = json!({ "name": "Bill" });
    for path in [object.as_str(), missing] {
        for method in ["GET", "PATCH", "PUT", "DELETE"] {
            let answer = bert.send(method, path, rename.clone()).await;
            answer.refused(404);
            assert_eq!(answer.text, bert.get(missing).await.text);
        }
        let options = bert.request("OPTIONS", path).send().await;
        assert_eq!(
            options.json,
            bert.request("OPTIONS", missing).send().await.json
        );
    }
    // A wrong content does not change that.
    bert.send("PATCH", &object, json!({ "name": "" }))
        .await
        .refused(404);
    let list = bert.get(TYPES).await;
    assert_eq!(
        (list.ok()["count"].clone(), list.names().len()),
        (json!(0), 0)
    );
    let id = object.trim_end_matches('/').rsplit('/').next().unwrap();
    assert_eq!(bert.get(&format!("{TYPES}?id={id}")).await.ok()["count"], 0);
    for wrong in ["a", "0", "-1", "1.0", "99999999999999999999"] {
        bert.get(&format!("{TYPES}{wrong}/")).await.refused(404);
    }
}

#[tokio::test]
async fn a_grant_opens_an_object() {
    let server = server().await;
    let anna = server.user("anna", &ALL).await;
    let bert = server.user("bert", &ALL).await;
    let object = path(&anna.create(TYPES, json!({ "name": "Invoice" })).await);
    let share = async |permissions: Value| {
        let path = format!("{object}?full_perms=true");
        let json = json!({ "set_permissions": permissions });
        anna.send("PATCH", &path, json).await.ok()["permissions"].clone()
    };
    assert_eq!(
        share(grants(&[bert.id], &[])).await,
        grants(&[bert.id], &[])
    );
    let seen = bert.get(&object).await;
    assert_eq!(seen.ok()["user_can_change"], false);
    assert_eq!(seen.json["owner"], anna.id);
    bert.send("PATCH", &object, json!({ "name": "Bill" }))
        .await
        .refused(403);
    bert.delete(&object).await.refused(403);

    // The right to change contains the right to see.
    let change = json!({ "change": { "users": [bert.id] } });
    assert_eq!(share(change).await, grants(&[bert.id], &[bert.id]));
    let changed = bert.send("PATCH", &object, json!({ "name": "Bill" })).await;
    assert_eq!(changed.ok()["user_can_change"], true);
    bert.delete(&object).await.refused(403);
    for refused in [
        json!({ "name": "x", "set_permissions": {} }),
        json!({ "name": "x", "set_permissions": grants(&[], &[]) }),
        json!({ "name": "x", "owner": bert.id }),
        json!({ "name": "x", "owner": null }),
    ] {
        bert.send("PATCH", &object, refused).await.refused(403);
        assert_eq!(anna.get(&object).await.ok()["name"], "Bill");
    }
    // Without the field, `PUT` would remove the owner.
    bert.send("PUT", &object, json!({ "name": "x" }))
        .await
        .refused(403);
    let same = json!({ "name": "Receipt", "owner": anna.id });
    bert.send("PUT", &object, same).await.ok();

    // `full_perms` accepts two words.
    for (word, is_full) in [
        ("true", true),
        ("1", true),
        ("True", false),
        ("yes", false),
        ("", false),
    ] {
        let answer = bert.get(&format!("{TYPES}?full_perms={word}")).await;
        let shown = &answer.ok()["results"][0];
        assert_eq!(shown.get("permissions").is_some(), is_full, "{word}");
        assert_eq!(shown.get("user_can_change").is_some(), !is_full, "{word}");
    }

    // The way back.
    assert_eq!(
        share(json!({ "view": { "users": null } })).await,
        grants(&[], &[])
    );
    bert.get(&object).await.refused(404);
}

#[tokio::test]
async fn wrong_grants_change_nothing() {
    let server = server().await;
    let anna = server.user("anna", &ALL).await;
    let bert = server.user("bert", &ALL).await;
    let json = json!({ "name": "Invoice", "set_permissions": grants(&[bert.id], &[]) });
    let object = path(&anna.create(TYPES, json).await);
    for wrong in [
        json!(null),
        json!([]),
        json!("x"),
        // Only a form has the object as a text.
        json!(grants(&[], &[]).to_string()),
        json!({ "view": null }),
        json!({ "view": [] }),
        json!({ "view": { "users": bert.id } }),
        json!({ "view": { "users": [999] } }),
        json!({ "view": { "users": ["x"] } }),
        json!({ "view": { "groups": [999] } }),
        json!({ "change": { "users": [anna.id, anna.id] } }),
        json!({ "fly": { "users": [] } }),
    ] {
        let json = json!({ "name": "x", "set_permissions": wrong });
        anna.send("PATCH", &object, json)
            .await
            .wrong(&["set_permissions"]);
        let current = anna.get(&format!("{object}?full_perms=1")).await;
        assert_eq!(current.ok()["permissions"], grants(&[bert.id], &[]));
        assert_eq!(current.json["name"], "Invoice");
    }
    let form = |grants: Value| {
        let form = form_urlencoded::Serializer::new(String::new())
            .append_pair("set_permissions", &grants.to_string())
            .finish();
        let request = anna.request("PATCH", &object);
        request.content("application/x-www-form-urlencoded", &form)
    };
    form(json!([])).send().await.wrong(&["set_permissions"]);
    form(grants(&[bert.id], &[])).send().await.ok();
    // The answer to a long wrong list is short.
    let many: Vec<_> = (1000..100_000).collect();
    let json = json!({ "set_permissions": grants(&many, &many) });
    let answer = anna.send("PATCH", &object, json).await;
    answer.wrong(&["set_permissions"]);
    assert!(answer.text.len() < 5000, "{}", answer.text.len());
    for owner in [json!(999), json!("x"), json!([])] {
        let json = json!({ "owner": owner });
        anna.send("PATCH", &object, json).await.wrong(&["owner"]);
    }
}

#[tokio::test]
async fn an_owner_can_give_an_object_away() {
    let server = server().await;
    let anna = server.user("anna", &ALL).await;
    let bert = server.user("bert", &ALL).await;
    let new = anna
        .create(TYPES, json!({ "name": "Invoice", "owner": null }))
        .await;
    assert_eq!(
        (&new["owner"], &new["user_can_change"]),
        (&json!(null), &json!(true))
    );
    let object = path(&new);
    bert.send("PATCH", &object, json!({ "owner": bert.id }))
        .await
        .ok();
    anna.get(&object).await.refused(404);

    // The same name for another owner is fine, for the same one it is not.
    anna.create(TYPES, json!({ "name": "Invoice" })).await;
    let twice = anna.send("POST", TYPES, json!({ "name": "Invoice" })).await;
    twice.wrong(&["error"]);
    assert!(twice.json["error"].is_string());

    // `PUT` with only a name removes the owner, and keeps the rest.
    let json = json!({ "match": "bill", "matching_algorithm": 3, "is_insensitive": false });
    bert.send("PATCH", &object, json).await.ok();
    let after = bert.send("PUT", &object, json!({ "name": "Bill" })).await;
    let after = after.ok();
    assert_eq!(
        (&after["owner"], &after["match"]),
        (&json!(null), &json!("bill"))
    );
    assert_eq!(
        (&after["matching_algorithm"], &after["is_insensitive"]),
        (&json!(3), &json!(false))
    );
    bert.send("PUT", &object, json!({ "match": "x" }))
        .await
        .wrong(&["name"]);

    // Somebody can lose a new object at once.
    let lost = anna
        .create(TYPES, json!({ "name": "Gift", "owner": bert.id }))
        .await;
    assert_eq!(
        (&lost["owner"], &lost["user_can_change"]),
        (&json!(bert.id), &json!(false))
    );
    anna.get(&path(&lost)).await.refused(404);
}

#[tokio::test]
async fn permissions_change_with_the_next_request() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &[]).await;
    let json = json!({ "name": "team", "permissions": ["view_documenttype", "add_token"] });
    let group = admin.create("/api/groups/", json).await;
    let anna_path = format!("/api/users/{}/", anna.id);
    anna.get(TYPES).await.refused(403);
    let join = json!({ "groups": [group["id"]] });
    let user = admin.send("PATCH", &anna_path, join).await;
    let inherited = json!(["authtoken.add_token", "documents.view_documenttype"]);
    assert_eq!(user.ok()["inherited_permissions"], inherited);
    anna.get(TYPES).await.ok();

    // A grant for the group ends with the membership too.
    let shared = json!({
        "name": "Invoice",
        "set_permissions": { "view": { "groups": [group["id"]] } },
    });
    let object = path(&admin.create(TYPES, shared).await);
    anna.get(&object).await.ok();
    admin
        .send("PATCH", &anna_path, json!({ "groups": [] }))
        .await
        .ok();
    anna.get(TYPES).await.refused(403);
    let direct = json!({ "user_permissions": ["view_documenttype"] });
    admin.send("PATCH", &anna_path, direct).await.ok();
    assert_eq!(anna.get(TYPES).await.ok()["count"], 0);
    anna.get(&object).await.refused(404);

    // A code without a meaning for Depaper stays.
    let group_path = format!("/api/groups/{}/", group["id"]);
    let renamed = json!({ "name": "crew", "permissions": group["permissions"] });
    admin.send("PUT", &group_path, renamed).await.ok();
    let again = admin.get(&group_path).await;
    assert_eq!(again.ok()["permissions"], group["permissions"]);
    let unknown = json!({ "permissions": ["view_documenttype", "fly_document"] });
    admin
        .send("PATCH", &group_path, unknown)
        .await
        .wrong(&["permissions"]);
}

#[tokio::test]
async fn a_user_with_objects_cannot_be_deleted() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &ALL).await;
    let bert = server.user("bert", &ALL).await;
    let object = path(&anna.create(TYPES, json!({ "name": "Invoice" })).await);
    let user = format!("/api/users/{}/", anna.id);
    let answer = admin.delete(&user).await;
    answer.wrong(&["error"]);
    let is_named = answer.text.contains("document type (1)");
    assert!(is_named, "{}", answer.text);
    assert_eq!(anna.get(&object).await.ok()["owner"], anna.id);
    bert.get(&object).await.refused(404);

    let to_bert = json!({ "owner": bert.id });
    admin.send("PATCH", &object, to_bert).await.ok();
    let answer = admin.delete(&user).await;
    assert_eq!(
        (answer.status, answer.text.as_str()),
        (StatusCode::NO_CONTENT, "")
    );
    assert_eq!(bert.get(&object).await.ok()["owner"], bert.id);
    anna.get(TYPES).await.refused(401);
}
