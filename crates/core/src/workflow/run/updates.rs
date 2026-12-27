//! Workflows for "document updated": they run soon after a user has changed a document.
//!
//! The change writes a row in its own transaction, so a stop of the server loses no event.
//! After the commit, a worker runs the workflows for one document after the other. **What a
//! workflow changes writes no row**, so two workflows cannot start each other for ever. That
//! is why the changes of users call [`start_later`] themselves, and why it is not a part of
//! `touch`.

use std::collections::HashMap;
use std::time::Duration;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query, SelectStatement};
use depaper_database::{Connection, escaped};
use depaper_file_names::{Placeholders, Runner};
use depaper_matching::Limit;
use depaper_processing::Stop;
use tokio::time::{sleep, timeout};

use super::{Event, Fitting, Outcome, Subject, Workflows, store};
use crate::document::creation::in_api_form;
use crate::document::naming::{About, placeholders};
use crate::document::{change_whole, move_into_trash, parts};
use crate::import::blocking;
use crate::matching::search as search_rules;
use crate::object::{lock, one, repeated, visible};
use crate::persistence::concerns_all;
use crate::{
    Actor, Archive, Document, DocumentDetails, DocumentInput, Error, Found, Imports, Kind, Reading,
    SharingDetails, SharingInput, Text, live, reasons, search, sharing,
};

const TABLE: &str = "depaper_workflow_events";

/// How often the worker looks for documents that it has not heard of: from another server,
/// or after a problem.
const LOOK_AGAIN: Duration = Duration::from_mins(1);

/// How long the worker waits after a problem that no document is the reason of.
const PAUSE: Duration = Duration::from_secs(10);

/// How often the worker tries the workflows for one change. A document with a problem must
/// not hold up the others for ever.
const TRIES: usize = 3;

/// Notes that a user has changed these documents. The query has their IDs in its only
/// column. Call it in the transaction of the change.
pub(crate) async fn start_later(
    connection: &mut Connection,
    documents: SelectStatement,
) -> Result<(), Error> {
    let column = |name| Expr::col(Alias::new(name));
    let of_event = Query::select()
        .column(Alias::new("workflow_id"))
        .from(Alias::new(Kind::WorkflowTrigger.place().table))
        .and_where(column("kind").eq(Event::DocumentUpdated as i32))
        .take();
    let workflow = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(Kind::Workflow.place().table))
        .and_where(column("is_enabled").eq(true))
        .and_where(column("id").in_subquery(of_event))
        .limit(1)
        .take();
    // Most installations have no such workflow, and a change can be one of many documents.
    if connection
        .fetch_optional::<(i64,)>(&workflow)
        .await?
        .is_none()
    {
        return Ok(());
    }
    search::stamp(connection, TABLE, documents).await
}

/// Runs the workflows for changed documents.
#[derive(Clone)]
pub struct WorkflowRuns(Imports);

/// A document that waits, and the time of its last change.
struct Waiting {
    document: i64,
    stamp: i64,
}

/// A document as the worker has read it, and what its workflows have made of it.
struct Changed {
    found: Found<Document>,
    before: Subject,
    subject: Subject,
    title: Option<String>,
    outcome: Outcome,
}

impl WorkflowRuns {
    /// The program of the imports also runs the templates and the expressions.
    pub fn new(imports: Imports) -> Self {
        Self(imports)
    }

    fn archive(&self) -> &Archive {
        self.0.archive()
    }

    /// Works until somebody stops it. What waits stays in the database.
    pub async fn run(&self) {
        let bell = self.archive().workflow_bell();
        loop {
            match self.run_waiting().await {
                // The bell keeps a sound that comes during the work.
                Ok(_) => _ = timeout(LOOK_AGAIN, bell.notified()).await,
                Err(error) => {
                    tracing::error!(
                        "the workflows for changed documents have to wait: {}",
                        reasons(&error)
                    );
                    sleep(PAUSE).await;
                }
            }
        }
    }

    /// Runs the workflows for all documents that wait now, and returns how many it were.
    ///
    /// # Errors
    ///
    /// The database does not answer. A problem with one document is only in the log.
    pub async fn run_waiting(&self) -> Result<usize, Error> {
        let mut count = 0;
        let mut failures: HashMap<(i64, i64), usize> = HashMap::new();
        while let Some(waiting) = self.next().await? {
            match self.run_for(&waiting).await {
                Ok(()) => count += 1,
                // Its row has a new stamp, it is in the trash, or another server has done the
                // work.
                Err(Error::ChangedMeanwhile) => {}
                Err(error) if concerns_all(self.archive(), &error).await => return Err(error),
                Err(error) => {
                    // Somebody can have deleted a tag that the action still had. The next try
                    // reads everything again.
                    let failed = failures
                        .entry((waiting.document, waiting.stamp))
                        .or_default();
                    *failed += 1;
                    if *failed < TRIES {
                        continue;
                    }
                    tracing::error!(
                        document = waiting.document,
                        "the workflows for a changed document do not run: {}",
                        reasons(&error)
                    );
                    let mut connection = self.archive().database().connection().await?;
                    waiting.forget(&mut connection).await?;
                }
            }
        }
        Ok(count)
    }

    /// The newest change comes first. Somebody who makes one document private must not wait
    /// behind a change of thousands of documents. The row of a document in the trash waits
    /// until somebody restores the document. Otherwise it would come back as public as it was.
    async fn next(&self) -> Result<Option<Waiting>, Error> {
        let in_trash = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(Kind::Document.place().table))
            .and_where(Expr::col(Alias::new("deleted_at")).is_not_null())
            .take();
        let next = Query::select()
            .columns(["document_id", "stamp"].map(Alias::new))
            .from(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("document_id")).not_in_subquery(in_trash))
            .order_by(Alias::new("stamp"), Order::Desc)
            .order_by(Alias::new("document_id"), Order::Asc)
            .limit(1)
            .take();
        let mut connection = self.archive().database().connection().await?;
        let next: Option<(i64, i64)> = connection.fetch_optional(&next).await?;
        Ok(next.map(|(document, stamp)| Waiting { document, stamp }))
    }

    async fn run_for(&self, waiting: &Waiting) -> Result<(), Error> {
        let Some(changed) = self.changed(waiting.document).await? else {
            let mut connection = self.archive().database().connection().await?;
            waiting.forget(&mut connection).await?;
            return Ok(());
        };
        repeated(|| self.write(waiting, &changed)).await?;
        for (id, name) in &changed.outcome.ran {
            tracing::info!(
                workflow = id,
                "the workflow {} ran for the changed document {}",
                escaped(name),
                waiting.document
            );
        }
        self.archive().left_out().report(changed.outcome.left_out);
        self.archive().ring();
        self.archive().follow_names_of(waiting.document);
        Ok(())
    }

    /// The result is nothing if no workflow is for the document.
    async fn changed(&self, id: i64) -> Result<Option<Changed>, Error> {
        let system = Actor::system();
        let workflows = Workflows::read(self.archive(), Event::DocumentUpdated).await?;
        if workflows.is_empty() {
            return Ok(None);
        }
        let mut connection = self.archive().database().connection().await?;
        let reading = Reading {
            actor: &system,
            order: &[],
            sharing: SharingDetails {
                grants: true,
                access: false,
            },
            details: DocumentDetails::default(),
        };
        let found = one::<Document>(&mut connection, &reading, id, visible::<Document>(&system));
        let found = match found.await {
            Ok(found) => found,
            // It went to the trash a moment ago, and its row stays.
            Err(Error::NotFound) => return Err(Error::ChangedMeanwhile),
            Err(error) => return Err(error),
        };
        let document = &found.object;
        let (triggers, rules) = workflows.rules();
        let fitting = if triggers.is_empty() {
            Fitting::default()
        } else {
            let file = document.current_file_id;
            let mut texts = parts::texts(&mut connection, Text::All, &[file]).await?;
            let text = texts.remove(&file).unwrap_or_default();
            let own = self.0.own_program().to_owned();
            let limit = Limit::new(self.0.settings().expression_time);
            let answers =
                blocking(move || search_rules(&rules, &text, &own, limit, &Stop::new())).await;
            workflows.fitting(&triggers, answers)
        };
        let sharing = found.sharing.clone().unwrap_or_default();
        let fields = document.custom_fields.iter();
        let before = Subject {
            correspondent: document.correspondent_id,
            document_type: document.document_type_id,
            storage_path: document.storage_path_id,
            tags: document.tags.clone(),
            fields: fields
                .map(|field| (field.field_id, field.value.clone()))
                .collect(),
            owner: sharing.owner,
            grants: sharing.grants.unwrap_or_default(),
        };
        let mut subject = before.clone();
        let name = document
            .first_file()
            .and_then(|file| file.original_name.clone())
            .unwrap_or_default();
        let outcome = workflows
            .run(&mut connection, &mut subject, &name, &fitting)
            .await?;
        if outcome.ran.is_empty() {
            return Ok(None);
        }
        sharing::keep_existing(
            &mut connection,
            &mut subject.owner,
            before.owner,
            &mut subject.grants,
        )
        .await?;
        // The title needs a connection of its own, and a full pool must not wait for itself.
        drop(connection);
        let title = self.title(document, &name, &outcome);
        let title = title.await?;
        Ok(Some(Changed {
            before,
            subject,
            title,
            outcome,
            found,
        }))
    }

    /// The text of the last template that gives one.
    async fn title(
        &self,
        document: &Document,
        name: &str,
        outcome: &Outcome,
    ) -> Result<Option<String>, Error> {
        if outcome.titles.is_empty() {
            return Ok(None);
        }
        let (system, id) = (Actor::system(), document.id);
        let stored = self.archive().stored_version(&system, id, Some(id)).await?;
        let about = About {
            name,
            added_at: document.added_at,
            created_and_id: Some((document.created, id)),
            stored_name: Some(stored.original_name()),
        };
        let zone = &self.0.settings().time_zone;
        let mut titles = Vec::new();
        let mut connection = self.archive().database().connection().await?;
        for (template, subject) in &outcome.titles {
            let known = placeholders(&mut connection, zone, subject, &about).await?;
            titles.push((template.clone(), known));
        }
        drop(connection);
        let program = self.0.own_program().to_owned();
        let what = format!("document {}", document.id);
        let title = blocking(move || last_text(&mut Runner::new(program), &what, titles)).await;
        Ok(title.map(|title| title.chars().take(Document::LONGEST_TITLE).collect()))
    }

    /// Everything of a run in one step. So nobody sees the new owner with the old rights.
    async fn write(&self, waiting: &Waiting, changed: &Changed) -> Result<(), Error> {
        let Changed {
            found,
            before,
            subject,
            title,
            outcome,
        } = changed;
        let (id, document) = (waiting.document, &found.object);
        let title = title.clone().filter(|title| *title != document.title);
        let system = Actor::system();
        let mut transaction = self.archive().database().begin().await?;
        let mut change = self.archive().change(&mut transaction, &system);
        if title.is_some() || subject != before {
            let input = DocumentInput {
                title,
                correspondent_id: Some(subject.correspondent),
                document_type_id: Some(subject.document_type),
                storage_path_id: Some(subject.storage_path),
                tags: Some(subject.tags.clone()),
                custom_fields: Some(in_api_form(subject.fields.clone())),
                unchanged_since: Some(document.modified_at),
                ..DocumentInput::default()
            };
            let sharing = SharingInput {
                owner: Some(subject.owner),
                grants: Some(sharing::replaced_by(&subject.grants)),
            };
            change_whole(&mut change, id, &input, &sharing).await?;
            live::Event::documents_changed(change.connection, &[id]).await?;
        } else {
            // A user also locks the document first, and then writes the row. In another order,
            // each could wait for the other one, and the database would stop the user.
            lock::<Document>(change.connection, id).await?;
        }
        if !waiting.forget(change.connection).await? {
            return Err(Error::ChangedMeanwhile);
        }
        let runs = outcome.ran.iter();
        let runs: Vec<_> = runs.map(|(id, _)| (*id, Event::DocumentUpdated)).collect();
        store(change.connection, id, &runs).await?;
        if outcome.goes_to_trash {
            move_into_trash(change.connection, &[id]).await?;
        }
        transaction.commit().await?;
        Ok(())
    }
}

impl Waiting {
    /// Whether the row was still there. With another change since then, it stays.
    async fn forget(&self, connection: &mut Connection) -> Result<bool, Error> {
        let delete = Query::delete()
            .from_table(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("document_id")).eq(self.document))
            .and_where(Expr::col(Alias::new("stamp")).eq(self.stamp))
            .take();
        Ok(connection.execute(&delete).await? > 0)
    }
}

/// The text of the last template that gives one. The log has the reason of each one that
/// fails.
pub(crate) fn last_text(
    runner: &mut Runner,
    what: &str,
    titles: Vec<(String, Placeholders)>,
) -> Option<String> {
    let mut titles = titles.into_iter().rev();
    titles.find_map(|(template, known)| match runner.text(&template, &known) {
        Ok(text) => Some(text).filter(|text| !text.trim().is_empty()),
        Err(error) => {
            tracing::error!(
                "the template {template:?} of a workflow gives no title to {}: {}",
                escaped(what),
                reasons(&error)
            );
            None
        }
    })
}
