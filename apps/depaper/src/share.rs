//! Asks whether the consumption folder answers, before the start touches it.
//!
//! It can be on a network share, and a call there can hang for hours. Such a call
//! cannot be stopped, so another process makes it. No thread can do that: the container
//! gives up root while the process has exactly one.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use depaper_config::{Environment, Files};
use depaper_storage::{is_of_the_network, try_to_write};
use rustix::io::Errno;

use crate::{consumption, container, own_folders};

/// The program calls itself with this word and the folder. Nobody else needs it.
pub const NAME: &str = "ask-folder";

/// How long the start waits for an answer. The start of the container asks three times.
const LIMIT: Duration = Duration::from_secs(3);

const LOOK: Duration = Duration::from_millis(10);

/// The exit code for a folder whose network is away. The reason is in the output.
const IS_AWAY: u8 = 3;

/// The processes that were too late. In a call that hangs, a process ends only when the
/// call does, also after a kill.
static LATE: Mutex<Vec<Child>> = Mutex::new(Vec::new());

/// What the other process has found out about a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Answer {
    /// It has passed all questions of the start.
    Good,
    /// Nobody can say anything about it now, for this reason.
    Away(String),
    /// It is missing or has a mistake, or there was no other process. The start has to
    /// find out.
    Unclear,
}

/// The answers, one for each folder.
static KNOWN: Mutex<Vec<(PathBuf, Answer)>> = Mutex::new(Vec::new());

/// Why nobody can say anything about this folder now.
pub fn away(folder: &Path) -> Option<String> {
    match answer(folder) {
        Answer::Away(reason) => Some(reason),
        Answer::Good | Answer::Unclear => None,
    }
}

/// Whether the start has no question about this folder, so that it does not touch it.
/// The next call there can hang, also after a good answer.
pub fn is_settled(folder: &Path) -> bool {
    answer(folder) != Answer::Unclear
}

/// The process asks once for each folder.
fn answer(folder: &Path) -> Answer {
    // Each change is complete at once.
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, answer)) = known.iter().find(|(path, _)| path == folder) {
        return answer.clone();
    }
    let answer = std::env::current_exe().and_then(|program| ask(&program, folder, LIMIT));
    let answer = answer.unwrap_or_else(|error| {
        tracing::debug!("cannot ask {folder:?} in another process: {error}");
        Answer::Unclear
    });
    known.push((folder.into(), answer.clone()));
    answer
}

/// The folder has given an answer, and then this error of the network. The rest of the start
/// leaves it alone.
pub fn lose(folder: &Path, error: &io::Error) {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known.retain(|(path, _)| path != folder);
    known.push((folder.into(), Answer::Away(error.to_string())));
}

fn ask(program: &Path, folder: &Path, limit: Duration) -> io::Result<Answer> {
    let mut child = Command::new(program)
        .arg(NAME)
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let end = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(Answer::Good);
            }
            if status.code() != Some(IS_AWAY.into()) {
                return Ok(Answer::Unclear);
            }
            let mut reason = String::new();
            if let Some(mut output) = child.stdout.take() {
                output.read_to_string(&mut reason)?;
            }
            return Ok(Answer::Away(reason));
        }
        if Instant::now() >= end {
            break;
        }
        sleep(LOOK);
    }
    let killed = child.kill();
    let mut late = LATE.lock().unwrap_or_else(PoisonError::into_inner);
    late.push(child);
    killed?;
    let reason = format!("no answer for {} seconds", limit.as_secs());
    Ok(Answer::Away(reason))
}

/// Lets a thread wait for the processes that were too late, so that nothing stays of
/// them. This is for the server, which has given up root by then. After the other steps
/// of the container, its first process does this.
pub fn collect() {
    let late = std::mem::take(&mut *LATE.lock().unwrap_or_else(PoisonError::into_inner));
    if !late.is_empty() {
        std::thread::spawn(move || {
            for mut child in late {
                let _ = child.wait();
            }
        });
    }
}

/// The other process. It has no log.
pub fn child_process(mut arguments: impl Iterator<Item = OsString>) -> ExitCode {
    let Some(folder) = arguments.next() else {
        return ExitCode::FAILURE;
    };
    // The question about the right to write is one for the user of the server.
    let environment = Environment::new(std::env::vars_os());
    if container::become_server(&environment).is_err() {
        return ExitCode::FAILURE;
    }
    let folder = Path::new(&folder);
    match look(folder) {
        Err(error) if is_away(&error) => {
            let _ = write!(io::stdout(), "{error}");
            ExitCode::from(IS_AWAY)
        }
        Ok(()) if is_apart(folder, environment) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// Whether it is no folder of Depaper. The start can know more than this process, because
/// root can read files with settings that nobody else can. So a mistake is no good answer.
fn is_apart(folder: &Path, environment: Environment) -> bool {
    let Ok(settings) = environment.load(Files::AllWithoutRoot).settings else {
        return false;
    };
    let choice = consumption::choice(&settings);
    choice.is_ok_and(|choice| {
        own_folders::check(&settings, &choice, consumption::FOLDER, folder).is_ok()
    })
}

fn look(folder: &Path) -> io::Result<()> {
    folder.read_dir()?.next().transpose()?;
    try_to_write(folder)
}

/// Whether this error says nothing about the settings of the folder.
pub fn is_away(error: &io::Error) -> bool {
    is_of_the_network(error) || Errno::from_io_error(error) == Some(Errno::STALE)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use rustix::process::{Pid, test_kill_process};

    use super::*;

    #[test]
    fn no_answer_is_an_answer_after_the_limit() {
        let place = tempfile::tempdir().unwrap();
        let program = |name: &str, script: &str| {
            let path = place.path().join(name);
            fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            path
        };
        let limit = Duration::from_secs(1);
        let ask = |program: &Path, folder: &str| ask(program, folder.as_ref(), limit);
        let checked = program("checked", "[ \"$1 $2\" = 'ask-folder /a b' ] || exit 1");
        assert_eq!(ask(&checked, "/a b").unwrap(), Answer::Good);
        // It has a mistake or has crashed, so the start has to look.
        assert_eq!(ask(&checked, "/other").unwrap(), Answer::Unclear);
        let lost = program("lost", "printf 'Host is down'; exit 3");
        let away = Answer::Away("Host is down".into());
        assert_eq!(ask(&lost, "/a").unwrap(), away);
        assert!(ask(&place.path().join("missing"), "/a").is_err());

        let hangs = program("hangs", "exec sleep 60");
        let start = Instant::now();
        let away = Answer::Away("no answer for 1 seconds".into());
        assert_eq!(ask(&hangs, "/a").unwrap(), away);
        assert!((limit..limit * 10).contains(&start.elapsed()));

        let late = Pid::from_child(LATE.lock().unwrap().last().unwrap());
        collect();
        while test_kill_process(late).is_ok() {
            assert!(start.elapsed() < limit * 20, "the process is still there");
            sleep(LOOK);
        }
    }

    /// A secret file that nobody can read has perhaps the place of the media folder.
    #[test]
    fn only_a_process_with_all_settings_gives_a_good_answer() {
        let place = tempfile::tempdir().unwrap();
        let media = place.path().join("media");
        let (inside, beside) = (
            media.join("documents/originals"),
            place.path().join("scans"),
        );
        for folder in [&inside, &beside] {
            fs::create_dir_all(folder).unwrap();
        }
        let is_apart = |folder: &Path, name: &str, value: &Path| {
            let variables = [(OsString::from(name), OsString::from(value))];
            is_apart(folder, Environment::new(variables))
        };
        assert!(is_apart(&beside, "PAPERLESS_MEDIA_ROOT", &media));
        assert!(!is_apart(&inside, "PAPERLESS_MEDIA_ROOT", &media));
        let unreadable = place.path().join("missing");
        assert!(!is_apart(&beside, "PAPERLESS_MEDIA_ROOT_FILE", &unreadable));
        assert!(!is_apart(&inside, "PAPERLESS_MEDIA_ROOT_FILE", &unreadable));
    }

    #[test]
    fn a_folder_with_a_mistake_gives_an_answer() {
        let place = tempfile::tempdir().unwrap();
        look(place.path()).unwrap();
        assert!(!is_away(&look(&place.path().join("missing")).unwrap_err()));
        for errno in [Errno::STALE, Errno::TIMEDOUT, Errno::NOTCONN] {
            assert!(is_away(&errno.into()), "{errno}");
        }
        for errno in [Errno::ACCESS, Errno::ROFS, Errno::IO, Errno::NOSPC] {
            assert!(!is_away(&errno.into()), "{errno}");
        }
    }
}
