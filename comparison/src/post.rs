//! A small mail server for Depaper. It takes every mail and forgets it, and one user can
//! sign in to a mailbox without mails. `compose.yaml` has the one of the reference.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

use anyhow::{Context, Result};

use crate::names::Names;

/// The user of the mailbox, in the cases and in `compose.yaml`.
const USER: &str = "archive";

/// Where the servers are. The threads end with the suite.
pub struct Post {
    /// The port that takes mails.
    pub port: u16,
    /// The port of the mailbox.
    mailbox: u16,
}

impl Post {
    /// The password of the mailbox is the one of the user `mailbox`.
    pub fn start(names: &Names) -> Result<Self> {
        let password = names.get("password", "mailbox").unwrap_or_default();
        let login = format!("LOGIN \"{USER}\" \"{password}\"");
        Ok(Self {
            port: listen("220 ready\r\n", take_mails)?,
            mailbox: listen("* OK ready\r\n", move |lines, answers| {
                open_mailbox(&login, lines, answers)
            })?,
        })
    }

    /// What a case writes in the place of the mail server.
    pub fn name(&self, names: &mut Names) -> Result<()> {
        names.insert("mail.host", "127.0.0.1")?;
        names.insert("mail.port", self.mailbox.to_string())
    }
}

type Lines = std::io::Lines<BufReader<TcpStream>>;

fn listen(
    greeting: &'static str,
    talk: impl Fn(Lines, TcpStream) -> Option<()> + Clone + Send + 'static,
) -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0").context("no port for a mail server")?;
    let port = listener.local_addr()?.port();
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let talk = talk.clone();
            std::thread::spawn(move || {
                let mut answers = client.try_clone().ok()?;
                answers.write_all(greeting.as_bytes()).ok()?;
                talk(BufReader::new(client).lines(), answers)
            });
        }
    });
    Ok(port)
}

/// SMTP.
fn take_mails(mut lines: Lines, mut answers: TcpStream) -> Option<()> {
    while let Some(line) = lines.next() {
        // A mail can have bytes that are no text, and then this ends.
        let command = line.ok()?.to_ascii_uppercase();
        if command == "DATA" {
            answers.write_all(b"354 go on\r\n").ok()?;
            while lines.next()?.ok()? != "." {}
        }
        answers.write_all(b"250 fine\r\n").ok()?;
        if command == "QUIT" {
            break;
        }
    }
    Some(())
}

/// IMAP, as much as a sign-in needs.
fn open_mailbox(login: &str, lines: Lines, mut answers: TcpStream) -> Option<()> {
    for line in lines {
        let line = line.ok()?;
        let (tag, command) = line.split_once(' ')?;
        let answer = match command {
            "CAPABILITY" => format!("* CAPABILITY IMAP4rev1\r\n{tag} OK done\r\n"),
            _ if command.starts_with("LOGIN") && command != login => {
                format!("{tag} NO this is not the password\r\n")
            }
            _ => format!("{tag} OK done\r\n"),
        };
        answers.write_all(answer.as_bytes()).ok()?;
        if command == "LOGOUT" {
            break;
        }
    }
    Some(())
}
