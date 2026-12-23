//! Changes that several clients send at the same moment. Each of them gets an
//! answer that is not an error of the server, and none breaks a rule.

mod common;

use std::io::Write;
use std::net::TcpStream;
use std::time::Duration;

use common::{NewDocument, Server, TestDatabase, User};
use depaper_database::sea_query::{Alias, Query};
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

#[tokio::test]
async fn a_stop_waits_for_requests_whose_client_is_gone() {
    let test = TestDatabase::create(System::Sqlite).await;
    let settings = test.settings.clone();
    let server = Server::new(test).await;
    let admin = server.superuser("admin").await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let clients = async {
        // Nobody else can write now. There are more requests than connections to
        // the database, so some of them still need one after the signal.
        let lock = server.test.database.begin().await.unwrap();
        let clients = (0..30).map(|index| {
            let tag = json!({ "name": format!("tag {index}") }).to_string();
            let mut stream = TcpStream::connect(address).unwrap();
            let head = format!(
                "POST /api/tags/ HTTP/1.1\r\nHost: {address}\r\nAuthorization: Token {}\r\n\
                 Content-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                admin.token,
                tag.len(),
            );
            stream.write_all((head + &tag).as_bytes()).unwrap();
            stream
        });
        let clients: Vec<_> = clients.collect();
        sleep(Duration::from_secs(1)).await;
        drop(clients);
        sleep(Duration::from_millis(500)).await;
        stop.send(()).unwrap();
        sleep(Duration::from_millis(500)).await;
        drop(lock);
    };
    tokio::join!(server.listen(listener, stopped), clients);
    let database = Database::connect(&settings).await.unwrap();
    let mut connection = database.connection().await.unwrap();
    let names = Query::select()
        .column(Alias::new("name"))
        .from(Alias::new("depaper_tags"))
        .take();
    let names: Vec<(String,)> = connection.fetch_all(&names).await.unwrap();
    assert_eq!(names.len(), 30, "{names:?}");
}
