use std::io;

use tantivy::TantivyError;
use tantivy::directory::error::LockError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("there is no search index")]
    Missing,
    /// The index is of another version of Depaper, or for another language or
    /// archive.
    #[error("the search index is {0}")]
    Outdated(String),
    /// Another process writes at the moment.
    #[error("another program writes to the search index")]
    Busy,
    #[error("the search takes too long")]
    TooExpensive,
    #[error("the folder of the search index cannot be used")]
    Folder(#[from] io::Error),
    #[error("the search index has a problem: {0}")]
    Engine(TantivyError),
}

impl From<TantivyError> for Error {
    fn from(error: TantivyError) -> Self {
        match error {
            TantivyError::LockFailure(LockError::LockBusy, _) => Self::Busy,
            error => Self::Engine(error),
        }
    }
}
