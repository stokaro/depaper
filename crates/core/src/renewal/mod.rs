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

use depaper_processing::{Error as ProcessingError, InstallationError, SettingsError, Stop};
use depaper_storage::Error as StorageError;
use depaper_tasks::{Failure, Outcome, Running};
use tokio::time::sleep;

pub use many::{ReadCounts, Unread};
pub(crate) use task::{counts, explain, new_task, run};

use crate::persistence::{GaveUp, Tries, Waits, concerns_all, persist};
use crate::trash::{Stuck, Trash};
use crate::{Error, Imports, Moves, reasons};

/// A finished reading is worth some patience.
const TRIES: Tries = Tries {
    refusals: 5,
    conflicts: 200,
};

/// How often a command looks whether it has to stop.
const LOOK: Duration = Duration::from_millis(200);

/// How often a server looks for the notes of killed programs. It is one question to
/// the database if there are none.
const LOOK_FOR_NOTES: Duration = Duration::from_secs(30);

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
    moves: Moves,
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

    fn of_storage(error: StorageError) -> Self {
        match error {
            StorageError::LockTimeout { .. } => Self::Stopped,
            error => Self::Failed(error.into()),
        }
    }

    fn of_processing(error: &ProcessingError) -> Self {
        match error {
            ProcessingError::File(error) => Self::of_document(format!("{error}.")),
            ProcessingError::Settings(error) => Self::of_settings(error),
            // Nobody can read the other documents either.
            ProcessingError::Installation(InstallationError::NoSpace) => {
                Self::Failed(Error::NoSpace)
            }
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
        let moves = Moves::new(imports.clone());
        Self {
            trash: Trash::of_renewals(archive, media, old_files, moves.clone()),
            moves,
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

    /// Ends what programs have left that were killed: a command that read documents
    /// again, or one that gave files other names.
    pub async fn finish(&self) {
        self.try_to_finish(&mut Stuck::default()).await;
    }

    async fn try_to_finish(&self, stuck: &mut Stuck) {
        let moved = self.moves.repair().await;
        let ended = self.trash.end_renewals(stuck).await;
        let troubles = [moved.err(), ended.err()].into_iter().flatten();
        let troubles: Vec<_> = troubles.map(|error| reasons(&error)).collect();
        let trouble = (!troubles.is_empty()).then(|| troubles.join("; "));
        if stuck.is_news(trouble.clone()) {
            tracing::warn!(
                "cannot end the work of a program that was killed, and the server tries it \
                 again: {}",
                trouble.unwrap_or_default()
            );
        }
    }

    /// Does this for a server, until somebody stops it. A command can be killed beside
    /// it at any time, and nobody else would look for its notes until the next start.
    pub async fn run(&self) {
        let mut stuck = Stuck::default();
        loop {
            // The start of the server has just done it.
            sleep(LOOK_FOR_NOTES).await;
            self.try_to_finish(&mut stuck).await;
        }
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

fn not_stored(error: &StorageError) -> String {
    let reason = match error {
        StorageError::DiskFull { .. } => "the disk of the media folder is full",
        StorageError::ReadOnly { .. } => "the media folder is read-only",
        StorageError::PermissionDenied { .. } => {
            "Depaper has no permission to write into the media folder"
        }
        _ => "the log of the server has the reason",
    };
    format!("Depaper cannot store the new files: {reason}.")
}

/// The errors of the engines begin with a small letter.
fn sentence(message: &str) -> String {
    let mut rest = message.chars();
    let first = rest.next().into_iter().flat_map(char::to_uppercase);
    first.chain(rest).collect()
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
            format!("The document stays as it was. {}", sentence(&message)),
        ),
        Trouble::Failed(error) => {
            tracing::error!(
                document,
                "cannot read a document again: {}",
                reasons(&error)
            );
            match &error {
                Error::MediaMissing { .. } => {
                    let message = "The media folder has no file of this archive, so perhaps its \
                                   disk is not mounted.";
                    return self::failure(document, Trouble::of_server(message));
                }
                Error::Storage(error) => {
                    return self::failure(document, Trouble::of_server(&not_stored(error)));
                }
                error => crate::document::bulk_task::of_database(error),
            }
        }
    };
    failure.with("document_id", document)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_is_a_whole_sentence() {
        let error = "the data for the OCR language xyz is not installed.";
        let failure = failure(5, Trouble::of_document(error));
        assert_eq!(
            failure.message(),
            "The document stays as it was. The data for the OCR language xyz is not installed."
        );
        assert_eq!(sentence(""), "");
    }

    /// Otherwise a command would read thousands of documents for nothing.
    #[test]
    fn a_full_disk_concerns_all_documents() {
        let path = || "/media/documents/archive/1.pdf".into();
        for (error, words) in [
            (StorageError::DiskFull { path: path() }, "is full"),
            (StorageError::ReadOnly { path: path() }, "is read-only"),
        ] {
            let Trouble::Failed(error) = Trouble::of_storage(error) else {
                panic!("{words}");
            };
            assert!(error.concerns_all());
            let failure = failure(5, Trouble::Failed(error));
            assert!(failure.message().contains(words), "{}", failure.message());
            // The path is only for the log.
            assert!(!failure.message().contains("/media"));
        }
        let full = ProcessingError::Installation(InstallationError::NoSpace);
        let Trouble::Failed(error) = Trouble::of_processing(&full) else {
            panic!("another trouble");
        };
        assert!(error.concerns_all());
    }
}
