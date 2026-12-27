//! The client against real mail servers. Each of them understands the standard in
//! its own way. `docs/mail.md` says how to start some of them.

#[path = "../../database/tests/common/password.rs"]
mod password;

use std::io::Write;

use depaper_mail::{MailLogin, MailboxError, Mailboxes, Password, Security};
use password::{random_password, reveals};

/// The servers with an account: `host port user password`, with commas between them.
fn logins(servers: &str) -> Vec<MailLogin> {
    let logins = servers.split(',').map(|server| {
        let parts: Vec<_> = server.split_whitespace().collect();
        let [host, port, user, password] = parts[..] else {
            panic!("a server has four parts");
        };
        MailLogin {
            server: host.into(),
            port: port.parse().unwrap(),
            security: Security::Off,
            user: user.into(),
            password: Password::new(password),
            is_token: false,
        }
    });
    logins.collect()
}

#[tokio::test]
#[ignore = "needs mail servers, see docs/mail.md"]
async fn every_server_accepts_a_right_login_and_refuses_others() {
    let Ok(servers) = std::env::var("DEPAPER_TEST_MAIL_SERVERS") else {
        // The test programs hide what `println!` writes in a test without an error.
        let words = "not tested: real mail servers, because DEPAPER_TEST_MAIL_SERVERS is not set";
        writeln!(std::io::stderr(), "{words}").unwrap();
        return;
    };
    let mailboxes = Mailboxes::new(None, true);
    for login in logins(&servers) {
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
