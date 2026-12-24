//! What needs no administrator: the first one from the settings, and commands
//! on the server for another one and for a new password.

use std::io::{IsTerminal, Write};

use anyhow::{Context, bail};
use clap::Args;
use depaper_config::Administrator;
use depaper_core::{Archive, FirstAdministrator, NewAdministrator, is_username, password_problem};
use tokio::task::spawn_blocking;

use crate::commands::{Maintenance, Work};

/// Create the administrator that the settings PAPERLESS_ADMIN_USER,
/// PAPERLESS_ADMIN_MAIL and PAPERLESS_ADMIN_PASSWORD describe, if there is no
/// superuser
#[derive(Args)]
pub struct FromSettings {}

impl Maintenance for FromSettings {
    const NAME: &'static str = "manage_superuser";

    async fn run(self, work: Work<'_>) -> anyhow::Result<()> {
        from_settings(work.archive, &work.settings.administrator).await
    }
}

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

/// Says who becomes the administrator. That is the first visitor, so nobody
/// should make a new server public before.
pub async fn explain_first_account(archive: &Archive) -> anyhow::Result<()> {
    if archive.is_new().await? {
        tracing::warn!(
            "this archive has no account yet; the first person who signs up at /accounts/signup/ \
             becomes the administrator, so do that before others can open the server, or run the \
             command createsuperuser"
        );
    }
    Ok(())
}

/// Create an account with all permissions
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
    #[arg(long = "noinput", visible_alias = "no-input")]
    no_input: bool,
}

impl Maintenance for NewSuperuser {
    const NAME: &'static str = "createsuperuser";

    async fn run(self, mut work: Work<'_>) -> anyhow::Result<()> {
        // After the answers, a signal does not end the command: nobody could
        // tell whether the account is there.
        let answers = self.answers(&work.settings.administrator);
        let left = "no account was created";
        let new = work.unless_stopped(answers, left).await?;
        create(work.archive, new).await
    }
}

impl NewSuperuser {
    /// The account that the command asks for, or that its options name.
    async fn answers(self, settings: &Administrator) -> anyhow::Result<NewAdministrator> {
        let Self {
            username,
            email,
            no_input,
        } = self;
        if !no_input {
            let hint = "; use --noinput";
            return ask(hint, move |person| new_account(person, username, email)).await;
        }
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
    }
}

/// Creates another superuser. It is the way back when no administrator can sign
/// in.
async fn create(archive: &Archive, new: NewAdministrator) -> anyhow::Result<()> {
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

/// Give a user another password. The sessions of the user end
#[derive(Args)]
pub struct NewPassword {
    /// The name that the user signs in with
    username: String,
}

impl Maintenance for NewPassword {
    const NAME: &'static str = "changepassword";

    async fn run(self, mut work: Work<'_>) -> anyhow::Result<()> {
        let Some(user) = work.archive.user_named(&self.username).await? else {
            bail!("there is no user `{}`", self.username);
        };
        let texts = [user.username.clone(), user.email];
        let answer = ask("", move |person| {
            let texts = [texts[0].as_str(), &texts[1]];
            password(person, "New password", &texts)
        });
        let left = "the password stays as it was";
        let password = work.unless_stopped(answer, left).await?;
        work.archive.replace_password(user.id, password).await?;
        tracing::info!("the user `{}` has a new password", user.username);
        if !user.is_active {
            tracing::warn!(
                "`{}` still cannot sign in, because the account is not active",
                user.username
            );
        }
        Ok(())
    }
}

/// Asks the person at the terminal. `hint` says what works without one.
async fn ask<T: Send + 'static>(
    hint: &str,
    questions: impl FnOnce(&mut Terminal) -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    if !std::io::stdin().is_terminal() {
        bail!("there is no terminal to ask for the password{hint}");
    }
    spawn_blocking(move || questions(&mut Terminal)).await?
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
            bail!("the input ended, and nothing was changed");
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

fn new_account(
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
    let password = password(person, "Password", &[&username, &email])?;
    Ok(NewAdministrator {
        username,
        email,
        password: Some(password),
    })
}

/// Asks twice for a password, and once more whether a weak one is meant. It
/// should not be like one of the `texts`.
fn password(person: &mut impl Person, name: &str, texts: &[&str]) -> anyhow::Result<String> {
    loop {
        let password = person.secret(&format!("{name}: "))?;
        if password.is_empty() {
            person.tell("The password cannot be empty.");
            continue;
        }
        if person.secret(&format!("{name} again: "))? != password {
            person.tell("The two passwords are different.");
            continue;
        }
        let Some(problem) = password_problem(&password, texts) else {
            return Ok(password);
        };
        person.tell(&problem.to_string());
        let answer = person.answer("Use this password anyway? [y/N] ")?;
        if ["y", "yes"].contains(&answer.to_lowercase().as_str()) {
            return Ok(password);
        }
    }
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
        let new = new_account(&mut person, None, None).unwrap();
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
        let new = new_account(&mut person, Some("ben".into()), Some(String::new())).unwrap();
        assert_eq!(new.password.as_deref(), Some(weak));
    }
}
