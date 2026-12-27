//! The log files: Depaper writes them, turns them over and reads them for the API.
//! `docs/logs.md` explains them to administrators.

mod files;
mod layer;
mod line;
mod read;

use std::path::{Path, PathBuf};

pub use files::Limits;
pub use layer::LogFiles;
pub use line::{SHORT_ID, TASK, is_wanted};
pub use read::{Lines, existing};

/// One of the three logs. Other programs know their names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Log {
    /// Everything that is not in the other two.
    Application,
    /// The fetching of mail.
    Mail,
    /// The queue of the background tasks.
    Tasks,
}

impl Log {
    /// In the order of the API.
    pub const ALL: [Self; 3] = [Self::Application, Self::Mail, Self::Tasks];

    pub fn name(self) -> &'static str {
        match self {
            Self::Application => "paperless",
            Self::Mail => "mail",
            Self::Tasks => "celery",
        }
    }

    /// Nothing else is the name of a log, so no request reaches another file.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|log| log.name() == name)
    }

    fn path(self, folder: &Path) -> PathBuf {
        folder.join(format!("{}.log", self.name()))
    }
}

/// The place of an older file. The one with the number 1 is the newest of them.
fn older(path: &Path, number: u32) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{number}"));
    name.into()
}
