//! Folders, searches, the content of mails, and changes of mails.

#[path = "../../database/tests/common/password.rs"]
mod password;
#[allow(dead_code)]
#[path = "common/post_office.rs"]
mod post_office;

use std::time::Duration;

use depaper_mail::{
    Deleted, MailLogin, Mailbox, MailboxError, Mailboxes, PIECE, Password, Search, Security,
};
use password::random_password;
use post_office::{Fault, Letter, PostOffice};

async fn open(server: &PostOffice, password: &str) -> Mailbox {
    let login = MailLogin {
        server: "127.0.0.1".into(),
        port: server.port,
        security: Security::Off,
        user: "ada".into(),
        password: Password::new(password),
        is_token: false,
    };
    let mailboxes = Mailboxes::new(None, true).with_patience(Duration::from_secs(5));
    let mailbox = mailboxes.open(&login).await;
    mailbox.unwrap_or_else(|error| panic!("{error}"))
}

async fn start() -> (PostOffice, Mailbox) {
    let password = random_password();
    let server = PostOffice::start(&format!("ada {password}")).await;
    let mailbox = open(&server, &password).await;
    (server, mailbox)
}

fn mail(subject: &str, body: &str) -> Vec<u8> {
    let mail = format!(
        "From: Bank <bank@example.org>\r\nTo: ada@example.org\r\nSubject: {subject}\r\n\
         Date: Fri, 01 Mar 2024 09:00:00 +0000\r\nMessage-ID: <{subject}@example.org>\r\n\r\n{body}\r\n"
    );
    mail.into_bytes()
}

#[tokio::test]
async fn a_folder_is_found_by_its_whole_name() {
    let (server, mut mailbox) = start().await;
    server.create("Archive/M&AOQ-rz", 7);
    server.create("A \"b\" \\", 8);
    for (name, validity) in [
        ("INBOX", Some(1)),
        ("Archive/März", Some(7)),
        ("A \"b\" \\", Some(8)),
        ("Archive", None),
        ("a\r\nD9 LOGOUT", None),
    ] {
        let folder = mailbox.open_folder(name).await.unwrap();
        assert_eq!(
            folder.map(|folder| folder.validity),
            validity.map(Some),
            "{name}"
        );
        assert_eq!(mailbox.has_folder(name).await.unwrap(), validity.is_some());
    }
    let mut folders = mailbox.folders().await.unwrap();
    folders.sort();
    assert_eq!(folders, ["A \"b\" \\", "Archive/März", "INBOX"]);
    assert!(mailbox.is_open());
}

#[tokio::test]
async fn a_search_has_all_its_conditions() {
    let (server, mut mailbox) = start().await;
    for (subject, flags, day) in [
        ("Invoice \"5\"", &[][..], (2024, 3, 1)),
        ("Müll", &["\\Seen"], (2024, 3, 1)),
        ("Invoice 6", &["\\Flagged", "Done"], (2024, 2, 1)),
    ] {
        server.put_letter(
            "INBOX",
            Letter {
                content: mail(subject, "Hello März"),
                flags: flags.iter().map(ToString::to_string).collect(),
                day,
            },
        );
    }
    mailbox.open_folder("INBOX").await.unwrap().unwrap();
    let text = |text: &str| text.to_owned();
    let since = Some(jiff::civil::date(2024, 2, 9));
    for (search, expected) in [
        (Search::default(), &[1, 2, 3][..]),
        (
            Search {
                subject: text("invoice"),
                ..Default::default()
            },
            &[1, 3],
        ),
        (
            Search {
                subject: text("\"5\""),
                ..Default::default()
            },
            &[1],
        ),
        (
            Search {
                subject: text("müll"),
                body: text("märz"),
                ..Default::default()
            },
            &[2],
        ),
        (
            Search {
                from: text("bank"),
                to: text("ada"),
                since,
                ..Default::default()
            },
            &[1, 2],
        ),
        (
            Search {
                from: text("nobody"),
                ..Default::default()
            },
            &[],
        ),
        (
            Search {
                is_unread: true,
                ..Default::default()
            },
            &[1, 3],
        ),
        (
            Search {
                is_unflagged: true,
                ..Default::default()
            },
            &[1, 2],
        ),
        (
            Search {
                without_keyword: Some(text("Done")),
                ..Default::default()
            },
            &[1, 2],
        ),
    ] {
        assert_eq!(
            mailbox.search(&search, "UTF-8").await.unwrap(),
            expected,
            "{search:?}"
        );
    }
    // These cannot be sent, and the connection stays.
    let search = Search {
        body: text("日本"),
        ..Default::default()
    };
    for charset in ["ISO-8859-1", "unknown"] {
        let error = mailbox
            .search(&search, charset)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains(charset), "{error}");
    }
    let without_keyword = Some(text("a b) DELETED"));
    let search = Search {
        without_keyword,
        ..Default::default()
    };
    mailbox.search(&search, "UTF-8").await.unwrap_err();
    assert!(mailbox.is_open());
    // Nobody has read a mail.
    assert_eq!(server.letters("INBOX")[0].1, [""; 0]);
}

#[tokio::test]
async fn a_large_mail_comes_in_pieces() {
    let (server, mut mailbox) = start().await;
    let large = mail("Large", &"x\0ÿ".repeat(2_000_000));
    let uid = server.put("INBOX", &large);
    let small = server.put("INBOX", b"");
    mailbox.open_folder("INBOX").await.unwrap().unwrap();
    assert_eq!(mailbox.size(uid).await.unwrap(), Some(large.len() as u64));
    let mut content: Vec<u8> = Vec::new();
    loop {
        let piece = mailbox
            .piece(uid, content.len() as u64)
            .await
            .unwrap()
            .unwrap();
        content.extend(&piece);
        if (piece.len() as u64) < PIECE {
            break;
        }
    }
    assert!(content == large);
    assert_eq!(mailbox.piece(small, 0).await.unwrap(), Some(Vec::new()));
    assert_eq!(mailbox.piece(99, 0).await.unwrap(), None);
    assert_eq!(mailbox.size(99).await.unwrap(), None);
    let lines = mailbox.header_lines(&[uid, small, 99]).await.unwrap();
    assert_eq!(
        lines.iter().map(|lines| lines.uid).collect::<Vec<_>>(),
        [uid, small]
    );
    let text = String::from_utf8(lines[0].content.clone()).unwrap();
    assert!(
        text.contains("Subject: Large") && text.contains("Message-ID:"),
        "{text}"
    );
    assert!(!text.contains("From:"));
    assert_eq!(server.letters("INBOX")[0].1, [""; 0]);
}

#[tokio::test]
async fn a_broken_connection_is_known() {
    for (fault, is_open) in [
        (Fault::Close, false),
        (Fault::Silence, false),
        (Fault::Refusal, true),
    ] {
        let (server, mut mailbox) = start().await;
        mailbox.open_folder("INBOX").await.unwrap().unwrap();
        server.play(move |command| command.starts_with("UID SEARCH").then_some(fault));
        if fault == Fault::Silence {
            // The client waits fifty seconds for a search.
            tokio::time::pause();
        }
        let answer = mailbox.search(&Search::default(), "UTF-8").await;
        assert!(answer.is_err());
        if fault == Fault::Silence {
            tokio::time::resume();
        }
        assert_eq!(mailbox.is_open(), is_open, "{fault:?}");
    }
}

#[tokio::test]
async fn a_mail_goes_alone() {
    let (server, mut mailbox) = start().await;
    server.create("Done", 2);
    let put = |subject: &str| server.put("INBOX", &mail(subject, "x"));
    let numbers = |folder: &str| -> Vec<_> {
        let letters = server.letters(folder).into_iter();
        letters.map(|(uid, _)| uid).collect()
    };
    let (first, second, third) = (put("One"), put("Two"), put("Three"));
    mailbox.open_for_change("INBOX").await.unwrap().unwrap();
    // Somebody else has marked another one.
    mailbox.mark(third, &["\\Deleted"]).await.unwrap();
    assert_eq!(mailbox.delete(first).await.unwrap(), Deleted::Gone);
    assert_eq!(numbers("INBOX"), [second, third]);
    assert_eq!(mailbox.delete(first).await.unwrap(), Deleted::Gone);
    assert_eq!(
        mailbox.move_to(second, "Done").await.unwrap(),
        Deleted::Gone
    );
    assert_eq!(numbers("INBOX"), [third]);
    assert_eq!(numbers("Done").len(), 1);
}

/// Such a server removes all marked mails at once.
#[tokio::test]
async fn an_old_server_never_removes_the_mail_of_somebody_else() {
    let password = random_password();
    let server = PostOffice::start(&format!("ada {password}")).await;
    server.office().capabilities = "IMAP4rev1".into();
    server.create("Done", 2);
    let mut mailbox = open(&server, &password).await;
    let put = |subject: &str| server.put("INBOX", &mail(subject, "x"));
    let (first, second, third) = (put("One"), put("Two"), put("Three"));
    mailbox.open_for_change("INBOX").await.unwrap().unwrap();
    assert_eq!(mailbox.delete(first).await.unwrap(), Deleted::Gone);
    assert_eq!(server.letters("INBOX").len(), 2);
    mailbox.mark(third, &["\\Deleted"]).await.unwrap();
    assert_eq!(
        mailbox.move_to(second, "Done").await.unwrap(),
        Deleted::OnlyMarked
    );
    let deleted = || vec!["\\Deleted".to_owned()];
    assert_eq!(
        server.letters("INBOX"),
        [(second, deleted()), (third, deleted())]
    );
    assert_eq!(server.letters("Done").len(), 1);
}

#[tokio::test]
async fn a_mail_gets_flags_keywords_and_labels() {
    let (server, mut mailbox) = start().await;
    let uid = server.put("INBOX", &mail("One", "x"));
    mailbox.open_for_change("INBOX").await.unwrap().unwrap();
    mailbox
        .mark(uid, &["\\Flagged", "$MailFlagBit0"])
        .await
        .unwrap();
    mailbox.add_label(uid, "M\u{e4}rz \"24\"").await.unwrap();
    let flags = &server.letters("INBOX")[0].1;
    assert_eq!(
        flags,
        &["$MailFlagBit0", "\\Flagged", "label M&AOQ-rz \"24\""]
    );

    // A keyword cannot bring a command of its own.
    for wrong in ["two words", "a)", "\\Seen\r\nD9 LOGOUT", "", "f\u{fc}nf"] {
        assert!(mailbox.mark(uid, &[wrong]).await.is_err());
    }
    let refusal = mailbox.move_to(uid, "Nowhere").await.unwrap_err();
    let MailboxError::Refused { reason, .. } = refusal else {
        panic!("{refusal:?}");
    };
    assert!(reason.contains("no such folder"), "{reason}");
    assert_eq!(server.letters("INBOX")[0].1.len(), 3);
}
