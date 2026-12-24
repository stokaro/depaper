//! The content of a secret file never appears in the log, whatever the message
//! is about: somebody can name the wrong file.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::fmt::{self, Write};

/// No message shows them. To hide them in other places could tell what they
/// are: a password is often the same word as the user or the database.
const PASSWORDS: [&str; 4] = [
    "PAPERLESS_DBPASS",
    "PAPERLESS_ADMIN_PASSWORD",
    "PAPERLESS_EMAIL_HOST_PASSWORD",
    "DJANGO_SUPERUSER_PASSWORD",
];

/// A database cuts a long name before it repeats it in a message. PostgreSQL
/// keeps 63 bytes, and perhaps not the last character of them, and MariaDB keeps
/// more.
const SHORTEST_CUT: usize = 60;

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
        while let Some((start, length, one)) = self.next(message, done) {
            shown.push_str(&message[done..start]);
            let _ = write!(shown, "[content of {}_FILE]", one.name);
            done = start + length;
        }
        if done == 0 {
            return message.into();
        }
        shown.push_str(&message[done..]);
        shown.into()
    }

    /// The next place with its length.
    fn next(&self, message: &str, from: usize) -> Option<(usize, usize, &Text)> {
        let places = self.0.iter().filter_map(|one| {
            let mut places = message[from..].match_indices(one.start());
            places.find_map(|(start, _)| {
                let start = from + start;
                let length = one.common_length(&message[start..])?;
                one.is_alone(message, start, length)
                    .then_some((start, length, one))
            })
        });
        places.min_by_key(|(start, length, _)| (*start, Reverse(*length)))
    }
}

/// No type of a file has a longer name.
const LONGEST_ENDING: usize = 8;

impl Text {
    /// The database can have the name `paperless`. That is no reason to hide a
    /// part of `paperless-ngx` or of `/usr/src/paperless/data`.
    /// The same is true for the end of `schedule.db`, if the server is `db`.
    fn is_alone(&self, message: &str, start: usize, length: usize) -> bool {
        let is_word = |one: Option<char>| {
            one.is_some_and(|one| one.is_alphanumeric() || ['-', '_'].contains(&one))
        };
        let before = &message[..start];
        let after = message[start + length..].chars().next();
        let is_folder = before.ends_with('/') && !before.ends_with("//") && after == Some('/');
        let is_ending = self.text.len() <= LONGEST_ENDING
            && self.text.bytes().all(|byte| byte.is_ascii_alphanumeric())
            && before
                .strip_suffix('.')
                .is_some_and(|name| is_word(name.chars().next_back()));
        !is_word(before.chars().next_back()) && !is_word(after) && !is_folder && !is_ending
    }

    /// The part that is in a message also after a cut.
    fn start(&self) -> &str {
        &self.text[..self.text.floor_char_boundary(SHORTEST_CUT)]
    }

    /// How much of the text is at the start of the message, if it is enough.
    fn common_length(&self, message: &str) -> Option<usize> {
        let pairs = self.text.chars().zip(message.chars());
        let common = pairs.take_while(|(one, other)| one == other);
        let length: usize = common.map(|(one, _)| one.len_utf8()).sum();
        (length >= self.start().len()).then_some(length)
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
            "PAPERLESS_EMAIL_HOST_PASSWORD",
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

    /// PostgreSQL and MariaDB cut names at their own limits.
    #[test]
    fn a_long_content_is_hidden_also_without_its_end() {
        let key: String = std::iter::repeat_with(|| uuid::Uuid::new_v4().simple().to_string())
            .take(4)
            .collect();
        for (name, length) in [("PAPERLESS_DBNAME", 64), ("PAPERLESS_DBUSER", 128)] {
            let mut hidden = Hidden::default();
            hidden.add(name, &key[..length]);
            for cut in [63, 64, 80, 100, 128]
                .into_iter()
                .filter(|cut| *cut <= length)
            {
                let message = format!("FATAL: \"{}\" does not exist", &key[..cut]);
                let expected = format!("FATAL: \"[content of {name}_FILE]\" does not exist");
                assert_eq!(hidden.hide(&message), expected, "{cut} of {length}");
            }
        }
        // The cut never goes through a letter, so there can be fewer bytes.
        let mut hidden = Hidden::default();
        let long = "\u{1f512}".repeat(20);
        hidden.add("PAPERLESS_DBNAME", &long);
        let message = format!("'{}'", &long[..60]);
        assert_eq!(
            hidden.hide(&message),
            "'[content of PAPERLESS_DBNAME_FILE]'"
        );
        // A short word is no reason to hide the start of another one.
        hidden.add("PAPERLESS_DBNAME", "paperless");
        assert_eq!(hidden.hide("paper less"), "paper less");
    }

    /// This is a file of paperless-ngx whose lock Depaper looks at.
    #[test]
    fn the_type_of_a_file_is_not_hidden() {
        let mut hidden = Hidden::default();
        hidden.add("PAPERLESS_DBHOST", "db");
        let message = "it has locked /data/celerybeat-schedule.db";
        assert_eq!(hidden.hide(message), message);
        let shown = "[content of PAPERLESS_DBHOST_FILE]";
        for (message, expected) in [
            ("no answer from db.", format!("no answer from {shown}.")),
            ("ends with .db", format!("ends with .{shown}")),
            ("'db.table'", format!("'{shown}.table'")),
        ] {
            assert_eq!(hidden.hide(message), expected);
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
