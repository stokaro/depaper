//! Users and groups as a client sees them: the checks of #78.

mod common;

use common::{Answer, NewDocument, Server, TestDatabase, User, random_password};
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

/// Everything that somebody needs to manage accounts, and one right of the
/// archive.
const MANAGER: [&str; 9] = [
    "view_user",
    "add_user",
    "change_user",
    "delete_user",
    "view_group",
    "add_group",
    "change_group",
    "delete_group",
    "view_tag",
];

const GROUPS: &str = "/api/groups/";

#[tokio::test]
async fn a_new_user_has_the_rights_of_the_groups() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let group = json!({ "name": "readers", "permissions": ["view_tag", "view_logentry"] });
    let group = admin.create(GROUPS, group).await["id"].clone();
    let password = random_password();
    let with = |username: &str, password: &str| {
        json!({
            "username": username,
            "password": password,
            "groups": [group],
            "user_permissions": ["add_tag", "view_document"],
        })
    };
    for (wrong, field) in [
        (with("anna", &password[..7]), "password"),
        (with("anna b", &password), "username"),
    ] {
        admin.send("POST", USERS, wrong).await.wrong(&[field]);
    }
    let new = admin.create(USERS, with("anna", &password)).await;
    assert_eq!(new["groups"], json!([group]));
    // The order of the documents and the tags, not the one of the request.
    assert_eq!(new["user_permissions"], json!(["view_document", "add_tag"]));
    let inherited = json!(["auditlog.view_logentry", "documents.view_tag"]);
    assert_eq!(new["inherited_permissions"], inherited);
    let as_anna = |path| server.get(path).basic("anna", &password).send();
    as_anna("/api/tags/").await.ok();
    as_anna(USERS).await.refused(403);

    // The members stay without the group.
    let path = format!("{GROUPS}{group}/");
    assert_eq!(admin.delete(&path).await.status, 204);
    as_anna("/api/tags/").await.refused(403);
    let after = admin.get(&format!("{USERS}{}/", new["id"])).await;
    assert_eq!(after.ok()["groups"], json!([]));
}

#[tokio::test]
async fn a_user_with_objects_cannot_be_deleted() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &["view_tag"]).await;
    let bert = server.user("bert", &["view_tag"]).await;
    let tag = json!({ "name": "Private", "owner": anna.id });
    let tag = admin.create("/api/tags/", tag).await["id"].clone();
    let document = NewDocument {
        owner: Some(anna.id),
        ..Default::default()
    };
    let document = document.insert(&server.test.database).await;
    let to_trash = server
        .test
        .archive
        .move_to_trash(&server.test.system, document);
    to_trash.await.unwrap();

    let path = format!("{USERS}{}/", anna.id);
    let refused = admin.delete(&path).await;
    assert_eq!(refused.status, 400, "{}", refused.text);
    let reason = refused.json["error"].as_str().unwrap();
    assert!(reason.contains("tag (1)"), "{reason}");
    assert!(reason.contains("document (1)"), "{reason}");
    let tags = anna.get("/api/tags/").await;
    assert_eq!(tags.results()[0]["owner"], anna.id);

    let to_bert = json!({ "owner": bert.id });
    let path_of_tag = format!("/api/tags/{tag}/");
    admin.send("PATCH", &path_of_tag, to_bert).await.ok();
    // No path of the API changes a document in the trash.
    let to_bert = format!("UPDATE depaper_documents SET owner_id = {}", bert.id);
    server.test.sql(&to_bert).await;
    assert_eq!(admin.delete(&path).await.status, 204);
    anna.get("/api/tags/").await.refused(401);
}

#[tokio::test]
async fn a_deleted_user_is_nobodys_default_owner() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let gone = server.user("gone", &[]).await;
    let group = json!({ "name": "gone", "permissions": [] });
    let group = admin.create(GROUPS, group).await["id"].clone();
    let lists = |users: Value, groups: Value| {
        json!({
            "default_view_users": users,
            "default_edit_users": users,
            "default_view_groups": groups,
            "default_edit_groups": groups,
        })
    };
    let mut before = lists(json!([admin.id, gone.id]), json!([group]));
    before["default_owner"] = json!(gone.id);
    let before = json!({ "settings": { "permissions": before } });
    admin.send("POST", "/api/ui_settings/", before).await.ok();
    for path in [format!("{USERS}{}/", gone.id), format!("{GROUPS}{group}/")] {
        assert_eq!(admin.delete(&path).await.status, 204);
    }
    // Not null: that means "no owner", and everybody could see the next objects.
    let after = admin.get("/api/ui_settings/").await;
    let expected = lists(json!([admin.id]), json!([]));
    assert_eq!(after.ok()["settings"]["permissions"], expected);
}

/// The state of all accounts and groups.
async fn accounts(admin: &User<'_>) -> [Value; 2] {
    let list = async |path: &str| admin.get(path).await.ok()["results"].clone();
    [list(USERS).await, list(GROUPS).await]
}

/// Whoever manages accounts could try to get more rights in many ways.
#[tokio::test]
async fn no_way_leads_a_manager_to_more_rights() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let manager = server.user("manager", &MANAGER).await;
    let strong = server.user("strong", &["delete_document"]).await;
    let owner = server.user("owner", &[]).await;
    let member = server.user("member", &[]).await;
    let sleeper = server.user("sleeper", &["delete_document"]).await;
    let new_group = async |name: &str, permissions: &[&str]| {
        let group = json!({ "name": name, "permissions": permissions });
        admin.create(GROUPS, group).await["id"].as_i64().unwrap()
    };
    let powers = new_group("powers", &["delete_document"]).await;
    let friends = new_group("friends", &[]).await;
    let own = new_group("own", &["view_tag"]).await;
    let private = json!({ "name": "Private", "owner": owner.id });
    admin.create("/api/tags/", private).await;
    let shared = json!({
        "name": "Shared",
        "owner": owner.id,
        "set_permissions": {
            "view": { "users": [], "groups": [friends] },
            "change": { "users": [], "groups": [] },
        },
    });
    admin.create("/api/tags/", shared).await;
    let change = async |id: i64, json: Value| {
        admin
            .send("PATCH", &format!("{USERS}{id}/"), json)
            .await
            .ok();
    };
    change(member.id, json!({ "groups": [powers] })).await;
    change(manager.id, json!({ "groups": [own] })).await;
    change(sleeper.id, json!({ "is_active": false })).await;

    let of_user = |id: i64| format!("{USERS}{id}/");
    let of_group = |id: i64| format!("{GROUPS}{id}/");
    let password = json!({ "password": random_password() });
    let new_user = |field: &str, value: Value| json!({ "username": "x", field: value });
    let mut ways = vec![
        (
            "POST",
            USERS.to_owned(),
            new_user("is_superuser", json!(true)),
        ),
        ("POST", USERS.to_owned(), new_user("is_staff", json!(true))),
        (
            "POST",
            USERS.to_owned(),
            new_user("groups", json!([powers])),
        ),
        (
            "POST",
            USERS.to_owned(),
            new_user("groups", json!([own, friends])),
        ),
        (
            "POST",
            USERS.to_owned(),
            new_user("user_permissions", json!(["view_tag", "add_tag"])),
        ),
        (
            "POST",
            GROUPS.to_owned(),
            json!({ "name": "x", "permissions": ["delete_document"] }),
        ),
        (
            "PATCH",
            of_group(own),
            json!({ "permissions": ["view_tag", "delete_document"] }),
        ),
        (
            "PUT",
            of_group(friends),
            json!({ "name": "friends", "permissions": ["delete_document"] }),
        ),
        ("DELETE", of_user(admin.id), json!(null)),
        ("PATCH", of_user(sleeper.id), json!({ "is_active": true })),
    ];
    // The own account, and another one that is weaker.
    for id in [manager.id, server.user("weak", &[]).await.id] {
        for json in [
            json!({ "is_superuser": true }),
            json!({ "is_staff": true }),
            json!({ "user_permissions": ["delete_document"] }),
            json!({ "groups": [own, powers] }),
            json!({ "groups": [friends] }),
        ] {
            ways.push(("PATCH", of_user(id), json));
        }
    }
    // The accounts with a right that the manager lacks.
    for (id, name) in [
        (admin.id, "admin"),
        (strong.id, "strong"),
        (owner.id, "owner"),
        (member.id, "member"),
        (sleeper.id, "sleeper"),
    ] {
        ways.push(("PATCH", of_user(id), password.clone()));
        ways.push(("PATCH", of_user(id), json!({ "email": "m@example.org" })));
        ways.push(("PATCH", of_user(id), json!({ "username": "manager2" })));
        let mut whole = password.clone();
        whole["username"] = name.into();
        ways.push(("PUT", of_user(id), whole));
    }
    let before = accounts(&admin).await;
    for (method, path, json) in ways {
        let answer = manager.send(method, &path, json.clone()).await;
        assert_eq!(
            answer.status, 403,
            "{method} {path} {json}: {}",
            answer.text
        );
        answer.refused(403);
        assert_eq!(accounts(&admin).await, before, "{method} {path} {json}");
    }
    let rights = manager.get(&of_user(manager.id)).await;
    assert_eq!(rights.ok()["is_superuser"], false);
}

#[tokio::test]
async fn the_last_superuser_stays() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let other = server.superuser("other").await;
    let path = format!("{USERS}{}/", admin.id);
    let refused = async |user: &User<'_>| {
        for (method, json, field) in [
            ("PATCH", json!({ "is_superuser": false }), "is_superuser"),
            ("PATCH", json!({ "is_active": false }), "is_active"),
            (
                "PUT",
                json!({ "username": "admin", "is_active": false, "is_superuser": false }),
                "is_superuser",
            ),
            ("DELETE", json!(null), "error"),
        ] {
            user.send(method, &path, json).await.wrong(&[field]);
        }
    };
    let inactive = json!({ "is_active": false });
    let path_of_other = format!("{USERS}{}/", other.id);
    admin.send("PATCH", &path_of_other, inactive).await.ok();
    refused(&admin).await;
    // A form without its boxes is the usual accident.
    let form = [("username", "admin")];
    let answer: Answer = admin.request("PUT", &path).form(&form).send().await;
    answer.wrong(&["is_superuser"]);
    let after = admin.get(&path).await;
    assert_eq!(after.ok()["is_superuser"], true);

    let active = json!({ "is_active": true });
    admin.send("PATCH", &path_of_other, active).await.ok();
    assert_eq!(admin.delete(&path).await.status, 204);
    other.get(USERS).await.ok();
}
