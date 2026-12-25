//! How a step of an operation ends when it has no result.

use depaper_database::Meaning;
use depaper_tasks::Running;

use crate::document::bulk_task::TRIES;
use crate::persistence::{GaveUp, persist};
use crate::{Archive, Error};

/// Why the work did not happen.
pub(super) enum End {
    /// The user cannot sign in anymore.
    NoAccount,
    /// The record has its end already.
    Lost,
    /// The queue ends the task.
    Stopped,
    Failed(Error),
}

impl End {
    /// Whether nothing has happened. A stop, or a cut connection, can come after
    /// a commit without an answer.
    pub fn is_certain(&self) -> bool {
        match self {
            Self::NoAccount => true,
            Self::Lost | Self::Stopped => false,
            Self::Failed(error) => !matches!(error.meaning(), Meaning::Cut | Meaning::Away),
        }
    }
}

impl<E: Into<Error>> From<E> for End {
    fn from(error: E) -> Self {
        Self::Failed(error.into())
    }
}

/// Repeats a step after a failure that can pass. Every other end is final.
pub(super) async fn patiently<T, F>(
    archive: &Archive,
    task: &Running,
    operation: &str,
    step: impl Fn() -> F,
) -> Result<T, End>
where
    F: Future<Output = Result<T, End>>,
{
    let step = || {
        let step = step();
        async move {
            match step.await {
                Err(End::Failed(error)) => Err(error),
                end => Ok(end),
            }
        }
    };
    match persist(archive, task, operation, TRIES, step).await {
        Ok(end) => end,
        Err(GaveUp::Stopped) => Err(End::Stopped),
        Err(GaveUp::Failed(error)) => Err(End::Failed(error)),
    }
}
