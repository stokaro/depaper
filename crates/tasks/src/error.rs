#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Database(#[from] depaper_database::Error),

    /// Another process has closed the record, or this one has, for example at
    /// the time limit. The caller must undo its transaction.
    #[error("the task does not belong to this process anymore")]
    Lost,
}

/// The message with all its causes.
pub(crate) fn chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text = format!("{text}: {cause}");
        source = cause.source();
    }
    depaper_database::escaped(text)
}
