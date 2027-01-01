//! What a test run leaves behind, so that somebody can look for its secrets in there.
//!
//! `cargo xtask check` names a folder in the variable [`FOLDER`]. The tests note each
//! password, token and key that they make, and keep what the servers say: their logs and
//! their answers. At the end, `cargo xtask` looks for each secret in all of these texts.
//! Without the variable, nobody writes anything.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

/// The variable with the folder for the records.
pub const FOLDER: &str = "DEPAPER_TEST_RECORDS";

/// The names of these files begin like this. Each process has its own ones.
pub const SECRETS: &str = "secrets-";
/// Secrets that a test has put into a text on purpose, each after the name of the place.
pub const PLANTED: &str = "planted-";

/// Shorter texts are in a log by chance, for example the codes of an authenticator app.
pub const SHORTEST: usize = 16;

/// Where a text comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The messages of a server inside a test program.
    Messages,
    /// What the program `depaper` writes on the console.
    Console,
    /// The log files of the program `depaper`.
    LogFiles,
    /// The answers of the API, with the results of the tasks.
    Answers,
}

impl Place {
    pub const ALL: [Self; 4] = [Self::Messages, Self::Console, Self::LogFiles, Self::Answers];

    /// The start of the names of the files with these texts.
    pub fn name(self) -> &'static str {
        match self {
            Self::Messages => "messages-",
            Self::Console => "console-",
            Self::LogFiles => "log-files-",
            Self::Answers => "answers-",
        }
    }
}

static FOLDER_OF_RUN: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    let folder = PathBuf::from(std::env::var_os(FOLDER).filter(|folder| !folder.is_empty())?);
    fs::create_dir_all(&folder).expect("the folder for the records of the tests");
    Some(folder)
});

static FILES: Mutex<BTreeMap<&str, File>> = Mutex::new(BTreeMap::new());

/// Whether somebody looks at the records later.
pub fn is_on() -> bool {
    FOLDER_OF_RUN.is_some()
}

fn append(start: &'static str, text: &[u8]) {
    let Some(folder) = &*FOLDER_OF_RUN else {
        return;
    };
    let mut files = FILES.lock().unwrap_or_else(PoisonError::into_inner);
    let file = files.entry(start).or_insert_with(|| {
        let path = folder.join(format!("{start}{}.txt", std::process::id()));
        let file = File::options().create(true).append(true).open(path);
        file.expect("a file for the records of the tests")
    });
    file.write_all(text).expect("the records of the tests");
}

/// Notes a password, a token or a key of this run. No log and no answer may have it. A text
/// that is too short is left out.
pub fn secret(secret: &str) {
    if secret.len() >= SHORTEST {
        append(SECRETS, format!("{secret}\n").as_bytes());
    }
}

/// Notes a text that the test is about to put at this place on purpose, as if it were a
/// secret. So the search shows that it reads this place, and finds what is there.
pub fn plant(place: Place, secret: &str) {
    assert!(secret.len() >= SHORTEST, "the planted text is too short");
    append(PLANTED, format!("{}\t{secret}\n", place.name()).as_bytes());
}

/// Keeps a text of a server.
pub fn keep(place: Place, text: &[u8]) {
    if is_on() {
        append(place.name(), &[text, b"\n"].concat());
    }
}

/// Keeps the log files in this folder and below it. The folder of a test disappears with the
/// test, so its helper calls this before.
pub fn keep_log_files(folder: &Path) {
    if !is_on() {
        return;
    }
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        // Nobody follows a link out of the folder.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            keep_log_files(&path);
        } else if is_log(&path)
            && let Ok(text) = fs::read(&path)
        {
            keep(Place::LogFiles, &text);
        }
    }
}

/// `paperless.log`, and the older `paperless.log.1`.
fn is_log(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let (start, end) = name.rsplit_once(".log").unwrap_or_default();
    let is_number = |end: &str| end.bytes().all(|sign| sign.is_ascii_digit());
    !start.is_empty() && end.strip_prefix('.').map_or(end.is_empty(), is_number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_log_files_count_too() {
        for name in ["paperless.log", "mail.log.1", "a.log.20"] {
            assert!(is_log(Path::new(name)), "{name}");
        }
        for name in [".log", "paperless.logs", "a.log.b", "a.txt", "log"] {
            assert!(!is_log(Path::new(name)), "{name}");
        }
    }
}
