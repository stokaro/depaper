//! The two ways to an administrator without another administrator: from the
//! settings, and with a command on the server.

use std::io::{IsTerminal, Write};

use anyhow::{Context, bail};
use clap::Args;
use depaper_config::Administrator;
use depaper_core::{Archive, FirstAdministrator, NewAdministrator, is_username, password_problem};
use tokio::task::spawn_blocking;

/// Creates the administrator of a new installation, or says why not. The start
/// of the server goes on in both cases.
pub async fn from_settings(archive: &Archive, settings: &Administrator) -> anyhow::Result<()> {
    // The sign-in ignores spaces around a name too.
    let name = settings.name.as_deref().unwrap_or("admin").trim();
    let Some(password) = &settings.password else {
        tracing::warn!(
            "no administrator was created, because PAPERLESS_ADMIN_PASSWORD is not set; set it, \
             or run the command createsuperuser"
        );
        return Ok(());
    };
    let new = NewAdministrator {
        username: name.into(),
        email: settings.mail_address.clone(),
        password: Some(password.expose().into()),
    };
    let result = archive.create_first_administrator(new).await;
    match result.context("cannot create the administrator from PAPERLESS_ADMIN_USER")? {
        FirstAdministrator::Created => {
            tracing::info!("created the administrator `{name}`");
            if !is_username(name) {
                tracing::warn!(
                    "the name `{name}` works, but new users can only have letters, digits, and \
                     @ . + - _ in their names; better change it in the settings of the user"
                );
            }
        }
        FirstAdministrator::NameExists => tracing::info!(
            "no administrator was created, because the user `{name}` exists; Depaper does not \
             change an existing account"
        ),
        FirstAdministrator::SuperuserExists => {
            tracing::info!("no administrator was created, because there is a superuser");
        }
    }
    Ok(())
}

#[derive(Args)]
pub struct NewSuperuser {
    /// The name to sign in with
    #[arg(long)]
    username: Option<String>,
    /// The mail address
    #[arg(long)]
    email: Option<String>,
    /// Do not ask anything. The password comes from the variable
    /// DJANGO_SUPERUSER_PASSWORD or PAPERLESS_ADMIN_PASSWORD. Without both,
    /// nobody can sign in with a password
    #[arg(long = "noinput")]
    no_input: bool,
}

/// The account that the command asks for, or that its options name.
pub async fn answers(
    new: &NewSuperuser,
    settings: &Administrator,
) -> anyhow::Result<NewAdministrator> {
    let (username, email) = (new.username.clone(), new.email.clone());
    if new.no_input {
        let Some(username) = username else {
            bail!("--noinput needs --username");
        };
        let password = settings.password_for_command.as_ref();
        let password = password.or(settings.password.as_ref());
        Ok(NewAdministrator {
            username,
            email: email.unwrap_or_default(),
            password: password.map(|password| password.expose().into()),
        })
    } else {
        if !std::io::stdin().is_terminal() {
            bail!("there is no terminal to ask for the password; use --noinput");
        }
        spawn_blocking(move || ask(&mut Terminal, username, email)).await?
    }
}

/// Creates another superuser. It is the way back when no administrator can sign
/// in.
pub async fn create(archive: &Archive, new: NewAdministrator) -> anyhow::Result<()> {
    let name = new.username.clone();
    let has_password = new.password.is_some();
    archive
        .create_administrator(new)
        .await
        .with_context(|| format!("cannot create the superuser `{name}`"))?;
    tracing::info!("created the superuser `{name}`");
    if !has_password {
        tracing::warn!("nobody can sign in as `{name}` with a password, because none was given");
    }
    Ok(())
}

/// Somebody who answers questions.
trait Person {
    fn answer(&mut self, question: &str) -> anyhow::Result<String>;
    /// The answer is not visible.
    fn secret(&mut self, question: &str) -> anyhow::Result<String>;
    fn tell(&mut self, text: &str);
}

struct Terminal;

impl Person for Terminal {
    fn answer(&mut self, question: &str) -> anyhow::Result<String> {
        eprint!("{question}");
        std::io::stderr().flush()?;
        let mut answer = String::new();
        if std::io::stdin().read_line(&mut answer)? == 0 {
            bail!("the input ended, and no account was created");
        }
        Ok(answer.trim().into())
    }

    fn secret(&mut self, question: &str) -> anyhow::Result<String> {
        Ok(rpassword::prompt_password(question)?)
    }

    fn tell(&mut self, text: &str) {
        eprintln!("{text}");
    }
}

fn ask(
    person: &mut impl Person,
    username: Option<String>,
    email: Option<String>,
) -> anyhow::Result<NewAdministrator> {
    let username = match username {
        Some(username) => username,
        None => person.answer("User name: ")?,
    };
    let email = match email {
        Some(email) => email,
        None => person.answer("Mail address: ")?,
    };
    let password = loop {
        let password = person.secret("Password: ")?;
        if password.is_empty() {
            person.tell("The password cannot be empty.");
            continue;
        }
        if person.secret("Password again: ")? != password {
            person.tell("The two passwords are different.");
            continue;
        }
        let Some(problem) = password_problem(&password, &[&username, &email]) else {
            break password;
        };
        person.tell(problem);
        let answer = person.answer("Use this password anyway? [y/N] ")?;
        if ["y", "yes"].contains(&answer.to_lowercase().as_str()) {
            break password;
        }
    };
    Ok(NewAdministrator {
        username,
        email,
        password: Some(password),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    /// Gives prepared answers, and remembers what was visible.
    struct Script {
        answers: VecDeque<String>,
        visible: String,
    }

    impl Script {
        fn new(answers: &[&str]) -> Self {
            Self {
                answers: answers.iter().map(ToString::to_string).collect(),
                visible: String::new(),
            }
        }

        fn next(&mut self, question: &str) -> anyhow::Result<String> {
            self.tell(question);
            self.answers.pop_front().context("no answer is left")
        }
    }

    impl Person for Script {
        fn answer(&mut self, question: &str) -> anyhow::Result<String> {
            let answer = self.next(question)?;
            self.tell(&answer);
            Ok(answer)
        }

        fn secret(&mut self, question: &str) -> anyhow::Result<String> {
            self.next(question)
        }

        fn tell(&mut self, text: &str) {
            self.visible += text;
            self.visible.push('\n');
        }
    }

    #[test]
    fn a_weak_password_needs_a_confirmation() {
        let good = uuid::Uuid::new_v4().to_string();
        let weak = &good[1..6];
        let mut person = Script::new(&[
            "anna",
            "a@example.org",
            "",
            weak,
            &good,
            weak,
            weak,
            "",
            &good,
            &good,
        ]);
        let new = ask(&mut person, None, None).unwrap();
        assert_eq!(
            (new.username.as_str(), new.email.as_str()),
            ("anna", "a@example.org")
        );
        assert_eq!(new.password.as_deref(), Some(good.as_str()));
        assert!(person.answers.is_empty());
        assert!(
            person.visible.contains("at least 8 characters"),
            "{}",
            person.visible
        );
        assert!(!person.visible.contains(weak), "{}", person.visible);

        let mut person = Script::new(&[weak, weak, "Y"]);
        let new = ask(&mut person, Some("ben".into()), Some(String::new())).unwrap();
        assert_eq!(new.password.as_deref(), Some(weak));
    }
}
