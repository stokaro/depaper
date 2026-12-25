use std::io;

/// Why a child process gave no result.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("{program} did not run: {reason}")]
    NotStarted { program: String, reason: String },
    #[error("{program} was stopped by the system: {reason}")]
    Stopped { program: String, reason: String },
    /// Signal 9. Nobody can say from outside who sent it, and the system does so
    /// when the computer has no memory left.
    #[error("{program} was stopped by the system: the memory was probably full (signal 9)")]
    Killed { program: String },
    #[error("{program} needed more than its limit of {megabytes} MB of memory")]
    OutOfMemory { program: String, megabytes: u64 },
    #[error("{program} took too long and was stopped after {seconds} seconds")]
    TookTooLong {
        program: String,
        seconds: u64,
        /// The seconds of processor time, where the system tells it.
        worked: Option<u64>,
        /// It waited for something, so it hangs. Otherwise it needs more time,
        /// or the machine is busy.
        was_idle: bool,
    },
    #[error("{program} gave an answer that Depaper cannot read: {reason}")]
    Answer { program: String, reason: String },
    /// The system did not give a file, a folder or a pipe.
    #[error("cannot talk to a child process: {reason}")]
    Files { reason: String },
    #[error("the call was canceled")]
    Canceled,
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        let reason = error.to_string();
        Self::Files { reason }
    }
}
