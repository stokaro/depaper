//! The form of a line, and which messages get into the files.
//!
//! ```text
//! [2026-12-22 17:50:12,201] [WARNING] [paperless.consumer] [1f0c2d3e] the message
//! ```

use std::borrow::Cow;
use std::fmt::{self, Write};

use jiff::ZonedDateTime;
use tracing::field::{Field, Visit};
use tracing::{Level, Metadata};

use crate::Log;

/// The name of the span around the work on a background task. It has the field `id`.
pub const TASK: &str = "task";

/// How much of the ID of a task is in each line.
pub const SHORT_ID: usize = 8;

/// What stands before each further line of a message. So no text of a stranger, such as the
/// name of a file, can look like a message of its own.
const MORE: &str = "\n    ";

/// The source of the failed sign-ins. A filter such as fail2ban blocks the address that one of
/// its lines names, and finds it between two backticks.
const SIGN_INS: &str = "paperless.auth";

/// Whether the files get this message. Everybody who reads them sees it, so a library does
/// not decide about that: only the crates of Depaper write what is less than a warning. This
/// goes by the name of the crate, and a new library is quiet by itself.
pub fn is_wanted(metadata: &Metadata<'_>) -> bool {
    let most = match own_crate(metadata) {
        Some(_) => Level::DEBUG,
        None => Level::WARN,
    };
    metadata.is_event() && *metadata.level() <= most || is_task(metadata)
}

/// Whether this is the span that names the task.
pub(crate) fn is_task(metadata: &Metadata<'_>) -> bool {
    metadata.is_span() && metadata.name() == TASK && own_crate(metadata).is_some()
}

/// The name of a crate of Depaper without `depaper_`, and the module in it.
fn own_crate<'a>(metadata: &Metadata<'a>) -> Option<(&'a str, &'a str)> {
    let mut parts = metadata.module_path()?.split("::");
    let name = match parts.next()? {
        "depaper" => "server",
        name => name.strip_prefix("depaper_")?,
    };
    Some((name, parts.next().unwrap_or_default()))
}

/// The log of a message, and the name of its source. `docs/logs.md` promises some of the
/// names, because other programs look for them.
fn source<'a>(metadata: &Metadata<'a>) -> (Log, Cow<'a, str>) {
    let target = metadata.target();
    let source: Cow<'a, str> = match own_crate(metadata) {
        Some(_) if target.starts_with("paperless.") => target.into(),
        Some(("consumption", _) | ("core", "import")) => "paperless.consumer".into(),
        Some(("mail", "mailer")) => "paperless.mailer".into(),
        Some(("mail", _) | ("core", "mails" | "mail_account") | ("server", "mail")) => {
            "paperless.mail".into()
        }
        Some(("http", _)) => "paperless.web".into(),
        Some(("core", module)) if !module.is_empty() => format!("paperless.{module}").into(),
        Some((name, _)) => format!("paperless.{name}").into(),
        None => target.replace("::", ".").into(),
    };
    let log = match &*source {
        "paperless.mail" => Log::Mail,
        "paperless.tasks" => Log::Tasks,
        _ => Log::Application,
    };
    (log, source)
}

/// Whether this is a line about a failed sign-in.
pub(crate) fn is_sign_in(metadata: &Metadata<'_>) -> bool {
    metadata.target() == SIGN_INS && own_crate(metadata).is_some()
}

/// The start of a line.
pub(crate) fn prefix(
    time: &ZonedDateTime,
    metadata: &Metadata<'_>,
    task: Option<&str>,
) -> (Log, String) {
    let (log, source) = source(metadata);
    let level = match *metadata.level() {
        Level::ERROR => "ERROR",
        Level::WARN => "WARNING",
        Level::INFO => "INFO",
        _ => "DEBUG",
    };
    let time = time.strftime("%Y-%m-%d %H:%M:%S,%3f");
    let mut prefix = format!("[{time}] [{level}] [{source}] ");
    if let Some(task) = task {
        let _ = write!(prefix, "[{task}] ");
    }
    (log, prefix)
}

/// The text of a message with its own end of the line, and without characters that a program
/// or a terminal would follow. Only a failed sign-in keeps its backticks. The name of a tag
/// or of a file can have the words of one, and somebody could get another address blocked.
pub(crate) fn text(message: &str, is_sign_in: bool) -> String {
    let mut text = String::with_capacity(message.len() + 1);
    for character in message.trim_end().chars() {
        match character {
            '\n' => text.push_str(MORE),
            '\t' => text.push(character),
            '`' if !is_sign_in => text.push('\''),
            // Some programs begin a new line at the last two.
            _ if character.is_control() || matches!(character, '\u{2028}' | '\u{2029}') => {
                text.extend(character.escape_default());
            }
            _ => text.push(character),
        }
    }
    text.push('\n');
    text
}

/// Collects the message and its fields: `a task succeeded seconds=1.5`.
#[derive(Default)]
pub(crate) struct Words {
    message: String,
    fields: String,
}

impl Words {
    pub fn joined(self) -> String {
        match self.message.is_empty() {
            true => self.fields.trim_start().to_owned(),
            false => self.message + &self.fields,
        }
    }
}

impl Visit for Words {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        let _ = match field.name() {
            "message" => write!(self.message, "{value:?}"),
            name => write!(self.fields, " {name}={value:?}"),
        };
    }
}

/// Takes the short ID of the task from its span.
#[derive(Default)]
pub(crate) struct TaskId(pub Option<String>);

impl Visit for TaskId {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "id" {
            self.0 = Some(value.chars().take(SHORT_ID).collect());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.record_str(field, &format!("{value:?}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_has_one_beginning() {
        let forged = "a file\n[2026-01-01 00:00:00,000] [INFO] [paperless.auth] Login failed\r\n";
        assert_eq!(
            text(forged, false),
            "a file\n    [2026-01-01 00:00:00,000] [INFO] [paperless.auth] Login failed\n"
        );
        let strange = text("a\u{1b}[2J\rb\u{2028}c\td  ", true);
        assert_eq!(strange, "a\\u{1b}[2J\\rb\\u{2028}c\td\n");
        assert_eq!(text("Größe 5 €", false), "Größe 5 €\n");
    }

    #[test]
    fn only_a_sign_in_has_the_mark_that_filters_look_for() {
        let words = "Login failed for user `admin` from IP `203.0.113.99`.";
        assert_eq!(text(words, true), format!("{words}\n"));
        let other = text(&format!("the tag {words:?} fits"), false);
        assert!(other.contains("IP '203.0.113.99'"), "{other}");
    }
}
