//! Reading a stored document again, for example after a change of the settings for
//! OCR. The document gets another text, another archive file and another thumbnail.
//! Its original never changes.
//!
//! The work has two parts. `reading.rs` reads a private copy of the original. That
//! can take an hour, so others can import and move files meanwhile. `storing.rs`
//! has the lock of the media folder. It looks first whether the document is still
//! the one that was read, and gives it the new files then.
//!
//! `docs/documents.md` explains the order of the steps and what an interruption
//! leaves.

mod many;
mod reading;
mod storing;
mod task;

use std::time::Duration;

use depaper_processing::{Error as ProcessingError, SettingsError, Stop};
use depaper_storage::Error as StorageError;
use depaper_tasks::{Failure, Outcome, Running};
use tokio::time::sleep;

pub use many::{ReadCounts, Unread};
pub(crate) use task::{counts, explain, new_task, run};

use crate::persistence::{GaveUp, Tries, Waits, concerns_all, persist};
use crate::trash::Trash;
use crate::{Error, Imports, reasons};

/// A finished reading is worth some patience.
const TRIES: Tries = Tries {
    refusals: 5,
    conflicts: 200,
};

/// How often a command looks whether it has to stop.
const LOOK: Duration = Duration::from_millis(200);

/// What a document gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhatAgain {
    /// The text, the archive file if the settings want one, and the thumbnail.
    Everything,
    Thumbnail,
}

/// What a reading did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadAgain {
    Done,
    /// The document is in the trash or gone. The log has nothing about it.
    NotThere,
    /// The document stays as it was. The log has the reason.
    Failed,
    /// Somebody wants the work to end.
    Stopped,
}

/// Reads stored documents again. Clones share one state.
#[derive(Clone)]
pub struct Renewals {
    imports: Imports,
    trash: Trash,
}

/// Who wants a document to be read.
#[derive(Clone, Copy)]
enum Caller<'a> {
    Task(&'a Running, &'a Stop),
    Command(&'a Stop),
}

impl Caller<'_> {
    fn stop(&self) -> &Stop {
        match self {
            Self::Task(_, stop) | Self::Command(stop) => stop,
        }
    }
}

impl Waits for Caller<'_> {
    async fn stopped(&self) {
        match self {
            Self::Task(task, _) => task.stopped().await,
            Self::Command(stop) => {
                while !stop.is_stopped() {
                    sleep(LOOK).await;
                }
            }
        }
    }

    fn task_id(&self) -> Option<&str> {
        match self {
            Self::Task(task, _) => task.task_id(),
            Self::Command(_) => None,
        }
    }
}

/// Why a document stays as it was.
#[derive(Debug)]
enum Trouble {
    Stopped,
    /// It is in the trash or gone.
    NotThere,
    /// The type of the error, and a sentence for whoever can see the task.
    Refused(&'static str, String),
    /// It is perhaps the same for all documents.
    Failed(Error),
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        Self::Failed(error)
    }
}

impl Trouble {
    /// The document or its files are the reason.
    fn of_document(message: impl Into<String>) -> Self {
        Self::Refused("ConsumerError", message.into())
    }

    /// The server is the reason, and somebody has to repair it.
    fn of_server(message: &str) -> Self {
        let message = format!(
            "{message} The document is not the reason. An administrator has to repair this first."
        );
        Self::Refused("InstallationError", message)
    }

    fn of_storage(error: &StorageError) -> Self {
        if let StorageError::LockTimeout { .. } = error {
            return Self::Stopped;
        }
        tracing::error!(
            "cannot store the new files of a document: {}",
            reasons(error)
        );
        let reason = match error {
            StorageError::DiskFull { .. } => "the disk of the media folder is full",
            StorageError::ReadOnly { .. } => "the media folder is read-only",
            StorageError::PermissionDenied { .. } => {
                "Depaper has no permission to write into the media folder"
            }
            _ => "the log of the server has the reason",
        };
        Self::of_server(&format!("Depaper cannot store the new files: {reason}."))
    }

    fn of_processing(error: &ProcessingError) -> Self {
        match error {
            ProcessingError::File(error) => Self::of_document(format!("{error}.")),
            ProcessingError::Settings(error) => Self::of_settings(error),
            ProcessingError::Installation(error) => Self::of_server(&format!("{error}.")),
            ProcessingError::Canceled => Self::Stopped,
        }
    }

    fn of_settings(error: &SettingsError) -> Self {
        let message = format!(
            "{error}. The document is not the reason. An administrator has to correct the \
             setting first."
        );
        Self::Refused("SettingsError", message)
    }
}

impl Renewals {
    pub fn new(imports: Imports) -> Self {
        let (archive, media) = (imports.archive().clone(), imports.media().clone());
        let old_files = imports.settings().old_files.clone();
        Self {
            trash: Trash::of_renewals(archive, media, old_files),
            imports,
        }
    }

    /// Reads the newest version of a document again. The end of the task comes with the
    /// change.
    async fn renew(
        &self,
        caller: Caller<'_>,
        document: i64,
        what: WhatAgain,
    ) -> Result<Outcome, Trouble> {
        let reading = self.read(caller, document, what).await?;
        self.store(caller, reading).await
    }

    /// Reads a document for a command.
    ///
    /// # Errors
    ///
    /// The error concerns all documents, so the command has to end.
    async fn read_again(
        &self,
        document: i64,
        what: WhatAgain,
        stop: &Stop,
    ) -> Result<ReadAgain, Error> {
        match self.renew(Caller::Command(stop), document, what).await {
            Ok(_) => Ok(ReadAgain::Done),
            Err(Trouble::NotThere) => Ok(ReadAgain::NotThere),
            Err(Trouble::Stopped) => Ok(ReadAgain::Stopped),
            Err(Trouble::Refused(_, message)) => {
                tracing::error!(document, "the document stays as it was: {message}");
                Ok(ReadAgain::Failed)
            }
            Err(Trouble::Failed(error)) => {
                if concerns_all(self.imports.archive(), &error).await {
                    return Err(error);
                }
                tracing::error!(
                    document,
                    "the document stays as it was: {}",
                    reasons(&error)
                );
                Ok(ReadAgain::Failed)
            }
        }
    }

    /// Ends what an earlier program has left. The server does the same at its start.
    pub async fn finish(&self) {
        self.trash.end_renewals().await;
    }

    /// Repeats a step while the database does not answer.
    async fn persist<T, F>(
        &self,
        caller: Caller<'_>,
        document: i64,
        step: impl Fn() -> F,
    ) -> Result<T, Trouble>
    where
        F: Future<Output = Result<T, Error>>,
    {
        let work = format!("the document {document}");
        let result = persist(self.imports.archive(), &caller, &work, TRIES, step).await;
        result.map_err(|end| match end {
            GaveUp::Stopped => Trouble::Stopped,
            GaveUp::Failed(error) => Trouble::Failed(error),
        })
    }
}

/// The words in the record of a task.
fn failure(document: i64, trouble: Trouble) -> Failure {
    let failure = match trouble {
        Trouble::Stopped => Failure::new("Stopped", "The work was stopped."),
        Trouble::NotThere => Failure::new(
            "ConsumerError",
            "The document is in the trash or removed, so nobody has read it.",
        ),
        Trouble::Refused(error_type, message) => Failure::new(
            error_type,
            format!("The document stays as it was. {message}"),
        ),
        Trouble::Failed(error) => {
            tracing::error!(
                document,
                "cannot read a document again: {}",
                reasons(&error)
            );
            if let Error::MediaMissing { .. } = error {
                let message = "The media folder has no file of this archive, so perhaps its disk \
                               is not mounted.";
                return self::failure(document, Trouble::of_server(message));
            }
            crate::document::bulk_task::of_database(&error)
        }
    };
    failure.with("document_id", document)
}
