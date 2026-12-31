//! Runs workflows for a document that is in the archive. The callers decide which workflows,
//! and when.

use depaper_database::{Connection, escaped};
use depaper_file_names::{Placeholders, Runner};
use depaper_matching::Limit;
use depaper_processing::Stop;

use super::{Event, Fitting, Outcome, Subject, Workflows, store};
use crate::document::creation::in_api_form;
use crate::document::naming::{About, placeholders};
use crate::document::{change_whole, modified_at, move_into_trash, parts};
use crate::import::blocking;
use crate::matching::search as search_rules;
use crate::object::{lock, one, repeated, visible};
use crate::{
    Actor, Archive, Document, DocumentDetails, DocumentInput, Error, Found, Imports, Reading,
    SharingDetails, SharingInput, Text, live, reasons, sharing,
};

/// The program of the imports also runs the templates and the expressions.
#[derive(Clone)]
pub(crate) struct StoredRuns(pub Imports);

/// Why workflows run for a document. The answer no gives [`Error::ChangedMeanwhile`], and
/// nothing happens.
pub(crate) trait Cause: Sync {
    const EVENT: Event;

    /// Whether the reason is still there. The change of the workflows comes after this, so
    /// a new owner or a new time of the last change is not in the way.
    fn holds(
        &self,
        connection: &mut Connection,
    ) -> impl Future<Output = Result<bool, Error>> + Send;

    /// Comes after the change, in the same transaction. A change by a user also locks the
    /// document before everything else.
    fn ends(&self, _: &mut Connection) -> impl Future<Output = Result<bool, Error>> + Send {
        async { Ok(true) }
    }
}

/// A document as it was read, and what its workflows have made of it.
pub(crate) struct Changed {
    found: Found<Document>,
    evaluated_text: Option<String>,
    before: Subject,
    subject: Subject,
    title: Option<String>,
    outcome: Outcome,
}

pub(super) struct Evaluation {
    pub changed: Option<Changed>,
    pub unanswered: bool,
}

impl StoredRuns {
    fn archive(&self) -> &Archive {
        self.0.archive()
    }

    /// Reads the document, and runs the workflows on it in memory. The result is nothing if
    /// none of them is for the document.
    pub(super) async fn run(&self, workflows: &Workflows, id: i64) -> Result<Evaluation, Error> {
        self.evaluate(workflows, id, &Actor::system()).await
    }

    /// A preview has no actions. Read the document under the same permissions
    /// as the list even if access has changed since the last page of candidates.
    pub(super) async fn evaluate(
        &self,
        workflows: &Workflows,
        id: i64,
        actor: &Actor,
    ) -> Result<Evaluation, Error> {
        let mut connection = self.archive().database().connection().await?;
        let reading = Reading {
            actor,
            order: &[],
            sharing: SharingDetails {
                grants: true,
                access: false,
            },
            details: DocumentDetails::default(),
        };
        let found = one::<Document>(&mut connection, &reading, id, visible::<Document>(actor));
        let found = match found.await {
            Ok(found) => found,
            // It went to the trash a moment ago.
            Err(Error::NotFound) => return Err(Error::ChangedMeanwhile),
            Err(error) => return Err(error),
        };
        let document = &found.object;
        let (triggers, rules) = workflows.rules();
        let (fitting, evaluated_text) = if triggers.is_empty() {
            (Fitting::default(), None)
        } else {
            let file = document.current_file_id;
            let mut texts = parts::texts(&mut connection, Text::All, &[file]).await?;
            let text = texts.remove(&file).unwrap_or_default();
            let own = self.0.own_program().to_owned();
            let limit = Limit::new(self.0.settings().expression_time);
            let (answers, text) = blocking(move || {
                let answers = search_rules(&rules, &text, &own, limit, &Stop::new());
                (answers, text)
            })
            .await;
            (workflows.fitting(&triggers, answers), Some(text))
        };
        let before = subject_of(&found);
        let mut subject = before.clone();
        let name = name_of(document);
        let outcome = workflows
            .run(&mut connection, &mut subject, &name, &fitting)
            .await?;
        let unanswered = outcome.unanswered != 0;
        if outcome.ran.is_empty() {
            return Ok(Evaluation {
                changed: None,
                unanswered,
            });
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
        Ok(Evaluation {
            unanswered,
            changed: Some(Changed {
                evaluated_text,
                before,
                subject,
                title,
                outcome,
                found,
            }),
        })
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

    /// Writes everything of a run in one step. So nobody sees the new owner with the old rights.
    /// If somebody has changed the document since [`Self::run`], nothing happens, and the
    /// result is [`Error::ChangedMeanwhile`].
    pub async fn write<C: Cause>(&self, changed: &Changed, cause: &C) -> Result<(), Error> {
        // A schedule preview stops at evaluation. Prepare deliveries only for a real run.
        let document = &changed.found.object;
        let deliveries = if changed.outcome.messages.is_empty() {
            Vec::new()
        } else {
            let id = document.id;
            let stored = self
                .archive()
                .stored_version(&Actor::system(), id, Some(id))
                .await?;
            let name = name_of(document);
            let about = About {
                name: &name,
                added_at: document.added_at,
                created_and_id: Some((document.created, id)),
                stored_name: Some(stored.original_name()),
            };
            self.0
                .prepare_deliveries(&changed.outcome, &about, &document.title, None)
                .await?
        };
        repeated(|| self.try_to_write(changed, cause, &deliveries)).await?;
        let id = changed.found.object.id;
        for (workflow, name) in &changed.outcome.ran {
            tracing::info!(
                workflow,
                "the workflow {} ran for the document {id}",
                escaped(name)
            );
        }
        let left_out = changed.outcome.left_out.clone();
        self.archive().left_out().report(left_out);
        self.archive().ring();
        self.archive().follow_names_of(id);
        Ok(())
    }

    async fn try_to_write<C: Cause>(
        &self,
        changed: &Changed,
        cause: &C,
        deliveries: &[super::Prepared],
    ) -> Result<(), Error> {
        let Changed {
            found,
            evaluated_text,
            before,
            subject,
            title,
            outcome,
        } = changed;
        let document = &found.object;
        let id = document.id;
        let title = title.clone().filter(|title| *title != document.title);
        let system = Actor::system();
        let mut transaction = self.archive().database().begin().await?;
        let mut change = self.archive().change(&mut transaction, &system);
        if !cause.holds(change.connection).await? {
            return Err(Error::ChangedMeanwhile);
        }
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
            // A trash-only action also depends on the filters of the document we read.
            if modified_at(change.connection, id).await? != Some(document.modified_at) {
                return Err(Error::ChangedMeanwhile);
            }
        }
        // OCR can replace the content without changing the document timestamp.
        // Both branches above now hold the document lock.
        if let Some(text) = evaluated_text {
            let file = document.current_file_id;
            let current = parts::texts(change.connection, Text::All, &[file]).await?;
            if current.get(&file) != Some(text) {
                return Err(Error::ChangedMeanwhile);
            }
        }
        if !cause.ends(change.connection).await? {
            return Err(Error::ChangedMeanwhile);
        }
        let runs = outcome.ran.iter();
        let runs: Vec<_> = runs.map(|(id, _)| (*id, C::EVENT)).collect();
        store(change.connection, id, &runs).await?;
        let queued = super::enqueue(&mut change, Some(id), deliveries).await?;
        let trash = outcome.goes_to_trash && queued && deliveries.len() == outcome.messages.len();
        let pending = crate::configuration::automation::enqueue(
            change.connection,
            id,
            &outcome.suggestions,
            outcome.trash_after_suggestions.as_ref().filter(|_| trash),
        )
        .await?;
        if trash && !pending {
            move_into_trash(change.connection, &[id]).await?;
        }
        transaction.commit().await?;
        Ok(())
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

/// The document as the workflows see it.
pub(super) fn subject_of(found: &Found<Document>) -> Subject {
    let document = &found.object;
    let sharing = found.sharing.clone().unwrap_or_default();
    let fields = document.custom_fields.iter();
    Subject {
        correspondent: document.correspondent_id,
        document_type: document.document_type_id,
        storage_path: document.storage_path_id,
        tags: document.tags.clone(),
        fields: fields
            .map(|field| (field.field_id, field.value.clone()))
            .collect(),
        owner: sharing.owner,
        grants: sharing.grants.unwrap_or_default(),
    }
}

/// The name that the file had when it came.
pub(super) fn name_of(document: &Document) -> String {
    let file = document.first_file();
    let name = file.and_then(|file| file.original_name.clone());
    name.unwrap_or_default()
}
