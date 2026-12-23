//! The settings of Depaper: their names, types, defaults and sources.
//!
//! The names and the syntax of the values are the ones of paperless-ngx, so
//! that the configuration of an existing installation works. `names.rs` has
//! the list of all settings and explains how to add one. `docs/settings.md`
//! explains the rules to users.

mod database;
mod file;
mod names;
mod schedule;
mod settings;
mod sources;
mod value;

use std::ffi::OsString;
use std::path::PathBuf;

pub use depaper_database::Password;
pub use depaper_search::Language;
pub use jiff::tz::TimeZone;
pub use schedule::{Cron, Schedule};
pub use settings::{
    Administrator, ContainerUser, Directories, Import, Listen, Ocr, Proxy, Settings, SignIn,
};
pub use url::Url;
pub use value::{
    ArchiveFileGeneration, BasePath, Cleaning, ColorConversion, HttpsHeader, OcrMode, OutputType,
    Rate, SecretKey,
};

use sources::Values;

/// The home of an installation in the container. The default folders are here.
const INSTALLATION: &str = "/usr/src/paperless";

/// The places of the configuration file. The first one that exists counts.
const FILES: [&str; 3] = [
    "/usr/src/paperless/paperless.conf",
    "/etc/paperless.conf",
    "/usr/local/etc/paperless.conf",
];

/// The result of `load`. The caller writes the texts to the log, after it has
/// set up the log with the settings. No text contains a secret.
#[derive(Debug)]
pub struct Loaded {
    pub settings: Result<Settings, Problems>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
}

/// Everything that is wrong with the settings. Each text names the variable.
#[derive(Debug, thiserror::Error)]
#[error("{}", .0.join("\n"))]
pub struct Problems(pub Vec<String>);

/// Reads the settings from the environment, the secret files that it names,
/// and the configuration file.
pub fn load(environment: impl IntoIterator<Item = (OsString, OsString)>) -> Loaded {
    let mut values = Values::read(environment, &FILES.map(PathBuf::from));
    let settings = Settings::read(&mut values);
    Loaded {
        settings: match values.problems.is_empty() {
            true => Ok(settings),
            false => Err(Problems(values.problems)),
        },
        warnings: values.warnings,
        notes: values.notes,
    }
}
