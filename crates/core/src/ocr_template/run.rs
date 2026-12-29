//! Run for stored documents. A task may commit several documents. Each
//! document has one transaction and no locks while reading the pages.
use std::net::IpAddr;

use depaper_database::Connection;
use depaper_database::sea_query::ExprTrait;
use depaper_processing::Stop;
use depaper_tasks::{Failure, Outcome, Running, Trigger};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::choose::{Target, matching, templates};
use super::preview::source;
use super::{OcrTemplate, OcrValues};
use crate::access::{column, not_allowed};
use crate::document::parts::FILES;
use crate::document::stored::one_stored;
use crate::document::{EndOfRequest, change_from_form, problem_of_number, these};
use crate::object::{lock, one, plain, repeated, visible};
use crate::workflow::run::start_later;
use crate::{
    Access, Actor, BulkAction, BulkEdit, Document, DocumentInput, DocumentSelection, Error,
    Imports, Kind, StoredVersion, Text, live, reasons,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReadZones {
    pub template: Option<i64>,
    pub version: Option<i64>,
}

struct Plan {
    document: Document,
    file: StoredVersion,
    eligible: Vec<OcrTemplate>,
}

impl Plan {
    async fn read(
        connection: &mut Connection,
        actor: &Actor,
        id: i64,
        run: ReadZones,
    ) -> Result<Self, Error> {
        actor
            .require_all(connection, Access::Change, Kind::Document, &[id])
            .await?;
        let mut reading = plain::<Document>(actor);
        reading.details.version = run.version;
        reading.details.text = Text::All;
        let found = one(connection, &reading, id, visible::<Document>(actor)).await?;
        let owner = found.sharing.and_then(|s| s.owner);
        let document = found.object;
        let version = run.version.unwrap_or(document.current_file_id);
        let belongs = column(FILES, "id")
            .eq(version)
            .and(column(FILES, "document_id").eq(id))
            .and(column(FILES, "deleted_at").is_null());
        let file = one_stored(connection, actor, belongs).await?;
        let eligible = templates(
            connection,
            Some(actor),
            Target::Stored(id),
            owner,
            run.template,
        )
        .await?;
        Ok(Self {
            document,
            file,
            eligible,
        })
    }

    async fn selected(
        &self,
        imports: &Imports,
        run: ReadZones,
        stop: &Stop,
    ) -> Result<Vec<OcrTemplate>, Error> {
        if run.template.is_some() || self.eligible.is_empty() {
            return Ok(self.eligible.clone());
        }
        matching(
            imports,
            self.eligible.clone(),
            self.document.content.clone(),
            stop,
        )
        .await
    }

    async fn recognize(
        &mut self,
        imports: &Imports,
        actor: &Actor,
        run: ReadZones,
        stop: &Stop,
    ) -> Result<OcrValues, Error> {
        let mut values = OcrValues::default();
        let forms = self.selected(imports, run, stop).await?;
        if forms.is_empty() {
            return Ok(values);
        }
        let Some((folder, _)) = source(&self.file) else {
            return Ok(values);
        };
        let open = imports.form_input(actor, &mut self.file, folder).await?;
        let copy = imports
            .private_copy(open.file, stop)
            .await?
            .ok_or(Error::ChangedMeanwhile)?;
        let pdf = self.file.archive().is_some().then_some(copy.path());
        for form in forms {
            let read = form
                .read_zones(imports, copy.path(), &self.file.mime_type, pdf, stop)
                .await?;
            values.fill_missing(read);
        }
        Ok(values)
    }
}

impl OcrValues {
    pub(crate) fn fill_missing(&mut self, later: Self) {
        self.title = self.title.take().or(later.title);
        self.created = self.created.or(later.created);
        self.serial = self.serial.or(later.serial);
        for (field, value) in later.fields {
            self.fields.entry(field).or_insert(value);
        }
    }

    pub(crate) async fn check_fields(&self, connection: &mut Connection) -> Result<(), Error> {
        use crate::DataType;
        use crate::document::custom_field::hold_fields;
        let ids = self.fields.keys().copied().collect::<Vec<_>>();
        let current = hold_fields(connection, &ids).await?;
        for (id, value) in &self.fields {
            let field = current.get(id).ok_or(Error::ChangedMeanwhile)?;
            if matches!(
                DataType::of(field.kind()),
                None | Some(DataType::DocumentLink | DataType::Select)
            ) || field.read(&value.json()).ok().flatten().as_ref() != Some(value)
            {
                return Err(Error::ChangedMeanwhile);
            }
        }
        Ok(())
    }

    pub(crate) async fn input(
        &self,
        connection: &mut Connection,
        actor: &Actor,
        document: &Document,
    ) -> Result<Option<DocumentInput>, Error> {
        let title = self.title.clone().filter(|title| *title != document.title);
        let created = self.created.filter(|date| *date != document.created);
        let mut serial = self
            .serial
            .filter(|number| Some(*number) != document.archive_serial_number);
        if let Some(number) = serial
            && problem_of_number(connection, actor, number)
                .await?
                .is_some()
        {
            serial = None;
        }
        let old = &document.custom_fields;
        let mut fields = old
            .iter()
            .map(|field| {
                (
                    field.field_id,
                    field.value.as_ref().map(|v| v.json()).unwrap_or_default(),
                )
            })
            .collect::<Vec<_>>();
        let mut changed = false;
        for (id, value) in &self.fields {
            let next = value.json();
            if let Some((_, stored)) = fields.iter_mut().find(|(key, _)| key == id) {
                if *stored == next {
                    continue;
                }
                *stored = next;
            } else {
                fields.push((*id, next));
            }
            changed = true;
        }
        if title.is_none() && created.is_none() && serial.is_none() && !changed {
            return Ok(None);
        }
        Ok(Some(DocumentInput {
            title,
            created,
            archive_serial_number: serial.map(Some),
            custom_fields: changed.then_some(fields),
            unchanged_since: Some(document.modified_at),
            ..DocumentInput::default()
        }))
    }
}

impl Imports {
    /// A single run reports a missing match before it enters the queue.
    pub async fn run_zone_ocr(
        &self,
        actor: &Actor,
        id: i64,
        version: Option<i64>,
        template: Option<i64>,
        trigger: Trigger,
    ) -> Result<Option<String>, Error> {
        let run = ReadZones { template, version };
        let plan = {
            let mut connection = self.archive().database().connection().await?;
            let plan = Plan::read(&mut connection, actor, id, run).await?;
            super::check_choice(&mut connection, actor, template).await?;
            plan
        };
        let end = EndOfRequest(Stop::new());
        // A broken expression gets a task with a failure, like a batch.
        if plan
            .selected(self, run, &end.0)
            .await
            .is_ok_and(|forms| forms.is_empty())
        {
            return Ok(None);
        }
        let edit = BulkEdit {
            action: BulkAction::ReadZones { template, version },
            method: "run_zone_ocr",
            trigger,
        };
        let selection = DocumentSelection::Ids(vec![id]);
        self.archive()
            .start_bulk_edit(actor, &selection, &edit)
            .await
            .map(Some)
    }
}

struct ByUser<'a> {
    imports: &'a Imports,
    task: &'a Running,
    user: i64,
    address: Option<IpAddr>,
    run: ReadZones,
}

impl ByUser<'_> {
    async fn actor(&self, connection: &mut Connection) -> Result<Actor, Error> {
        let user = Actor::of_user(connection, self.user).await?;
        Ok(user.ok_or_else(not_allowed)?.at(self.address))
    }

    async fn apply(&self, id: i64) -> Result<(), Error> {
        let archive = self.imports.archive();
        let (actor, mut plan) = {
            let mut connection = archive.database().connection().await?;
            if !self.task.is_ours(&mut connection).await? {
                return Err(Error::ChangedMeanwhile);
            }
            let actor = self.actor(&mut connection).await?;
            let plan = Plan::read(&mut connection, &actor, id, self.run).await?;
            (actor, plan)
        };
        let end = EndOfRequest(Stop::new());
        let values = plan
            .recognize(self.imports, &actor, self.run, &end.0)
            .await?;
        if values == OcrValues::default() {
            return Ok(());
        }
        if repeated(|| self.write(&plan, &values)).await? {
            archive.ring();
            archive.follow_names_of(id);
        }
        Ok(())
    }

    async fn write(&self, plan: &Plan, values: &OcrValues) -> Result<bool, Error> {
        let archive = self.imports.archive();
        let mut transaction = archive.database().begin().await?;
        if !self.task.hold_for_step(&mut transaction).await? {
            return Err(Error::ChangedMeanwhile);
        }
        let id = plan.document.id;
        lock::<Document>(&mut transaction, id).await?;
        let actor = self.actor(&mut transaction).await?;
        let now = Plan::read(&mut transaction, &actor, id, self.run).await?;
        if now.document.modified_at != plan.document.modified_at
            || now.document.content != plan.document.content
            || now.file.id != plan.file.id
            || now.file.checksum != plan.file.checksum
            || now.file.archive_checksum != plan.file.archive_checksum
            || source(&now.file) != source(&plan.file)
            || now.eligible != plan.eligible
        {
            return Err(Error::ChangedMeanwhile);
        }
        values.check_fields(&mut transaction).await?;
        let Some(input) = values
            .input(&mut transaction, &actor, &now.document)
            .await?
        else {
            return Ok(false);
        };
        let mut change = archive.change(&mut transaction, &actor);
        change_from_form(&mut change, id, &input, values).await?;
        let rows = these(change.connection.system(), &[id]);
        start_later(change.connection, rows).await?;
        live::Event::documents_changed(change.connection, &[id]).await?;
        transaction.commit().await?;
        Ok(true)
    }
}

impl ReadZones {
    pub(crate) async fn run(
        self,
        imports: &Imports,
        task: &Running,
        user: i64,
        address: Option<IpAddr>,
        documents: &[i64],
    ) -> Result<Outcome, Failure> {
        let by = ByUser {
            imports,
            task,
            user,
            address,
            run: self,
        };
        let mut failed = Vec::new();
        for &id in documents {
            let result = tokio::select! {
                biased;
                () = task.stopped() => return Err(Failure::new("Stopped", "The OCR run was stopped.")
                    .with("failed", failed)),
                result = by.apply(id) => result,
            };
            if let Err(error) = result {
                tracing::warn!(
                    document = id,
                    "cannot apply an OCR template: {}",
                    reasons(&error)
                );
                failed.push(json!({ "document_id": id, "reason": "ocr_failed" }));
            }
        }
        if !failed.is_empty() {
            return Err(Failure::new(
                "OcrError",
                format!(
                    "Could not apply the template to {} documents.",
                    failed.len()
                ),
            )
            .with("failed", failed));
        }
        Ok(Outcome::default().with("failed", failed))
    }
}
