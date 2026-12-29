//! What clients get while the database has too much to do.

mod common;

use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use common::browser::{Browser, CODE, LOGIN};
use common::{Answer, App, Call, NewDocument, Server, TestDatabase, file, random_password};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use depaper_database::{Connection, System};
use futures_util::future::join_all;
use serde_json::json;
use tokio::time::{sleep, timeout};

/// Takes connections away until only so many are free.
async fn leave(server: &Server, free: u32) -> Vec<Connection> {
    let database = &server.test.database;
    let mut in_use = Vec::new();
    for _ in free..database.most_connections() {
        in_use.push(database.connection().await.unwrap());
    }
    in_use
}

fn assert_busy(answer: &Answer) {
    assert_eq!(
        answer.status,
        StatusCode::SERVICE_UNAVAILABLE,
        "{}",
        answer.text
    );
    assert_eq!(answer.header("retry-after"), "5");
}

on_every_system! {
    async fn a_request_without_a_free_connection_changes_nothing(test: TestDatabase) {
        let server = Server::new(test).await;
        let admin = server.superuser("admin").await;
        let tag = server.test.tag("old", None).await;
        let of_tag = format!("/api/tags/{tag}/");
        let credentials = json!({ "username": "admin", "password": admin.password });
        let content = [file("letter.txt", b"A letter")];

        let in_use = leave(&server, 0).await;
        let start = Instant::now();
        let requests: [Call<'_>; 7] = [
            admin.request("GET", "/api/documents/"),
            admin.request("POST", "/api/tags/").json(&json!({ "name": "new" })),
            admin.request("PATCH", &of_tag).json(&json!({ "name": "changed" })),
            admin.request("DELETE", &of_tag),
            admin.request("POST", "/api/documents/post_document/").parts(&content),
            server.post("/api/token/", &credentials),
            admin.request("GET", "/api/tags/").header("accept-language", "de"),
        ];
        let answers = join_all(requests.map(Call::send)).await;
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", start.elapsed());
        for answer in &answers {
            assert_busy(answer);
        }
        let detail = |answer: &Answer| answer.json["detail"].as_str().unwrap().to_owned();
        assert!(detail(&answers[0]).starts_with("The server has too much to do"));
        assert!(detail(&answers[6]).starts_with("Der Server hat im Moment zu viel zu tun"));
        let page = server.get(LOGIN).send().await;
        assert_busy(&page);
        assert!(page.text.contains("The server has too much to do"), "{}", page.text);

        drop(in_use);
        assert_eq!(admin.get("/api/tags/").await.names(), ["old"]);
        assert_eq!(server.waiting_files(), Vec::<Vec<u8>>::new());
        assert_eq!(admin.get("/api/tasks/").await.json["count"], 0);
        let token = server.post("/api/token/", &credentials).send().await;
        assert_eq!(token.ok()["token"], admin.token);
    }

    async fn a_password_does_not_wait_behind_other_requests(test: TestDatabase) {
        const LISTS: usize = 40;
        let server = Server::new(test).await;
        let admin = server.superuser("admin").await;
        let credentials = json!({ "username": "admin", "password": admin.password });
        let with_app = server.user("anna", &[]).await;
        App::turn_on(&server.test, with_app.id).await;
        let browser = Browser::new(&server);
        let form = browser.first_step(LOGIN, "anna", &with_app.password).await;
        let token = form.field("csrfmiddlewaretoken");
        let code = [("csrfmiddlewaretoken", &*token), ("code", "31415926")];
        let visitor = Browser::new(&server);
        let token = visitor.get(LOGIN).await.field("csrfmiddlewaretoken");
        let wrong = random_password();
        let sign_in =
            [("csrfmiddlewaretoken", &*token), ("login", "admin"), ("password", &*wrong)];
        let mut in_use = leave(&server, 0).await;
        let done = Mutex::new(Vec::new());
        let note = async |name, wait, call: Call<'_>| {
            sleep(Duration::from_millis(wait)).await;
            call.send().await.ok();
            done.lock().unwrap().push(name);
        };
        let lists = (0..LISTS).map(|_| note("list", 0, admin.request("GET", "/api/tags/")));
        let requests = async {
            tokio::join!(
                join_all(lists),
                note("health", 100, server.get("/healthz")),
                // Strangers can ask for the page as often as they like.
                note("page", 100, server.get(LOGIN)),
                note("password", 200, server.post("/api/token/", &credentials)),
                note("code", 200, browser.request("POST", CODE).form(&code)),
                note("sign-in", 200, visitor.request("POST", LOGIN).form(&sign_in)),
            )
        };
        // The check of a password takes its time, so the turns come slowly.
        let turns = async {
            sleep(Duration::from_millis(500)).await;
            loop {
                in_use.pop();
                in_use.push(server.test.database.connection().await.unwrap());
                sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::select! {
            _ = requests => {}
            () = turns => {}
        }
        let done = done.lock().unwrap();
        let place = |name| done.iter().position(|other| *other == name).unwrap();
        assert_eq!(place("health"), 0, "{done:?}");
        assert!(place("password") < LISTS, "{done:?}");
        assert!(place("code") < LISTS, "{done:?}");
        assert!(place("sign-in") < LISTS, "{done:?}");
        assert!(place("page") > LISTS / 2, "{done:?}");
    }

    /// The connection that the request waited for goes to somebody else.
    async fn a_client_that_leaves_takes_no_connection(test: TestDatabase) {
        let server = Server::new(test).await;
        let admin = server.superuser("admin").await;
        let mut in_use = leave(&server, 0).await;
        let limit = Duration::from_millis(200);
        let gone = (0..50).map(|_| timeout(limit, admin.get("/api/documents/")));
        assert!(join_all(gone).await.iter().all(Result::is_err));
        in_use.pop();
        let start = Instant::now();
        admin.get("/api/documents/").await.ok();
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
    }
}

/// Another server holds the document, user and preferences. Only the three
/// requests should give up. An import can wait for the other server to finish.
async fn request_locks(system: System) {
    let server = Server::new(TestDatabase::create(system).await).await;
    let admin = server.superuser("admin").await;
    let reader = server.user("reader", &[]).await;
    let db = &server.test.database;
    let document = NewDocument::titled("Old title").insert(db).await;
    let document_path = format!("/api/documents/{document}/");
    let user_path = format!("/api/users/{}/", reader.id);
    let settings = "/api/ui_settings/";
    let value = |owner: i64| json!({"settings":{"permissions":{"default_owner":owner}}});
    admin.send("POST", settings, value(admin.id)).await.ok();
    let lock = |table: &str, id: i64, kind: LockType| {
        Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(table))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .lock(kind)
            .take()
    };
    let mut held = db.begin().await.unwrap();
    let preferences = Query::select()
        .column(Alias::new("user_id"))
        .from(Alias::new("depaper_user_preferences"))
        .and_where(Expr::col(Alias::new("user_id")).eq(admin.id))
        .lock(LockType::Update)
        .take();
    held.fetch_one::<(i64,)>(&preferences).await.unwrap();
    let row = lock("depaper_documents", document, LockType::Update);
    held.fetch_one::<(i64,)>(&row).await.unwrap();
    // An import references its owner. Waiting for an exclusive lock behind
    // that shared lock can delay the next shared lock for a sign-in.
    held.fetch_one::<(i64,)>(&lock("depaper_users", reader.id, LockType::Share))
        .await
        .unwrap();
    let mut background = db.begin().await.unwrap();
    let mut import = Box::pin(background.fetch_one::<(i64,)>(&row));
    let rename = || admin.send("PATCH", &document_path, json!({"title":"After"}));
    let update = || admin.send("PATCH", &user_path, json!({"first_name":"New"}));
    let login = async {
        sleep(Duration::from_millis(300)).await;
        let credentials = json!({ "username": reader.name, "password": reader.password });
        server.post("/api/token/", &credentials).send().await
    };
    let start = Instant::now();
    // Saving preferences uses a writer without an explicit transaction.
    let save = || admin.send("POST", settings, value(reader.id));
    let requests = async { tokio::join!(rename(), update(), save(), login) };
    let (one, two, three, sign_in) = tokio::select! {
        reply = timeout(Duration::from_secs(10), requests) => reply.expect("a request still waits for the other server"),
        result = &mut import => panic!("a background job stopped waiting: {result:?}"),
    };
    assert_eq!(sign_in.ok()["token"], reader.token);
    for answer in [&one, &two, &three] {
        assert_busy(answer);
        assert!(answer.json["detail"].is_string(), "{}", answer.text);
    }
    assert!(start.elapsed() >= Duration::from_secs(4));
    assert_eq!(admin.get(&document_path).await.ok()["title"], "Old title");
    assert_eq!(admin.get(&user_path).await.ok()["first_name"], "");
    let owner = |answer: Answer| answer.ok()["settings"]["permissions"]["default_owner"].clone();
    assert_eq!(owner(admin.get(settings).await), admin.id);
    held.commit().await.unwrap();
    assert_eq!(import.await.unwrap(), (document,));
    drop(background);
    assert_eq!(rename().await.ok()["title"], "After");
    assert_eq!(update().await.ok()["first_name"], "New");
    save().await.ok();
    assert_eq!(owner(admin.get(settings).await), reader.id);
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn request_locks_on_postgres() {
    request_locks(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn request_locks_on_mariadb() {
    request_locks(System::MariaDb).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn unrelated_locks_do_not_prevent_a_demotion_on_mariadb() {
    let server = Server::new(TestDatabase::create(System::MariaDb).await).await;
    let ordinary = server.user("reader", &[]).await;
    let admin = server.superuser("admin").await;
    let other = server.superuser("other").await;
    let path = format!("/api/users/{}/", other.id);
    let mut held = server.test.database.begin().await.unwrap();
    let reader = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_users"))
        .and_where(Expr::col(Alias::new("id")).eq(ordinary.id))
        .lock(LockType::Update)
        .take();
    held.fetch_one::<(i64,)>(&reader).await.unwrap();
    let change = admin.send("PATCH", &path, json!({"is_superuser": false}));
    let answer = timeout(Duration::from_secs(4), change).await.unwrap();
    assert_eq!(answer.ok()["is_superuser"], false);
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn unrelated_locks_do_not_prevent_removing_a_default_owner_on_mariadb() {
    let server = Server::new(TestDatabase::create(System::MariaDb).await).await;
    let admin = server.superuser("admin").await;
    let other = server.superuser("other").await;
    let gone = server.user("gone", &[]).await;
    let settings = "/api/ui_settings/";
    for (user, owner) in [(&admin, gone.id), (&other, admin.id)] {
        let value = json!({"settings":{"permissions":{"default_owner":owner}}});
        user.send("POST", settings, value).await.ok();
    }
    let mut held = server.test.database.begin().await.unwrap();
    let locked = Query::select()
        .column(Alias::new("user_id"))
        .from(Alias::new("depaper_user_preferences"))
        .and_where(Expr::col(Alias::new("user_id")).eq(other.id))
        .lock(LockType::Update)
        .take();
    held.fetch_one::<(i64,)>(&locked).await.unwrap();
    let path = format!("/api/users/{}/", gone.id);
    let answer = timeout(Duration::from_secs(4), admin.delete(&path))
        .await
        .unwrap();
    assert_eq!(answer.status, 204, "{}", answer.text);
    let after = admin.get(settings).await;
    assert!(
        after.ok()["settings"]["permissions"]
            .get("default_owner")
            .is_none()
    );
    let unchanged = other.get(settings).await;
    assert_eq!(
        unchanged.ok()["settings"]["permissions"]["default_owner"],
        admin.id
    );
}

/// The database ends one of two transactions that wait for each other, and that
/// can happen several times in a row.
async fn a_change_waits_until_a_deadlock_is_over(system: System, trigger: &str) {
    let server = Server::new(TestDatabase::create(system).await).await;
    let admin = server.superuser("admin").await;
    server.test.sql(trigger).await;
    let start = Instant::now();
    admin.create("/api/tags/", json!({ "name": "new" })).await;
    assert!(start.elapsed() > Duration::from_secs(1));
    assert_eq!(admin.get("/api/tags/").await.names(), ["new"]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_change_waits_until_a_deadlock_is_over_on_postgres() {
    let trigger =
        "CREATE TABLE deadlock AS SELECT clock_timestamp() + interval '1.5 seconds' AS over_at;
        GRANT SELECT ON deadlock TO PUBLIC;
        CREATE FUNCTION deadlock() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
            IF clock_timestamp() < (SELECT over_at FROM deadlock) THEN
                RAISE EXCEPTION 'a deadlock' USING ERRCODE = '40P01';
            END IF;
            RETURN NEW;
        END $$;
        CREATE TRIGGER deadlock BEFORE INSERT ON depaper_tags
            FOR EACH ROW EXECUTE FUNCTION deadlock();";
    a_change_waits_until_a_deadlock_is_over(System::Postgres, trigger).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_change_waits_until_a_deadlock_is_over_on_mariadb() {
    let trigger =
        "CREATE TABLE deadlock AS SELECT now(6) + INTERVAL 1500000 MICROSECOND AS over_at;
        CREATE TRIGGER deadlock BEFORE INSERT ON depaper_tags FOR EACH ROW
            IF sysdate(6) < (SELECT over_at FROM deadlock) THEN
                SIGNAL SQLSTATE '40001' SET MESSAGE_TEXT = 'a deadlock', MYSQL_ERRNO = 1213;
            END IF;";
    a_change_waits_until_a_deadlock_is_over(System::MariaDb, trigger).await;
}
