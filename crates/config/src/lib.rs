//! The settings of Depaper: their names, types, defaults and sources.
//!
//! The names and the syntax of the values are the ones of paperless-ngx, so
//! that the configuration of an existing installation works. `names.rs` has
//! the list of all settings and explains how to add one. `docs/settings.md`
//! explains the rules to users.

mod database;
mod file;
mod hidden;
mod names;
mod providers;
mod settings;
mod sources;
mod value;

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

pub use depaper_database::DatabaseSettings;
pub use depaper_database::Password;
pub use depaper_mail::MailSettings;
pub use depaper_search::Language;
pub use depaper_tasks::Schedule;
pub use hidden::Hidden;
pub use jiff::tz::TimeZone;
pub use providers::{Provider, TokenAuth};
pub use settings::{
    Accounts, Administrator, Confirmation, Connections, Consumption, Container, ContainerFolder,
    ContainerUser, Dates, Directories, Import, ImportScripts, LanguageModel, Listen, LogSettings,
    MailClient, MailProviders, Ocr, Proxy, RemoteOcr, Settings, SignIn,
};
pub use sources::ModelDefaults;
pub use url::Url;
pub use value::{
    ArchiveFileGeneration, BasePath, Cleaning, ColorConversion, HttpsHeader, MailLayout, OcrMode,
    OutputType, Rate, SecretKey,
};

use sources::{Unread, Values};

/// The largest resolution for pictures. The text recognition has the same limit.
pub const MOST_DPI: u32 = 9600;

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
    /// The same settings, with the default in the place of each wrong value.
    /// They are only for more checks, so that all problems come at once.
    pub usable: Settings,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
    /// What the log must not show, also in the messages of other crates.
    pub hidden: Hidden,
}

/// Everything that is wrong with the settings. Each text names the variable.
#[derive(Debug, thiserror::Error)]
#[error("{}", .0.join("\n"))]
pub struct Problems(pub Vec<String>);

/// Reads the settings from the environment, the secret files that it names,
/// and the configuration file.
pub fn load(environment: impl IntoIterator<Item = (OsString, OsString)>) -> Loaded {
    Environment::new(environment).load(Files::All)
}

/// The variables of the environment, for a program that starts as root and
/// gives up root on the way.
///
/// Whoever starts the container writes the environment, and nobody else. The
/// configuration file can be in a folder that the user of the server, or other
/// people, can write to. So root must use nothing from it.
pub struct Environment(Values);

/// Which files `Environment::load` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Files {
    /// The configuration file, and the secret files that it and the
    /// environment name.
    All,
    /// The same, after the program has given up root. A file that only root can
    /// read is a mistake then.
    AllWithoutRoot,
    /// None, because the environment has a mistake and root cannot be given up.
    None,
}

impl Environment {
    pub fn new(environment: impl IntoIterator<Item = (OsString, OsString)>) -> Self {
        Self(Values::new(environment))
    }

    /// What root does at the start of the container.
    pub fn container(&self) -> Result<Container, Problems> {
        let mut values = self.0.clone();
        let container = Container::read(&mut values);
        match values.problems.is_empty() {
            true => Ok(container),
            false => Err(Problems(values.problems)),
        }
    }

    /// Reads the secret files that the environment names. If `read` refuses
    /// one, `load` tries it again.
    pub fn read_secret_files(&mut self, read: impl Fn(&Path) -> io::Result<Vec<u8>>) {
        self.0.read_secret_files(read);
    }

    /// The values that `read_secret_files` has read, for the scripts of the user.
    pub fn secret_values(&self) -> Vec<(String, OsString)> {
        self.0.secret_values()
    }

    /// The address of the server, also if other settings are wrong or cannot be
    /// read. The texts say which files with a part of the address cannot be read.
    pub fn listen(self, files: Files) -> (Listen, Vec<String>) {
        let Self(mut values) = self;
        values.read_files(&FILES.map(PathBuf::from), files == Files::AllWithoutRoot);
        let names = ["PAPERLESS_PORT_FILE", "PAPERLESS_BIND_ADDR_FILE"];
        let unread = values.unread.iter();
        let unread = unread.filter(|file| names.contains(&file.variable.as_str()));
        let unread = unread.map(Unread::without_effect).collect();
        (Listen::read(&mut values), unread)
    }

    pub fn load(self, files: Files) -> Loaded {
        let Self(mut values) = self;
        if files != Files::None {
            values.read_files(&FILES.map(PathBuf::from), files == Files::AllWithoutRoot);
        }
        values.check_names();
        let mut settings = Settings::read(&mut values);
        settings.without_effect = std::mem::take(&mut values.without_effect);
        let unused = database::without_effect(&settings.database, &values);
        values.report_unread(unused);
        Loaded {
            settings: match values.problems.is_empty() {
                true => Ok(settings.clone()),
                false => Err(Problems(values.problems)),
            },
            usable: settings,
            warnings: values.warnings,
            notes: values.notes,
            hidden: values.hidden,
        }
    }
}
