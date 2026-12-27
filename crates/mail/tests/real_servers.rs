//! The client against real mail servers. Each of them understands the standard in
//! its own way. `docs/mail.md` says how to start some of them.

#[path = "../../database/tests/common/password.rs"]
mod password;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;

use depaper_mail::{
    Deleted, MailLogin, Mailbox, MailboxError, Mailboxes, PIECE, Password, Search, Security,
};
use password::{random_password, reveals};

/// The servers with an account: `host port user password`, with commas between them.
/// The password is there once more, for another client.
fn logins() -> Vec<(MailLogin, String)> {
    let Ok(servers) = std::env::var("DEPAPER_TEST_MAIL_SERVERS") else {
        // The test programs hide what `println!` writes in a test without an error.
        let words = "not tested: real mail servers, because DEPAPER_TEST_MAIL_SERVERS is not set\n";
        std::io::stderr().write_all(words.as_bytes()).unwrap();
        return Vec::new();
    };
    let logins = servers.split(',').map(|server| {
        let parts: Vec<_> = server.split_whitespace().collect();
        let [host, port, user, password] = parts[..] else {
            panic!("a server has four parts");
        };
        let login = MailLogin {
            server: host.into(),
            port: port.parse().unwrap(),
            security: Security::Off,
            user: user.into(),
            password: Password::new(password),
            is_token: false,
        };
        (login, password.to_owned())
    });
    logins.collect()
}

#[tokio::test]
#[ignore = "needs mail servers, see docs/mail.md"]
async fn every_server_accepts_a_right_login_and_refuses_others() {
    let mailboxes = Mailboxes::new(None, true);
    for (login, _) in logins() {
        let mailbox = mailboxes.open(&login).await;
        mailbox
            .unwrap_or_else(|error| panic!("{error}"))
            .close()
            .await;
        for (is_token, end) in [(false, ""), (false, r#" "\"#), (false, "ä"), (true, "")] {
            let password = random_password() + end;
            let wrong = MailLogin {
                password: Password::new(&*password),
                is_token,
                ..login.clone()
            };
            let Err(error) = mailboxes.open(&wrong).await else {
                // Some servers for tests accept everything.
                println!("{} accepts a wrong login", login.server);
                continue;
            };
            println!("{error}");
            // A server does not have to know the other methods.
            let is_usual = !is_token && end != "ä";
            let is_refused = matches!(error, MailboxError::Refused { .. });
            assert!(is_refused || !is_usual, "{error}");
            assert!(!reveals(&error.to_string(), &password));
        }
    }
}

/// Another client, which puts mails into the mailbox.
struct Writer {
    stream: BufReader<TcpStream>,
    count: usize,
}

impl Writer {
    fn sign_in(login: &MailLogin, password: &str) -> Self {
        let stream = TcpStream::connect((login.server.as_str(), login.port)).unwrap();
        let mut writer = Self {
            stream: BufReader::new(stream),
            count: 0,
        };
        writer.line();
        let login = format!("LOGIN {} {password}", login.user);
        assert!(writer.ask(&login, b""), "the login fails");
        writer
    }

    fn line(&mut self) -> String {
        let mut line = String::new();
        self.stream.read_line(&mut line).unwrap();
        line
    }

    /// Sends a command with a value at its end. Returns whether it worked.
    fn ask(&mut self, command: &str, value: &[u8]) -> bool {
        self.count += 1;
        let tag = format!("w{} ", self.count);
        write!(self.stream.get_mut(), "{tag}{command}").unwrap();
        if !value.is_empty() {
            write!(self.stream.get_mut(), " {{{}}}\r\n", value.len()).unwrap();
            let line = self.line();
            if !line.starts_with('+') {
                return false;
            }
            self.stream.get_mut().write_all(value).unwrap();
        }
        write!(self.stream.get_mut(), "\r\n").unwrap();
        loop {
            let line = self.line();
            // GreenMail ends the connection when somebody deletes a folder.
            if line.is_empty() {
                return false;
            }
            if let Some(end) = line.strip_prefix(&tag) {
                // The command can have a password.
                println!("{}: {}", command.split(' ').next().unwrap(), end.trim_end());
                return end.starts_with("OK");
            }
        }
    }
}

fn letter(subject: &str, body: &str) -> Vec<u8> {
    let letter = format!(
        "From: Bank <bank@example.org>\r\nTo: ada@example.org\r\nSubject: {subject}\r\n\
         Date: Fri, 01 Mar 2024 09:00:00 +0000\r\nMessage-ID: <{subject}@example.org>\r\n\
         MIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\
         Content-Transfer-Encoding: 8bit\r\n\r\n{body}\r\n"
    );
    letter.into_bytes()
}

async fn whole(mailbox: &mut Mailbox, uid: u32) -> Vec<u8> {
    let mut whole = Vec::new();
    while let Some(piece) = mailbox.piece(uid, whole.len() as u64).await.unwrap() {
        let is_last = (piece.len() as u64) < PIECE;
        whole.extend(piece);
        if is_last {
            break;
        }
    }
    whole
}

#[tokio::test]
#[ignore = "needs mail servers, see docs/mail.md"]
async fn every_server_gives_the_mails_of_a_folder() {
    for (login, password) in logins() {
        println!("== {} {}", login.server, login.port);
        let mut writer = Writer::sign_in(&login, &password);
        let number = std::process::id();
        // Some servers have all folders below the inbox.
        let mut places = ["", "INBOX.", "INBOX/"].into_iter();
        let folder = places.find_map(|start| {
            let sent = format!("{start}Depaper M&AOQ-rz {number}");
            let is_made = writer.ask(&format!("CREATE \"{sent}\""), b"");
            is_made.then(|| (sent, format!("{start}Depaper März {number}")))
        });
        let (sent, folder) = folder.expect("a new folder");
        // The second one comes in three pieces.
        let large = "0123456789 abcdefghij\r\n".repeat(400_000);
        let letters = [
            letter("Rent", "The rent for March"),
            letter("Large", &large),
            letter("=?utf-8?q?M=C3=A4rz?=", "Miete für März"),
        ];
        for letter in &letters {
            assert!(writer.ask(&format!("APPEND \"{sent}\""), letter));
        }

        let mut mailbox = Mailboxes::new(None, true).open(&login).await.unwrap();
        assert!(mailbox.folders().await.unwrap().contains(&folder));
        assert!(mailbox.has_folder(&folder).await.unwrap());
        assert!(
            mailbox
                .open_folder("Depaper nowhere")
                .await
                .unwrap()
                .is_none()
        );
        let open = mailbox.open_folder(&folder).await.unwrap().unwrap();
        assert!(open.validity.is_some());
        let mut all = mailbox.search(&Search::default(), "UTF-8").await.unwrap();
        all.sort_unstable();
        assert_eq!(all.len(), 3);
        for (uid, letter) in all.iter().zip(&letters) {
            let size = mailbox.size(*uid).await.unwrap().unwrap();
            println!("{} bytes, and the server says {size}", letter.len());
            assert_eq!(&whole(&mut mailbox, *uid).await, letter);
        }
        let lines = mailbox.header_lines(&all).await.unwrap();
        let mut lines: Vec<_> = lines
            .into_iter()
            .map(|line| (line.uid, line.content))
            .collect();
        lines.sort();
        for ((uid, content), subject) in
            lines.iter().zip(["Rent", "Large", "=?utf-8?q?M=C3=A4rz?="])
        {
            assert!(all.contains(uid));
            let content = String::from_utf8_lossy(content);
            assert!(
                content.contains(&format!("Subject: {subject}")),
                "{content}"
            );
        }
        let missing = mailbox.piece(4711, 0).await.unwrap();
        assert!(missing.is_none(), "{missing:?}");

        let search = Search {
            is_unread: true,
            is_unflagged: true,
            without_keyword: Some("depaper".into()),
            // Some servers find no part of an address.
            from: "bank@example.org".into(),
            ..Search::default()
        };
        for (what, search, expected) in [
            // Nothing above has marked a mail as read.
            ("no mark", search, all.clone()),
            (
                "a subject",
                Search {
                    subject: "Rent".into(),
                    ..Search::default()
                },
                vec![all[0]],
            ),
            (
                "a letter",
                Search {
                    subject: "März".into(),
                    ..Search::default()
                },
                vec![all[2]],
            ),
            (
                "a word of the text",
                Search {
                    body: "rent for".into(),
                    ..Search::default()
                },
                vec![all[0]],
            ),
            (
                "nothing",
                Search {
                    subject: "Invoice \"7\"".into(),
                    ..Search::default()
                },
                vec![],
            ),
        ] {
            let mut found = mailbox.search(&search, "UTF-8").await.unwrap();
            found.sort_unstable();
            println!("{what}: {found:?}");
            assert_eq!(found, expected, "{what}");
        }
        change(&mut mailbox, &mut writer, (&sent, &folder), &all).await;
        mailbox.close().await;
        for name in [&sent, &format!("{sent} done")] {
            writer.ask(&format!("DELETE \"{name}\""), b"");
        }
    }
}

/// Marks, moves and deletes the three mails, and looks at the result as a new search.
async fn change(
    mailbox: &mut Mailbox,
    writer: &mut Writer,
    (sent, folder): (&str, &str),
    all: &[u32],
) {
    let done = format!("{folder} done");
    assert!(writer.ask(&format!("CREATE \"{sent} done\""), b""));
    mailbox.open_for_change(folder).await.unwrap().unwrap();
    mailbox.mark(all[0], &["\\Seen"]).await.unwrap();
    mailbox.mark(all[1], &["\\Flagged"]).await.unwrap();
    let unread = Search {
        is_unread: true,
        ..Search::default()
    };
    let unflagged = Search {
        is_unflagged: true,
        ..Search::default()
    };
    let mut found = async |search: &Search| {
        let mut found = mailbox.search(search, "UTF-8").await.unwrap();
        found.sort_unstable();
        found
    };
    assert_eq!(found(&unread).await, all[1..]);
    assert_eq!(found(&unflagged).await, [all[0], all[2]]);
    // Not every server takes new keywords.
    match mailbox.mark(all[2], &["$MailFlagBit0", "archived"]).await {
        Ok(()) => {
            let without = Search {
                without_keyword: Some("archived".into()),
                ..Search::default()
            };
            let found = mailbox.search(&without, "UTF-8").await.unwrap();
            println!("without the keyword: {found:?}");
            assert_eq!(found.len(), 2);
        }
        Err(error) => println!("{error}"),
    }

    let refusal = mailbox
        .move_to(all[0], "Depaper nowhere")
        .await
        .unwrap_err();
    println!("{refusal}");
    assert!(matches!(refusal, MailboxError::Refused { .. }), "{refusal}");
    assert_eq!(mailbox.move_to(all[0], &done).await.unwrap(), Deleted::Gone);
    assert_eq!(mailbox.delete(all[1]).await.unwrap(), Deleted::Gone);
    // Both can come twice.
    mailbox.move_to(all[0], &done).await.unwrap();
    assert_eq!(mailbox.delete(all[1]).await.unwrap(), Deleted::Gone);
    let left = mailbox.search(&Search::default(), "UTF-8").await.unwrap();
    assert_eq!(left, [all[2]]);
    mailbox.open_folder(&done).await.unwrap().unwrap();
    let moved = mailbox.search(&Search::default(), "UTF-8").await.unwrap();
    assert_eq!(moved.len(), 1);
}
