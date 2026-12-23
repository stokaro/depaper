//! Starts Depaper with an empty SQLite database.

use std::collections::BTreeMap;
use std::fs::Permissions;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;

use anyhow::{Context, Result, bail};
use tempfile::TempDir;
use uuid::Uuid;

use crate::Suite;
use crate::client::Client;
use crate::clock::Clock;
use crate::names::Names;
use crate::run::{Host, SCRIPTS, Server};

/// A running Depaper. It ends with this value, and its files are removed.
pub struct Depaper {
    process: Child,
    url: String,
    names: Names,
    clock: Clock,
    installation: Rc<Installation>,
}

/// The files and the settings of Depaper.
struct Installation {
    program: PathBuf,
    directory: TempDir,
    settings: Vec<(&'static str, String)>,
}

/// Commands start in the empty folder `src`, so that `../export` is the same
/// folder as in the container.
const FOLDERS: [&str; 6] = ["data", "media", "consume", "export", SCRIPTS, "src"];

impl Installation {
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command
            .env_clear()
            .envs(self.settings.iter().map(|(name, value)| (name, value)))
            .current_dir(self.directory.path().join("src"));
        command
    }
}

impl Depaper {
    /// The first start creates the user `admin`.
    pub fn start(suite: &Suite, program: &Path, ptah: &Path, log: &Path) -> Result<Self> {
        let names = suite.passwords()?;
        let directory = tempfile::tempdir()?;
        for folder in FOLDERS {
            std::fs::create_dir(directory.path().join(folder))?;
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
        let settings = vec![
            ("PATH", std::env::var("PATH").unwrap_or_default()),
            ("DEPAPER_PTAH", absolute(ptah)?),
            ("PAPERLESS_SECRET_KEY", Uuid::new_v4().simple().to_string()),
            ("PAPERLESS_ADMIN_USER", "admin".into()),
            ("PAPERLESS_ADMIN_PASSWORD", names.fill("{password.admin}")?),
            ("PAPERLESS_BIND_ADDR", "127.0.0.1".into()),
            ("PAPERLESS_PORT", "0".into()),
            ("PAPERLESS_DATA_DIR", path("data")),
            ("PAPERLESS_MEDIA_ROOT", path("media")),
            ("PAPERLESS_CONSUMPTION_DIR", path("consume")),
            ("PAPERLESS_TIME_ZONE", "Asia/Kolkata".into()),
            ("PAPERLESS_TOKEN_THROTTLE_RATE", "100000/day".into()),
            ("PAPERLESS_OCR_LANGUAGE", "eng".into()),
            ("PAPERLESS_PRE_CONSUME_SCRIPT", path("before-import")),
            ("PAPERLESS_POST_CONSUME_SCRIPT", path("after-import")),
            ("COMPARISON_SCRIPTS", path(SCRIPTS)),
        ];
        let installation = Installation {
            program: absolute(program)?.into(),
            directory,
            settings,
        };
        let clock = Clock::own();
        let mut process = installation
            .command()
            .arg("serve")
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("{} does not start", program.display()))?;
        let mut lines = BufReader::new(process.stderr.take().context("no log")?).lines();
        let mut log = std::fs::File::create(log)?;
        let mut last = String::new();
        let url = loop {
            let Some(line) = lines.next().transpose()? else {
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
        Ok(Self {
            process,
            url,
            names,
            clock,
            installation: Rc::new(installation),
        })
    }

    pub fn server(&self) -> Server {
        Server {
            client: Client::new(&self.url),
            names: self.names.clone(),
            clock: self.clock,
            host: Some(Box::new(self.installation.clone())),
            leftovers: None,
        }
    }
}

impl Host for Rc<Installation> {
    fn files(&self, folder: &str) -> Result<BTreeMap<String, Vec<u8>>> {
        let mut found = BTreeMap::new();
        let start = self.directory.path().join(folder);
        let mut folders = vec![start.clone()];
        while let Some(folder) = folders.pop() {
            // A folder that is not there has no files.
            for entry in std::fs::read_dir(folder).into_iter().flatten() {
                let path = entry?.path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let name = path.strip_prefix(&start)?.to_string_lossy().into_owned();
                    found.insert(name, std::fs::read(path)?);
                }
            }
        }
        Ok(found)
    }

    fn run(&self, command: &str) -> Result<i32> {
        let status = self
            .command()
            .args(command.split_whitespace())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        status.code().context("a signal ended the command")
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
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
