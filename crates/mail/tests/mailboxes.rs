//! The sign-in to the mailboxes of mail accounts.

#[path = "common/certificates.rs"]
mod certificates;
#[path = "../../core/tests/common/log.rs"]
mod log;
#[path = "common/mailbox.rs"]
mod mailbox;
#[path = "../../database/tests/common/password.rs"]
mod password;

use std::time::{Duration, Instant};

use depaper_mail::{MailLogin, MailboxError, Mailboxes, Password, Security};
use log::Log;
use mailbox::{Behavior, Server};
use password::{random_password, reveals};
use tokio::net::TcpListener;
use tracing_subscriber::filter::LevelFilter;

const USER: &str = "ada@example.org";
const ALL: [Security; 3] = [Security::Off, Security::Tls, Security::StartTls];

fn login(server: &Server, security: Security, password: &str) -> MailLogin {
    MailLogin {
        server: "localhost".into(),
        port: server.port,
        security,
        user: USER.into(),
        password: Password::new(password),
        is_token: false,
    }
}

fn mailboxes(server: &Server) -> Mailboxes {
    Mailboxes::new(Some(server.authority.clone()), true)
}

async fn start(security: Security, password: &str) -> Server {
    let login = format!("{USER} {password}");
    Server::start(Behavior::new(security, login)).await
}

async fn refusal(mailboxes: &Mailboxes, login: &MailLogin) -> MailboxError {
    match mailboxes.open(login).await {
        Ok(_) => panic!("the login worked"),
        Err(error) => error,
    }
}

#[tokio::test]
async fn a_login_works_with_each_kind_of_security() {
    for security in ALL {
        let password = format!(r#"a "b" \ {}"#, random_password());
        let server = start(security, &password).await;
        let login = login(&server, security, &password);
        let mailbox = mailboxes(&server).open(&login).await;
        mailbox.unwrap().close().await;
        let heard = server.heard();
        let expected = ("LOGIN".into(), format!("{USER} {password}"));
        assert_eq!(heard.logins, [expected]);
        // Nothing but the start of the encryption goes without it.
        let commands = heard.commands.iter();
        let open = commands.filter(|(_, is_encrypted)| !is_encrypted);
        let open: Vec<_> = open.map(|(word, _)| word.as_str()).collect();
        let expected: &[&str] = match security {
            Security::Off => &["CAPABILITY", "LOGIN", "LOGOUT"],
            Security::Tls => &[],
            Security::StartTls => &["STARTTLS"],
        };
        assert_eq!(open, expected);
    }
}

#[tokio::test]
async fn a_token_and_other_characters_have_their_own_methods() {
    // Some servers take the token in the command, and the others ask for it.
    for capabilities in [
        "IMAP4rev1 AUTH=XOAUTH2",
        "IMAP4rev1 SASL-IR AUTH=XOAUTH2",
        "",
    ] {
        let token = random_password();
        let server = Server::start(Behavior {
            capabilities,
            ..Behavior::new(Security::Tls, format!("{USER} {token}"))
        });
        let server = server.await;
        let with_token = MailLogin {
            is_token: true,
            ..login(&server, Security::Tls, &token)
        };
        mailboxes(&server).open(&with_token).await.unwrap();
        let expected = ("XOAUTH2".into(), format!("{USER} {token}"));
        assert_eq!(server.heard().logins, [expected]);

        let password = Password::new(random_password());
        let wrong = MailLogin {
            password,
            ..with_token
        };
        let error = refusal_of(&server, &wrong).await;
        assert!(matches!(error, MailboxError::Refused { .. }), "{error}");
    }

    let password = format!("{}ä", random_password());
    let server = start(Security::Tls, &password).await;
    let login = login(&server, Security::Tls, &password);
    mailboxes(&server).open(&login).await.unwrap();
    let expected = ("PLAIN".into(), format!("{USER} {password}"));
    assert_eq!(server.heard().logins, [expected]);
}

/// The server of the test repeats each wrong login, also as it was sent.
#[tokio::test]
async fn a_wrong_login_shows_no_password() {
    let log = Log::start_with(LevelFilter::TRACE);
    let server = start(Security::Tls, &random_password()).await;
    for (is_token, end) in [(false, ""), (false, r#" "\"#), (false, "ä"), (true, "")] {
        let password = random_password() + end;
        let login = MailLogin {
            is_token,
            ..login(&server, Security::Tls, &password)
        };
        let error = refusal(&mailboxes(&server), &login).await;
        assert!(matches!(error, MailboxError::Refused { .. }), "{error}");
        assert!(error.to_string().contains("[hidden]"), "{error}");
        for text in [
            error.to_string(),
            format!("{error:?} {login:?}"),
            log.lines("").join("\n"),
        ] {
            assert!(!reveals(&text, &password), "the password is in a text");
        }
    }
}

/// In a form that is no answer, nothing of it gets into the error.
#[tokio::test]
async fn a_login_in_another_form_is_in_no_text() {
    for refusal in [
        "{sent} is wrong",
        "* {sent}\r\n{login}",
        "{tag} {sent}",
        // The server cuts what it repeats.
        "{tag} BAD unknown: LOGIN {start}",
        "{tag} NO {start}",
        "* BYE {start}...",
    ] {
        let password = random_password();
        let server = Server::start(Behavior {
            refusal,
            ..Behavior::new(Security::Off, String::new())
        });
        let server = server.await;
        let login = login(&server, Security::Off, &password);
        let error = refusal_of(&server, &login).await;
        // `{start}` has seven characters of the password. Four of them can also be in the port
        // of the server or in a word such as "accepts".
        for text in [error.to_string(), format!("{error:?}")] {
            assert!(
                !text.contains(&password[..6]),
                "a part of the password is there"
            );
        }
    }
}

/// Nothing goes over the network that the server refuses in any case.
#[tokio::test]
async fn a_login_that_the_server_does_not_want_is_not_sent() {
    for (security, is_token, password, capabilities, text) in [
        (
            Security::Off,
            false,
            "a",
            "IMAP4rev1 LoginDisabled",
            "without encryption",
        ),
        (
            Security::Off,
            true,
            "a",
            "LOGINDISABLED AUTH=XOAUTH2",
            "without encryption",
        ),
        (
            Security::Tls,
            false,
            "a",
            "IMAP4rev1 LOGINDISABLED",
            "PLAIN",
        ),
        (Security::Tls, false, "ä", "IMAP4rev1", "PLAIN"),
        (Security::Tls, true, "a", "IMAP4rev1 AUTH=PLAIN", "XOAUTH2"),
    ] {
        let password = random_password() + password;
        let server = Server::start(Behavior {
            capabilities,
            ..Behavior::new(security, format!("{USER} {password}"))
        });
        let server = server.await;
        let login = MailLogin {
            is_token,
            ..login(&server, security, &password)
        };
        let error = refusal_of(&server, &login).await;
        assert!(error.to_string().contains(text), "{error}");
        assert_eq!(server.heard().logins, []);
    }
    // With encryption, another method can take the place of the usual login.
    let password = random_password();
    let server = Server::start(Behavior {
        capabilities: "IMAP4rev1 LOGINDISABLED AUTH=PLAIN SASL-IR",
        ..Behavior::new(Security::Tls, format!("{USER} {password}"))
    });
    let server = server.await;
    let login = login(&server, Security::Tls, &password);
    mailboxes(&server).open(&login).await.unwrap();
    assert_eq!(server.heard().logins[0].0, "PLAIN");
}

/// The user must not look for a mistake in a password that is right.
#[tokio::test]
async fn a_refusal_for_another_reason_is_no_wrong_password() {
    for (answer, is_about_login) in [
        ("{tag} NO", true),
        ("{tag} no [AuthenticationFailed] Invalid", true),
        ("{tag} NO [EXPIRED] old", true),
        ("{tag} NO [UNAVAILABLE] later", false),
        ("{tag} NO [LIMIT] too many", false),
        ("{tag} NO [ALERT] read this", false),
        ("{tag} BAD what", false),
        ("* BYE no", false),
    ] {
        let server = Server::start(Behavior {
            refusal: answer,
            ..Behavior::new(Security::Off, String::new())
        });
        let server = server.await;
        let login = login(&server, Security::Off, &random_password());
        let error = refusal_of(&server, &login).await;
        let is_unwilling = matches!(error, MailboxError::Unwilling { .. });
        let is_refused = matches!(error, MailboxError::Refused { .. });
        assert_eq!(
            (is_refused, is_unwilling),
            (is_about_login, !is_about_login),
            "{error}"
        );
    }
}

/// The server wants to end Depaper, or to take its memory.
#[tokio::test]
async fn a_hostile_greeting_is_only_an_error() {
    let brackets = "* 1 FETCH (BODYSTRUCTURE ".to_owned() + &"(".repeat(5000);
    for greeting in [
        &*brackets,
        "* LIST () \"/\" {536000000}",
        "HTTP/1.1 400 Bad Request",
        "* PREAUTH welcome",
        "",
    ] {
        let server = Server::start(Behavior {
            greeting: greeting.to_owned().leak(),
            ..Behavior::new(Security::Off, String::new())
        });
        let server = server.await;
        let login = login(&server, Security::Off, &random_password());
        let begin = Instant::now();
        let error = refusal_of(&server, &login).await;
        assert!(matches!(error, MailboxError::Failed { .. }), "{error}");
        assert!(begin.elapsed() < Duration::from_secs(20));
        assert!(server.heard().commands.is_empty());
    }
}

async fn refusal_of(server: &Server, login: &MailLogin) -> MailboxError {
    refusal(&mailboxes(server), login).await
}

/// No login goes over a connection without the encryption that the account asks
/// for.
#[tokio::test]
async fn without_the_encryption_there_is_no_login() {
    let password = random_password();
    let expected = format!("{USER} {password}");
    for answer in ["NO not here", "BAD what"] {
        let server = Server::start(Behavior {
            starttls: answer,
            ..Behavior::new(Security::StartTls, expected.clone())
        });
        let server = server.await;
        let login = login(&server, Security::StartTls, &password);
        let error = refusal(&mailboxes(&server), &login).await;
        assert!(matches!(error, MailboxError::Failed { .. }), "{error}");
        assert_eq!(server.heard().logins, []);
    }
    // The greeting can say that everybody is signed in already.
    let server = Server::start(Behavior {
        greeting: "* PREAUTH welcome",
        ..Behavior::new(Security::StartTls, expected.clone())
    });
    let server = server.await;
    let login = login(&server, Security::StartTls, &password);
    let error = refusal(&mailboxes(&server), &login).await;
    assert!(matches!(error, MailboxError::Failed { .. }), "{error}");
    assert!(server.heard().commands.is_empty());

    let port_of_tls = MailLogin { port: 993, ..login };
    let error = refusal(&mailboxes(&server), &port_of_tls).await;
    assert!(matches!(error, MailboxError::StartTlsOnTlsPort), "{error}");
}

/// Somebody on the way can put more answers behind the one to STARTTLS. They
/// are not part of the encrypted connection.
#[tokio::test]
async fn an_answer_before_the_encryption_does_not_count_after_it() {
    let password = random_password();
    let server = Server::start(Behavior {
        injected: "\r\n* BYE somebody else\r\nD2 NO somebody else",
        ..Behavior::new(Security::StartTls, format!("{USER} {password}"))
    });
    let server = server.await;
    let login = login(&server, Security::StartTls, &password);
    mailboxes(&server).open(&login).await.unwrap();
}

#[tokio::test]
async fn a_certificate_must_be_valid_for_the_server() {
    let password = random_password();
    for (certificate_for, signs_itself, knows_authority, text) in [
        ("localhost", false, false, "UnknownIssuer"),
        ("other.example.org", false, true, "other.example.org"),
        ("localhost", true, true, "CA:FALSE"),
    ] {
        for security in [Security::Tls, Security::StartTls] {
            let server = Server::start(Behavior {
                certificate_for,
                signs_itself,
                ..Behavior::new(security, format!("{USER} {password}"))
            });
            let server = server.await;
            let file = knows_authority.then(|| server.authority.clone());
            let login = login(&server, security, &password);
            let error = refusal(&Mailboxes::new(file, true), &login).await;
            let is_named = matches!(error, MailboxError::Certificate { .. });
            assert!(is_named && error.to_string().contains(text), "{error}");
            assert_eq!(server.heard().logins, [], "{text}");
        }
    }
    let server = start(Security::Tls, &password).await;
    let missing = Mailboxes::new(Some("/nonexistent".into()), true);
    let error = refusal(&missing, &login(&server, Security::Tls, &password)).await;
    let is_named = matches!(error, MailboxError::Certificates { .. });
    assert!(is_named, "{error}");
    assert_eq!(server.heard().connections, 0);
}

#[tokio::test]
async fn servers_in_the_own_network_can_be_forbidden() {
    let password = random_password();
    let server = start(Security::Off, &password).await;
    let public_only = Mailboxes::new(None, false);
    for name in [
        "localhost",
        "127.0.0.1",
        "10.0.0.5",
        "::1",
        "[::1]",
        "::ffff:127.0.0.1",
        // Other forms of 127.0.0.1 that a system can accept as a name.
        "2130706433",
        "127.1",
    ] {
        let login = MailLogin {
            server: name.into(),
            ..login(&server, Security::Off, &password)
        };
        refusal(&public_only, &login).await;
    }
    let by_name = login(&server, Security::Off, &password);
    let error = refusal(&public_only, &by_name).await;
    assert!(matches!(error, MailboxError::Internal { .. }), "{error}");
    assert_eq!(server.heard().connections, 0);
    mailboxes(&server).open(&by_name).await.unwrap();
}

#[tokio::test]
async fn a_silent_server_is_given_up() {
    let password = random_password();
    let patience = Duration::from_millis(300);
    // Without a greeting, without an answer to STARTTLS, and without one to the
    // login.
    for silent_after in 0..3 {
        let server = Server::start(Behavior {
            silent_after: Some(silent_after),
            ..Behavior::new(Security::StartTls, format!("{USER} {password}"))
        });
        let server = server.await;
        let login = login(&server, Security::StartTls, &password);
        // The encryption itself needs its time, so only one step is short.
        let limit = match silent_after {
            2 => Duration::from_secs(3),
            _ => patience,
        };
        let mailboxes = mailboxes(&server).with_patience(limit);
        let error = refusal(&mailboxes, &login).await;
        assert!(matches!(error, MailboxError::Silent { .. }), "{error}");
    }
}

#[tokio::test]
async fn a_server_with_another_security_gets_no_login() {
    let password = random_password();
    for (security, asked) in [
        (Security::Off, Security::Tls),
        (Security::Tls, Security::Off),
        (Security::Tls, Security::StartTls),
    ] {
        let server = start(security, &password).await;
        let login = login(&server, asked, &password);
        let mailboxes = mailboxes(&server).with_patience(Duration::from_secs(2));
        refusal(&mailboxes, &login).await;
        assert_eq!(server.heard().logins, []);
    }
}

#[tokio::test]
async fn the_reason_of_the_server_is_kept_for_the_log() {
    let server = Server::start(Behavior {
        greeting: "* BYE too many connections",
        ..Behavior::new(Security::Off, String::new())
    });
    let server = server.await;
    let mut login = login(&server, Security::Off, &random_password());
    let error = refusal(&mailboxes(&server), &login).await.to_string();
    assert!(error.contains("too many connections"), "{error}");
    assert!(error.contains(&server.port.to_string()), "{error}");

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    login.port = listener.local_addr().unwrap().port();
    drop(listener);
    let error = refusal(&mailboxes(&server), &login).await.to_string();
    assert!(error.contains("the connection"), "{error}");

    login.server = "a\nWARN b".into();
    let error = refusal(&mailboxes(&server), &login).await.to_string();
    assert!(
        error.contains(r"a\nWARN b:") && !error.contains('\n'),
        "{error}"
    );
}
