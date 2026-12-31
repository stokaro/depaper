//! Commit the proposed values, any new labels and the task result together.
//! The ordinary document writer updates search and history. This is the end
//! of the original workflow, so it must not start another update workflow.

use depaper_database::Connection;
use depaper_tasks::{Outcome, Running};

use super::super::{Question, Suggestions, answer::Choices, question::Labels};
use super::{Archive, Error, Pending, Permission, task::Rule};
use crate::document::{Text, change_whole, custom_field::date, parts, version};
use crate::object::{lock, to_change};
use crate::{
    Access, Action, Actor, Correspondent, Document, DocumentInput, DocumentType, Editable, Kind,
    LabelInput, Right, SharingInput, Tag, TagInput, Workflow, live,
};

pub(super) struct Answer<'a> {
    pub pending: &'a Pending,
    pub grant: &'a Permission<'a>,
    pub rule: &'a Rule,
    pub question: &'a Question,
    pub reply: &'a Suggestions,
}

struct Writer<'a> {
    archive: &'a Archive,
    actor: &'a Actor,
    connection: &'a mut Connection,
    created: Vec<(Kind, i64)>,
    rule: &'a Rule,
}

impl Writer<'_> {
    fn accepts(&self, name: &str) -> bool {
        self.rule.fields.iter().any(|field| field == name)
    }

    fn can_create(&self, kind: Kind) -> bool {
        self.rule.create
            && self.actor.may(Right::To(Action::View, kind))
            && self.actor.may(Right::To(Action::Add, kind))
    }

    async fn create<T: Editable>(&mut self, mut input: T::Input) -> Result<i64, Error> {
        T::prepare(self.archive, self.actor, None, &mut input).await?;
        let id = self
            .archive
            .insert_prepared::<T>(self.connection, self.actor, input, &SharingInput::default())
            .await?;
        self.created.push((T::KIND, id));
        Ok(id)
    }

    async fn classify<T: Editable<Input = LabelInput>>(
        &mut self,
        choices: &Choices,
    ) -> Result<Option<i64>, Error> {
        if let Some(&id) = choices.ids.first() {
            return Ok(Some(id));
        }
        if self.can_create(T::KIND)
            && let Some(name) = choices.names.first()
        {
            return self.create::<T>(label(name)).await.map(Some);
        }
        Ok(None)
    }

    async fn fill(
        &mut self,
        document: &Document,
        answer: &Suggestions,
    ) -> Result<DocumentInput, Error> {
        let mut input = DocumentInput {
            unchanged_since: Some(document.modified_at),
            ..Default::default()
        };
        let replace = self.rule.replace;
        if self.accepts("title")
            && (replace || document.title.trim().is_empty())
            && !answer.title.is_empty()
        {
            input.title = Some(answer.title.clone());
        }
        // Every stored document has a date.
        if self.accepts("created") && replace {
            input.created = answer.dates.iter().find_map(|day| date(day));
        }
        if self.accepts("correspondent") && (replace || document.correspondent_id.is_none()) {
            input.correspondent_id = self
                .classify::<Correspondent>(&answer.correspondents)
                .await?
                .map(Some);
        }
        if self.accepts("document_type") && (replace || document.document_type_id.is_none()) {
            input.document_type_id = self
                .classify::<DocumentType>(&answer.document_types)
                .await?
                .map(Some);
        }
        if self.accepts("storage_path") && (replace || document.storage_path_id.is_none()) {
            input.storage_path_id = answer.storage_paths.ids.first().copied().map(Some);
        }
        if self.accepts("tags") {
            let mut tags = document.tags.clone();
            for id in &answer.tags.ids {
                if !tags.contains(id) {
                    tags.push(*id);
                }
            }
            if self.can_create(Kind::Tag) {
                for name in &answer.tags.names {
                    let tag = TagInput {
                        label: label(name),
                        ..Default::default()
                    };
                    tags.push(self.create::<Tag>(tag).await?);
                }
            }
            if tags != document.tags {
                input.tags = Some(tags);
            }
        }
        Ok(input)
    }
}

fn label(name: &str) -> LabelInput {
    LabelInput {
        name: Some(name.to_owned()),
        ..Default::default()
    }
}

impl Answer<'_> {
    // The writer can wait for a label lock even after locking the rule and
    // document. Compare again after those waits. Only the labels created by
    // this transaction may have appeared since we built the question.
    async fn recheck(
        &self,
        archive: &Archive,
        connection: &mut Connection,
        id: i64,
        created: &[(Kind, i64)],
    ) -> Result<(), Error> {
        let actor = self.pending.actor(connection).await?;
        actor.require(Right::To(Action::View, Kind::Document))?;
        actor.require(Right::To(Action::Change, Kind::Document))?;
        version::require_for_this(connection, &actor, Access::Change, id).await?;
        let mut labels = Labels::in_transaction(connection, &actor).await?;
        for &(kind, new) in created {
            actor.require(Right::To(Action::Add, kind))?;
            let names = match kind {
                Kind::Tag => &mut labels.tags,
                Kind::Correspondent => &mut labels.correspondents,
                Kind::DocumentType => &mut labels.document_types,
                _ => return Err(Error::ChangedMeanwhile),
            };
            let index = names
                .binary_search_by_key(&new, |row| row.0)
                .map_err(|_| Error::ChangedMeanwhile)?;
            names.remove(index);
        }
        if labels != self.question.labels {
            return Err(Error::ChangedMeanwhile);
        }
        self.grant.still_active(archive, connection).await
    }

    pub(super) async fn save(
        &self,
        archive: &Archive,
        task: &Running,
        id: i64,
    ) -> Result<Outcome, Error> {
        let mut tx = archive.database().begin().await?;
        if !task.hold_for_step(&mut tx).await? {
            return Err(Error::ChangedMeanwhile);
        }
        let rule = self.pending.request.workflow;
        let trash = self
            .pending
            .trash
            .as_ref()
            .map_or(rule, |item| item.workflow);
        lock::<Workflow>(&mut tx, rule.min(trash)).await?;
        if rule != trash {
            lock::<Workflow>(&mut tx, rule.max(trash)).await?;
        }
        lock::<Document>(&mut tx, id).await?;
        self.grant.still_active(archive, &mut tx).await?;
        if self.pending.rule(&mut tx, self.grant, id).await? != *self.rule {
            return Err(Error::ChangedMeanwhile);
        }
        let actor = self.pending.actor(&mut tx).await?;
        actor.require(Right::To(Action::View, Kind::Document))?;
        version::require_for_this(&mut tx, &actor, Access::Change, id).await?;
        let document = to_change::<Document>(&mut tx, &actor, id).await?.object;
        let file = self.pending.file;
        let current = parts::texts(&mut tx, Text::Beginning(4000), &[file]).await?;
        let text = self.question.data["text"]
            .as_str()
            .ok_or(Error::ChangedMeanwhile)?;
        let budget = self
            .grant
            .service
            .context
            .saturating_sub(256)
            .saturating_mul(2);
        if (document.modified_at != self.question.modified
            && !crate::moves::is_only_moved(&mut tx, id, self.question.modified).await?)
            || document.current_file_id != file
            || current
                .get(&file)
                .is_none_or(|value| !value.chars().take(4000.min(budget)).eq(text.chars()))
            || self.question.labels != Labels::in_transaction(&mut tx, &actor).await?
        {
            return Err(Error::ChangedMeanwhile);
        }
        let mut writer = Writer {
            archive,
            actor: &actor,
            connection: &mut tx,
            created: Vec::new(),
            rule: self.rule,
        };
        let input = writer.fill(&document, self.reply).await?;
        let created = writer.created;
        if input.title.is_some()
            || input.created.is_some()
            || input.correspondent_id.is_some()
            || input.document_type_id.is_some()
            || input.storage_path_id.is_some()
            || input.tags.is_some()
        {
            let mut change = archive.change(&mut tx, &actor);
            change_whole(&mut change, id, &input, &SharingInput::default()).await?;
            live::Event::documents_changed(&mut tx, &[id]).await?;
        }
        self.recheck(archive, &mut tx, id, &created).await?;
        let mut outcome = Outcome::default();
        if !self.pending.last {
            let at = crate::document::modified_at(&mut tx, id)
                .await?
                .ok_or(Error::NotFound)?;
            outcome = outcome.with("modified_at", at);
        } else if self.pending.trash.is_some() {
            crate::document::move_into_trash(&mut tx, &[id]).await?;
        }
        task.succeed(&mut tx, &outcome)
            .await
            .map_err(|error| match error {
                depaper_tasks::Error::Lost => Error::ChangedMeanwhile,
                depaper_tasks::Error::Database(error) => error.into(),
            })?;
        tx.commit().await?;
        archive.ring();
        archive.follow_names_of(id);
        Ok(outcome)
    }
}
