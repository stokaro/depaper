mod common;
#[path = "../../core/tests/common/log.rs"]
mod log;
#[path = "../../database/tests/common/password.rs"]
mod password;

use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use common::{Behavior, Server};
use depaper_mail::{Attachment, Encryption, Mail, MailSettings, Mailer, Password};
use log::Log;
use mail_parser::MessageParser;
use password::{random_password, reveals};
use tokio::net::TcpListener;
use tracing_subscriber::filter::LevelFilter;

fn hello() -> Mail {
    Mail::new(
        "reader@example.org",
        "Hello",
        "The first line\nThe second line",
    )
}

fn log_in(settings: &mut MailSettings, password: &str) {
    settings.user = "archive@example.org".into();
    settings.password = Password::new(password);
}

fn pdf(name: &str, content: &[u8]) -> Attachment {
    Attachment {
        name: name.into(),
        media_type: "application/pdf".into(),
        content: content.into(),
    }
}

#[tokio::test]
async fn a_mail_arrives_without_a_login() {
    let server = Server::start(Behavior::default()).await;
    server.mailer(|_| {}).send(&hello()).await.unwrap();
    let heard = server.heard();
    assert!(!heard.has("AUTH"));
    assert!(heard.has("MAIL FROM:<archive@example.org>"));
    assert!(heard.has("RCPT TO:<reader@example.org>"));
    let mail = server.mail();
    let mail = MessageParser::default().parse(&mail).unwrap();
    assert_eq!(mail.subject(), Some("Hello"));
    let sender = mail.from().and_then(|from| from.first()).unwrap();
    assert_eq!(sender.name(), Some("Archive"));
    let text = mail.body_text(0).unwrap();
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        ["The first line", "The second line"]
    );
    assert!(mail.date().is_some());
    assert!(mail.message_id().unwrap().ends_with("@example.org"));
}

#[tokio::test]
async fn both_kinds_of_encryption_protect_the_password_and_the_mail() {
    for (encryption, speaks_tls) in [(Encryption::StartTls, false), (Encryption::Tls, true)] {
        let behavior = Behavior {
            speaks_tls,
            offers_starttls: !speaks_tls,
            offers_login: true,
            ..Behavior::default()
        };
        let server = Server::start(behavior).await;
        let password = random_password();
        let mailer = server.mailer(|settings| {
            settings.encryption = encryption;
            log_in(settings, &password);
        });
        mailer.send(&hello()).await.unwrap();
        let heard = server.heard();
        assert_eq!(heard.logins, [format!("\0archive@example.org\0{password}")]);
        for (command, is_encrypted) in &heard.commands {
            let is_start = ["EHLO", "STARTTLS"].contains(&command.split(' ').next().unwrap());
            assert!(*is_encrypted || is_start, "{command}");
        }
        assert_eq!(heard.mails.len(), 1);
    }
}

/// Each of these servers would get the password and the mail from a client that
/// is less strict.
#[tokio::test]
async fn nothing_leaves_without_the_encryption_of_the_settings() {
    let other_name = Behavior {
        certificate_for: "mail.example.org",
        offers_login: true,
        ..Behavior::default()
    };
    let with_starttls = Behavior {
        offers_starttls: true,
        ..other_name.clone()
    };
    let with_tls = Behavior {
        speaks_tls: true,
        ..other_name
    };
    let without = Behavior {
        offers_login: true,
        ..Behavior::default()
    };
    let refuses = Behavior {
        offers_starttls: true,
        refuses: Some(("STARTTLS", "454 not now")),
        ..without.clone()
    };
    for (behavior, encryption, reason) in [
        (with_starttls, Encryption::StartTls, "certificate"),
        (with_tls, Encryption::Tls, "certificate"),
        (without, Encryption::StartTls, "STARTTLS"),
        (refuses, Encryption::StartTls, "not now"),
    ] {
        let server = Server::start(behavior).await;
        let mailer = server.mailer(|settings| {
            settings.encryption = encryption;
            log_in(settings, &random_password());
        });
        let error = mailer.send(&hello()).await.unwrap_err().to_string();
        assert!(error.contains(reason), "{error}");
        let heard = server.heard();
        assert!(!heard.has("AUTH") && !heard.has("MAIL"), "{heard:?}");
        assert!(heard.logins.is_empty() && heard.mails.is_empty());
    }
}

#[tokio::test]
async fn a_certificate_needs_an_authority_that_is_known() {
    let server = Server::start(Behavior {
        speaks_tls: true,
        ..Behavior::default()
    })
    .await;
    let mailer = server.mailer(|settings| {
        settings.encryption = Encryption::Tls;
        settings.certificates = None;
    });
    let error = mailer.send(&hello()).await.unwrap_err().to_string();
    assert!(error.contains("certificate"), "{error}");
    assert!(server.heard().commands.is_empty());

    let missing = server.authority.with_file_name("missing.pem");
    let mailer = server.mailer(|settings| {
        settings.encryption = Encryption::Tls;
        settings.certificates = Some(missing);
    });
    let error = mailer.send(&hello()).await.unwrap_err().to_string();
    assert!(error.contains("missing.pem"), "{error}");
}

/// `openssl req -x509` makes such a certificate without other options.
#[tokio::test]
async fn a_server_that_is_its_own_authority_is_explained() {
    let server = Server::start(Behavior {
        speaks_tls: true,
        signs_itself: true,
        ..Behavior::default()
    })
    .await;
    let mailer = server.mailer(|settings| settings.encryption = Encryption::Tls);
    let error = mailer.send(&hello()).await.unwrap_err().to_string();
    assert!(error.contains("CA:FALSE"), "{error}");
    assert!(server.heard().commands.is_empty());
}

#[tokio::test]
async fn two_kinds_of_encryption_send_nothing() {
    let server = Server::start(Behavior::default()).await;
    let mailer = server.mailer(|settings| settings.encryption = Encryption::Both);
    let error = mailer.send(&hello()).await.unwrap_err().to_string();
    assert!(error.contains("PAPERLESS_EMAIL_USE_TLS"), "{error}");
    assert!(error.contains("PAPERLESS_EMAIL_USE_SSL"), "{error}");
    assert!(server.heard().commands.is_empty());
}

#[tokio::test]
async fn a_subject_has_one_line_and_adds_no_header() {
    let server = Server::start(Behavior::default()).await;
    let subject = "Invoice\r\nBcc: other@example.org\nX-Other: 1\r2\u{85}ü";
    let mail = Mail::new("reader@example.org", subject, "Text");
    server.mailer(|_| {}).send(&mail).await.unwrap();
    let mail = server.mail();
    let mail = MessageParser::default().parse(&mail).unwrap();
    let subject = mail.subject().unwrap();
    assert!(subject.starts_with("Invoice"), "{subject}");
    assert!(!subject.contains(char::is_control), "{subject:?}");
    assert!(subject.ends_with("Bcc: other@example.org X-Other: 1 2 ü"));
    assert!(mail.bcc().is_none());
    assert!(!mail.headers().contains("X-Other"));
}

#[tokio::test]
async fn an_address_cannot_add_a_command_or_a_header() {
    let server = Server::start(Behavior::default()).await;
    let mailer = server.mailer(|_| {});
    for address in [
        "",
        "reader",
        "reader@example.org\r\nBcc: other@example.org",
        "reader@example.org>\r\nRCPT TO:<other@example.org",
        "reader@example.org, other@example.org",
    ] {
        let mail = Mail::new(address, "Hello", "Text");
        let error = mailer.send(&mail).await.unwrap_err().to_string();
        assert!(!error.contains(['\r', '\n']), "{error}");
    }
    let nobody = Mail {
        to: Vec::new(),
        ..hello()
    };
    mailer.send(&nobody).await.unwrap_err();
    let mailer = server.mailer(|settings| settings.sender = Some("a@b.c\r\nBcc: d@e.f".into()));
    mailer.send(&hello()).await.unwrap_err();
    assert!(server.heard().commands.is_empty());
}

#[tokio::test]
async fn several_recipients_get_one_common_mail() {
    let server = Server::start(Behavior::default()).await;
    let mut mail = hello();
    mail.to.push("second@example.org".into());
    server.mailer(|_| {}).send(&mail).await.unwrap();
    assert!(server.heard().has("RCPT TO:<second@example.org>"));
    let mail = server.mail();
    let mail = MessageParser::default().parse(&mail).unwrap();
    let to = mail.to().unwrap();
    let to: Vec<_> = to.mailboxes().filter_map(|to| to.address()).collect();
    assert_eq!(to, ["reader@example.org", "second@example.org"]);
}

#[tokio::test]
async fn attachments_keep_their_content_and_get_different_names() {
    let server = Server::start(Behavior::default()).await;
    let bytes: Vec<u8> = (0..=255).cycle().take(100_000).collect();
    let mut mail = hello();
    mail.attachments = vec![
        pdf("Rechnung für März.pdf", b"%PDF-1 the first"),
        pdf("Rechnung für März.pdf", &bytes),
        pdf("rechnung für märz.PDF", b".\r\n.\nlines\r"),
        pdf("Two\r\nlines\".pdf", b""),
        pdf("", b"x"),
    ];
    server.mailer(|_| {}).send(&mail).await.unwrap();
    let mail = server.mail();
    let mail = MessageParser::default().parse(&mail).unwrap();
    let parts: Vec<_> = mail.attachments().collect();
    let names: Vec<_> = parts.iter().map(|part| part.attachment_name()).collect();
    assert_eq!(
        names,
        [
            Some("Rechnung für März.pdf"),
            Some("Rechnung für März (2).pdf"),
            Some("rechnung für märz (3).PDF"),
            Some("Two  lines\".pdf"),
            Some("attachment"),
        ]
    );
    assert!(
        parts
            .iter()
            .all(|part| part.is_content_type("application", "pdf"))
    );
    assert_eq!(&*parts[1].decoded(), bytes);
    assert_eq!(&*parts[2].decoded(), b".\r\n.\nlines\r");
}

#[tokio::test]
async fn a_stored_mail_is_attached_as_a_mail() {
    let stored = "Subject: Stored\nFrom: a@example.org\nContent-Type: text/plain; charset=utf-8\n\n\
                  .Grüße\n";
    for knows_8bit in [true, false] {
        let server = Server::start(Behavior {
            knows_8bit,
            ..Behavior::default()
        })
        .await;
        let mut mail = hello();
        mail.attachments = vec![Attachment {
            name: "Stored.eml".into(),
            media_type: "message/rfc822".into(),
            content: stored.into(),
        }];
        server.mailer(|_| {}).send(&mail).await.unwrap();
        let received = server.mail();
        assert!(knows_8bit || received.is_ascii());
        let mail = MessageParser::default().parse(&received).unwrap();
        let part = mail.attachments().next().unwrap();
        assert_eq!(part.attachment_name(), Some("Stored.eml"));
        if knows_8bit {
            let nested = part.nested().expect("a mail in the mail");
            assert_eq!(nested.subject(), Some("Stored"));
            assert_eq!(nested.body_text(0).unwrap().trim_end(), ".Grüße");
        } else {
            // A mail in a mail cannot have the encoding that this server needs.
            assert!(part.is_content_type("application", "octet-stream"));
            assert_eq!(&*part.decoded(), stored.as_bytes());
        }
    }
}

#[tokio::test]
async fn the_sender_follows_the_settings() {
    for (sender, user, expected) in [
        (Some("a@example.org"), "b@example.org", "a@example.org"),
        (None, "b@example.org", "b@example.org"),
        (None, "apikey", "depaper@localhost"),
        (None, "", "depaper@localhost"),
    ] {
        let server = Server::start(Behavior::default()).await;
        let mailer = server.mailer(|settings| {
            settings.sender = sender.map(Into::into);
            settings.user = user.into();
        });
        mailer.send(&hello()).await.unwrap();
        // Without a password there is no login.
        assert!(!server.heard().has("AUTH"));
        assert!(server.heard().has(&format!("MAIL FROM:<{expected}>")));
    }
}

/// Every line of this thread, also the most detailed ones.
fn text(log: &Log) -> String {
    log.lines("").join("\n")
}

#[tokio::test]
async fn the_log_has_the_reason_of_the_server_and_never_the_password() {
    let log = Log::start_with(LevelFilter::TRACE);
    // The second server repeats what it got.
    for answer in ["535 the password is wrong", "535 not accepted: {}"] {
        let server = Server::start(Behavior {
            offers_login: true,
            refuses: Some(("AUTH", answer)),
            ..Behavior::default()
        })
        .await;
        let password = random_password();
        let mailer = server.mailer(|settings| log_in(settings, &password));
        let error = mailer.send(&hello()).await.unwrap_err();
        assert!(!error.refused_delivery());
        let encoded = BASE64_STANDARD.encode(format!("\0archive@example.org\0{password}"));
        for text in [text(&log), format!("{error} {error:?} {mailer:?}")] {
            assert!(!reveals(&text, &password), "{text}");
            assert!(!text.contains(&encoded), "{text}");
        }
        assert!(text(&log).contains("535"));
        assert!(!server.heard().has("MAIL"));
    }
    assert!(text(&log).contains("the password is wrong"));
    assert!(text(&log).contains("not accepted: PLAIN [hidden]"));
}

#[tokio::test]
async fn only_a_permanent_refusal_of_this_delivery_stops_retries() {
    for (command, answer, refused) in [
        ("RCPT", "550 no such reader", true),
        ("RCPT", "450 mailbox busy", false),
        ("DATA", "554 message refused", true),
        ("DATA", "451 disk full", false),
        ("EHLO", "550 try another server", false),
        ("MAIL", "550 sender configuration", false),
    ] {
        let server = Server::start(Behavior {
            refuses: Some((command, answer)),
            ..Behavior::default()
        })
        .await;
        let error = server.mailer(|_| {}).send(&hello()).await.unwrap_err();
        assert_eq!(error.refused_delivery(), refused, "{command} {answer}");
        assert!(server.heard().mails.is_empty());
    }
}

#[tokio::test]
async fn a_refused_mail_says_which_step_failed() {
    for (command, answer, expected) in [
        ("MAIL", "550 no such sender", "550 no such sender"),
        ("RCPT", "550 no such reader", "reader@example.org"),
        ("DATA", "451 disk full", "451 disk full"),
        ("DATA", "250 fine", "DATA"),
        ("EHLO", "550 go\u{7} away", "550 go  away"),
    ] {
        let server = Server::start(Behavior {
            refuses: Some((command, answer)),
            ..Behavior::default()
        })
        .await;
        let error = server.mailer(|_| {}).send(&hello()).await.unwrap_err();
        let error = error.to_string();
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains(char::is_control), "{error}");
        assert!(server.heard().mails.is_empty());
    }
}

#[tokio::test]
async fn a_server_that_says_nothing_ends_the_sending() {
    let patience = Duration::from_millis(300);
    // The greeting, EHLO, MAIL, RCPT, DATA and the end of the mail.
    for answers in 0..=5 {
        let server = Server::start(Behavior {
            silent_after: Some(answers),
            ..Behavior::default()
        })
        .await;
        let mailer = server.mailer(|_| {}).with_patience(patience);
        let start = Instant::now();
        let error = mailer.send(&hello()).await.unwrap_err().to_string();
        assert!(error.contains("no answer"), "{answers}: {error}");
        let time = start.elapsed();
        assert!(time >= patience && time < 20 * patience, "{time:?}");
    }
}

#[tokio::test]
async fn the_patience_ends_after_thirty_seconds() {
    // The system takes the connection, and no program ever answers.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mailer = Mailer::new(MailSettings {
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
        ..MailSettings::default()
    });
    let log = Log::start_with(LevelFilter::TRACE);
    let start = Instant::now();
    mailer.send(&hello()).await.unwrap_err();
    let seconds = start.elapsed().as_secs();
    assert!((30..35).contains(&seconds), "{seconds}");
    assert!(text(&log).contains("no answer"), "{}", text(&log));
}

#[tokio::test]
async fn a_server_that_is_away_is_an_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let mailer = Mailer::new(MailSettings {
        host: "localhost".into(),
        port,
        ..MailSettings::default()
    });
    let error = mailer.send(&hello()).await.unwrap_err().to_string();
    assert!(error.contains(&format!("localhost:{port}")), "{error}");
}

#[test]
fn mail_is_configured_with_another_host_or_a_user() {
    let settings = MailSettings::default();
    assert_eq!((settings.host.as_str(), settings.port), ("localhost", 25));
    assert!(!settings.is_configured());
    assert!(settings.warnings().is_empty());
    let mut host = settings.clone();
    host.host = "mail.example.org".into();
    assert!(host.is_configured());
    let mut user = settings;
    user.user = "archive".into();
    assert!(user.is_configured());
}

#[test]
fn warnings_name_the_setting_to_change() {
    let good = MailSettings {
        host: "mail.example.org".into(),
        sender: Some("archive@example.org".into()),
        ..MailSettings::default()
    };
    assert!(good.warnings().is_empty());
    let warning = |change: fn(&mut MailSettings)| {
        let mut settings = good.clone();
        change(&mut settings);
        let warnings = settings.warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        warnings.concat()
    };
    let both = warning(|settings| settings.encryption = Encryption::Both);
    assert!(both.contains("PAPERLESS_EMAIL_USE_SSL"), "{both}");
    let no_sender = warning(|settings| settings.sender = None);
    assert!(no_sender.contains("PAPERLESS_EMAIL_FROM"), "{no_sender}");
    assert!(
        no_sender.contains("depaper@mail.example.org"),
        "{no_sender}"
    );
    let bad_sender = warning(|settings| settings.sender = Some("archive".into()));
    assert!(bad_sender.contains("PAPERLESS_EMAIL_FROM"), "{bad_sender}");
    let plain = warning(|settings| {
        settings.user = "archive".into();
        settings.password = Password::new(random_password());
    });
    assert!(plain.contains("PAPERLESS_EMAIL_HOST_PASSWORD"), "{plain}");
}
