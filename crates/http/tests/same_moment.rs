//! Changes that several clients send at the same moment. Each of them gets an
//! answer that is not an error of the server, and none breaks a rule.

mod common;

use std::io::Write;
use std::net::TcpStream;
use std::time::Duration;

use common::{NewDocument, Server, TestDatabase, User};
use depaper_database::sea_query::{Alias, Order, Query};
use depaper_database::{Database, System};
use futures_util::future::join_all;
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::time::sleep;

async fn document_with(server: &Server, tags: &[i64]) -> i64 {
    let tags = tags.into();
    let document = NewDocument {
        tags,
        ..Default::default()
    };
    document.insert(&server.test.database).await
}

async fn change_document(user: &User<'_>, document: i64, change: Value) -> Value {
    let path = format!("/api/documents/{document}/");
    user.send("PATCH", &path, change).await.ok().clone()
}

async fn move_tag(user: &User<'_>, tag: i64, parent: Option<i64>) {
    let path = format!("/api/tags/{tag}/");
    let moved = user.send("PATCH", &path, json!({ "parent": parent })).await;
    assert_eq!(moved.ok()["parent"], json!(parent));
}

on_every_system! {
    async fn only_one_change_can_use_the_same_old_label_name(test: TestDatabase) {
        let server = Server::new(test).await;
        let anna = server.superuser("anna").await;
        let bert = server.superuser("bert").await;
        for resource in ["tags", "correspondents", "document_types"] {
            let list = format!("/api/{resource}/");
            let label = anna.create(&list, json!({"name": "Car"})).await;
            let path = format!("{list}{}/", label["id"]);
            let rename = |name| json!({"name": name, "expected": {"name": "Car"}});
            let (one, two) = tokio::join!(
                anna.send("PATCH", &path, rename("Vehicle")),
                bert.send("PUT", &path, rename("Automobile")),
            );
            let (winner, other) = if one.status.as_u16() == 200 { (one, two) } else { (two, one) };
            other.refused(409);
            let name = &winner.ok()["name"];
            assert_eq!(anna.get(&path).await.ok()["name"], *name);
            anna.send("PATCH", &path, json!({"name": "Car", "expected": {"name": name}})).await.ok();
        }

        let tag = anna.create("/api/tags/", json!({"name": "Truck", "color": "#a6cee3"})).await;
        let path = format!("/api/tags/{}/", tag["id"]);
        let (name, color) = tokio::join!(
            anna.send("PATCH", &path, json!({"name": "Lorry", "expected": {"name": "Truck"}})),
            bert.send("PATCH", &path, json!({"color": "#4287f5", "expected": {"color": "#a6cee3"}})),
        );
        name.ok();
        color.ok();
        let given = common::grants(&[bert.id], &[]);
        bert.send("PATCH", &path, json!({"owner": bert.id, "set_permissions": given})).await.ok();
        anna.send("PATCH", &path, json!({"owner": null, "expected": {"owner": anna.id}}))
            .await.refused(409);
        anna.send("PATCH", &path, json!({
            "set_permissions": {"view": {"users": []}},
            "expected": {"set_permissions": {"view": {"users": []}}}
        })).await.refused(409);
        let tag = anna.get(&format!("{path}?full_perms=true")).await;
        let tag = tag.ok();
        assert_eq!(tag["name"], "Lorry");
        assert_eq!(tag["color"], "#4287f5");
        assert_eq!(tag["owner"], bert.id);
        assert_eq!(tag["permissions"], given);
    }

    async fn a_document_never_has_a_tag_without_the_one_above(test: TestDatabase) {
        let server = Server::new(test).await;
        let admin = server.superuser("admin").await;
        for round in 0..20 {
            let q = server.test.tag(&format!("Q {round}"), None).await;
            let x = server.test.tag(&format!("X {round}"), None).await;
            let document = document_with(&server, &[q, x]).await;
            tokio::join!(
                change_document(&admin, document, json!({ "tags": [x] })),
                move_tag(&admin, x, Some(q)),
            );
            let after = admin.get(&format!("/api/documents/{document}/")).await;
            let tags = &after.ok()["tags"];
            // If the tag moves first, the client removes Q and with it X.
            assert!(*tags == json!([q, x]) || *tags == json!([]), "round {round}: {tags}");
        }
    }

    async fn a_tag_moves_while_others_change_its_documents(test: TestDatabase) {
        let server = Server::new(test).await;
        let admin = server.superuser("admin").await;
        let p = server.test.tag("P", None).await;
        for round in 0..10 {
            let x = server.test.tag(&format!("X {round}"), None).await;
            let mut documents = Vec::new();
            for _ in 0..4 {
                documents.push(document_with(&server, &[x]).await);
            }
            let title = |edit: usize| json!({ "title": format!("title {round} {edit}") });
            let edits = documents.iter().map(async |document| {
                for edit in 0..5 {
                    let after = change_document(&admin, *document, title(edit)).await;
                    assert_eq!(after["title"], title(edit)["title"]);
                }
            });
            tokio::join!(join_all(edits), move_tag(&admin, x, Some(p)));
            for document in documents {
                let after = admin.get(&format!("/api/documents/{document}/")).await;
                assert_eq!(after.ok()["tags"], json!([p, x]));
                assert_eq!(after.json["title"], title(4)["title"]);
            }
        }
    }
}

/// The other systems need no test of their own, because the server does not
/// know which one it waits for.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_stop_waits_for_changes_whose_client_is_gone_on_postgres() {
    let test = TestDatabase::create(System::Postgres).await;
    let settings = test.settings.clone();
    let db = test.server();
    let options = sqlx::postgres::PgConnectOptions::new_without_pgpass()
        .host(&db.host)
        .port(db.port)
        .database(&db.name)
        .username(&db.user)
        .password(db.password.expose());
    let mut blocker = PgConnection::connect_with(&options).await.unwrap();
    let server = Server::new(test).await;
    let admin = server.superuser("admin").await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let names = ["a", "b", "c"];
    // Everybody can read the table then, but a change waits in the middle.
    let mut lock = blocker.begin().await.unwrap();
    sqlx::query("LOCK TABLE depaper_correspondents IN SHARE MODE")
        .execute(&mut *lock)
        .await
        .unwrap();
    let (stop, stopped) = oneshot::channel();
    let clients = async {
        let clients = names.map(|name| {
            let content = json!({ "name": name }).to_string();
            let mut stream = TcpStream::connect(address).unwrap();
            let head = format!(
                "POST /api/correspondents/ HTTP/1.1\r\nHost: {address}\r\n\
                 Authorization: Token {}\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\n\r\n",
                admin.token,
                content.len(),
            );
            stream.write_all((head + &content).as_bytes()).unwrap();
            stream
        });
        let these = "wait_event_type = 'Lock' AND datname = current_database()";
        let waiting = format!("pg_stat_activity WHERE {these}");
        server.wait_for(3, &waiting).await;
        drop(clients);
        sleep(Duration::from_millis(500)).await;
        stop.send(()).unwrap();
    };
    // The stop must wait for these writes. Release the table while the
    // requests still have time to finish within their lock timeout.
    let listening = server.listen(listener, stopped);
    tokio::pin!(listening);
    tokio::select! {
        () = &mut listening => panic!("the server stopped before the changes"),
        () = clients => {}
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(250), &mut listening)
            .await
            .is_err()
    );
    lock.commit().await.unwrap();
    listening.await;
    blocker.close().await.unwrap();
    let database = Database::connect(&settings).await.unwrap();
    let mut connection = database.connection().await.unwrap();
    let stored = Query::select()
        .column(Alias::new("name"))
        .from(Alias::new("depaper_correspondents"))
        .order_by(Alias::new("name"), Order::Asc)
        .take();
    let stored: Vec<(String,)> = connection.fetch_all(&stored).await.unwrap();
    assert_eq!(stored, names.map(|name| (name.to_owned(),)));
}
