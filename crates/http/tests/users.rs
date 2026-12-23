//! Users and groups as a client sees them, as far as sign-in and permissions
//! need them. #78 has the rest.

mod common;

use common::{Server, TestDatabase, random_password};
use depaper_database::System;
use serde_json::{Value, json};

const USERS: &str = "/api/users/";
const HIDDEN: &str = "**********";

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

#[tokio::test]
async fn a_user_has_the_fields_of_the_contract() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let password = random_password();
    let new = admin
        .create(
            USERS,
            json!({
                "username": "anna",
                "password": password,
                "email": "anna@example.org",
                "date_joined": "2020-01-02",
                "user_permissions": ["view_tag", "view_document"],
            }),
        )
        .await;
    let expected = json!({
        "id": new["id"],
        "username": "anna",
        "email": "anna@example.org",
        "password": HIDDEN,
        "first_name": "",
        "last_name": "",
        "date_joined": "2020-01-02T00:00:00Z",
        "is_staff": false,
        "is_active": true,
        "is_superuser": false,
        "groups": [],
        "user_permissions": ["view_document", "view_tag"],
        "inherited_permissions": [],
        "is_mfa_enabled": false,
    });
    assert_eq!(new, expected);
    server
        .get(USERS)
        .basic("anna", &password)
        .send()
        .await
        .refused(403);
    let found = admin
        .get("/api/users/?username__icontains=ANN&ordering=-username")
        .await;
    assert_eq!(found.ok()["results"], json!([new]));
}

#[tokio::test]
async fn a_password_never_leaves_the_server() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &[]).await;
    let path = format!("{USERS}{}/", anna.id);
    let is_right = async |password: &str| {
        let answer = server.get(USERS).basic("anna", password).send().await;
        // 403 means that the sign-in worked.
        answer.status == 403
    };
    // A client can send back what it got.
    let mut user = admin.get(&path).await.ok().clone();
    user["first_name"] = "Anna".into();
    admin.send("PUT", &path, user).await.ok();
    assert!(is_right(&anna.password).await);
    for wrong in [json!(null), json!(""), json!(anna.password[..7])] {
        admin
            .send("PATCH", &path, json!({ "password": wrong }))
            .await
            .wrong(&["password"]);
    }
    let new = random_password();
    let answer = admin.send("PATCH", &path, json!({ "password": new })).await;
    assert_eq!(answer.ok()["password"], HIDDEN);
    assert!(!answer.text.contains(&new));
    assert!(is_right(&new).await && !is_right(&anna.password).await);
}

#[tokio::test]
async fn wrong_values_come_together() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let wrong = json!({
        "username": "a b",
        "email": "a@b",
        "first_name": "x".repeat(151),
        "date_joined": "x",
        "groups": null,
        "is_staff": "x",
    });
    let fields = ["date_joined", "email", "first_name", "groups", "is_staff"];
    admin.send("POST", USERS, wrong).await.wrong(&fields);
    for (wrong, field) in [
        (json!({}), "username"),
        (json!({ "username": "a b" }), "username"),
        (json!({ "username": "admin" }), "username"),
        (json!({ "username": "x".repeat(151) }), "username"),
        (json!({ "username": "x", "groups": [99] }), "groups"),
        (
            json!({ "username": "x", "user_permissions": ["fly"] }),
            "user_permissions",
        ),
        (
            json!({ "username": "x", "user_permissions": ["documents.view_tag"] }),
            "user_permissions",
        ),
    ] {
        admin.send("POST", USERS, wrong).await.wrong(&[field]);
    }
    admin
        .send("POST", "/api/groups/", json!({ "name": "x" }))
        .await
        .wrong(&["permissions"]);
}

#[tokio::test]
async fn a_manager_of_accounts_gets_no_more_rights() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let rights = ["view_user", "add_user", "change_user", "delete_user"];
    let manager = server.user("manager", &rights).await;
    let admin_path = format!("{USERS}{}/", admin.id);
    let own_path = format!("{USERS}{}/", manager.id);
    for (method, path, json) in [
        ("PATCH", &admin_path, json!({ "first_name": "x" })),
        ("PATCH", &admin_path, json!({})),
        ("DELETE", &admin_path, json!(null)),
        ("PATCH", &own_path, json!({ "is_superuser": true })),
        ("PATCH", &own_path, json!({ "is_staff": true })),
        (
            "PATCH",
            &own_path,
            json!({ "user_permissions": ["view_document"] }),
        ),
        (
            "POST",
            &USERS.to_owned(),
            json!({ "username": "x", "is_superuser": true }),
        ),
    ] {
        manager.send(method, path, json).await.refused(403);
    }
    let own = manager.get(&own_path).await;
    assert_eq!(own.ok()["is_superuser"], false);
    let superuser = admin.get(&admin_path).await;
    let inherited = superuser.ok()["inherited_permissions"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(inherited, 178);
    assert_eq!(superuser.json["user_permissions"], Value::Array(vec![]));
}
