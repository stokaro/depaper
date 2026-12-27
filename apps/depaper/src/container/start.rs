//! The first program of the container. It prepares the user and the folders, runs
//! the scripts of the owner, and becomes the server, or the command that
//! somebody gave to the container. The image needs no shell for this.

use std::ffi::OsString;
use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus, Stdio};
use std::time::Duration;

use anyhow::{Context, bail};
use depaper_config::Environment;
use rustix::process::{Pid, Signal, geteuid, kill_process};

use super::{Owner, START_SCRIPTS, as_root, differences};
use crate::commands::StopSignal;
use crate::{log, stop_signal};

/// The image calls it by this name.
pub const NAME: &str = "start-container";

/// The user in `/etc/passwd` and the group in `/etc/group` of the image.
const USER: &str = "paperless";

/// A script that runs so long gets a line in the log.
const LONG: Duration = Duration::from_secs(60);

/// The bash of Oils then writes the command that ends a script with `set -e`. The one
/// of GNU, which the image on Debian has, does not know the option.
const NAME_THE_END: [&str; 2] = ["-O", "verbose_errexit"];

/// Where a script that may not work with the bash of Oils finds the usual one.
const WAY_OUT: &str =
    "https://github.com/stokaro/depaper/blob/main/docs/image.md#the-image-on-debian";

/// What a process returns that ended with the signal to stop.
const STOPPED: u8 = 143;

/// What the container shall become.
#[derive(Debug, PartialEq)]
enum Purpose {
    Server,
    /// It changes nothing, and does the check before the start itself.
    Check,
    Other,
}

impl Purpose {
    fn of(words: &[OsString]) -> Self {
        let words: Vec<_> = words.iter().map(|word| word.to_str()).collect();
        match words[..] {
            [Some("depaper"), Some("serve")] => Self::Server,
            [Some("depaper"), Some("check")] => Self::Check,
            [Some("python3"), Some(file), Some("check")]
                if Path::new(file).ends_with("manage.py") =>
            {
                Self::Check
            }
            _ => Self::Other,
        }
    }
}

/// Runs the start. It comes back only if there is no server and no command.
pub fn run(words: impl Iterator<Item = OsString>) -> ExitCode {
    log::start(false);
    log::without_files();
    let mut words: Vec<_> = words.collect();
    if words.is_empty() {
        words = vec!["depaper".into(), "serve".into()];
    }
    match start(&words) {
        Ok(code) => code,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn start(words: &[OsString]) -> anyhow::Result<ExitCode> {
    let environment = Environment::new(std::env::vars_os());
    if geteuid().is_root() {
        match environment.container() {
            Ok(container) => name_user(Path::new("/etc"), Owner::from(container.user)),
            Err(error) => {
                // The check names this mistake together with all others.
                let mut check = Command::new(std::env::current_exe()?);
                let status = check.args(["check-start", "--server"]).status()?;
                return match status.success() {
                    true => Err(error.into()),
                    false => Ok(ExitCode::FAILURE),
                };
            }
        }
    }
    let ended = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the runtime of the program")?
        .block_on(prepare(Purpose::of(words), environment))?;
    if let Some(code) = ended {
        return Ok(code);
    }
    let name = &words[0];
    let error = Command::new(name).args(&words[1..]).exec();
    // A shell has these codes for the two cases.
    tracing::error!("cannot start {name:?}: {error}");
    let is_missing = error.kind() == ErrorKind::NotFound;
    Ok(ExitCode::from(if is_missing { 127 } else { 126 }))
}

/// Everything before the server or the command. If the result is a code, the
/// container ends with it.
async fn prepare(purpose: Purpose, environment: Environment) -> anyhow::Result<Option<ExitCode>> {
    let mut steps = Steps {
        program: std::env::current_exe().context("cannot find the program")?,
        stop: stop_signal().context("cannot receive signals")?,
    };
    // Nothing changes in the folders before the check: another program can use
    // them at this moment, or a volume is missing. A command can be the way out,
    // so it runs all the same.
    match purpose {
        Purpose::Check => Ok(None),
        Purpose::Other => {
            match steps.own(&["check-start"]).await? {
                End::Good => match steps.own(&["prepare-folders"]).await? {
                    End::Stopped => return Ok(Some(STOPPED.into())),
                    End::Good | End::Bad(_) => {}
                },
                End::Bad(_) => {
                    tracing::warn!("the folders and the owners of the files stay as they are");
                }
                End::Stopped => return Ok(Some(STOPPED.into())),
            }
            Ok(None)
        }
        Purpose::Server => {
            for step in [&["check-start", "--server"][..], &["prepare-folders"]] {
                if let Some(code) = steps.own(step).await?.code() {
                    return Ok(Some(code));
                }
            }
            steps.scripts(environment).await
        }
    }
}

enum End {
    Good,
    /// It has written the reason to the log.
    Bad(ExitStatus),
    /// The container shall stop.
    Stopped,
}

impl End {
    fn code(self) -> Option<ExitCode> {
        match self {
            Self::Good => None,
            Self::Bad(_) => Some(ExitCode::FAILURE),
            Self::Stopped => Some(STOPPED.into()),
        }
    }
}

struct Steps {
    program: PathBuf,
    stop: StopSignal,
}

impl Steps {
    async fn own(&mut self, arguments: &[&str]) -> anyhow::Result<End> {
        let mut command = tokio::process::Command::new(&self.program);
        // The configuration file can use the variable, and the server has this one.
        self.wait(command.args(arguments).env("HOME", super::HOME))
            .await
    }

    /// Waits for the end of a program, and passes on the signal to stop.
    async fn wait(&mut self, command: &mut tokio::process::Command) -> anyhow::Result<End> {
        let name = command.as_std().get_program().to_owned();
        let failed = || format!("cannot start {name:?}");
        let mut child = command.spawn().with_context(failed)?;
        let status = tokio::select! {
            status = child.wait() => status.with_context(failed)?,
            () = &mut self.stop => {
                let id = child.id().and_then(|id| Pid::from_raw(id.cast_signed()));
                if let Some(id) = id {
                    // The program can have ended at this moment.
                    let _ = kill_process(id, Signal::TERM);
                }
                child.wait().await.with_context(failed)?;
                return Ok(End::Stopped);
            }
        };
        Ok(match status.success() {
            true => End::Good,
            false => End::Bad(status),
        })
    }

    /// Runs the scripts of the owner after the database is ready.
    async fn scripts(&mut self, mut environment: Environment) -> anyhow::Result<Option<ExitCode>> {
        let folder = Path::new(START_SCRIPTS);
        let scripts = match scripts(folder, 0) {
            Ok(scripts) => scripts,
            Err(reason) => {
                tracing::warn!("the scripts in {START_SCRIPTS} do not run, because {reason:#}");
                return Ok(None);
            }
        };
        if scripts.is_empty() {
            return Ok(None);
        }
        tracing::warn!(
            "Depaper runs the scripts in {START_SCRIPTS}, but Python file processors installed by these scripts have no effect"
        );
        if let Some(code) = self.own(&["migrate"]).await?.code() {
            return Ok(Some(code));
        }
        match geteuid().is_root() {
            true => environment.read_secret_files(as_root::read),
            false => environment.read_secret_files(|file| fs::read(file)),
        }
        let secrets = environment.secret_values();
        let mut test = tokio::process::Command::new("bash");
        test.args(NAME_THE_END).args(["-c", ":"]);
        let test = test.stderr(Stdio::null()).status().await;
        let is_oils = test.is_ok_and(|status| status.success());
        let options = if is_oils { &NAME_THE_END[..] } else { &[] };
        // All of them before the first one runs, because it may never end.
        let warnings: Vec<_> = scripts
            .iter()
            .map(|script| {
                if is_oils {
                    warnings(script)
                } else {
                    Vec::new()
                }
            })
            .collect();
        for warning in warnings.iter().flatten() {
            tracing::warn!("{warning}");
        }
        for (script, warnings) in scripts.iter().zip(warnings) {
            tracing::info!("running the script {script:?}");
            let mut command = tokio::process::Command::new("bash");
            command.args(options).arg(script);
            command.envs(secrets.iter().cloned());
            let end = with_note(self.wait(&mut command), LONG, || {
                let start = format!(
                    "the script {script:?} has been running for a minute, and the server starts \
                     only after its end"
                );
                if !is_oils {
                    tracing::warn!("{start}");
                    return;
                }
                tracing::warn!(
                    "{start}; if it never ends, the bash of this image can be the reason; \
                     the way out is an image on Debian, which you can build: {WAY_OUT}"
                );
                for warning in warnings {
                    tracing::warn!("{warning}");
                }
            });
            match end.await? {
                End::Good => {}
                End::Bad(status) => {
                    tracing::error!("the script {script:?} failed, {status}; the start goes on");
                }
                End::Stopped => return Ok(Some(STOPPED.into())),
            }
        }
        Ok(None)
    }
}

/// What may not work in the script. If nobody can read it, its run says so.
fn warnings(script: &Path) -> Vec<String> {
    let text = fs::read(script).unwrap_or_default();
    let found = differences::find(&String::from_utf8_lossy(&text)).into_iter();
    let warning = |(what, lines): (&str, Vec<usize>)| {
        let lines: Vec<_> = lines.iter().map(usize::to_string).collect();
        format!(
            "the script {script:?} may not work in this image, because of line {}: {what}; \
             the way out is an image on Debian, which you can build: {WAY_OUT}",
            lines.join(", ")
        )
    };
    found.map(warning).collect()
}

/// Waits for the work, and calls `note` once if that takes long.
async fn with_note<T>(work: impl Future<Output = T>, long: Duration, note: impl FnOnce()) -> T {
    let mut work = std::pin::pin!(work);
    tokio::select! {
        result = &mut work => return result,
        () = tokio::time::sleep(long) => note(),
    }
    work.await
}

/// The files in the folder, by name. A script often runs as root, so nobody else
/// may be able to change one or to add one. `root` is 0 outside of tests.
fn scripts(folder: &Path, root: u32) -> anyhow::Result<Vec<PathBuf>> {
    const REMEDY: &str = "give the folder and everything in it to root, and take the right to \
         write from all others";
    let check = |path: &Path| -> anyhow::Result<fs::Metadata> {
        let found = fs::metadata(path).with_context(|| format!("{path:?} cannot be read"))?;
        // The name can be a link.
        let own = fs::symlink_metadata(path)?;
        if found.uid() != root || own.uid() != root {
            bail!("{path:?} does not belong to root; {REMEDY}");
        }
        if found.mode() & 0o022 != 0 {
            bail!("others may write to {path:?}; {REMEDY}");
        }
        Ok(found)
    };
    match fs::symlink_metadata(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        _ => check(folder)?,
    };
    let mut scripts = Vec::new();
    let failed = || format!("{folder:?} cannot be read");
    let home = folder.canonicalize().with_context(failed)?;
    for entry in fs::read_dir(folder).with_context(failed)? {
        let path = entry.with_context(failed)?.path();
        if !check(&path)?.is_file() {
            continue;
        }
        // Kubernetes makes links to files in a subfolder. Nobody has looked at the
        // folders in another place.
        let file = path.canonicalize().with_context(failed)?;
        if !file.starts_with(&home) {
            bail!("{path:?} is a link to a file outside of the folder");
        }
        for place in file.ancestors().skip(1).take_while(|place| **place != home) {
            check(place)?;
        }
        scripts.push(path);
    }
    scripts.sort();
    Ok(scripts)
}

/// Gives the name of the user and of the group the numbers of the settings. Own
/// scripts can use the name. Depaper uses only the numbers, so nothing is lost
/// if the root file system is read-only.
fn name_user(folder: &Path, owner: Owner) {
    let files = [
        ("group", format!("{USER}:x:{}:", owner.gid)),
        ("passwd", format!("{USER}:x:{}:{}:", owner.uid, owner.gid)),
    ];
    for (file, start) in files {
        match name_in(folder, &folder.join(file), &start) {
            Err(error) if error.kind() != ErrorKind::ReadOnlyFilesystem => tracing::warn!(
                "the user {USER} keeps its old numbers in /etc/{file}, for example because a file \
                 is mounted there: {error}; the server runs as {owner} all the same"
            ),
            _ => {}
        }
    }
}

/// Replaces the file. It must not write into it, because it can be a mounted file
/// of the host.
fn name_in(folder: &Path, file: &Path, start: &str) -> io::Result<()> {
    let old = fs::read_to_string(file)?;
    let new = with_numbers(&old, start);
    if new == old {
        return Ok(());
    }
    let part = tempfile::NamedTempFile::new_in(folder)?;
    fs::write(part.path(), new)?;
    fs::set_permissions(part.path(), fs::Permissions::from_mode(0o644))?;
    part.persist(file)?;
    Ok(())
}

/// Replaces the start of the line of the user. `start` has as many fields as it
/// replaces.
fn with_numbers(text: &str, start: &str) -> String {
    let count = start.matches(':').count();
    let lines = text.split_inclusive('\n').map(|line| {
        let is_user = line.starts_with(&format!("{USER}:"));
        match line.splitn(count + 1, ':').nth(count) {
            Some(rest) if is_user => format!("{start}{rest}"),
            _ => line.to_owned(),
        }
    });
    lines.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_long_work_gets_a_note() {
        let sleep = tokio::time::sleep;
        let mut notes = 0;
        with_note(async {}, Duration::from_secs(60), || notes += 1).await;
        assert_eq!(notes, 0);
        let work = sleep(Duration::from_millis(100));
        with_note(work, Duration::from_millis(1), || notes += 1).await;
        assert_eq!(notes, 1);
    }

    #[test]
    fn the_user_gets_the_numbers_of_the_settings() {
        let folder = tempfile::tempdir().unwrap();
        let file = |name: &str| folder.path().join(name);
        fs::write(file("group"), "root:x:0:\npaperless:x:1000:\n").unwrap();
        let old = "root:x:0:0::/root:/bin/sh\npaperless:x:1000:1000::/home:/bin/bash\n";
        fs::write(file("passwd"), old).unwrap();
        name_user(folder.path(), Owner { uid: 12, gid: 34 });
        let read = |name| fs::read_to_string(file(name)).unwrap();
        assert_eq!(read("group"), "root:x:0:\npaperless:x:34:\n");
        let new = "root:x:0:0::/root:/bin/sh\npaperless:x:12:34::/home:/bin/bash\n";
        assert_eq!(read("passwd"), new);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
    }

    #[test]
    fn only_these_words_are_the_server_or_the_check() {
        let purpose = |words: &str| {
            let words: Vec<_> = words.split(' ').map(OsString::from).collect();
            Purpose::of(&words)
        };
        assert_eq!(purpose("depaper serve"), Purpose::Server);
        for check in [
            "depaper check",
            "python3 manage.py check",
            "python3 /usr/src/paperless/src/manage.py check",
        ] {
            assert_eq!(purpose(check), Purpose::Check, "{check}");
        }
        for other in ["depaper serve --help", "bash", "python3 manage.py migrate"] {
            assert_eq!(purpose(other), Purpose::Other, "{other}");
        }
    }

    #[test]
    fn a_warning_names_the_line_and_not_its_content() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let password = uuid::Uuid::new_v4().to_string();
        let script = format!("\ncurl --user a:{password} http://b | exec > >(tee {password})\n");
        fs::write(&file, script).unwrap();
        let [warning] = &warnings(file.path())[..] else {
            panic!("there is one warning");
        };
        let name = file.path().to_str().unwrap();
        for part in [name, "line 2: `exec`", WAY_OUT] {
            assert!(warning.contains(part), "{warning}");
        }
        assert!(!warning.contains(&password), "{warning}");
        assert!(warnings(Path::new("/not/there")).is_empty());
    }

    #[test]
    fn scripts_come_from_one_trusted_folder() {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("scripts");
        assert!(scripts(&place, 0).unwrap().is_empty());
        fs::create_dir_all(place.join("sub")).unwrap();
        for name in ["20-b", "10-a", "sub/00-no"] {
            fs::write(place.join(name), "").unwrap();
        }
        let mode = |name: &str, mode| {
            let mode = fs::Permissions::from_mode(mode);
            fs::set_permissions(place.join(name), mode).unwrap();
        };
        for name in ["10-a", "20-b"] {
            mode(name, 0o644);
        }
        mode("sub", 0o755);
        mode("", 0o755);
        let own = geteuid().as_raw();
        let expected = ["10-a", "20-b"].map(|name| place.join(name));
        assert_eq!(scripts(&place, own).unwrap(), expected);

        let refused = |part: &str| {
            let error = scripts(&place, own).unwrap_err().to_string();
            assert!(error.contains(part), "{error}");
        };
        mode("20-b", 0o666);
        refused("others may write to");
        mode("20-b", 0o644);
        mode("", 0o777);
        refused("others may write to");
        mode("", 0o755);

        // As Kubernetes does it.
        std::os::unix::fs::symlink("sub/00-no", place.join("30-c")).unwrap();
        mode("sub/00-no", 0o644);
        assert_eq!(scripts(&place, own).unwrap().len(), 3);
        mode("sub", 0o777);
        refused("others may write to");
        mode("sub", 0o755);
        let other = folder.path().join("other");
        fs::write(&other, "").unwrap();
        fs::set_permissions(&other, fs::Permissions::from_mode(0o644)).unwrap();
        std::os::unix::fs::symlink(other, place.join("40-d")).unwrap();
        refused("outside of the folder");
        fs::remove_file(place.join("40-d")).unwrap();
        let error = scripts(&place, own + 1).unwrap_err().to_string();
        assert!(error.contains("does not belong to root"), "{error}");
    }
}
