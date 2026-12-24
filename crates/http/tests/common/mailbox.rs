//! A server that can send mail, and what arrives.

use std::time::{Duration, Instant};

use mail_parser::MessageParser;
use tokio::time::sleep;

use super::{Server, TestDatabase};
use depaper_database::System;

#[allow(
    dead_code,
    unused_imports,
    reason = "not every test file needs everything"
)]
#[path = "../../../mail/tests/common/mod.rs"]
mod catcher;

pub use catcher::{Behavior, Server as Catcher};

/// The public address of the server, and its name.
pub const PUBLIC: &str = "https://docs.example.org";
pub const NAME: &str = "docs.example.org";

#[derive(Debug)]
pub struct Letter {
    pub to: String,
    pub from: String,
    pub subject: String,
    pub text: String,
}

impl Letter {
    /// The only link in the mail, without the start of the server.
    pub fn path(&self) -> &str {
        let mut links = self.text.split_whitespace();
        let link = links.find(|word| word.contains("://")).unwrap();
        assert!(!links.any(|word| word.contains("://")), "{}", self.text);
        let path = link.strip_prefix(PUBLIC);
        path.expect("a link that starts with the public address")
    }
}

/// A server with these settings that sends its mail to the catcher.
pub async fn server_with_mail(catcher: &Catcher, variables: &[(&str, &str)]) -> Server {
    server_on(
        TestDatabase::create(System::Sqlite).await,
        catcher,
        variables,
    )
    .await
}

pub async fn server_on(
    database: TestDatabase,
    catcher: &Catcher,
    variables: &[(&str, &str)],
) -> Server {
    let port = catcher.port.to_string();
    let mut all = vec![
        // `localhost` stands for a server without mail.
        ("PAPERLESS_EMAIL_HOST", "127.0.0.1"),
        ("PAPERLESS_EMAIL_PORT", &port),
        ("PAPERLESS_EMAIL_FROM", "archive@example.org"),
    ];
    all.extend(variables);
    Server::with(database, &all).await
}

/// Waits for so many mails, and returns all of them.
pub async fn letters(catcher: &Catcher, count: usize) -> Vec<Letter> {
    let start = Instant::now();
    while catcher.heard().mails.len() < count {
        assert!(start.elapsed() < Duration::from_secs(20), "no mail arrived");
        sleep(Duration::from_millis(10)).await;
    }
    // One that is too many arrives at the same time.
    sleep(Duration::from_millis(150)).await;
    let mails = catcher.heard().mails;
    assert_eq!(mails.len(), count);
    let letter = |mail: &Vec<u8>| {
        let mail = MessageParser::default().parse(mail).unwrap();
        Letter {
            to: mail
                .to()
                .unwrap()
                .mailboxes()
                .find_map(|one| one.address())
                .unwrap()
                .into(),
            from: mail
                .from()
                .unwrap()
                .mailboxes()
                .find_map(|one| one.address())
                .unwrap()
                .into(),
            subject: mail.subject().unwrap().into(),
            text: mail.body_text(0).unwrap().into_owned(),
        }
    };
    mails.iter().map(letter).collect()
}
