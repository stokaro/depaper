//! Starts the reference from its public container image and records answers.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::{OffsetDateTime, UtcOffset};
use uuid::Uuid;

use crate::case::Case;
use crate::client::Client;
use crate::clock::{self, Clock};
use crate::depaper::Old;
use crate::names::Names;
use crate::operations::Description;
use crate::rules::plain;
use crate::run::{Host, PART, Patience, SCRIPTS, Server, Variant};
use crate::{Suite, write_json};

/// The first start creates the database.
const START_TIMEOUT: Duration = Duration::from_secs(300);

/// The containers of the reference. They are removed at the end, unless
/// `keep` was called.
pub struct Reference {
    project: Project,
    state: State,
    state_file: PathBuf,
    kept: bool,
}

/// What a later run needs to use the same containers again.
#[derive(Serialize, Deserialize)]
struct State {
    url: String,
    names: Names,
    /// When it started, by the clock of this computer in seconds since 1970.
    started: i64,
    /// The checksum of the synthetic data that the reference has.
    filled_with: Option<String>,
    /// Whether a case that changes something ran. It can leave a trace, such as
    /// a new entry in the list of tasks.
    is_changed: bool,
}

#[derive(Clone)]
struct Project {
    files: Vec<PathBuf>,
    variables: Vec<(&'static str, String)>,
}

impl Project {
    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new("docker");
        command
            .arg("compose")
            .args(self.files.iter().flat_map(|file| [Path::new("-f"), file]))
            .args(arguments)
            .envs(self.variables.iter().cloned());
        command
    }

    fn compose(&self, arguments: &[&str]) -> Result<Vec<u8>> {
        let output = self
            .command(arguments)
            .stderr(Stdio::inherit())
            .output()
            .context("docker does not start")?;
        ensure!(
            output.status.success(),
            "docker compose {} failed",
            arguments.join(" ")
        );
        Ok(output.stdout)
    }
}

/// Reads names of files, and prints one line with the name and one with the
/// content for each.
const PRINT_FILES: &str = "sort | while read -r file; do \
     echo \"${file#./}\"; base64 \"$file\" | tr -d '\\n'; echo; done";

fn read_files(output: Vec<u8>) -> Result<BTreeMap<String, Vec<u8>>> {
    let text = String::from_utf8(output)?;
    let lines: Vec<_> = text.lines().collect();
    let file =
        |[name, content]: &[&str; 2]| Ok(((*name).to_owned(), BASE64_STANDARD.decode(content)?));
    lines.as_chunks().0.iter().map(file).collect()
}

impl Host for Project {
    fn files(&self, folder: &str) -> Result<BTreeMap<String, Vec<u8>>> {
        let script = format!("cd \"/$1\" 2>/dev/null || exit 0; find . -type f | {PRINT_FILES}");
        read_files(self.compose(&["exec", "-T", "files", "sh", "-c", &script, "sh", folder])?)
    }

    fn run(&self, command: &str, settings: &BTreeMap<String, String>) -> Result<i32> {
        let mut arguments = vec!["exec", "-T"];
        let settings = settings.iter();
        let settings: Vec<_> = settings
            .map(|(name, value)| format!("--env={name}={value}"))
            .collect();
        if settings.is_empty() {
            arguments.push("reference");
        } else {
            // The short form takes only the settings of the container.
            arguments.push("--user=paperless");
            arguments.extend(settings.iter().map(String::as_str));
            arguments.extend(["reference", "python3", "manage.py"]);
        }
        arguments.extend(command.split_whitespace());
        let status = self
            .command(&arguments)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        status.code().context("a signal ended the command")
    }

    fn put(&self, name: &str, content: &[u8]) -> Result<()> {
        let script = "cd /consume && echo \"$1\" | base64 -d >\"$2\" && chmod 666 \"$2\" && \
                      mv \"$2\" \"$3\"";
        let content = BASE64_STANDARD.encode(content);
        let run = ["exec", "-T", "files", "sh", "-c", script, "sh"];
        self.compose(&[&run[..], &[content.as_str(), PART, name]].concat())?;
        Ok(())
    }

    fn take(&self, name: &str) -> Result<()> {
        let path = format!("/consume/{name}");
        self.compose(&["exec", "-T", "files", "rm", "-f", &path])?;
        Ok(())
    }

    fn media(&self) -> String {
        "/usr/src/paperless/media".into()
    }
}

impl Reference {
    /// Starts an empty reference, or takes the one that an earlier run kept.
    /// `wanted` tells which cases will run. A case that only reads needs a
    /// reference that no other case has changed.
    pub fn start_for(suite: &Suite, target: &Path, wanted: impl Fn(&Case) -> bool) -> Result<Self> {
        let all = suite.cases.iter().flat_map(|(_, cases)| cases);
        let cases: Vec<_> = all.filter(|case| wanted(case)).collect();
        let mut reference = Self::start(suite, target, Part::Cases)?;
        if reference.state.is_changed && cases.iter().any(|case| case.only_reads()) {
            reference.stop()?;
            reference = Self::start(suite, target, Part::Cases)?;
        }
        // The file must be right also when the run is interrupted.
        reference.state.is_changed |= cases.iter().any(|case| !case.only_reads());
        if reference.kept {
            write_json(&reference.state_file, &reference.state)?;
        }
        Ok(reference)
    }

    pub fn start(suite: &Suite, target: &Path, part: Part) -> Result<Self> {
        std::fs::create_dir_all(target)?;
        let state_file = target.join(part.state_file());
        let kept: Option<State> = match std::fs::read(&state_file) {
            Ok(text) => Some(serde_json::from_slice(&text).context("reference.json")?),
            Err(_) => None,
        };
        let is_kept = kept.is_some();
        let mut state = match kept {
            Some(mut state) => {
                // A new case can have a new user.
                let mut names = suite.passwords()?;
                names.extend(state.names);
                state.names = names;
                state
            }
            None => State {
                url: format!("http://127.0.0.1:{}", part.port()?),
                names: suite.passwords()?,
                started: OffsetDateTime::now_utc().unix_timestamp(),
                filled_with: None,
                is_changed: false,
            },
        };
        state.names.insert("mail.host", "post-office")?;
        state.names.insert("mail.port", "3143")?;
        let password = |user| {
            let password = state.names.get("password", user);
            password.with_context(|| format!("{user} has no password"))
        };
        let mut variables = vec![
            ("REFERENCE_PROJECT", part.project()),
            ("REFERENCE_PORT", part.port()?.to_string()),
            ("REFERENCE_WORKERS", part.workers().into()),
            ("REFERENCE_ADMIN_PASSWORD", password("admin")?),
            ("REFERENCE_MAILBOX_PASSWORD", password("mailbox")?),
            ("REFERENCE_SECRET_KEY", Uuid::new_v4().simple().to_string()),
            ("REFERENCE_SCRIPT", suite.script.clone()),
        ];
        let mut files = vec![suite.directory.join("compose.yaml")];
        if let Some(file) = part.compose_file() {
            files.push(suite.directory.join(file));
            variables.push(("REFERENCE_DB_PORT", (part.port()? + 1).to_string()));
            let password = Uuid::new_v4().simple().to_string();
            variables.push(("REFERENCE_DB_PASSWORD", password));
        }
        let project = Project { files, variables };
        let reference = Self {
            project,
            state,
            state_file,
            kept: is_kept,
        };
        if !is_kept {
            reference
                .project
                .compose(&["up", "--detach", "--quiet-pull"])?;
        }
        reference.wait()?;
        Ok(reference)
    }

    /// Removes the containers that an earlier run kept.
    pub fn stop_kept(suite: &Suite, target: &Path, part: Part) -> Result<()> {
        if target.join(part.state_file()).exists() {
            Self::start(suite, target, part)?.stop()?;
        }
        Ok(())
    }

    fn wait(&self) -> Result<()> {
        let client = Client::new(&self.state.url);
        let start = Instant::now();
        loop {
            match client.send("GET", "/api/schema/", &BTreeMap::new(), None) {
                Ok(answer) if answer.status == 200 => return Ok(()),
                other if start.elapsed() > START_TIMEOUT => match other {
                    Ok(answer) => bail!("{} answers {}", self.state.url, answer.status),
                    Err(error) => return Err(error.context("the reference did not start in time")),
                },
                _ => std::thread::sleep(Duration::from_secs(1)),
            }
        }
    }

    /// Starts the reference again on its data. With `near`, it finds words with
    /// a typing error too.
    pub fn restart(&mut self, suite: &Suite, near: bool) -> Result<()> {
        let file = suite.directory.join("compose.near.yaml");
        self.project.files.retain(|other| *other != file);
        if near {
            self.project.files.push(file);
        }
        self.project.compose(&["up", "--detach"])?;
        self.wait()
    }

    pub fn server(&self) -> Result<Server> {
        Ok(Server {
            client: Client::new(&self.state.url),
            names: self.state.names.clone(),
            clock: self.clock()?,
            host: Some(Box::new(self.project.clone())),
            leftovers: Some(Vec::new()),
            patience: Patience::default(),
        })
    }

    /// The container can run on another computer. A new user has the time of its
    /// clock, so the suite creates some users and deletes them again.
    fn clock(&self) -> Result<Clock> {
        let client = Client::new(&self.state.url);
        let headers = BTreeMap::from([
            ("Accept".into(), "application/json; version=10".into()),
            (
                "Authorization".into(),
                self.state.names.fill("Basic {basic.admin}")?,
            ),
        ]);
        let started = OffsetDateTime::from_unix_timestamp(self.state.started)?;
        let mut users = Vec::new();
        let clock = Clock::of(started, || {
            let user = json!({"username": format!("clock-{}", Uuid::new_v4().simple())});
            let body = ("application/json".into(), user.to_string().into_bytes());
            let answer = client.send("POST", "/api/users/", &headers, Some(body))?;
            let user = answer
                .json()
                .filter(|_| answer.status == 201)
                .with_context(|| format!("a new user gives the status {}", answer.status))?;
            users.push(user["id"].clone());
            let joined = user["date_joined"].as_str().unwrap_or_default();
            let offset = joined
                .get(joined.len().saturating_sub(6)..)
                .and_then(clock::offset)
                .unwrap_or(UtcOffset::UTC);
            clock::read(joined, offset).context("a new user has no time")
        })?;
        for id in users {
            let address = format!("/api/users/{}/", plain(&id));
            let answer = client.send("DELETE", &address, &headers, None)?;
            ensure!(answer.status == 204, "a user stays: {}", answer.status);
        }
        Ok(clock)
    }

    /// `data` is the checksum of the synthetic data.
    pub fn is_filled(&self, data: &str) -> Result<bool> {
        match &self.state.filled_with {
            None => Ok(false),
            Some(found) if found == data => Ok(true),
            Some(_) => {
                bail!("the kept reference has other synthetic data, run `cargo xtask compare stop`")
            }
        }
    }

    /// Ends the reference and returns what it leaves for Depaper. A PostgreSQL
    /// server goes on until this value ends.
    pub fn leave(&self, server: &Server, part: Part) -> Result<Old> {
        self.project
            .compose(&["stop", "--timeout", "60", "reference"])?;
        let mut files = BTreeMap::new();
        for folder in ["media", "export", SCRIPTS] {
            let found = self.project.files(folder)?.into_iter();
            files.extend(found.map(|(name, content)| (format!("{folder}/{name}"), content)));
        }
        let variable = |name: &str| {
            let mut variables = self.project.variables.iter();
            let found = variables.find(|(other, _)| *other == name);
            found.map(|(_, value)| value.clone()).context("no variable")
        };
        let mut settings = vec![("PAPERLESS_SECRET_KEY", variable("REFERENCE_SECRET_KEY")?)];
        let engine = match part {
            Part::Takeover(system) => system.engine(),
            Part::Cases | Part::Corpus => None,
        };
        if let Some(engine) = engine {
            if let Part::Takeover(System::MariaDb) = part {
                self.forget_time_zones()?;
            }
            settings.extend(database_settings(
                engine,
                variable("REFERENCE_DB_PORT")?,
                variable("REFERENCE_DB_PASSWORD")?,
            ));
        } else {
            let script = format!("cd /data && ls db.sqlite3* | {PRINT_FILES}");
            let run = ["run", "--rm", "-T", "database-files", "sh", "-c", &script];
            let found = read_files(self.project.compose(&run)?)?.into_iter();
            files.extend(found.map(|(name, content)| (format!("data/{name}"), content)));
        }
        Ok(Old {
            import: false,
            files,
            settings,
            names: server.names.clone(),
            clock: server.clock,
        })
    }

    /// Take only the files that the exporter writes. A new installation
    /// has its own secret key and no access to the old database or media.
    pub fn export(&self, server: &Server) -> Result<Old> {
        let code = self
            .project
            .run("document_exporter ../export", &BTreeMap::new())?;
        ensure!(code == 0, "document_exporter failed with exit code {code}");
        let files = self.project.files("export")?;
        ensure!(files.contains_key("manifest.json"), "no exported manifest");
        let mut names = server.names.clone();
        names.use_export_precision();
        Ok(Old {
            import: true,
            files: files
                .into_iter()
                .map(|(name, bytes)| (format!("export/{name}"), bytes))
                .collect(),
            settings: vec![("PAPERLESS_SECRET_KEY", Uuid::new_v4().simple().to_string())],
            names,
            clock: server.clock,
        })
    }

    /// The reference needs the tables for time zones of MariaDB, and many servers
    /// do not have them. Depaper must give the same answers without them.
    fn forget_time_zones(&self) -> Result<()> {
        let tables = [
            "",
            "_leap_second",
            "_name",
            "_transition",
            "_transition_type",
        ];
        let empty = tables.map(|table| format!("TRUNCATE mysql.time_zone{table};"));
        let script = format!(
            "MYSQL_PWD=\"$MARIADB_ROOT_PASSWORD\" mariadb --user=root --execute '{}'",
            empty.concat()
        );
        let run = ["exec", "-T", "database", "sh", "-c", &script];
        self.project.compose(&run).map(drop)
    }

    /// Leaves the containers for the next run.
    pub fn keep(mut self, data: String, server: &Server) -> Result<()> {
        self.state.names = server.names.clone();
        self.state.filled_with = Some(data);
        write_json(&self.state_file, &self.state)?;
        self.kept = true;
        Ok(())
    }

    /// Removes the containers and their volumes.
    pub fn stop(mut self) -> Result<()> {
        self.kept = true;
        self.remove()
    }

    fn remove(&self) -> Result<()> {
        if self.state_file.exists() {
            std::fs::remove_file(&self.state_file)?;
        }
        self.project.compose(&["down", "--volumes"]).map(|_| ())
    }
}

impl Drop for Reference {
    fn drop(&mut self) {
        if !self.kept
            && let Err(error) = self.remove()
        {
            eprintln!("the containers of the reference are still there: {error:#}");
        }
    }
}

/// The database server of `check-update`, without the reference. It ends with this
/// value.
pub struct Database {
    project: Project,
    settings: Vec<(&'static str, String)>,
}

impl Database {
    /// SQLite needs no server.
    pub fn start(suite: &Suite, system: System) -> Result<Option<Self>> {
        let part = Part::Takeover(system);
        let (Some(file), Some(engine)) = (part.compose_file(), system.engine()) else {
            return Ok(None);
        };
        let port = (part.port()? + 1).to_string();
        let password = Uuid::new_v4().simple().to_string();
        let mut variables = vec![
            ("REFERENCE_PROJECT", part.project()),
            ("REFERENCE_DB_PORT", port.clone()),
            ("REFERENCE_DB_PASSWORD", password.clone()),
        ];
        // Docker Compose wants a value for each, also for a service that does not start.
        let others = [
            "REFERENCE_PORT",
            "REFERENCE_WORKERS",
            "REFERENCE_ADMIN_PASSWORD",
            "REFERENCE_MAILBOX_PASSWORD",
            "REFERENCE_SECRET_KEY",
            "REFERENCE_SCRIPT",
        ];
        variables.extend(others.map(|name| (name, "1".into())));
        let files = ["compose.yaml", file].map(|name| suite.directory.join(name));
        let database = Self {
            project: Project {
                files: files.into(),
                variables,
            },
            settings: database_settings(engine, port, password),
        };
        let start = ["up", "--detach", "--quiet-pull", "--wait", "database"];
        database.project.compose(&start)?;
        Ok(Some(database))
    }

    pub fn settings(&self) -> Vec<(&'static str, String)> {
        self.settings.clone()
    }

    /// Sends SQL, and returns one line for each row, with tabs between the cells.
    pub fn ask(&self, system: System, sql: &str) -> Result<String> {
        let script = match system {
            System::Postgres => {
                "psql --username=paperless --no-align --tuples-only --field-separator=$'\\t' \
                 --set=ON_ERROR_STOP=1 --quiet paperless"
            }
            _ => {
                "MYSQL_PWD=\"$MARIADB_PASSWORD\" mariadb --user=paperless --batch \
                 --skip-column-names paperless"
            }
        };
        // All statements are one argument, and a shell passes them on.
        let script = format!("printf '%s' \"$1\" | {script}");
        let run = ["exec", "-T", "database", "bash", "-c", &script, "bash", sql];
        Ok(String::from_utf8(self.project.compose(&run)?)?)
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        if let Err(error) = self.project.compose(&["down", "--volumes"]) {
            eprintln!("the container of the database is still there: {error:#}");
        }
    }
}

fn database_settings(engine: &str, port: String, password: String) -> Vec<(&'static str, String)> {
    vec![
        ("PAPERLESS_DBENGINE", engine.into()),
        ("PAPERLESS_DBHOST", "127.0.0.1".into()),
        ("PAPERLESS_DBPORT", port),
        ("PAPERLESS_DBNAME", "paperless".into()),
        ("PAPERLESS_DBUSER", "paperless".into()),
        ("PAPERLESS_DBPASS", password),
    ]
}

/// The two parts of the suite have different synthetic data, so each has its own
/// reference. The one for a takeover has the data of the cases, and ends before
/// Depaper starts.
#[derive(Clone, Copy)]
pub enum Part {
    Cases,
    Corpus,
    Takeover(System),
}

/// The database of an installation that Depaper takes over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum System {
    Sqlite,
    Postgres,
    #[value(name = "mariadb")]
    MariaDb,
}

impl System {
    /// The name in the settings. SQLite is the default.
    fn engine(self) -> Option<&'static str> {
        match self {
            Self::Sqlite => None,
            Self::Postgres => Some("postgresql"),
            Self::MariaDb => Some("mariadb"),
        }
    }
}

impl Part {
    fn state_file(self) -> &'static str {
        match self {
            Self::Cases => "reference.json",
            Self::Corpus => "reference-corpus.json",
            Self::Takeover(_) => "reference-takeover.json",
        }
    }

    /// What changes for the reference with a database server.
    fn compose_file(self) -> Option<&'static str> {
        match self {
            Self::Takeover(System::Postgres) => Some("compose.postgres.yaml"),
            Self::Takeover(System::MariaDb) => Some("compose.mariadb.yaml"),
            Self::Cases | Self::Corpus | Self::Takeover(System::Sqlite) => None,
        }
    }

    /// The name of the Docker Compose project. Another name lets two people use
    /// one Docker host.
    fn project(self) -> String {
        let name = std::env::var("REFERENCE_PROJECT");
        let name = name.unwrap_or_else(|_| "depaper-comparison".into());
        match self {
            Self::Cases => name,
            Self::Corpus => name + "-corpus",
            Self::Takeover(_) => name + "-takeover",
        }
    }

    /// REFERENCE_PORT and the ports after it. The one for a takeover is followed
    /// by the port of its database.
    fn port(self) -> Result<u16> {
        let port = std::env::var("REFERENCE_PORT").unwrap_or_else(|_| "18017".into());
        let port: u16 = port.parse().context("REFERENCE_PORT")?;
        Ok(match self {
            Self::Cases => port,
            Self::Corpus => port + 1,
            Self::Takeover(_) => port + 2,
        })
    }

    fn workers(self) -> &'static str {
        match self {
            // One import after the other gives documents the same numbers each
            // time.
            Self::Cases | Self::Takeover(_) => "1",
            Self::Corpus => "4",
        }
    }
}

/// Reads the API description and stores it without its texts.
pub fn record_operations(server: &Server, file: &Path) -> Result<Description> {
    let read = |version: u8| {
        let accept = format!("application/vnd.oai.openapi+json; version={version}");
        let headers = BTreeMap::from([("Accept".into(), accept)]);
        let answer = server.client.send("GET", "/api/schema/", &headers, None)?;
        answer
            .json()
            .with_context(|| format!("the API description has the status {}", answer.status))
    };
    let description = Description::from_openapi(&read(10)?, &read(9)?)?;
    write_json(file, &description)?;
    Ok(description)
}

/// Runs the wanted cases on the reference and stores the answers.
pub fn record(
    suite: &Suite,
    server: &mut Server,
    fill: bool,
    wanted: impl Fn(&Case) -> bool,
) -> Result<()> {
    let mut recordings = suite.recordings()?;
    let data = suite.checksum()?;
    let mut problems = Vec::new();
    let mut add = |case: &Case, variant: Variant, outcomes: Vec<crate::run::Outcome>| {
        let mut answers = Vec::new();
        for (step, outcome) in case.steps.iter().zip(outcomes) {
            match outcome.answer {
                Ok(_) if !outcome.missing.is_empty() => problems.push(format!(
                    "{variant}: {}: the answer has no {}, correct `only`",
                    step.title(),
                    outcome.missing.join(" and no ")
                )),
                Ok(answer) if answer.status < 500 => answers.push(answer),
                Ok(answer) => problems.push(format!(
                    "{variant}: {}: the status is {}",
                    step.title(),
                    answer.status
                )),
                Err(reason) => problems.push(format!("{variant}: {}: {reason}", step.title())),
            }
        }
        if answers.len() == case.steps.len() {
            let file = case.id.split('/').next().unwrap_or_default();
            recordings
                .get_mut(file)
                .context("each file has a recording")?
                .insert(case, &suite.checksum_of(case, &data)?, &variant, answers)?;
        }
        Ok(())
    };
    if fill {
        server.fill(suite, &mut add)?;
    }
    server.run(suite, wanted, &mut add)?;
    for (file, cases) in suite.all() {
        let recording = recordings
            .get_mut(file)
            .context("each file has a recording")?;
        recording.keep(cases);
        recording.write(&suite.recording_file(file))?;
    }
    ensure!(
        problems.is_empty(),
        "these cases have no usable answer:\n{}",
        problems.join("\n")
    );
    server.check_leftovers()?;
    Ok(())
}
