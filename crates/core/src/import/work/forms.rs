//! Read forms after text extraction, while the files are still private.
//! Reuse the result if a different server claims the planned file number.
use depaper_database::Connection;
use depaper_processing::Stop;
use depaper_tasks::Running;

use super::{Contents, Imports, New, NewDocument, NewOwner, progress};
use crate::document::{change_whole, problem_of_number};
use crate::object::{Change, one, plain, visible};
use crate::ocr_template::choose::{Target, matching, templates};
use crate::{Actor, Document, Error, Grants, OcrTemplate, OcrValues, reasons};

#[derive(Default)]
pub(super) struct Supplied {
    pub title: bool,
    pub date: bool,
}

/// Workflows can change the owner or the grants later in the import.
/// Check the access that applied when the forms ran.
enum For {
    Document(NewOwner, Grants),
    Version(i64),
}

impl For {
    async fn eligible(
        &self,
        connection: &mut Connection,
        sender: Option<i64>,
    ) -> Result<Vec<OcrTemplate>, Error> {
        let (target, owner) = match self {
            Self::Document(owner, grants) => (Target::Incoming(grants), owner.or(sender)),
            Self::Version(id) => {
                let actor = Actor::system();
                let doc = one(
                    connection,
                    &plain::<Document>(&actor),
                    *id,
                    visible::<Document>(&actor),
                )
                .await?;
                (
                    Target::Stored(*id),
                    doc.sharing.and_then(|sharing| sharing.owner),
                )
            }
        };
        templates(connection, None, target, owner, None).await
    }
}

pub(super) struct Forms {
    destination: For,
    eligible: Vec<OcrTemplate>,
    values: OcrValues,
}

impl Imports {
    pub(super) async fn forms(
        &self,
        task: &Running,
        new: &New,
        supplied: Supplied,
        contents: &Contents,
        stop: &Stop,
    ) -> Option<Forms> {
        match Forms::read(self, task, new, supplied, contents, stop).await {
            Ok(forms) => forms,
            Err(error) => {
                tracing::warn!(
                    task = task.id,
                    "skipping form recognition: {}",
                    reasons(&error)
                );
                None
            }
        }
    }
}

impl Forms {
    async fn read(
        imports: &Imports,
        task: &Running,
        new: &New,
        supplied: Supplied,
        contents: &Contents,
        stop: &Stop,
    ) -> Result<Option<Self>, Error> {
        let (destination, file) = match new {
            New::Document(doc) => (For::Document(doc.owner, doc.grants.clone()), &doc.file),
            New::Version(version) => (For::Version(version.document_id), &version.file),
        };
        let database = imports.archive().database();
        let eligible = {
            let mut connection = database.connection().await?;
            let sender = progress::owner(&mut connection, task).await?;
            destination.eligible(&mut connection, sender).await?
        };
        if eligible.is_empty() {
            return Ok(None);
        }
        let selected = matching(imports, eligible.clone(), file.text.clone(), stop).await?;
        let mut values = OcrValues::default();
        for form in selected {
            if stop.is_stopped() {
                return Ok(None);
            }
            let next = form
                .read_zones(
                    imports,
                    &contents.file.path,
                    &file.mime_type,
                    contents.archive.as_deref(),
                    stop,
                )
                .await?;
            values.fill_missing(next);
        }
        if let New::Document(doc) = new {
            if supplied.title {
                values.title = None;
            }
            if supplied.date {
                values.created = None;
            }
            if doc.archive_serial_number.is_some() {
                values.serial = None;
            } else if let Some(number) = values.serial {
                let mut connection = database.connection().await?;
                if problem_of_number(&mut connection, &Actor::system(), number)
                    .await?
                    .is_some()
                {
                    values.serial = None;
                }
            }
            for (field, old) in &doc.custom_fields {
                if !old.is_null() {
                    values.fields.remove(field);
                }
            }
        }
        Ok((values != OcrValues::default()).then_some(Self {
            destination,
            eligible,
            values,
        }))
    }

    /// Only a value we recognized is optional. A duplicate number from
    /// the sender still has to be reported.
    pub(super) fn skip_number(&mut self, number: i64) -> bool {
        self.values
            .serial
            .take_if(|value| *value == number)
            .is_some()
    }

    pub(super) fn fill(&self, doc: &mut NewDocument) {
        let values = &self.values;
        if let Some(title) = &values.title {
            doc.title.clone_from(title);
        }
        if let Some(date) = values.created {
            doc.created = date;
        }
        if let Some(number) = values.serial {
            doc.archive_serial_number = Some(number);
        }
        for (field, value) in &values.fields {
            if let Some((_, old)) = doc.custom_fields.iter_mut().find(|(id, _)| id == field) {
                *old = value.json();
            } else {
                doc.custom_fields.push((*field, value.json()));
            }
        }
    }

    pub(super) async fn check(
        &self,
        connection: &mut Connection,
        sender: Option<i64>,
    ) -> Result<(), Error> {
        if self.destination.eligible(connection, sender).await? != self.eligible {
            return Err(Error::ChangedMeanwhile);
        }
        self.values.check_fields(connection).await
    }

    /// The new version has locked the main document and queued the
    /// workflow for its update. The two changes commit together.
    pub(super) async fn on_version(&self, change: &mut Change<'_>, id: i64) -> Result<(), Error> {
        let actor = change.actor;
        let doc = one(
            change.connection,
            &plain::<Document>(actor),
            id,
            visible::<Document>(actor),
        )
        .await?;
        if let Some(input) = self
            .values
            .input(change.connection, actor, &doc.object)
            .await?
        {
            change_whole(change, id, &input, &Default::default()).await?;
        }
        Ok(())
    }
}
