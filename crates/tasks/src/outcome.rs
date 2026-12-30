use std::time::Duration;

use depaper_database::folded;
use depaper_database::sea_query::{Alias, DynIden, SimpleExpr};
use serde_json::{Map, Value};

use crate::Task;

/// What a task leaves in its record. Clients see it. The fields have the names
/// that the API gives them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub(crate) fields: Map<String, Value>,
    /// The matching file can be a version in the trash of an otherwise visible document.
    duplicate_file: Option<i64>,
    /// The part of the message that filters look at, if it is not all of it.
    searched: Option<String>,
}

impl Outcome {
    pub fn with(mut self, field: &str, value: impl Into<Value>) -> Self {
        self.fields.insert(field.into(), value.into());
        self
    }

    /// The columns of the record that follow from the result. Filters use them.
    pub(crate) fn columns(&self) -> Vec<(DynIden, SimpleExpr)> {
        let fields = &self.fields;
        let number = |field: &str| fields.get(field).and_then(Value::as_i64);
        let message = fields.get("error_message").or_else(|| fields.get("reason"));
        let message = self.searched.as_deref().or(message.and_then(Value::as_str));
        let message = message.map(folded);
        let result = (!fields.is_empty()).then(|| Value::Object(fields.clone()).to_string());
        [
            ("result", result.into()),
            ("message_fold", message.into()),
            ("document_id", number("document_id").into()),
            ("duplicate_of_id", number("duplicate_of").into()),
            ("duplicate_file_id", self.duplicate_file.into()),
        ]
        .map(|(column, value)| (Alias::new(column).into(), value))
        .into()
    }
}

/// Why a task did not succeed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure(pub(crate) Outcome);

impl Failure {
    /// `error_type` is a name for programs. The message is for users: it says
    /// what happened and what they can do, without a trace of the program.
    pub fn new(error_type: &str, message: impl Into<String>) -> Self {
        let outcome = Outcome::default().with("error_type", error_type);
        Self(outcome.with("error_message", message.into()))
    }

    #[must_use]
    pub fn with(self, field: &str, value: impl Into<Value>) -> Self {
        Self(self.0.with(field, value))
    }

    /// Keep the file for permission checks. Clients get the ID of the document.
    #[must_use]
    pub fn with_duplicate(mut self, document: i64, file: i64) -> Self {
        self.0.duplicate_file = Some(file);
        self.with("duplicate_of", document)
    }

    /// Adds a sentence about the place of a file. Filters do not look at it: a
    /// place can have a random name, and its digits are not the number of a
    /// document.
    #[must_use]
    pub fn with_place(mut self, sentence: &str) -> Self {
        let message = self.message().to_owned();
        let complete = format!("{message} {sentence}");
        self.0.searched.get_or_insert(message);
        self.with("error_message", complete)
    }

    /// A worker can have a smaller packet limit than the request that
    /// started it. Keep the type and the message if it cannot save the list.
    pub(crate) fn omit_failure_list(&mut self) -> bool {
        if self.0.fields.remove("failed").is_none() {
            return false;
        }
        self.0
            .fields
            .insert("failed_list_omitted".into(), true.into());
        true
    }

    /// The name for programs.
    pub fn error_type(&self) -> &str {
        let name = self.0.fields.get("error_type").and_then(Value::as_str);
        name.unwrap_or_default()
    }

    pub fn message(&self) -> &str {
        let message = self.0.fields.get("error_message").and_then(Value::as_str);
        message.unwrap_or_default()
    }
}

/// Why the work of a task ended without a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unfinished {
    Failed(Failure),
    /// Nobody can do the work now, and the task is not the reason. It waits in the
    /// queue again, as if it had not started. [`Work::waiting`](crate::Work::waiting)
    /// has to keep it there, or it starts again at once.
    Waits,
}

impl From<Failure> for Unfinished {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure)
    }
}

/// Why the queue ends a task, and not the work itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// The task ran longer than this.
    TimeLimit(Duration),
    /// The server stopped or died.
    ServerEnded,
    /// The server had no connection to the database for a while. Another server
    /// could take the work then, so this one stopped it.
    DatabaseLost,
    /// A defect of Depaper. The log has the details.
    Defect,
}

impl Cause {
    /// The name for programs.
    pub fn error_type(self) -> &'static str {
        match self {
            Self::TimeLimit(_) => "TimeLimitExceeded",
            Self::ServerEnded => "ServerEnded",
            Self::DatabaseLost => "DatabaseLost",
            Self::Defect => "InternalError",
        }
    }

    /// Whether the task can start again because of this.
    pub fn is_interruption(self) -> bool {
        matches!(self, Self::ServerEnded | Self::DatabaseLost)
    }

    /// The words for users.
    pub fn message(self, task: &Task) -> String {
        let reason = match self {
            Self::TimeLimit(limit) => format!(
                "This took longer than the limit of {} seconds, so Depaper ended it. An \
                 administrator can set another limit with PAPERLESS_WORKER_TIMEOUT.",
                limit.as_secs()
            ),
            Self::ServerEnded => "The server ended during this task.".into(),
            Self::DatabaseLost => {
                "The server lost its connection to the database during this task.".into()
            }
            Self::Defect => "The task ended because of a defect in Depaper. The log of the \
                             server has the details."
                .into(),
        };
        if self.is_interruption() && task.starts_again() {
            return format!("{reason} The work starts again as a new task.");
        }
        reason
    }
}
