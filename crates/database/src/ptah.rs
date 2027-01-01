//! Runs Ptah, the program that applies the migrations.

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;

use serde::Deserialize;
use tokio::process::Command;

use crate::connection::settle_encryption;
use crate::{DatabaseSettings, Error};

/// The table where Ptah records the applied migrations.
pub(crate) const RECORD_TABLE: &str = "depaper_schema_migrations";

/// They change where the certificate authorities of the operating system are.
/// The connections of Depaper itself follow them too.
const AUTHORITIES: [&str; 2] = ["SSL_CERT_FILE", "SSL_CERT_DIR"];

/// The Ptah program of the version that this version of Depaper was tested
/// with.
#[derive(Clone, Debug)]
pub struct Ptah {
    program: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Applied,
    UpToDate,
}

/// The parts of the JSON answer of `ptah migrations up` that Depaper reads.
#[derive(Deserialize)]
struct Answer {
    outcome: String,
    error: Option<AnswerError>,
    status: Option<Status>,
}

#[derive(Deserialize)]
struct AnswerError {
    message: String,
}

#[derive(Deserialize)]
struct Status {
    current_version: u64,
}

impl Ptah {
    /// The same as in `tools/install-ptah.sh`.
    pub const VERSION: &str = "v0.47.3-0.20270101081339-84695a2738fd";

    /// Takes the given program. Without one, looks beside the running program
    /// and then in the search path. Refuses another version, because the
    /// migrations were not tested with it.
    pub async fn find(program: Option<PathBuf>) -> Result<Self, Error> {
        let program = match program {
            // The path stays valid when Ptah runs in another directory.
            Some(program) => std::path::absolute(&program).unwrap_or(program),
            None => search().unwrap_or_else(|| "ptah".into()),
        };
        let output = Command::new(&program)
            .arg("--version")
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output();
        let output = output.await.map_err(|source| Error::PtahMissing {
            program: program.clone(),
            version: Self::VERSION,
            source,
        })?;
        let text = String::from_utf8_lossy(&output.stdout);
        let found = text
            .lines()
            .find_map(|line| line.strip_prefix("Version: "))
            .unwrap_or("unknown");
        if found != Self::VERSION {
            return Err(Error::PtahVersion {
                program,
                found: found.into(),
                expected: Self::VERSION,
            });
        }
        Ok(Self { program })
    }

    /// Applies the migrations of a directory that the database does not have.
    pub async fn migrate(
        &self,
        settings: &DatabaseSettings,
        directory: &Path,
    ) -> Result<Outcome, Error> {
        let settings = &*settle_encryption(settings).await?;
        let mut answer = self.up(settings, directory).await?;
        if let ("unknown", Some(status)) = (answer.outcome.as_str(), &answer.status) {
            // MariaDB cannot undo a schema change, so after a crash nobody
            // knows whether the last statement took effect. Ptah says the same
            // about a schema change that the server refused. The migrations of
            // Depaper for MariaDB can run twice, so the migration starts again
            // from its first statement.
            tracing::warn!(
                "the last migration of the database schema did not end, it starts again"
            );
            let version = status.current_version.to_string();
            self.run(settings, directory, &["set", "--version", &version])
                .await?;
            answer = self.up(settings, directory).await?;
        }
        match answer.outcome.as_str() {
            "applied" => Ok(Outcome::Applied),
            "up-to-date" => Ok(Outcome::UpToDate),
            outcome => Err(Error::Migration {
                system: settings.system(),
                reason: answer
                    .error
                    .map_or_else(|| outcome.to_owned(), |error| error.message),
            }),
        }
    }

    async fn up(&self, settings: &DatabaseSettings, directory: &Path) -> Result<Answer, Error> {
        // A migration that failed is tried again. Ptah skips the statements
        // that took effect, and refuses when the files changed since then.
        // It also refuses to remove a column or a table without the third
        // flag. A person reviewed the SQL before it became part of Depaper.
        let arguments = [
            "up",
            "--verify-sum",
            "--allow-dirty",
            "--allow-destructive",
            "--json",
        ];
        let output = self.run(settings, directory, &arguments).await?;
        serde_json::from_slice(&output.stdout).map_err(|source| Error::PtahAnswer {
            answer: String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned(),
            source,
        })
    }

    async fn run(
        &self,
        settings: &DatabaseSettings,
        directory: &Path,
        arguments: &[&str],
    ) -> Result<Output, Error> {
        let mut command = Command::new(&self.program);
        command
            .arg("migrations")
            .args(arguments)
            .args([OsString::from("--migrations-dir"), directory.into()])
            .args(["--migrations-table", RECORD_TABLE])
            // Ptah reads settings from its environment and from files in its
            // working directory. Only the ones that Depaper gives may count.
            .env_clear()
            .env("PTAH_DB_URL", settings.ptah_url())
            .envs(
                AUTHORITIES
                    .iter()
                    .filter_map(|name| Some((name, env::var_os(name)?))),
            )
            .current_dir(directory)
            .stdin(Stdio::null())
            .kill_on_drop(true);
        let output = command.output();
        tokio::pin!(output);
        let output = tokio::select! {
            biased;
            result = &mut output => result,
            () = tokio::time::sleep(Duration::from_secs(3)) => {
                tracing::info!(
                    system = %settings.system(),
                    "waiting for the database migration; an earlier migration may still hold the lock. No action is needed"
                );
                output.await
            }
        };
        output.map_err(|source| Error::PtahMissing {
            program: self.program.clone(),
            version: Self::VERSION,
            source,
        })
    }
}

fn search() -> Option<PathBuf> {
    let beside = env::current_exe()
        .ok()
        .and_then(|program| program.parent().map(Path::to_owned));
    let search_path = env::var_os("PATH").unwrap_or_default();
    beside
        .into_iter()
        .chain(env::split_paths(&search_path))
        .map(|directory| directory.join("ptah"))
        .find(|program| program.is_file())
}
