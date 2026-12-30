//! Files that Depaper has made from stored documents. They become versions or
//! new documents through the import, like every other file.

use std::io::ErrorKind;

use depaper_database::Connection;
use depaper_processing::{ArchiveFile, Stop};
use depaper_tasks::{Kind as TaskKind, NewTask, Task, Trigger, add};
use serde_json::Value;

use super::area::Incoming;
use super::place::Place;
use super::target::ImportTarget;
use super::values::ImportValues;
use super::{Described, Imports, blocking};
use crate::mails::{self, MailPart};
use crate::object::{one, plain, visible};
use crate::pages::{PART, Part};
use crate::{Access, Actor, CustomValue, Document, Error, Kind, sharing};

/// A finished file in the storage area for imports.
pub(crate) enum MadeFile {
    /// This process has just written it. It disappears with this value, unless
    /// `leave` was called.
    New(Box<Incoming>),
    /// The record of a task has its name.
    Waiting(String),
}

impl MadeFile {
    pub fn name(&self) -> &str {
        match self {
            Self::New(file) => file.name(),
            Self::Waiting(name) => name,
        }
    }

    /// Leaves the file alone, because its import can be there.
    pub fn leave(&mut self) {
        if let Self::New(file) = self {
            file.leave();
        }
    }

    /// The import is certainly not there.
    pub fn take_back(self) {
        if let Self::New(file) = self {
            file.take_back();
        }
    }
}

pub(super) const VERSION_BEFORE_EDIT: &str = "version_before_edit";

/// An import of such a file.
pub(crate) struct Made<'a> {
    /// The name in the storage area.
    pub stored: &'a str,
    /// The name for the document.
    pub name: &'a str,
    pub media_type: &'a str,
    pub sender: i64,
    pub trigger: Trigger,
    /// The current version when the edit selected its source.
    pub version_before_edit: Option<i64>,
    /// The place among the imports of one operation, if something follows after
    /// all of them.
    pub part: Option<Part>,
}

impl Made<'_> {
    /// Adds the import to the queue, in the transaction of the caller. The
    /// caller has checked the rights.
    pub async fn add(
        &self,
        connection: &mut Connection,
        target: &ImportTarget,
    ) -> Result<(), Error> {
        let file = Described {
            place: Place::Area(self.stored.into()),
            name: self.name.into(),
            media_type: self.media_type.into(),
            trigger: self.trigger,
        };
        let mut private = target.to_private_input(&file.place);
        if let Some(version) = self.version_before_edit {
            private[VERSION_BEFORE_EDIT] = version.into();
        }
        private[IS_MADE] = true.into();
        if let Some(part) = &self.part {
            private[PART] = serde_json::to_value(part).expect("it is JSON");
        }
        let task = NewTask {
            kind: TaskKind::ConsumeFile,
            trigger: self.trigger,
            owner: Some(self.sender),
            input: target.to_input(Some(self.sender), &file),
            private_input: Some(private.to_string()),
        };
        add(connection, &task).await?;
        Ok(())
    }
}

/// An import of a file of a mail, or of the mail itself.
pub(crate) struct OfMail<'a> {
    /// The name in the storage area.
    pub stored: &'a str,
    /// The name for the document.
    pub name: &'a str,
    pub media_type: &'a str,
    pub rule: i64,
    pub part: MailPart,
    /// Which pages the mail gets, see [`MailRule::LAYOUTS`](crate::MailRule::LAYOUTS).
    pub layout: Option<i32>,
    /// It is the mail itself, as the mail server has sent it.
    pub is_whole: bool,
    /// Keep the names in the document and out of the logs, including after a restart.
    pub decrypted: bool,
}

pub(crate) const MAIL: &str = "message/rfc822";

/// The names in the part of the record that no client sees.
pub(super) const IS_MADE: &str = "is_made_by_depaper";
const LAYOUT: &str = "mail_layout";
const WHOLE: &str = "is_whole_mail";

impl OfMail<'_> {
    /// Adds the import to the queue, in the transaction of the caller. The task and the
    /// document belong to the owner in the values.
    pub async fn add(
        &self,
        connection: &mut Connection,
        values: &ImportValues,
    ) -> Result<(), Error> {
        let file = Described {
            place: Place::Area(self.stored.into()),
            name: self.name.into(),
            media_type: self.media_type.into(),
            trigger: Trigger::EmailConsume,
        };
        let target = ImportTarget::from(values.clone());
        let mut private = target.to_private_input(&file.place);
        private[mails::PART] = serde_json::to_value(self.part).expect("it is JSON");
        if let Some(layout) = self.layout {
            private[LAYOUT] = layout.into();
        }
        if self.is_whole {
            private[WHOLE] = true.into();
        }
        if self.decrypted {
            private[Task::HIDE_DETAILS] = true.into();
        }
        let mut input = target.to_input(None, &file);
        input.insert("mailrule_id".into(), self.rule.into());
        let task = NewTask {
            kind: TaskKind::ConsumeFile,
            trigger: Trigger::EmailConsume,
            owner: values.owner_id,
            input,
            private_input: Some(private.to_string()),
        };
        add(connection, &task).await?;
        Ok(())
    }
}

/// The layout that the rule of a mail wants.
pub(super) fn layout_of(task: &Task) -> Option<i32> {
    i32::try_from(private(task, LAYOUT)?.as_i64()?).ok()
}

/// Whether the file came from a mail server as a mail. It stays one, also if a part of
/// it has bytes that no text has.
pub(super) fn is_whole_mail(task: &Task) -> bool {
    private(task, WHOLE) == Some(Value::Bool(true))
}

pub(super) fn from_pages(task: &Task) -> bool {
    private(task, IS_MADE) == Some(Value::Bool(true))
}

fn private(task: &Task, name: &str) -> Option<Value> {
    let input: Value = serde_json::from_str(task.private_input.as_deref()?).ok()?;
    input.get(name).cloned()
}

impl Imports {
    /// An empty file in the storage area for imports. It disappears with the value.
    pub(crate) async fn new_file(&self) -> Result<Box<Incoming>, Error> {
        let area = self.0.area.clone();
        let created = self.with_files(move || area.create()).await;
        Ok(Box::new(
            created.map_err(|error| self.0.area.failure(error))?,
        ))
    }

    /// Writes more bytes into such a file.
    pub(crate) async fn write_to(
        &self,
        mut file: Box<Incoming>,
        data: Vec<u8>,
    ) -> Result<Box<Incoming>, Error> {
        let written = self.with_files(move || file.write(&data).map(|()| file));
        written.await.map_err(|error| self.0.area.failure(error))
    }

    /// Makes such a file survive the end of the server, once a task names it.
    pub(crate) async fn finish_file(&self, file: Box<Incoming>) -> Result<Box<Incoming>, Error> {
        let finished = self.with_files(move || file.finish().map(|()| file));
        finished.await.map_err(|error| self.0.area.failure(error))
    }

    /// Puts a new file into the storage area for imports. It survives the end of
    /// the server, but the next start removes it if there is no task for it.
    pub(crate) async fn take_in(&self, made: ArchiveFile) -> Result<Box<Incoming>, Error> {
        let area = self.0.area.clone();
        let taken = blocking(move || {
            let mut source = std::fs::File::open(&*made)?;
            let mut file = area.create()?;
            file.fill(&mut source, || false)?;
            file.finish()?;
            Ok(Box::new(file))
        });
        taken.await.map_err(|error| self.0.area.failure(error))
    }

    /// A copy of an open file that nobody else changes. It disappears with the value.
    /// The result is nothing if somebody stopped the work.
    pub(crate) async fn private_copy(
        &self,
        mut file: std::fs::File,
        stop: &Stop,
    ) -> Result<Option<Incoming>, Error> {
        let (area, stop) = (self.0.area.clone(), stop.clone());
        let copied = blocking(move || {
            let mut copy = area.create()?;
            copy.fill(&mut file, || stop.is_stopped())?;
            Ok::<_, std::io::Error>(copy)
        });
        match copied.await {
            Ok(copy) => Ok(Some(copy)),
            Err(error) if error.kind() == ErrorKind::Interrupted => Ok(None),
            Err(error) => Err(self.0.area.failure(error)),
        }
    }

    /// Gives a file its final name after the commit of its import.
    pub(crate) async fn keep(&self, file: MadeFile) {
        let area = self.0.area.clone();
        let kept = blocking(move || match file {
            MadeFile::New(file) => file.keep(),
            MadeFile::Waiting(name) => match area.open_file(&name) {
                // The import was faster.
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
                opened => opened.map(drop),
            },
        });
        if let Err(error) = kept.await {
            // The import finds the file also under its first name.
            tracing::warn!("cannot rename a file that waits for its import: {error}");
        }
    }

    /// Deletes files that certainly have no import. The result is whether
    /// everything is done.
    pub(crate) async fn discard_files(&self, names: Vec<String>) -> bool {
        let area = self.0.area.clone();
        blocking(move || {
            let mut is_done = true;
            for name in names {
                if let Err(error) = area.discard(&name) {
                    tracing::warn!("cannot remove a file that nobody needs: {error}");
                    is_done = false;
                }
            }
            is_done
        })
        .await
    }
}

/// The values of a document for a new one that is made of its pages. The new
/// one has no archive serial number, because each number is there once, and no
/// notes.
///
/// The actor can perhaps not see all tags and holders. They come along, because
/// they decide who finds the document. A link appears in both documents, so the
/// new one gets only links to documents that the actor may change.
pub(crate) async fn values_like(
    connection: &mut Connection,
    actor: &Actor,
    document: i64,
) -> Result<ImportValues, Error> {
    let system = Actor::system();
    let rows = visible::<Document>(&system);
    let old = one::<Document>(connection, &plain(&system), document, rows).await?;
    let old = old.object;
    let mut custom_fields = Vec::with_capacity(old.custom_fields.len());
    for field in old.custom_fields {
        let value = match field.value {
            Some(CustomValue::Documents(linked)) => {
                let (change, ids) = (Access::Change, linked.iter().copied().collect());
                let refused = actor.without(connection, change, Kind::Document, ids);
                let refused = refused.await?;
                if !refused.is_empty() {
                    tracing::warn!(
                        document,
                        field = field.field_id,
                        "a document with the values of this one does not get {} of its links, \
                         because the user may not change the linked documents",
                        refused.len()
                    );
                }
                let linked = linked.into_iter().filter(|id| !refused.contains(id));
                Some(CustomValue::Documents(linked.collect()))
            }
            value => value,
        };
        let value = value.as_ref().map(CustomValue::json).unwrap_or_default();
        custom_fields.push((field.field_id, value));
    }
    let mut grants = sharing::read(connection, "document", &[document]).await?;
    Ok(ImportValues {
        title: Some(old.title),
        created: Some(old.created),
        correspondent_id: old.correspondent_id,
        document_type_id: old.document_type_id,
        storage_path_id: old.storage_path_id,
        tags: old.tags,
        archive_serial_number: None,
        custom_fields,
        owner_id: None,
        grants: grants.remove(&document).unwrap_or_default(),
    })
}
