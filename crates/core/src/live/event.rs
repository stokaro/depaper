use depaper_database::sea_query::{Alias, Query};
use depaper_database::{Connection, Error};
use serde::{Deserialize, Serialize};

use super::TABLE;
use crate::{Holders, now};

/// How many documents one row can have. A tag can be on all documents of a large
/// archive, and one text for all of them would be too large for a look.
const MOST_DOCUMENTS: usize = 1000;

/// Something that happened, as a row of the table. It is for this server and
/// for the others that use the same database, perhaps of another version. Its
/// rights are looked up when a message goes out, so an event about a document
/// has only the numbers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Event {
    Import(ImportProgress),
    DocumentsChanged {
        ids: Vec<i64>,
    },
    DocumentsDeleted {
        ids: Vec<i64>,
    },
    /// The documents are gone from the database, and not in the trash. So the
    /// event has who could see them.
    DocumentsGone {
        documents: Vec<(i64, Audience)>,
    },
    /// Only for the user who started it.
    BulkOperation {
        user: i64,
        operation: BulkOperation,
    },
}

/// How far the import of a file is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportProgress {
    /// The random number of the task, which the answer to an upload has too.
    pub task_id: String,
    pub file_name: String,
    pub step: ImportStep,
    /// Only after a success.
    pub document_id: Option<i64>,
    /// Who will see the document.
    pub audience: Audience,
    /// Who has sent the file, if somebody else gets the document. This user hears how the
    /// import goes on too, and nothing about the others.
    #[serde(default)]
    pub sender: Option<i64>,
}

/// The owner of a document, and the users and groups who may see it besides.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Audience {
    pub owner: Option<i64>,
    pub users: Vec<i64>,
    pub groups: Vec<i64>,
}

impl Audience {
    pub(crate) fn new(owner: Option<i64>, view: Holders) -> Self {
        Self {
            owner,
            users: view.users,
            groups: view.groups,
        }
    }
}

/// A step of an import, or its end. The names go to clients.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportStep {
    NewFile,
    ParsingDocument,
    GeneratingThumbnail,
    ParseDate,
    SaveDocument,
    Finished,
    #[serde(rename = "Front pages saved. Scan the backs in reverse order within 30 minutes.")]
    FrontPagesSaved,
    FileNotFound,
    PreConsumeScriptNotFound,
    PreConsumeScriptError,
    PostConsumeScriptNotFound,
    PostConsumeScriptError,
    UnsupportedType,
    DocumentAlreadyExists,
    DocumentAlreadyExistsInTrash,
    AsnAlreadyExists,
    AsnAlreadyExistsInTrash,
    AsnValueOutOfRange,
    /// Every other reason. The record of the task has the words for it.
    Failed,
}

impl ImportStep {
    /// The part of the work that is done, of 100.
    pub fn progress(self) -> u8 {
        match self {
            Self::NewFile => 0,
            Self::ParsingDocument => 20,
            Self::GeneratingThumbnail => 70,
            Self::ParseDate => 90,
            Self::SaveDocument => 95,
            _ => 100,
        }
    }

    /// Whether the import has ended with a document, or without one. It is
    /// nothing as long as the import runs.
    pub fn success(self) -> Option<bool> {
        match self {
            Self::Finished | Self::FrontPagesSaved => Some(true),
            step => (step.progress() == 100).then_some(false),
        }
    }
}

/// The end of a change of many documents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulkOperation {
    pub task_id: String,
    pub method: String,
    pub end: BulkEnd,
    /// Only the failures already named in the message to the sender.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_failures: Option<PageFailures>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFailures {
    pub failed: Vec<serde_json::Value>,
    pub more: usize,
    pub partial: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BulkEnd {
    Success,
    /// The words are for the user.
    Failure(String),
}

impl Event {
    /// Writes that these documents have changed, see [`Event::write`].
    pub async fn documents_changed(connection: &mut Connection, ids: &[i64]) -> Result<(), Error> {
        for ids in ids.chunks(MOST_DOCUMENTS) {
            let event = Self::DocumentsChanged { ids: ids.into() };
            event.write(connection).await?;
        }
        Ok(())
    }

    /// Adds the event to the transaction of what happened, so that nobody hears
    /// of something that did not happen. Call `Archive::ring` after the commit.
    pub async fn write(&self, connection: &mut Connection) -> Result<(), Error> {
        let event = serde_json::to_string(self).expect("an event is JSON");
        let insert = Query::insert()
            .into_table(Alias::new(TABLE))
            .columns(["created_at", "event"].map(Alias::new))
            .values_panic([now().into(), event.into()])
            .take();
        connection.execute(&insert).await?;
        Ok(())
    }
}
