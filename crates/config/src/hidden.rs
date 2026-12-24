//! The content of a secret file never appears in the log, whatever the message
//! is about: somebody can name the wrong file.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::fmt::{self, Write};

/// No message shows them. To hide them in other places could tell what they
/// are: a password is often the same word as the user or the database.
const PASSWORDS: [&str; 3] = [
    "PAPERLESS_DBPASS",
    "PAPERLESS_ADMIN_PASSWORD",
    "DJANGO_SUPERUSER_PASSWORD",
];

/// The texts from secret files that a message could show.
#[derive(Clone, Default)]
pub struct Hidden(Vec<Text>);

#[derive(Clone, PartialEq, Eq)]
struct Text {
    text: String,
    /// The setting that has the text.
    name: String,
}

impl Hidden {
    /// Remembers a value of the setting `name`.
    pub(crate) fn add(&mut self, name: &str, text: &str) {
        if PASSWORDS.contains(&name) {
            return;
        }
        let text = text.trim();
        // Many messages have a path in this form.
        let quoted = format!("{text:?}");
        for text in [text, &quoted[1..quoted.len() - 1]] {
            let one = Text {
                text: text.into(),
                name: name.into(),
            };
            if !text.is_empty() && !self.0.contains(&one) {
                self.0.push(one);
            }
        }
    }

    /// Puts the name of the variable in the place of each content.
    pub fn hide<'m>(&self, message: &'m str) -> Cow<'m, str> {
        let mut shown = String::new();
        let mut done = 0;
        while let Some((start, one)) = self.next(message, done) {
            shown.push_str(&message[done..start]);
            let _ = write!(shown, "[content of {}_FILE]", one.name);
            done = start + one.text.len();
        }
        if done == 0 {
            return message.into();
        }
        shown.push_str(&message[done..]);
        shown.into()
    }

    fn next(&self, message: &str, from: usize) -> Option<(usize, &Text)> {
        let places = self.0.iter().filter_map(|one| {
            let mut places = message[from..].match_indices(&one.text);
            let (start, _) = places.find(|(start, _)| one.is_alone(message, from + start))?;
            Some((from + start, one))
        });
        places.min_by_key(|(start, one)| (*start, Reverse(one.text.len())))
    }
}

impl Text {
    /// The database can have the name `paperless`. That is no reason to hide a
    /// part of `paperless-ngx` or of `/usr/src/paperless/data`.
    fn is_alone(&self, message: &str, start: usize) -> bool {
        let is_word = |one: Option<char>| {
            one.is_some_and(|one| one.is_alphanumeric() || ['-', '_'].contains(&one))
        };
        let before = &message[..start];
        let after = message[start + self.text.len()..].chars().next();
        let is_folder = before.ends_with('/') && !before.ends_with("//") && after == Some('/');
        !is_word(before.chars().next_back()) && !is_word(after) && !is_folder
    }
}

impl fmt::Debug for Hidden {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[hidden]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::SETTINGS;

    /// Somebody can name the file of a password for any setting. This also holds
    /// for a new one.
    #[test]
    fn no_setting_shows_the_content_of_its_secret_file() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("secret");
        let secret = uuid::Uuid::new_v4().simple().to_string();
        for text in [secret.clone(), format!("{secret}+eng={secret},{secret}")] {
            std::fs::write(&file, text).unwrap();
            for setting in SETTINGS {
                let variable = format!("{}_FILE", setting.name).into();
                let loaded = crate::load([
                    ("PAPERLESS_DBHOST".into(), "db".into()),
                    (variable, file.clone().into()),
                ]);
                let problems = loaded.settings.map(drop);
                let texts = (loaded.usable, problems, loaded.warnings, loaded.notes);
                let shown = format!("{texts:?}");
                let shown = loaded.hidden.hide(&shown);
                assert!(!shown.contains(&secret), "{}: {shown}", setting.name);
            }
        }
    }

    /// The mark would tell the password: it is the name of the database.
    #[test]
    fn a_password_does_not_change_other_words() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("password");
        let word = uuid::Uuid::new_v4().simple().to_string();
        std::fs::write(&file, &word).unwrap();
        for name in [
            "PAPERLESS_DBPASS",
            "PAPERLESS_ADMIN_PASSWORD",
            "DJANGO_SUPERUSER_PASSWORD",
        ] {
            let loaded = crate::load([
                ("PAPERLESS_DBHOST".into(), "db".into()),
                (format!("{name}_FILE").into(), file.clone().into()),
            ]);
            assert!(!format!("{:?}", loaded.usable).contains(&word), "{name}");
            assert_eq!(loaded.hidden.hide(&word), word, "{name}");
        }
    }

    #[test]
    fn only_the_whole_content_is_hidden() {
        let mut hidden = Hidden::default();
        for (name, text) in [
            ("PAPERLESS_DBNAME", "paperless"),
            ("PAPERLESS_DBHOST", "db"),
            ("PAPERLESS_DATA_DIR", "/run/a \"b\"/db\n"),
        ] {
            hidden.add(name, text);
        }
        for (message, expected) in [
            (
                "paperless on db:5432 as user paperless-ngx",
                "[content of PAPERLESS_DBNAME_FILE] on [content of PAPERLESS_DBHOST_FILE]:5432 \
                 as user paperless-ngx",
            ),
            (
                "postgres://db/paperless",
                "postgres://[content of PAPERLESS_DBHOST_FILE]/[content of PAPERLESS_DBNAME_FILE]",
            ),
            ("/usr/src/paperless/data", "/usr/src/paperless/data"),
            (
                "/run/a \"b\"/db/db.sqlite3",
                "[content of PAPERLESS_DATA_DIR_FILE]/[content of PAPERLESS_DBHOST_FILE].sqlite3",
            ),
            (
                r#"the folder "/run/a \"b\"/db" is"#,
                "the folder \"[content of PAPERLESS_DATA_DIR_FILE]\" is",
            ),
            ("", ""),
        ] {
            assert_eq!(hidden.hide(message), expected);
        }
    }
}
