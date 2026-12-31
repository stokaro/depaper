//! The first answer for a client: the checks of #29.

mod common;

use common::browser::Browser;
use common::{Server, TestDatabase, User};
use depaper_core::UserInput;
use depaper_database::System;
use serde_json::{Value, json};

const PATH: &str = "/api/ui_settings/";
const BOTH: [&str; 2] = ["view_uisettings", "add_uisettings"];

async fn server_with(variables: &[(&str, &str)]) -> Server {
    let database = TestDatabase::create(System::Sqlite).await;
    Server::with(database, variables).await
}

async fn save(user: &User<'_>, settings: Value) {
    let answer = user
        .send("POST", PATH, json!({ "settings": settings }))
        .await;
    assert_eq!(answer.ok(), &json!({ "success": true }));
}

async fn settings(user: &User<'_>) -> Value {
    user.get(PATH).await.ok()["settings"].clone()
}

on_every_system! {
    async fn first_visit_only_fills_a_missing_version(database: TestDatabase) {
        let server = Server::with(database, &[]).await;
        let user = server.user("anna", &BOTH).await;
        let viewer = server.user("bert", &["view_uisettings"]).await;
        let path = "/api/ui_settings/first_visit/";
        viewer.send("POST", path, json!({})).await.refused(403);
        let mark = || user.send("POST", path, json!({}));
        mark().await.ok();
        let version = env!("CARGO_PKG_VERSION");
        let first = settings(&user).await;
        assert_eq!(first["whats_new"]["last_seen_version"], version);
        assert!(settings(&viewer).await["whats_new"].is_null());

        // Another client saves after the page reads the settings, before its first visit arrives.
        let mut newer = json!({"seen": "other", "whats_new": {"extra": 7}});
        save(&user, newer.clone()).await;
        mark().await.ok();
        let after = settings(&user).await;
        assert_eq!(after["seen"], "other");
        assert_eq!(after["whats_new"]["extra"], 7);
        assert_eq!(after["whats_new"]["last_seen_version"], version);
        newer["whats_new"]["last_seen_version"] = "3.6.3".into();
        save(&user, newer.clone()).await;
        mark().await.ok();
        assert_eq!(settings(&user).await["whats_new"], newer["whats_new"]);

        let more = json!({"seen": "in parallel", "custom": [1, 2]});
        save(&user, json!({})).await;
        let (visit, ()) = tokio::join!(mark(), save(&user, more.clone()));
        visit.ok();
        let after = settings(&user).await;
        assert_eq!(after["seen"], more["seen"]);
        assert_eq!(after["custom"], more["custom"]);
    }
}

#[tokio::test]
async fn preferences_come_back_unchanged() {
    let server = server_with(&[]).await;
    let [anna, bert] = [
        server.user("anna", &BOTH).await,
        server.user("bert", &BOTH).await,
    ];
    let preferences = json!({
        "a": { "b": [1] },
        "": null,
        "language": "de-de",
        "large": 9_007_199_254_740_993_i64,
        "exact": 0.1,
    });
    save(&anna, preferences.clone()).await;
    save(&bert, json!({ "d": "ü\u{0}" })).await;
    let answer = settings(&anna).await;
    for (key, value) in preferences.as_object().unwrap() {
        assert_eq!(&answer[key], value);
    }
    assert_eq!(answer["version"], "3.6.3");
    assert_eq!(answer["d"], Value::Null);
    assert_eq!(settings(&bert).await["d"], "ü\u{0}");

    save(&anna, json!({ "c": 1 })).await;
    let answer = settings(&anna).await;
    assert_eq!(answer["c"], 1);
    assert!(answer.get("a").is_none());
}

#[tokio::test]
async fn the_values_of_the_server_win() {
    let server = server_with(&[
        ("PAPERLESS_APP_TITLE", "Archive"),
        ("PAPERLESS_APP_LOGO", "/logo/a.png"),
        ("PAPERLESS_EMPTY_TRASH_DELAY", "7"),
        ("PAPERLESS_TIME_ZONE", "Asia/Kolkata"),
        ("PAPERLESS_AUDIT_LOG_ENABLED", "false"),
        ("PAPERLESS_ENABLE_UPDATE_CHECK", "true"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/paperless"),
    ])
    .await;
    let user = server.user("anna", &BOTH).await;
    save(
        &user,
        json!({
            "version": "1",
            "depaper_version": "2",
            "workflow_parts": { "triggers": [5], "actions": [4] },
            "zone_ocr": false,
            "trash_delay": 1,
            "trash_cleanup_enabled": false,
            "time_zone": "Europe/Berlin",
            "app_title": "x",
            "update_checking": { "enabled": true, "backend_setting": "x" },
        }),
    )
    .await;
    let expected = json!({
        "version": "3.6.3",
        "depaper_version": env!("CARGO_PKG_VERSION"),
        "app_title": "Archive",
        // A client puts the address of the server in front, with the base path.
        "app_logo": "/logo/a.png",
        "trash_delay": 7,
        "trash_cleanup_enabled": true,
        "time_zone": "Asia/Kolkata",
        "auditlog_enabled": false,
        "update_checking": { "enabled": true, "backend_setting": true },
        "email_enabled": false,
        "public_address": null,
        "workflow_parts": { "triggers": [1, 2, 3, 4, 5], "actions": [1, 2, 3, 4, 6, 7, 8], "skip_at_start": true, "approved_suggestions": [] },
        "zone_ocr": true,
        "remote_ocr": { "configured": false, "mode": "always" },
        "ai_enabled": false,
    });
    assert_eq!(settings(&user).await, expected);
    // A strange value does not lock the user out.
    save(&user, json!({ "update_checking": [1] })).await;
    let update = &settings(&user).await["update_checking"];
    assert_eq!(update, &json!({ "backend_setting": true }));
}

/// The interface shows the days that a search means by `today` or `this month`.
#[tokio::test]
async fn the_time_zone_has_a_name_without_the_variable_too() {
    let server = server_with(&[]).await;
    let user = server.user("anna", &BOTH).await;
    assert_eq!(settings(&user).await["time_zone"], "UTC");
}

/// The page of the trash says how many days are left only if something happens
/// after them.
#[tokio::test]
async fn the_cleanup_of_the_trash_is_on_with_a_schedule() {
    for (schedule, expected) in [("disable", false), ("0 3 * * 0", true)] {
        let server = server_with(&[("PAPERLESS_EMPTY_TRASH_TASK_CRON", schedule)]).await;
        let user = server.user("anna", &BOTH).await;
        let answer = settings(&user).await;
        assert_eq!(answer["trash_cleanup_enabled"], expected, "{schedule}");
        assert_eq!(answer["trash_delay"], 30);
    }
}

/// The interface offers to send documents by mail only then.
#[tokio::test]
async fn mail_is_on_with_a_host_or_a_user() {
    for (variables, expected) in [
        (&[][..], false),
        (&[("PAPERLESS_EMAIL_HOST", "localhost")], false),
        (&[("PAPERLESS_EMAIL_HOST", "mail.example.org")], true),
        (&[("PAPERLESS_EMAIL_HOST_USER", "archive")], true),
    ] {
        let server = server_with(variables).await;
        let user = server.user("anna", &BOTH).await;
        let answer = settings(&user).await;
        assert_eq!(answer["email_enabled"], expected, "{variables:?}");
    }
}

#[tokio::test]
async fn a_wrong_content_changes_nothing() {
    let server = server_with(&[]).await;
    let user = server.user("anna", &BOTH).await;
    let before = settings(&user).await;
    assert_eq!(before["app_title"], Value::Null);
    assert_eq!(before["update_checking"]["backend_setting"], "default");
    save(&user, json!({ "a": 1 })).await;
    for content in [json!([]), json!(null), json!("x")] {
        assert_eq!(user.send("POST", PATH, content).await.status, 400);
    }
    for content in [
        json!({}),
        json!({ "settings": null }),
        json!({ "settings": [] }),
        json!({ "settings": "{}" }),
    ] {
        user.send("POST", PATH, content).await.wrong(&["settings"]);
    }
    assert_eq!(settings(&user).await["a"], 1);
}

#[tokio::test]
async fn reading_and_saving_need_different_permissions() {
    let server = server_with(&[]).await;
    let content = json!({ "settings": {} });
    let nobody = server.user("nobody", &[]).await;
    nobody.get(PATH).await.refused(403);
    nobody
        .send("POST", PATH, content.clone())
        .await
        .refused(403);
    let reader = server.user("reader", &BOTH[..1]).await;
    reader.get(PATH).await.ok();
    reader.send("POST", PATH, content).await.refused(403);
    server.get(PATH).send().await.refused(401);
}

#[tokio::test]
async fn the_answer_says_who_the_user_is() {
    let server = server_with(&[]).await;
    let root = server.superuser("root").await;
    let group = json!({ "name": "readers", "permissions": ["view_document", "view_tag"] });
    let group = root.create("/api/groups/", group).await["id"].clone();
    let user = server.user("anna", &["view_uisettings"]).await;
    let input = UserInput {
        groups: Some(vec![group.as_i64().unwrap()]),
        first_name: Some("Anna".into()),
        is_staff: Some(true),
        ..Default::default()
    };
    server
        .test
        .change::<depaper_core::User>(user.id, input)
        .await;
    let answer = user.get(PATH).await;
    assert_eq!(
        answer.ok()["user"],
        json!({
            "id": user.id,
            "username": "anna",
            "is_staff": true,
            "is_superuser": false,
            "groups": [group],
            "first_name": "Anna",
        })
    );
    let codes = json!(["view_document", "view_tag", "view_uisettings"]);
    let mut permissions = answer.ok()["permissions"].as_array().unwrap().clone();
    permissions.sort_by_key(ToString::to_string);
    assert_eq!(Value::from(permissions), codes);

    let all = root.get(PATH).await;
    let all = all.ok()["permissions"].as_array().unwrap();
    assert_eq!(all.len(), 178);
    for code in [
        "add_document",
        "view_system_monitoring",
        "delete_paperlesstask",
    ] {
        assert!(all.contains(&code.into()), "{code}");
    }
}

/// The interface saves with the session of the browser.
#[tokio::test]
async fn a_browser_can_save() {
    let server = server_with(&[]).await;
    let user = server.user("anna", &BOTH).await;
    let browser = Browser::new(&server);
    browser
        .sign_in("/accounts/login/", "anna", &user.password)
        .await;
    let content = json!({ "settings": { "a": 1 } });
    let call = browser.request("POST", PATH).json(&content);
    browser.send(call).await.refused(403);
    let token = browser.cookie("csrftoken").unwrap();
    let call = browser.request("POST", PATH).header("x-csrftoken", token);
    browser.send(call.json(&content)).await.ok();
    assert_eq!(browser.get(PATH).await.ok()["settings"]["a"], 1);
}
