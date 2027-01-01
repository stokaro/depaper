//! Starts Depaper with an empty SQLite database, or on what the reference left.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::Permissions;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use depaper_storage::{ARCHIVE_MARKER, LOCK_LIMIT, MediaStore};
use tempfile::TempDir;
use uuid::Uuid;

use crate::Suite;
use crate::client::Client;
use crate::clock::Clock;
use crate::limit;
use crate::names::Names;
use crate::post::Post;
use crate::run::{Host, PART, Patience, SCRIPTS, Server};

/// A running Depaper. It ends with this value, and its files are removed.
pub struct Depaper {
    process: Child,
    url: String,
    names: Names,
    clock: Clock,
    installation: Rc<Installation>,
}

/// How long the program may need until it takes requests.
const LONGEST_START: Duration = Duration::from_mins(5);

/// How long an import that runs may hold up the end of the program.
const LONGEST_END: Duration = Duration::from_mins(1);

/// How much of a log helps to see why a server hangs.
const LAST_LINES: usize = 30;

/// The processes that run now, by their number, with their logs.
static SERVERS: Mutex<Vec<(u32, PathBuf)>> = Mutex::new(Vec::new());

/// Ends all servers when the program has to end at once, and prints what they said last.
pub(crate) fn end_servers() {
    let servers = SERVERS.lock().unwrap_or_else(PoisonError::into_inner);
    for (process, log) in servers.iter() {
        let _ = Command::new("kill")
            .args(["-KILL", &process.to_string()])
            .status();
        let text = std::fs::read(log).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        let lines: Vec<_> = text.lines().collect();
        let last = &lines[lines.len().saturating_sub(LAST_LINES)..];
        eprintln!("The end of {}:\n{}", log.display(), last.join("\n"));
    }
}

fn servers(change: impl FnOnce(&mut Vec<(u32, PathBuf)>)) {
    change(&mut SERVERS.lock().unwrap_or_else(PoisonError::into_inner));
}

/// Another process can get the number of one that has ended.
fn forget(process: u32) {
    servers(|servers| servers.retain(|(server, _)| *server != process));
}

/// What Depaper finds at its first start.
pub struct Old {
    /// Restore the export before starting the server on this installation.
    pub import: bool,
    /// The files by their paths, for example `data/db.sqlite3`.
    pub files: BTreeMap<String, Vec<u8>>,
    pub settings: Vec<(&'static str, String)>,
    pub names: Names,
    pub clock: Clock,
}

impl Old {
    pub fn nothing(suite: &Suite) -> Result<Self> {
        Ok(Self {
            import: false,
            files: BTreeMap::new(),
            settings: vec![("PAPERLESS_SECRET_KEY", Uuid::new_v4().simple().to_string())],
            names: suite.passwords()?,
            clock: Clock::own(),
        })
    }
}

/// The files and the settings of Depaper.
struct Installation {
    program: PathBuf,
    directory: TempDir,
    settings: Vec<(&'static str, String)>,
}

/// Commands start in the empty folder `src`, so that `../export` is the same
/// folder as in the container.
const FOLDERS: [&str; 8] = [
    "data",
    "media",
    CONSUME,
    "export",
    "export-zip",
    SCRIPTS,
    "src",
    WEB,
];
const CONSUME: &str = "consume";

/// The web interface has only its start page here. The suite does not look into
/// a page, so the interface does not have to be built.
const WEB: &str = "web";
const INDEX: &str = include_str!("../../web/index.html");

impl Installation {
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command
            .env_clear()
            .envs(self.settings.iter().map(|(name, value)| (name, value)))
            .current_dir(self.directory.path().join("src"));
        command
    }

    /// Starts the program and returns its address.
    fn serve(&self, settings: &[(&str, &str)], log: &Path) -> Result<(Child, String)> {
        let what = format!("the start of Depaper with the log {}", log.display());
        limit::within(LONGEST_START, &what, || self.start(settings, log))
    }

    fn start(&self, settings: &[(&str, &str)], log: &Path) -> Result<(Child, String)> {
        let mut process = self
            .command()
            .envs(settings.iter().copied())
            .arg("serve")
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("{} does not start", self.program.display()))?;
        let id = process.id();
        servers(|servers| servers.push((id, log.into())));
        let mut lines = BufReader::new(process.stderr.take().context("no log")?).lines();
        let mut log = std::fs::File::create(log)?;
        let mut last = String::new();
        let url = loop {
            let Some(line) = lines.next().transpose()? else {
                forget(id);
                bail!("Depaper ended at its start: {last}");
            };
            writeln!(log, "{line}")?;
            if let Some((_, address)) = line.split_once("listening on ") {
                break format!("http://{}", address.trim());
            }
            last = line;
        };
        // The program would stop at a full pipe.
        std::thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                let _ = writeln!(log, "{line}");
            }
        });
        Ok((process, url))
    }
}

impl Depaper {
    /// The first start creates the user `admin` if there are no users.
    /// `tools` are settings with the paths of other programs.
    pub fn start(
        suite: &Suite,
        program: &Path,
        tools: [(&'static str, PathBuf); 2],
        log: &Path,
        mut old: Old,
    ) -> Result<Self> {
        let post = Post::start(&old.names)?;
        post.name(&mut old.names)?;
        let directory = tempfile::tempdir()?;
        for folder in FOLDERS {
            std::fs::create_dir(directory.path().join(folder))?;
        }
        std::fs::write(directory.path().join(WEB).join("index.html"), INDEX)?;
        for (name, content) in &old.files {
            let file = directory.path().join(name);
            std::fs::create_dir_all(file.parent().context("a file is in a folder")?)?;
            std::fs::write(file, content)?;
        }
        for script in ["before-import", "after-import"] {
            let file = directory.path().join(script);
            std::fs::write(&file, &suite.script)?;
            std::fs::set_permissions(file, Permissions::from_mode(0o755))?;
        }
        let path = |name: &str| directory.path().join(name).to_string_lossy().into_owned();
        let absolute = |path: &Path| -> Result<String> {
            Ok(std::path::absolute(path)?.to_string_lossy().into_owned())
        };
        // The settings are the ones of the reference in compose.yaml.
        let mut settings = vec![
            ("PATH", std::env::var("PATH").unwrap_or_default()),
            ("DEPAPER_WEB_DIR", path(WEB)),
            ("PAPERLESS_ADMIN_USER", "admin".into()),
            (
                "PAPERLESS_ADMIN_PASSWORD",
                old.names.fill("{password.admin}")?,
            ),
            ("PAPERLESS_BIND_ADDR", "127.0.0.1".into()),
            ("PAPERLESS_PORT", "0".into()),
            ("PAPERLESS_DATA_DIR", path("data")),
            ("PAPERLESS_MEDIA_ROOT", path("media")),
            ("PAPERLESS_CONSUMPTION_DIR", path(CONSUME)),
            ("PAPERLESS_CONSUMER_STABILITY_DELAY", "1".into()),
            ("PAPERLESS_EMAIL_TASK_CRON", "disable".into()),
            ("PAPERLESS_TIME_ZONE", "Asia/Kolkata".into()),
            ("PAPERLESS_TOKEN_THROTTLE_RATE", "100000/day".into()),
            ("PAPERLESS_OCR_LANGUAGE", "eng".into()),
            ("PAPERLESS_EMAIL_HOST", "127.0.0.1".into()),
            ("PAPERLESS_EMAIL_PORT", post.port.to_string()),
            ("PAPERLESS_EMAIL_FROM", "archive@example.org".into()),
            ("PAPERLESS_PRE_CONSUME_SCRIPT", path("before-import")),
            ("DEPAPER_ENABLE_CONSUME_SCRIPTS", "true".into()),
            ("DEPAPER_CONSUME_SCRIPT_ENV", "COMPARISON_SCRIPTS".into()),
            ("PAPERLESS_POST_CONSUME_SCRIPT", path("after-import")),
            ("COMPARISON_SCRIPTS", path(SCRIPTS)),
        ];
        for (name, tool) in tools {
            settings.push((name, absolute(&tool)?));
        }
        settings.extend(old.settings);
        let installation = Rc::new(Installation {
            program: absolute(program)?.into(),
            directory,
            settings,
        });
        if old.import {
            let code = installation.run("document_importer ../export", &BTreeMap::new())?;
            if code != 0 {
                bail!("document_importer failed with exit code {code}");
            }
        }
        let (process, url) = installation.serve(&[], log)?;
        Ok(Self {
            process,
            url,
            names: old.names,
            clock: old.clock,
            installation,
        })
    }

    /// Ends the program and starts it again on the same files. Its address is
    /// another one then.
    pub fn restart(&mut self, settings: &[(&str, &str)], log: &Path) -> Result<()> {
        self.end();
        (self.process, self.url) = self.installation.serve(settings, log)?;
        Ok(())
    }

    /// Stops this version as an administrator does, and starts another one on the
    /// same files with the same settings. `names` are the ones of the filled server.
    pub fn update(
        mut self,
        program: &Path,
        tools: [(&'static str, PathBuf); 2],
        names: Names,
        log: &Path,
    ) -> Result<Self> {
        let process = self.process.id();
        let status = Command::new("kill")
            .args(["-TERM", &process.to_string()])
            .status()?;
        ensure!(status.success(), "the earlier version got no signal to end");
        let status = limit::within(LONGEST_END, "the end of the earlier version", || {
            self.process.wait()
        })?;
        ensure!(status.success(), "the earlier version ended with {status}");
        let installation = Rc::get_mut(&mut self.installation)
            .context("a server still uses the earlier version")?;
        installation.program = std::path::absolute(program)?;
        for (name, tool) in tools {
            let tool = std::path::absolute(tool)?.to_string_lossy().into_owned();
            let mut settings = installation.settings.iter_mut();
            let setting = settings.find(|(other, _)| *other == name);
            setting.context("the earlier version has each tool")?.1 = tool;
        }
        self.names = names;
        (self.process, self.url) = self.installation.serve(&[], log)?;
        Ok(self)
    }

    /// The files of the documents by their paths.
    pub fn documents(&self) -> Result<BTreeMap<String, Vec<u8>>> {
        self.installation.files("media/documents")
    }

    /// Sends SQL to the SQLite database, and returns one line for each row, with tabs
    /// between the cells.
    pub fn ask(&self, sql: &str) -> Result<String> {
        let database = self
            .installation
            .directory
            .path()
            .join("data/depaper.sqlite3");
        let output = Command::new("sqlite3")
            .args(["-batch", "-bail", "-readonly", "-separator", "\t"])
            .args([database.as_os_str(), OsStr::new(sql)])
            .output()
            .context("the program sqlite3 does not start")?;
        let error = String::from_utf8_lossy(&output.stderr);
        ensure!(output.status.success(), "sqlite3: {}", error.trim());
        Ok(String::from_utf8(output.stdout)?)
    }

    fn end(&mut self) {
        forget(self.process.id());
        let _ = self.process.kill();
        let _ = self.process.wait();
    }

    pub fn server(&self) -> Server {
        Server {
            client: Client::new(&self.url),
            names: self.names.clone(),
            clock: self.clock,
            host: Some(Box::new(self.installation.clone())),
            leftovers: None,
            patience: Patience::default(),
        }
    }
}

impl Host for Rc<Installation> {
    fn files(&self, folder: &str) -> Result<BTreeMap<String, Vec<u8>>> {
        // A move commits the new name before dropping the old one. Read
        // the whole tree under the writer's lock, including file contents.
        let _lock = if Path::new(folder).starts_with("media/documents") {
            let media = MediaStore::find(&self.directory.path().join("media"))?;
            Some(media.lock(LOCK_LIMIT)?)
        } else {
            None
        };
        let mut found = BTreeMap::new();
        let start = self.directory.path().join(folder);
        let mut folders = vec![start.clone()];
        while let Some(folder) = folders.pop() {
            // A folder that is not there has no files.
            for entry in std::fs::read_dir(folder).into_iter().flatten() {
                let path = entry?.path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.file_name() != Some(OsStr::new(ARCHIVE_MARKER)) {
                    let name = path.strip_prefix(&start)?.to_string_lossy().into_owned();
                    found.insert(name, std::fs::read(path)?);
                }
            }
        }
        Ok(found)
    }

    fn run(&self, command: &str, settings: &BTreeMap<String, String>) -> Result<i32> {
        let status = self
            .command()
            .args(command.split_whitespace())
            .envs(settings)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        status.code().context("a signal ended the command")
    }

    fn put(&self, name: &str, content: &[u8]) -> Result<()> {
        let folder = self.directory.path().join(CONSUME);
        std::fs::write(folder.join(PART), content)?;
        Ok(std::fs::rename(folder.join(PART), folder.join(name))?)
    }

    fn take(&self, name: &str) -> Result<()> {
        match std::fs::remove_file(self.directory.path().join(CONSUME).join(name)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    fn media(&self) -> String {
        self.directory
            .path()
            .join("media")
            .to_string_lossy()
            .into_owned()
    }
}

impl Drop for Depaper {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::mpsc::{self, RecvTimeoutError};

    #[test]
    fn file_comparison_waits_for_the_move_and_keeps_extra_files() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("media");
        fs::create_dir(&root).unwrap();
        let media = depaper_storage::MediaStore::open(&root).unwrap();
        let lock = media.lock(Duration::ZERO).unwrap();
        let folder = "media/documents/originals";
        let files = directory.path().join(folder);
        let before = files.join("first.txt");
        fs::write(&before, b"Page one").unwrap();
        fs::hard_link(&before, files.join("second.txt")).unwrap();
        fs::write(files.join("extra.txt"), b"Another page").unwrap();
        let installation = Installation {
            program: PathBuf::new(),
            directory,
            settings: vec![],
        };
        let (start, ready) = mpsc::sync_channel(0);
        let (send, done) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            let host = Rc::new(installation);
            start.send(()).unwrap();
            let found = host.files(folder).unwrap();
            send.send(found).unwrap();
        });
        ready.recv().unwrap();
        let early = done.recv_timeout(Duration::from_millis(150));
        assert_eq!(early, Err(RecvTimeoutError::Timeout));
        fs::remove_file(before).unwrap();
        drop(lock);
        let found = done.recv_timeout(Duration::from_secs(10)).unwrap();
        handle.join().unwrap();
        assert_eq!(
            found,
            BTreeMap::from([
                ("extra.txt".to_owned(), b"Another page".to_vec()),
                ("second.txt".to_owned(), b"Page one".to_vec()),
            ])
        );
    }
}
