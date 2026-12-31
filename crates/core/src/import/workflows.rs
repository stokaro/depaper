//! What workflows do with a new document: before its text is read, and when everything else
//! about it is known.
//!
//! Their changes are a part of the document that the last transaction creates. So nobody sees
//! a document before its workflows have given it its owner and its rights.

use depaper_database::{Connection, escaped};
use depaper_file_names::{Placeholders, Runner};
use depaper_matching::Limit;
use depaper_processing::Stop;
use depaper_tasks::{Running, Task, Trigger};
use serde_json::Value;

use super::made::IS_MADE;
use super::place::Place;
use super::work::{End, broken, for_log};
use super::{ImportValues, Imports, blocking, progress};
use crate::document::creation::{NewDocument, NewOwner, in_api_form, read_values};
use crate::document::naming::{About, placeholders};
use crate::live::Audience;
use crate::matching::search;
use crate::workflow::run::{
    Arrival, Event, Fitting, Outcome, Prepared, Source, Subject, Workflows, enqueue, last_text,
};
use crate::{Error, Grants, now, sharing};

/// The most characters of a title that a workflow gives to a document.
const LONGEST_TITLE: usize = 128;

/// What the workflows at the start of an import have left for its end.
#[derive(Debug, Default)]
pub(super) struct Started {
    pub skip: bool,
    pub remote_ocr: bool,
    pub owner: NewOwner,
    pub runs: Vec<(i64, Event)>,
    pub deliveries: Vec<Prepared>,
    /// The last template counts. Its text is made when the import has read the file.
    title: Option<String>,
}

impl Imports {
    /// Runs the workflows for "consumption started". What they assign wins over the values
    /// of the upload or of the mail rule, and is added to its tags, rights and fields.
    pub(super) async fn start_workflows(
        &self,
        task: &Running,
        name: &str,
        values: &mut ImportValues,
    ) -> Result<Started, End> {
        let database = self.0.archive.database();
        let file = arrival(task, name);
        let event = Event::ConsumptionStarted;
        let workflows = self
            .persist(task, name, || Workflows::read(&self.0.archive, event))
            .await?;
        let about = About {
            name,
            added_at: now(),
            created_and_id: None,
            stored_name: None,
        };
        let title = super::values::title(values.title.as_deref(), name);
        let mut may_skip = true;
        let (subject, outcome, deliveries, skip) = loop {
            let begun = self.persist(task, name, || async {
                let mut connection = database.connection().await?;
                let of_task = progress::owner(&mut connection, task).await?;
                let (mut subject, outcome) = workflows.begin(&file, may_skip);
                let checked = check_owner(&mut connection, &mut subject, of_task).await?;
                Ok(checked.map(|()| (subject, outcome)))
            });
            let (subject, outcome) = begun.await?.map_err(|nobody| nobody.end(name))?;
            let skip = may_skip && outcome.goes_to_trash;
            let messages = self
                .persist(task, name, || {
                    self.prepare_deliveries(&outcome, &about, &title, Some(task.id))
                })
                .await?;
            let complete = messages.len() == outcome.messages.len();
            let (deliveries, immediate): (Vec<_>, Vec<_>) = messages
                .into_iter()
                .partition(|message| message.needs_file());
            if skip && (!complete || !deliveries.is_empty()) {
                // A failed template prevents the skip. Apply the remaining
                // workflows too, including any later owner assignment.
                may_skip = false;
                continue;
            }
            if !immediate.is_empty() {
                let accepted = self
                    .persist(task, name, || async {
                        let mut transaction = database.begin().await?;
                        let system = crate::Actor::system();
                        let mut change = self.0.archive.change(&mut transaction, &system);
                        if !enqueue(&mut change, None, &immediate).await? && skip {
                            // Approval changed. Roll back this partial batch
                            // before preparing the full set of actions.
                            return Ok(false);
                        }
                        transaction.commit().await?;
                        Ok(true)
                    })
                    .await?;
                if !accepted {
                    may_skip = false;
                    continue;
                }
            }
            break (subject, outcome, deliveries, skip);
        };
        let runs = tell_log(&outcome, event, &format!("the file {}", for_log(name)));
        self.0.archive.left_out().report(outcome.left_out);
        if skip || runs.is_empty() {
            // Only the original sender or an administrator can download a
            // skipped file, regardless of workflow assignments.
            if progress::has_audience(task) {
                self.tell_these(task, name, None).await?;
            }
            return Ok(Started {
                skip,
                ..Started::default()
            });
        }
        let started = Started {
            skip: false,
            remote_ocr: outcome.remote_ocr,
            deliveries,
            owner: match subject.owner {
                Some(owner) => NewOwner::Chosen(Some(owner)),
                None => NewOwner::OfTask,
            },
            runs,
            title: outcome
                .titles
                .into_iter()
                .next_back()
                .map(|(title, _)| title),
        };
        add_to(values, subject);
        self.tell_people(task, name, started.owner, &values.grants)
            .await?;
        Ok(started)
    }

    /// The title from the source of the file, or the one of the last workflow for "consumption
    /// started" that has one. If its template fails, the document has the name of its file,
    /// also if the upload has given a title.
    pub(super) async fn first_title(
        &self,
        task: &Running,
        name: &str,
        started: &Started,
        values: &ImportValues,
    ) -> Result<Option<String>, End> {
        let Some(template) = &started.title else {
            return Ok(values.title.clone());
        };
        let database = self.0.archive.database();
        let zone = &self.0.settings.time_zone;
        let known = self.persist(task, name, || async {
            let mut connection = database.connection().await?;
            let of_task = progress::owner(&mut connection, task).await?;
            let subject = Subject {
                correspondent: values.correspondent_id,
                document_type: values.document_type_id,
                fields: read_values(&mut connection, &values.custom_fields).await?,
                owner: started.owner.or(of_task),
                ..Subject::default()
            };
            let about = About {
                name,
                added_at: now(),
                created_and_id: None,
                stored_name: None,
            };
            placeholders(&mut connection, zone, &subject, &about).await
        });
        let titles = vec![(template.clone(), known.await?)];
        Ok(self.last_text(name, titles).await)
    }

    /// Runs the workflows for "document added". They see the document with everything that the
    /// import knows, also its inbox tags and the labels of the matching rules.
    pub(super) async fn run_workflows(
        &self,
        task: &Running,
        name: &str,
        id: i64,
        new: &mut NewDocument,
        stop: &Stop,
    ) -> Result<(), End> {
        let database = self.0.archive.database();
        let event = Event::DocumentAdded;
        let workflows = self.persist(task, name, || async {
            Workflows::read(&self.0.archive, event).await
        });
        let workflows = workflows.await?;
        if workflows.is_empty() {
            return Ok(());
        }
        let fitting = self.fitting_triggers(&workflows, new, stop).await?;
        let zone = &self.0.settings.time_zone;
        let done = self.persist(task, name, || async {
            let mut connection = database.connection().await?;
            let of_task = progress::owner(&mut connection, task).await?;
            let owner = new.owner.or(of_task);
            let mut subject = new.subject(&mut connection, owner).await?;
            let file_name = &new.file.original_name;
            let run = workflows.run(&mut connection, &mut subject, file_name, &fitting);
            let outcome = run.await?;
            if let Err(nobody) = check_owner(&mut connection, &mut subject, owner).await? {
                return Ok(Err(nobody));
            }
            let mut titles = Vec::new();
            for (template, subject) in &outcome.titles {
                let about = About {
                    name: file_name,
                    added_at: now(),
                    created_and_id: Some((new.created, id)),
                    stored_name: None,
                };
                let known = placeholders(&mut connection, zone, subject, &about);
                titles.push((template.clone(), known.await?));
            }
            Ok(Ok((subject, owner, outcome, titles)))
        });
        let done = done.await?;
        let (subject, owner, outcome, titles) = done.map_err(|nobody| nobody.end(name))?;
        new.unanswered = outcome.unanswered;
        if outcome.ran.is_empty() {
            return Ok(());
        }
        let about = About {
            name: &new.file.original_name,
            added_at: now(),
            created_and_id: Some((new.created, id)),
            stored_name: None,
        };
        let messages = self
            .persist(task, name, || {
                self.prepare_deliveries(&outcome, &about, &new.title, None)
            })
            .await?;
        let ready = messages.len() == outcome.messages.len();
        new.deliveries.extend(messages);
        if let Some(title) = self.last_text(name, titles).await {
            new.title = title.chars().take(LONGEST_TITLE).collect();
        }
        new.become_subject(subject, owner);
        new.goes_to_trash = outcome.goes_to_trash && ready;
        let runs = tell_log(&outcome, event, &format!("the new document {id}"));
        new.runs.extend(runs);
        new.suggestions.extend(outcome.suggestions);
        new.trash_after_suggestions = outcome.trash_after_suggestions;
        self.0.archive.left_out().report(outcome.left_out);
        // A retry can discard the result of these workflows. Only the
        // transaction that creates the document may change its audience.
        Ok(())
    }

    /// The workflows that never run, because Depaper cannot search for the expression of one of
    /// their triggers. An old installation can have such an expression.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub async fn workflows_with_mistakes(&self) -> Result<Vec<String>, Error> {
        let mut names = Vec::new();
        for event in [
            Event::DocumentAdded,
            Event::DocumentUpdated,
            Event::Scheduled,
            Event::ByHand,
        ] {
            let workflows = Workflows::read(&self.0.archive, event).await?;
            let (triggers, rules) = workflows.rules();
            if triggers.is_empty() {
                continue;
            }
            let own = self.0.processing.own_program().to_owned();
            let limit = Limit::new(self.0.settings.expression_time);
            let work = move || search(&rules, "", &own, limit, &Stop::new());
            let (answers, _) = blocking(work).await;
            names.extend(workflows.with_mistakes(&triggers, &answers));
        }
        // One can have a trigger for each event.
        names.sort();
        names.dedup();
        Ok(names)
    }

    /// What the rules of the workflows say about the text of the document.
    async fn fitting_triggers(
        &self,
        workflows: &Workflows,
        new: &mut NewDocument,
        stop: &Stop,
    ) -> Result<Fitting, End> {
        let (triggers, rules) = workflows.rules();
        if triggers.is_empty() {
            return Ok(Fitting::default());
        }
        let text = std::mem::take(&mut new.file.text);
        let own = self.0.processing.own_program().to_owned();
        let limit = Limit::new(self.0.settings.expression_time);
        let of_search = stop.clone();
        let work = move || {
            let answers = search(&rules, &text, &own, limit, &of_search);
            (text, answers)
        };
        let (text, answers) = blocking(work).await;
        new.file.text = text;
        match stop.is_stopped() {
            true => Err(End::Stopped),
            false => Ok(workflows.fitting(&triggers, answers)),
        }
    }

    /// The text of the last template that gives one. The log has the reason of each one that
    /// fails.
    async fn last_text(&self, name: &str, titles: Vec<(String, Placeholders)>) -> Option<String> {
        if titles.is_empty() {
            return None;
        }
        let program = self.0.processing.own_program().into();
        let name = name.to_owned();
        blocking(move || last_text(&mut Runner::new(program), &name, titles)).await
    }

    /// From now on, the messages go to the people who will see the document.
    async fn tell_people(
        &self,
        task: &Running,
        name: &str,
        owner: NewOwner,
        grants: &Grants,
    ) -> Result<(), End> {
        let database = self.0.archive.database();
        let of_task = self.persist(task, name, || async {
            Ok(progress::owner(&mut database.connection().await?, task).await?)
        });
        let audience = audience(owner.or(of_task.await?), grants);
        self.tell_these(task, name, Some(&audience)).await
    }

    async fn tell_these(
        &self,
        task: &Running,
        name: &str,
        audience: Option<&Audience>,
    ) -> Result<(), End> {
        let database = self.0.archive.database();
        let told = self.persist(task, name, || async {
            let mut transaction = database.begin().await?;
            progress::tell_these(&mut transaction, task, audience).await?;
            Ok(transaction.commit().await?)
        });
        told.await
    }
}

pub(super) fn audience(owner: Option<i64>, grants: &Grants) -> Audience {
    Audience {
        owner,
        users: [&grants.view.users[..], &grants.change.users].concat(),
        groups: [&grants.view.groups[..], &grants.change.groups].concat(),
    }
}

/// Names the runs in the log.
fn tell_log(outcome: &Outcome, event: Event, what: &str) -> Vec<(i64, Event)> {
    let runs = outcome.ran.iter().map(|(id, name)| {
        tracing::info!(
            workflow = id,
            "the workflow {} runs for {what}",
            escaped(name)
        );
        (*id, event)
    });
    runs.collect()
}

/// Where the file of a task came from, for the filters of a workflow.
fn arrival(task: &Task, name: &str) -> Arrival {
    let private = task.private_input.as_deref();
    let private: Option<Value> = private.and_then(|input| serde_json::from_str(input).ok());
    // Pages that somebody has split or merged count as a file from the folder, as in v3.6.3.
    let scan_path = private
        .as_ref()
        .and_then(|input| input["scan_path"].as_str())
        .map(str::to_owned);
    let is_made = private.is_some_and(|private| private[IS_MADE] == true);
    let source = match task.trigger_source {
        _ if is_made => Source::Folder,
        Trigger::ApiUpload => Source::Api,
        Trigger::EmailConsume => Source::Mail,
        Trigger::WebUi => Source::Interface,
        _ => Source::Folder,
    };
    let place = task.private_input.as_deref().and_then(Place::read);
    let path = match place {
        Some(Place::Folder(file)) => file.path().to_string_lossy().into_owned(),
        Some(Place::Area(_)) | None => scan_path.unwrap_or_else(|| name.into()),
    };
    let mail_rule = task.input_value("mailrule_id");
    Arrival {
        source,
        name: name.into(),
        path,
        mail_rule: mail_rule.and_then(|rule| rule.as_i64()),
    }
}

/// Adds what the workflows have assigned to the values of the source.
fn add_to(values: &mut ImportValues, subject: Subject) {
    values.correspondent_id = subject.correspondent.or(values.correspondent_id);
    values.document_type_id = subject.document_type.or(values.document_type_id);
    values.storage_path_id = subject.storage_path.or(values.storage_path_id);
    let add = |list: &mut Vec<i64>, more: Vec<i64>| {
        for id in more {
            if !list.contains(&id) {
                list.push(id);
            }
        }
    };
    add(&mut values.tags, subject.tags);
    let (old, new) = (&mut values.grants, subject.grants);
    add(&mut old.view.users, new.view.users);
    add(&mut old.view.groups, new.view.groups);
    add(&mut old.change.users, new.change.users);
    add(&mut old.change.groups, new.change.groups);
    for (id, value) in in_api_form(subject.fields) {
        let mut known = values.custom_fields.iter_mut();
        match known.find(|(known, _)| *known == id) {
            // Without a value in the action, the one of the source stays.
            Some((_, old)) if !value.is_null() => *old = value,
            Some(_) => {}
            None => values.custom_fields.push((id, value)),
        }
    }
}

/// An old database can have an action that names a user who does not exist. Then the document
/// stays with the owner from before. If there is none, the result is an error: everybody could
/// see a document that somebody wanted to be private.
async fn check_owner(
    connection: &mut Connection,
    subject: &mut Subject,
    before: Option<i64>,
) -> Result<Result<(), NoOwner>, Error> {
    let Some(owner) = subject.owner else {
        return Ok(Ok(()));
    };
    if sharing::is_user(connection, owner).await? {
        return Ok(Ok(()));
    }
    tracing::warn!("a workflow gives a new document to the user {owner}, who does not exist");
    if before.is_none() {
        return Ok(Err(NoOwner));
    }
    subject.owner = before;
    Ok(Ok(()))
}

struct NoOwner;

impl NoOwner {
    fn end(self, name: &str) -> End {
        let message = "A workflow gives this file to a user who does not exist, and without an \
                       owner, everybody could see the document.";
        broken(name, message)
    }
}

#[cfg(test)]
mod tests {
    use depaper_tasks::Kind as TaskKind;
    use serde_json::json;

    use super::*;
    use crate::CustomValue;

    fn task(trigger_source: Trigger, input: &Value, private_input: &Value) -> Task {
        Task {
            id: 1,
            task_id: "one".into(),
            kind: TaskKind::ConsumeFile,
            trigger_source,
            created_at: 0,
            started_at: None,
            input: input.to_string(),
            private_input: Some(private_input.to_string()),
            attempt: 1,
            owner_id: None,
        }
    }

    #[test]
    fn a_file_has_the_source_that_v3_6_3_gives_it() {
        let area = json!({"file": "abc"});
        let made = json!({"file": "abc", IS_MADE: true});
        let folder = json!({"folder": "/consume", "name": "In/a.pdf", "identity": "1"});
        for (trigger, private, source, path) in [
            (Trigger::ApiUpload, &area, Source::Api, "a.pdf"),
            (Trigger::WebUi, &area, Source::Interface, "a.pdf"),
            (Trigger::EmailConsume, &area, Source::Mail, "a.pdf"),
            (
                Trigger::FolderConsume,
                &folder,
                Source::Folder,
                "/consume/In/a.pdf",
            ),
            // Somebody has split a document in the browser.
            (Trigger::WebUi, &made, Source::Folder, "a.pdf"),
        ] {
            let found = arrival(&task(trigger, &json!({}), private), "a.pdf");
            assert_eq!((found.source, &*found.path), (source, path), "{trigger:?}");
            assert_eq!(found.mail_rule, None);
        }
        let of_rule = task(Trigger::EmailConsume, &json!({"mailrule_id": 7}), &area);
        assert_eq!(arrival(&of_rule, "a.pdf").mail_rule, Some(7));

        for (trigger, source, path) in [
            (Trigger::ApiUpload, Source::Api, "stack.pdf"),
            (Trigger::EmailConsume, Source::Mail, "stack.pdf"),
            (
                Trigger::FolderConsume,
                Source::Folder,
                "/consume/In/stack.pdf",
            ),
        ] {
            let part = json!({"file":"part", "scan_path":path});
            let found = arrival(&task(trigger, &json!({}), &part), "stack_document_1.pdf");
            assert_eq!(found.path, path);
            assert_eq!(found.name, "stack_document_1.pdf");
            assert_eq!(found.source, source);
        }
    }

    #[test]
    fn a_workflow_wins_over_the_source() {
        let mut values = ImportValues {
            correspondent_id: Some(1),
            document_type_id: Some(2),
            tags: vec![3, 4],
            custom_fields: vec![(5, json!(1)), (6, json!(1))],
            ..ImportValues::default()
        };
        values.grants.view.users = vec![1];
        let mut subject = Subject {
            correspondent: Some(9),
            storage_path: Some(9),
            tags: vec![4, 8],
            fields: vec![(5, None), (6, Some(CustomValue::Integer(2))), (7, None)],
            ..Subject::default()
        };
        subject.grants.view.users = vec![2, 1];
        subject.grants.change.groups = vec![3];
        add_to(&mut values, subject);
        let ids = (
            values.correspondent_id,
            values.document_type_id,
            values.storage_path_id,
        );
        assert_eq!(ids, (Some(9), Some(2), Some(9)));
        assert_eq!(values.tags, [3, 4, 8]);
        let fields = [(5, json!(1)), (6, json!(2)), (7, Value::Null)];
        assert_eq!(values.custom_fields, fields);
        assert_eq!(values.grants.view.users, [1, 2]);
        assert_eq!(values.grants.change.groups, [3]);
    }
}
