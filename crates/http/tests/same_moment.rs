//! Changes that several clients send at the same moment. Each of them gets an
//! answer that is not an error of the server, and none breaks a rule.

mod common;

use std::io::Write;
use std::net::TcpStream;
use std::time::{Duration, Instant};

use common::{NewDocument, Server, TestDatabase, User};
use depaper_database::sea_query::{Alias, Expr, Order, Query};
use depaper_database::{Database, System};
use futures_util::future::join_all;
use serde_json::{Value, json};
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
    let server = Server::new(test).await;
    let admin = server.superuser("admin").await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let names = ["a", "b", "c"];
    // Everybody can read the table then, but a change waits in the middle.
    let lock = "LOCK TABLE depaper_correspondents IN SHARE MODE; SELECT pg_sleep(8)";
    let (stop, stopped) = oneshot::channel();
    let clients = async {
        let wait_for = async |count: usize, what: &str| {
            let rows = Expr::cust(format!("(SELECT COUNT(*) FROM {what})"));
            let rows = Query::select().expr(rows).take();
            let mut connection = server.test.database.connection().await.unwrap();
            let start = Instant::now();
            while connection.fetch_one::<(i64,)>(&rows).await.unwrap() != (count as i64,) {
                assert!(start.elapsed() < Duration::from_secs(5), "{what}");
                sleep(Duration::from_millis(20)).await;
            }
        };
        let of_table = "relation = 'depaper_correspondents'::regclass AND mode = 'ShareLock'";
        wait_for(1, &format!("pg_locks WHERE {of_table} AND granted")).await;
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
        wait_for(names.len(), &format!("pg_stat_activity WHERE {these}")).await;
        drop(clients);
        sleep(Duration::from_millis(500)).await;
        stop.send(()).unwrap();
    };
    tokio::join!(
        server.test.sql(lock),
        server.listen(listener, stopped),
        clients
    );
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
