//! Documents as attachments of a mail (#90).

mod common;
#[path = "../../core/tests/common/log.rs"]
mod log;
#[allow(
    dead_code,
    unused_imports,
    reason = "the links of the mails are tested elsewhere"
)]
#[path = "common/mailbox.rs"]
mod mailbox;

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{NewDocument, NewFile, Server, TestDatabase, User};
use depaper_database::System;
use log::Log;
use mail_parser::MessageParser;
use mailbox::{Behavior, Catcher, server_with_mail};
use serde_json::{Value, json};

const PATH: &str = "/api/documents/email/";
const TWO: &str = "ada@example.test, bert@example.test";

struct World {
    server: Server,
    catcher: Catcher,
}

/// What arrived: the subject, the text and the attachments.
type Arrived = (String, String, Vec<(String, Vec<u8>)>);

impl World {
    async fn new() -> Self {
        Self::with(Behavior::default()).await
    }

    async fn with(behavior: Behavior) -> Self {
        let catcher = Catcher::start(behavior).await;
        let server = server_with_mail(&catcher, &[]).await;
        Self { server, catcher }
    }

    /// Stores the files of a version, whose contents have its number.
    fn store(&self, id: i64) {
        for (folder, extension, name) in [
            ("originals", "txt", "original"),
            ("archive", "pdf", "archive"),
        ] {
            let folder = self
                .server
                .folder
                .path()
                .join("media/documents")
                .join(folder);
            fs::create_dir_all(&folder).unwrap();
            fs::write(
                folder.join(format!("{id:07}.{extension}")),
                format!("{name} {id}"),
            )
            .unwrap();
        }
    }

    async fn document(&self, title: &str, owner: Option<i64>) -> i64 {
        let mut document = NewDocument::titled(title);
        document.owner = owner;
        document.file = file();
        let id = document.insert(&self.server.test.database).await;
        self.store(id);
        id
    }

    fn mails(&self) -> Vec<Arrived> {
        let mails = self.catcher.heard().mails;
        let read = |mail: &Vec<u8>| {
            let mail = MessageParser::default().parse(mail).unwrap();
            let files = mail.attachments();
            let files = files.map(|file| {
                (
                    file.attachment_name().unwrap().to_owned(),
                    file.decoded().into_owned(),
                )
            });
            (
                mail.subject().unwrap().to_owned(),
                mail.body_text(0).unwrap().into_owned(),
                files.collect(),
            )
        };
        mails.iter().map(read).collect()
    }
}

fn file() -> NewFile {
    NewFile {
        mime_type: "text/plain".into(),
        has_archive_file: true,
        ..Default::default()
    }
}

fn mail(documents: &[i64]) -> Value {
    json!({ "documents": documents, "addresses": TWO, "subject": "The rent", "message": " Hello,\n\nAda " })
}

fn with(mut mail: Value, name: &str, value: Value) -> Value {
    mail[name] = value;
    mail
}

async fn history(user: &User<'_>, id: i64) -> Vec<Value> {
    let history = user.get(&format!("/api/documents/{id}/history/")).await;
    let entries = history.ok().as_array().unwrap().iter();
    entries.map(|entry| entry["changes"].clone()).collect()
}

#[tokio::test]
async fn one_mail_has_all_documents() {
    let world = World::new().await;
    let anna = world
        .server
        .user("anna", &["view_document", "view_logentry"])
        .await;
    // The same title and the same date.
    let ids = [
        world.document("Rent", Some(anna.id)).await,
        world.document("rent", Some(anna.id)).await,
        world.document("Rent", Some(anna.id)).await,
    ];
    let answer = anna.send("POST", PATH, mail(&ids)).await;
    assert_eq!(answer.ok(), &json!({ "message": "The mail is sent." }));
    let heard = world.catcher.heard();
    let mut recipients: Vec<_> = heard
        .commands
        .iter()
        .map(|(command, _)| command.as_str())
        .collect();
    recipients.retain(|command| command.starts_with("RCPT"));
    assert_eq!(recipients.len(), 2, "{recipients:?}");
    let [(subject, text, files)] = &world.mails()[..] else {
        panic!("one mail");
    };
    assert_eq!(subject, "The rent");
    assert_eq!(
        text.replace("\r\n", "\n").trim_end_matches('\n'),
        " Hello,\n\nAda "
    );
    let expected = [
        ("2024-03-31 Rent.pdf", ids[0]),
        ("2024-03-31 rent_01.pdf", ids[1]),
        ("2024-03-31 Rent_02.pdf", ids[2]),
    ];
    let expected =
        expected.map(|(name, id)| (name.to_owned(), format!("archive {id}").into_bytes()));
    assert_eq!(files[..], expected);
    for id in ids {
        assert_eq!(
            history(&anna, id).await,
            [json!({ "Email Sent": ["None", TWO] })]
        );
    }

    let originals = with(mail(&ids[..1]), "use_archive_version", json!(false));
    anna.send("POST", PATH, originals).await.ok();
    let (_, _, files) = &world.mails()[1];
    let original = format!("original {}", ids[0]).into_bytes();
    assert_eq!(files[..], [("2024-03-31 Rent.txt".to_owned(), original)]);
}

#[tokio::test]
async fn the_newest_version_goes_out() {
    let world = World::new().await;
    let anna = world
        .server
        .user("anna", &["view_document", "view_logentry"])
        .await;
    let id = world.document("Rent", Some(anna.id)).await;
    let version = file().insert_version(&world.server.test.database, id).await;
    world.store(version);
    // The old address has only one document, and takes a form too.
    let path = format!("/api/documents/{id}/email/");
    let letter = json!({ "addresses": "ada@example.test", "subject": "x", "message": "x" });
    anna.send("POST", &path, letter).await.ok();
    let form = [
        ("addresses", "ada@example.test"),
        ("subject", "x"),
        ("message", "x"),
    ];
    let form = anna.request("POST", &path).form(&form).send().await;
    form.ok();
    let mails = world.mails();
    assert_eq!(mails.len(), 2);
    for (_, _, files) in mails {
        assert_eq!(files[0].1, format!("archive {version}").into_bytes());
    }
    let sent = json!({ "Email Sent": ["None", "ada@example.test"] });
    assert_eq!(history(&anna, id).await, [sent.clone(), sent]);
}

#[tokio::test]
async fn a_subject_adds_no_header() {
    let world = World::new().await;
    let anna = world.server.user("anna", &["view_document"]).await;
    let id = world.document("Rent", Some(anna.id)).await;
    let subject = "A\r\nBcc: stranger@example.test";
    anna.send("POST", PATH, with(mail(&[id]), "subject", json!(subject)))
        .await
        .ok();
    let heard = world.catcher.heard();
    assert!(
        !heard
            .commands
            .iter()
            .any(|(command, _)| command.contains("stranger"))
    );
    assert!(
        world.mails()[0].0.starts_with("A "),
        "{:?}",
        world.mails()[0].0
    );
}

#[tokio::test]
async fn a_request_with_a_mistake_sends_nothing() {
    let world = World::new().await;
    let anna = world.server.user("anna", &["view_document"]).await;
    let bert = world.server.user("bert", &["view_document"]).await;
    let nobody = world.server.user("nobody", &[]).await;
    let own = world.document("Rent", Some(anna.id)).await;
    let hidden = world.document("Secret", Some(bert.id)).await;
    for (name, value) in [
        ("addresses", json!("")),
        ("addresses", json!("bad")),
        ("addresses", json!("ada@example.test,")),
        ("addresses", json!(["ada@example.test"; 51].join(","))),
        ("addresses", Value::Null),
        ("subject", json!("  ")),
        ("message", json!("")),
        ("documents", json!([])),
        ("documents", json!(vec![own; 101])),
        ("documents", json!([own, 4711])),
        ("documents", Value::Null),
    ] {
        let answer = anna
            .send("POST", PATH, with(mail(&[own]), name, value.clone()))
            .await;
        answer.wrong(&[name]);
    }
    anna.send("POST", PATH, mail(&[own, hidden]))
        .await
        .refused(403);
    anna.send(
        "POST",
        &format!("/api/documents/{hidden}/email/"),
        mail(&[]),
    )
    .await
    .refused(403);
    nobody.send("POST", PATH, mail(&[own])).await.refused(403);
    let trash = anna.send("POST", PATH, mail(&[own])).await;
    trash.ok();
    world
        .server
        .test
        .sql("UPDATE depaper_documents SET deleted_at = 1")
        .await;
    anna.send("POST", PATH, mail(&[own]))
        .await
        .wrong(&["documents"]);
    assert_eq!(world.mails().len(), 1);
}

#[tokio::test]
async fn a_failure_is_no_success() {
    let log = Log::start();
    let world = World::with(Behavior {
        refuses: Some(("RCPT", "550 nobody has this name")),
        ..Behavior::default()
    })
    .await;
    let anna = world
        .server
        .user("anna", &["view_document", "view_logentry"])
        .await;
    let id = world.document("Rent", Some(anna.id)).await;
    anna.send("POST", PATH, mail(&[id])).await.refused(500);
    assert_eq!(log.lines("nobody has this name").len(), 1);
    // The reason is there, and nothing of the mail itself.
    for text in ["The rent", "Hello"] {
        assert!(log.lines(text).is_empty(), "{:?}", log.lines(text));
    }
    assert!(history(&anna, id).await.is_empty());

    // The document is there, and its file is not.
    let world = World::new().await;
    let anna = world.server.user("anna", &["view_document"]).await;
    let id = world.document("Rent", Some(anna.id)).await;
    fs::remove_dir_all(world.server.folder.path().join("media/documents/archive")).unwrap();
    anna.send("POST", PATH, mail(&[id])).await.refused(500);
    assert!(world.mails().is_empty());

    // Without a mail server.
    let server = Server::new(TestDatabase::create(System::Sqlite).await);
    let server = server.await;
    let anna = server.user("anna", &["view_document"]).await;
    let mut document = NewDocument::titled("Rent");
    document.owner = Some(anna.id);
    let id = document.insert(&server.test.database).await;
    let folder = server.folder.path().join("media/documents/originals");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(format!("{id:07}.pdf")), "x").unwrap();
    anna.send("POST", PATH, mail(&[id])).await.refused(500);
}

/// The mail can be out already when the client goes away.
#[tokio::test]
async fn the_history_knows_a_mail_whose_sender_is_gone() {
    let go = Arc::new(tokio::sync::Notify::new());
    let world = World::with(Behavior {
        before_data: Some(go.clone()),
        ..Default::default()
    })
    .await;
    let anna = world
        .server
        .user("anna", &["view_document", "view_logentry"])
        .await;
    let id = world.document("Rent", Some(anna.id)).await;
    let is_under_way = async {
        while !world.catcher.heard().has("RCPT") {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    tokio::select! {
        () = is_under_way => {}
        _ = anna.send("POST", PATH, mail(&[id])) => panic!("the answer was too quick"),
    }
    // The client has gone away before the server accepts the mail.
    go.notify_one();
    let start = Instant::now();
    while history(&anna, id).await.is_empty() {
        assert!(start.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(world.mails().len(), 1);
}

/// With a stolen account, nobody sends masses of mails.
#[tokio::test]
async fn one_user_has_so_many_recipients_in_an_hour() {
    let log = Log::start();
    let world = World::new().await;
    let anna = world.server.user("anna", &["view_document"]).await;
    let bert = world.server.user("bert", &["view_document"]).await;
    let ids = [
        world.document("Rent", None).await,
        world.document("Tax", None).await,
    ];
    let many = with(
        mail(&ids),
        "addresses",
        json!(["ada@example.test"; 50].join(",")),
    );
    anna.send("POST", PATH, many).await.ok();
    let line = &log.lines("a user sends documents by mail")[..];
    let [line] = line else {
        panic!("{line:?}");
    };
    let user = anna.id;
    for text in [&*format!("user={user}"), "documents=2", "recipients=50"] {
        assert!(line.contains(text), "{line}");
    }
    assert!(log.lines("ada@example.test").is_empty());

    // What does not come to the mail server does not count.
    let without = with(mail(&ids), "documents", json!([4711]));
    anna.send("POST", PATH, without).await.wrong(&["documents"]);
    let to = |count: usize| {
        let addresses = vec!["ada@example.test"; count].join(",");
        with(mail(&ids[..1]), "addresses", json!(addresses))
    };
    for count in [50, 50, 49] {
        anna.send("POST", PATH, to(count)).await.ok();
    }
    // One place is left.
    let answer = anna.send("POST", PATH, to(2)).await;
    answer.refused(429);
    let wait: u64 = answer.header("retry-after").parse().unwrap();
    assert!((3000..=3600).contains(&wait), "{wait}");
    anna.send("POST", PATH, to(1)).await.ok();
    anna.send("POST", PATH, to(1)).await.refused(429);
    assert_eq!(world.mails().len(), 5);
    bert.send("POST", PATH, to(1)).await.ok();
}

#[tokio::test]
async fn a_mail_has_a_largest_size() {
    let world = World::new().await;
    let anna = world.server.user("anna", &["view_document"]).await;
    let id = world.document("Rent", Some(anna.id)).await;
    let path = format!("media/documents/archive/{id:07}.pdf");
    let file = fs::File::create(world.server.folder.path().join(path)).unwrap();
    file.set_len((100 << 20) + 1).unwrap();
    let answer = anna.send("POST", PATH, mail(&[id])).await;
    answer.wrong(&["documents"]);
    assert!(answer.text.contains("100 MiB"), "{}", answer.text);
    assert!(world.mails().is_empty());
}
