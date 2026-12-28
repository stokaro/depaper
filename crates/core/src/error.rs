use std::path::PathBuf;
use std::time::Duration;

use depaper_database::{Changes, Meaning, Trouble};
use depaper_processing::{Error as ProcessingError, InstallationError};
use depaper_texts::Text;

use crate::document::QueryProblem;

/// Why the archive did not do what an actor asked for.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The object does not exist, or the actor may not see it. The caller cannot
    /// tell the two cases apart, and must not try to.
    #[error("the object does not exist")]
    NotFound,

    #[error("{0}")]
    Forbidden(Text),

    /// The user can correct this.
    #[error("the input is wrong: {0}")]
    Invalid(Problems),

    /// The query of a client for the values of custom fields is wrong.
    #[error("the query is wrong: {}", .0.message)]
    WrongQuery(Box<QueryProblem>),

    /// The settings turn the history of changes off.
    #[error("the history of changes is turned off")]
    NoHistory,

    /// The sign-in of the request does not count anymore. The account has got another password
    /// or was turned off since then.
    #[error("the sign-in has ended in the meantime")]
    SignInEnded,

    /// Somebody saved the object after the caller read it.
    #[error("the object changed in the meantime")]
    ChangedMeanwhile,

    /// The new settings of a custom field do not have a choice that the client
    /// did not name as removed.
    #[error("the field has a choice that the change would take away unnamed")]
    ChoiceMissing,

    /// A deletion would take more than the caller has named.
    #[error("the deletion would take more objects than expected")]
    MoreThanExpected,

    /// The selection has another number of documents than the user has seen.
    #[error("the selection has {found} documents and not {expected}")]
    OtherCount { expected: i64, found: i64 },

    #[error("too many sign-ins wait for the check of their password")]
    Busy,

    /// Other slow reads have all places.
    #[error("too many slow requests run at the same time")]
    Crowded,

    #[error("the database needed more than {0:?} for one part of a request")]
    TooSlow(Duration),

    /// The uploaded file has more bytes than the settings allow.
    #[error("the file has more than {limit} bytes")]
    TooLarge { limit: u64 },

    /// A user has more imports in the queue than Depaper accepts.
    #[error("too many imports of this user wait")]
    TooManyImports,

    /// The key of an upload belongs to another file.
    #[error("the key of this upload belongs to another file")]
    OtherContent,

    #[error("the disk has no place for another file")]
    NoSpace,

    /// The folder for the files that wait for their import does not work.
    #[error(
        "cannot use the folder {} for imports; check the rights and the disk of \
         PAPERLESS_DATA_DIR",
        folder.display()
    )]
    Files {
        folder: PathBuf,
        source: std::io::Error,
    },

    /// An import would store its files in the wrong place.
    #[error(
        "cannot find any original of this archive, for example {} is missing; probably the volume \
         is not mounted, or PAPERLESS_MEDIA_ROOT names another folder",
        path.display()
    )]
    MediaMissing { path: PathBuf },

    /// A deletion in this folder would take files that are not from an export.
    #[error(
        "{} has other files, for example {}, and no export, so nothing was written or deleted \
         there; if it is the right folder, run the command once without `--delete`; otherwise, \
         use an empty folder",
        target.display(),
        other.display()
    )]
    NotAnExport { target: PathBuf, other: PathBuf },

    /// Nobody knows which files an old installation still needs.
    #[error("cannot ask the old database for its files: {0}")]
    OldFilesUnknown(String),

    /// The files of a document can have names that only this note knows.
    #[error("nobody can read the note about the names of the files of the document {0}")]
    UnreadableNote(i64),

    /// The programs that read documents do not work.
    #[error("cannot examine the file")]
    Processing(#[source] depaper_processing::Error),

    /// No template of any user can run, so this one is not the reason.
    #[error("cannot test the template for file names")]
    TemplateProcess(#[source] depaper_file_names::Error),

    #[error("no program for the templates of file names is known here")]
    NoTemplates,

    #[error(transparent)]
    Storage(#[from] depaper_storage::Error),

    #[error(transparent)]
    Restore(#[from] crate::RestoreError),

    #[error(transparent)]
    Database(#[from] depaper_database::Error),

    #[error(transparent)]
    SearchIndex(#[from] depaper_search::Error),

    #[error("the program for the search index stopped at a problem in it")]
    SearchStopped,

    #[error("there is no search index")]
    NoSearch,

    #[error("the automatic matching is not known here; it needs PAPERLESS_SECRET_KEY")]
    NoAutomaticMatching,

    #[error("could not evaluate a rule for an OCR template")]
    OcrRule,

    #[error(
        "there is nothing to learn from, because no document in the archive is without an inbox \
         tag; an inbox tag says that nobody has checked the document yet"
    )]
    NothingToLearn,

    #[error("cannot learn from the documents")]
    Learning(#[source] depaper_learning::ProcessError),

    #[error("cannot write what the server has learned to {}", path.display())]
    ModelFile {
        path: std::path::PathBuf,
        source: std::io::Error,
    },

    #[error("PAPERLESS_SECRET_KEY is not known here, and stored passwords need it")]
    NoSecretKey,

    #[error("the operating system has no random numbers")]
    NoRandomNumbers,

    #[error("a check of a password ended without a result")]
    PasswordCheck(#[source] tokio::task::JoinError),
}

/// The most messages for one field.
const MOST_OF_FIELD: usize = 20;

/// What is wrong with an input, for each field.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Problems(Vec<Problem>);

#[derive(Debug, PartialEq, Eq)]
pub struct Problem {
    /// The name of the field in the API, or `error` for a name that is taken.
    pub field: &'static str,
    /// For a list of objects: the position in the list, and the field there.
    pub place: Option<(usize, &'static str)>,
    pub message: Text,
}

impl Problems {
    /// The name in the API for a problem with a whole object in a list.
    pub const WHOLE: &'static str = "non_field_errors";

    pub fn one(field: &'static str, message: Text) -> Self {
        let mut problems = Self::default();
        problems.add(field, message);
        problems
    }

    /// After the first messages for a field, the others do not help anybody.
    /// Without this limit, a long wrong list has a very long answer.
    pub fn add(&mut self, field: &'static str, message: Text) {
        self.push(Problem {
            field,
            place: None,
            message,
        });
    }

    /// A problem with an object in a list.
    pub(crate) fn add_in_list(
        &mut self,
        field: &'static str,
        position: usize,
        name: &'static str,
        message: Text,
    ) {
        self.push(Problem {
            field,
            place: Some((position, name)),
            message,
        });
    }

    /// The problems of an object in a list.
    pub(crate) fn extend_in_list(&mut self, field: &'static str, position: usize, others: Self) {
        for problem in others {
            self.add_in_list(field, position, problem.field, problem.message);
        }
    }

    fn push(&mut self, problem: Problem) {
        let of_field = self.0.iter().filter(|known| known.field == problem.field);
        if of_field.count() < MOST_OF_FIELD {
            self.0.push(problem);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn extend(&mut self, others: Self) {
        for problem in others {
            self.push(problem);
        }
    }

    pub(crate) fn into_result<T>(self, value: T) -> Result<T, Self> {
        match self.is_empty() {
            true => Ok(value),
            false => Err(self),
        }
    }
}

impl IntoIterator for Problems {
    type Item = Problem;
    type IntoIter = std::vec::IntoIter<Problem>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl Error {
    /// Whether nothing is wrong but a full disk, also the one of a database
    /// server.
    pub fn is_disk_full(&self) -> bool {
        match self {
            Self::NoSpace
            | Self::Storage(depaper_storage::Error::DiskFull { .. })
            | Self::Processing(ProcessingError::Installation(InstallationError::NoSpace)) => true,
            Self::Database(error) => error.is_disk_full(),
            _ => false,
        }
    }

    /// The limit of the database for one change, in bytes, if this one is larger.
    pub fn exceeded_limit(&self) -> Option<u64> {
        match self {
            Self::Database(depaper_database::Error::StatementTooLarge { limit, .. }) => {
                Some(*limit)
            }
            _ => None,
        }
    }

    /// What this means for somebody who can do the same again. An error that is
    /// not about the database is a refusal.
    pub(crate) fn meaning(&self) -> Meaning {
        match self {
            Self::Database(error) => error.meaning(),
            _ => Meaning::Refusal,
        }
    }

    /// Whether the same work on every other document, file or note would have this
    /// error now, so that all of it has to wait. Only what is known to be of this
    /// kind is in the list. After every other error, the work goes on with the next
    /// one.
    pub fn concerns_all(&self) -> bool {
        use depaper_storage::Error as Storage;
        match self {
            // A conflict has run again until now. If it is still there, it counts
            // for all, because a busy database gives it too.
            Self::Database(error) => {
                let is_away = matches!(error.meaning(), Meaning::Away | Meaning::Cut);
                is_away || error.trouble().is_some() || error.is_disk_full()
            }
            Self::Storage(
                Storage::LockTimeout { .. }
                | Storage::Lock { .. }
                | Storage::MediaRootMissing { .. },
            ) => true,
            Self::Storage(error) => error.of_the_disk().is_some(),
            // As long as nobody knows what paperless-ngx still needs, all files stay.
            Self::OldFilesUnknown(_) | Self::NoRandomNumbers | Self::MediaMissing { .. } => true,
            _ => self.is_disk_full(),
        }
    }

    /// Why the database does not do its work at the moment. Then nothing has
    /// changed, and the same request can succeed later.
    pub fn trouble(&self) -> Option<Trouble> {
        let Self::Database(error) = self else {
            return None;
        };
        error.trouble().filter(|_| !Changes::are_final())
    }
}

impl From<QueryProblem> for Error {
    fn from(problem: QueryProblem) -> Self {
        Self::WrongQuery(Box::new(problem))
    }
}

impl From<Problems> for Error {
    fn from(problems: Problems) -> Self {
        Self::Invalid(problems)
    }
}

impl std::fmt::Display for Problems {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (index, problem) in self.0.iter().enumerate() {
            let separator = if index == 0 { "" } else { " " };
            write!(
                formatter,
                "{separator}{}: {}",
                problem.field, problem.message
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_has_each_reason_once() {
        let mut runner = depaper_file_names::Runner::new("/nowhere/depaper".into());
        let error = Error::TemplateProcess(runner.try_out("{{ title }}").unwrap_err());
        let reasons = crate::causes(&error);
        let start = "cannot test the template for file names: the process for templates did not \
                     run: ";
        assert!(reasons.starts_with(start), "{reasons}");
        assert_eq!(reasons.matches("did not run").count(), 1, "{reasons}");
    }

    #[test]
    fn only_what_every_document_would_meet_concerns_all() {
        use depaper_database::Error as Database;
        use depaper_storage::Error as Storage;

        let path = || PathBuf::from("media");
        let of_system = |number| std::io::Error::from_raw_os_error(number);
        let all = [
            Error::from(Database::NoTurn {
                needed: "a connection",
                waited: Duration::ZERO,
                others: 1,
            }),
            Error::NoSpace,
            Error::Processing(InstallationError::NoSpace.into()),
            Error::OldFilesUnknown("it is away".into()),
            Error::MediaMissing { path: path() },
            Error::Storage(Storage::DiskFull { path: path() }),
            Error::Storage(Storage::LockTimeout {
                path: path(),
                limit: Duration::from_secs(1),
            }),
            Error::Storage(Storage::Io {
                path: path(),
                source: of_system(5),
            }),
        ];
        for error in all {
            assert!(error.concerns_all(), "{error:?}");
        }
        let one = [
            Error::from(Database::StatementTooLarge { bytes: 9, limit: 8 }),
            Error::from(Database::AttemptLost),
            Error::Storage(Storage::PermissionDenied { path: path() }),
            Error::Storage(Storage::NameTooLong { path: path() }),
            Error::Storage(Storage::Io {
                path: path(),
                source: of_system(27),
            }),
        ];
        for error in one {
            assert!(!error.concerns_all(), "{error:?}");
        }
    }
}
