//! Changes of a workflow with its triggers and actions, in one step.

use std::collections::BTreeSet;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use depaper_texts::Text;

use super::input::{Model, WorkflowActionInput, WorkflowInput, WorkflowTriggerInput};
use super::{Workflow, WorkflowAction, WorkflowTrigger, titles};
use crate::access::unknown;
use crate::object::Change;
use crate::{Action, Actor, Archive, Editable, Error, Kind, Object, Problems, Right};

/// The names of the lists in the API.
const TRIGGERS: &str = "triggers";
const ACTIONS: &str = "actions";

/// The triggers and actions of one workflow, for the rules between them.
#[derive(Clone)]
pub(super) struct Parts {
    triggers: Vec<WorkflowTrigger>,
    actions: Vec<WorkflowAction>,
}

impl Parts {
    pub(super) async fn read(connection: &mut Connection, workflow: i64) -> Result<Self, Error> {
        let mut triggers = WorkflowTrigger::of_workflows(connection, &[workflow]).await?;
        let mut actions = WorkflowAction::of_workflows(connection, &[workflow]).await?;
        Ok(Self {
            triggers: triggers.remove(&workflow).unwrap_or_default(),
            actions: actions.remove(&workflow).unwrap_or_default(),
        })
    }

    fn of(workflow: &Workflow) -> Self {
        Self {
            triggers: workflow.triggers.clone(),
            actions: workflow.actions.clone(),
        }
    }

    pub(super) async fn check_deliveries(
        connection: &mut Connection,
        actor: &Actor,
        workflow: Option<i64>,
    ) -> Result<(), Error> {
        if let Some(id) = workflow {
            let parts = Self::read(connection, id).await?;
            let mail = parts.actions.iter().any(WorkflowAction::sends_mail);
            let hooks = parts.actions.iter().any(WorkflowAction::sends_webhook);
            for (present, field, error) in [
                (mail, "mail_revision", Text::WorkflowMailAdmin),
                (hooks, "webhook_revision", Text::WorkflowWebhookAdmin),
            ] {
                if !present {
                    continue;
                }
                if !actor.is_superuser() {
                    return Err(Error::Forbidden(error));
                }
                // A direct edit of a trigger or action also holds the workflow lock.
                // Never grant approval on an edit of just one part.
                let revision = Alias::new(field);
                let update = Query::update()
                    .table(Alias::new(Kind::Workflow.place().table))
                    .value(revision.clone(), uuid::Uuid::new_v4().to_string())
                    .and_where(Expr::col(Alias::new("id")).eq(id))
                    .and_where(Expr::col(revision).is_not_null())
                    .take();
                connection.execute(&update).await?;
            }
            // The caller holds the workflow lock. A direct edit or removal of
            // a single part also changes the scope of automatic suggestions.
            let update = Query::update()
                .table(Alias::new(Kind::Workflow.place().table))
                .value(Alias::new("ai_revision"), uuid::Uuid::new_v4().to_string())
                .and_where(Expr::col(Alias::new("id")).eq(id))
                .take();
            connection.execute(&update).await?;
            if mail || hooks {
                cancel_deliveries(connection, id).await?;
            }
        }
        Ok(())
    }

    pub(super) fn replace_trigger(&mut self, new: &WorkflowTrigger) {
        for trigger in self.triggers.iter_mut().filter(|old| old.id == new.id) {
            trigger.clone_from(new);
        }
    }

    pub(super) fn replace_action(&mut self, new: &WorkflowAction) {
        for action in self.actions.iter_mut().filter(|old| old.id == new.id) {
            action.clone_from(new);
        }
    }

    pub(super) fn problems(&self) -> Vec<Text> {
        let is_import = |trigger: &WorkflowTrigger| trigger.kind == WorkflowTrigger::CONSUMPTION;
        let has = |kind| self.actions.iter().any(|action| action.kind == kind);
        let mut problems = Vec::new();
        // The service gets the file before there is a document.
        if has(WorkflowAction::REMOTE_OCR) && !self.triggers.iter().any(is_import) {
            problems.push(Text::OcrWithoutTrigger);
        }
        // Suggestions need the text of the document.
        if has(WorkflowAction::SUGGESTIONS) && self.triggers.iter().all(is_import) {
            problems.push(Text::SuggestionsWithoutTrigger);
        }
        problems
    }

    /// The problems that were not there before. An old workflow with one can still get
    /// another name or be turned off.
    pub(super) fn new_problems(&self, before: &[Text]) -> Problems {
        let mut problems = Problems::default();
        for problem in self.problems() {
            if !before.contains(&problem) {
                problems.add(Problems::WHOLE, problem);
            }
        }
        problems
    }
}

/// A trigger or an action in the list of a request.
trait Part: Object + Editable + PartialEq {
    /// The name of the list.
    const LIST: &'static str;

    fn number(input: &Self::Input) -> Option<i64>;
    fn set_position(&mut self, position: i32);
}

impl Part for WorkflowTrigger {
    const LIST: &'static str = TRIGGERS;

    fn number(input: &WorkflowTriggerInput) -> Option<i64> {
        input.id
    }

    fn set_position(&mut self, position: i32) {
        self.position = position;
    }
}

impl Part for WorkflowAction {
    const LIST: &'static str = ACTIONS;

    fn number(input: &WorkflowActionInput) -> Option<i64> {
        input.id
    }

    fn set_position(&mut self, position: i32) {
        self.position = position;
    }
}

/// The new list. A part that is not in it goes away.
fn merged<T: Part>(old: &[T], inputs: Vec<T::Input>, problems: &mut Problems) -> Vec<T> {
    let mut seen = BTreeSet::new();
    let mut parts = Vec::with_capacity(inputs.len());
    for (place, input) in inputs.into_iter().enumerate() {
        let id = T::number(&input);
        let known = id.and_then(|id| old.iter().find(|part| part.id() == id));
        if let Some(id) = id {
            if known.is_none() {
                problems.add_in_list(T::LIST, place, "id", unknown(T::KIND, id));
            } else if !seen.insert(id) {
                problems.add_in_list(T::LIST, place, "id", Text::ObjectsNotUnique);
            }
        }
        match T::changed(known, input) {
            Ok(part) => parts.push(part),
            Err(wrong) => problems.extend_in_list(T::LIST, place, wrong),
        }
    }
    parts
}

fn number_all<T: Part>(parts: &mut [T]) {
    for (position, part) in (0..).zip(parts) {
        part.set_position(position);
    }
}

/// Triggers have no sequence, and answers show them by their ID. New ones come last, as
/// they get the next numbers. The list itself stays as in the request, because an error
/// names the place there.
fn number_by_id(triggers: &mut [WorkflowTrigger]) {
    let mut places: Vec<_> = triggers.iter_mut().collect();
    places.sort_by_key(|trigger| match trigger.id {
        0 => i64::MAX,
        id => id,
    });
    for (position, trigger) in (0..).zip(places) {
        trigger.position = position;
    }
}

/// Writes the parts that have changed, and removes the ones that are gone.
async fn save_all<T: Part>(
    change: &mut Change<'_>,
    workflow: i64,
    old: &[T],
    new: &[T],
) -> Result<(), Error> {
    let table = T::KIND.place().table;
    let kept: BTreeSet<_> = new.iter().map(Object::id).collect();
    let gone: Vec<_> = old.iter().map(Object::id).collect();
    let gone: Vec<_> = gone.into_iter().filter(|id| !kept.contains(id)).collect();
    if !gone.is_empty() {
        let id = Expr::col(Alias::new("id"));
        let delete = Query::delete()
            .from_table(Alias::new(table))
            .and_where(change.connection.system().id_in_set(id, &gone))
            .take();
        change.connection.execute(&delete).await?;
    }
    for part in new {
        let before = old.iter().find(|old| old.id() == part.id());
        if before == Some(part) {
            continue;
        }
        let mut values = part.values();
        values.push(("workflow_id", workflow.into()));
        let id = write_row(change.connection, table, part.id(), values).await?;
        part.save_parts(change, id, before).await?;
    }
    Ok(())
}

/// Keep completed receipts. They count toward the hourly limit across edits.
async fn cancel_deliveries(connection: &mut Connection, workflow: i64) -> Result<(), Error> {
    let delete = Query::delete()
        .from_table(Alias::new("depaper_workflow_deliveries"))
        .and_where(Expr::col(Alias::new("workflow_id")).eq(workflow))
        .and_where(Expr::col(Alias::new("claim")).is_null())
        .and_where(Expr::col(Alias::new("payload")).is_not_null())
        .take();
    connection.execute(&delete).await?;
    // The receiver may already have the message. Keep its reservation for accounting
    // but clear its contents, so a failed attempt can never be retried.
    let cancel = Query::update()
        .table(Alias::new("depaper_workflow_deliveries"))
        .value(Alias::new("payload"), Option::<String>::None)
        .and_where(Expr::col(Alias::new("workflow_id")).eq(workflow))
        .and_where(Expr::col(Alias::new("claim")).is_not_null())
        .take();
    connection.execute(&cancel).await?;
    Ok(())
}

impl Editable for Workflow {
    const TAKEN: (&'static str, Text) = ("name", Text::WorkflowNameTaken);
    type Input = WorkflowInput;

    fn changed(old: Option<&Self>, input: WorkflowInput) -> Result<Self, Problems> {
        let mut problems = Problems::default();
        let mut new = old.cloned().unwrap_or(Self {
            id: 0,
            name: String::new(),
            position: 0,
            is_enabled: true,
            schedule_needs_review: false,
            mail_revision: None,
            webhook_revision: None,
            ai_revision: None,
            triggers: Vec::new(),
            actions: Vec::new(),
        });
        match input.name {
            Some(name) => new.name = name,
            None if old.is_none() => problems.add("name", Text::FieldRequired),
            None => {}
        }
        new.position = input.position.unwrap_or(new.position);
        new.is_enabled = input.is_enabled.unwrap_or(new.is_enabled);
        if let Some(triggers) = input.triggers {
            new.triggers = merged(&new.triggers, triggers, &mut problems);
            number_by_id(&mut new.triggers);
        }
        if new.is_enabled
            || !new
                .triggers
                .iter()
                .any(|trigger| trigger.kind == super::run::Event::Scheduled as i32)
        {
            new.schedule_needs_review = false;
        }
        let mut approved = new.mail_revision.is_some();
        let mut hooks_approved = new.webhook_revision.is_some();
        if let Some(actions) = input.actions {
            let hooks: Vec<_> = actions
                .iter()
                .map(|action| action.webhook.is_some())
                .collect();
            let explicit: Vec<_> = actions
                .iter()
                .map(|action| action.email.is_some())
                .collect();
            new.actions = merged(&new.actions, actions, &mut problems);
            number_all(&mut new.actions);
            // A client may save a whole old workflow unchanged. Even a full
            // copy of the requests is not consent to start sending them.
            hooks_approved = (input.approve_webhooks
                || !old.is_some_and(Self::webhook_needs_review))
                && new.actions.iter().zip(hooks).all(|(action, supplied)| {
                    !action.sends_webhook()
                        || supplied
                        || (hooks_approved
                            && old.is_some_and(|old| {
                                old.actions
                                    .iter()
                                    .any(|before| before.id == action.id && before.sends_webhook())
                            }))
                });
            approved = new.actions.iter().zip(explicit).all(|(action, supplied)| {
                !action.sends_mail()
                    || supplied
                    || (approved
                        && old.is_some_and(|old| {
                            old.actions
                                .iter()
                                .any(|before| before.id == action.id && before.sends_mail())
                        }))
            });
        }
        let changed = old != Some(&new);
        if changed {
            new.ai_revision = Some(uuid::Uuid::new_v4().to_string());
        }
        if changed || new.webhook_revision.is_none() {
            new.webhook_revision = (hooks_approved
                && new.actions.iter().any(WorkflowAction::sends_webhook))
            .then(|| uuid::Uuid::new_v4().to_string());
        }
        if changed || new.mail_revision.is_none() {
            new.mail_revision = (approved && new.actions.iter().any(WorkflowAction::sends_mail))
                .then(|| uuid::Uuid::new_v4().to_string());
        }
        if problems.is_empty() {
            let before = old.map(|old| Parts::of(old).problems()).unwrap_or_default();
            problems.extend(Parts::of(&new).new_problems(&before));
        }
        problems.into_result(new)
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        vec![
            ("name", self.name.as_str().into()),
            ("position", self.position.into()),
            ("is_enabled", self.is_enabled.into()),
            ("schedule_needs_review", self.schedule_needs_review.into()),
            ("mail_revision", self.mail_revision.as_deref().into()),
            ("webhook_revision", self.webhook_revision.as_deref().into()),
            ("ai_revision", self.ai_revision.as_deref().into()),
        ]
    }

    /// Finds out what the IDs mean that are not in the workflow, and tries the titles.
    async fn prepare(
        archive: &Archive,
        actor: &Actor,
        old: Option<&Self>,
        input: &mut WorkflowInput,
    ) -> Result<(), Error> {
        let mut problems = Problems::default();
        let mut connection = archive.database().connection().await?;
        for (place, trigger) in input.triggers.iter_mut().flatten().enumerate() {
            let is_wrong = !find_trigger(&mut connection, actor, old, trigger).await?;
            if let Some(id) = trigger.id.filter(|_| is_wrong) {
                problems.add_in_list(TRIGGERS, place, "id", unknown(Kind::WorkflowTrigger, id));
            }
        }
        for (place, action) in input.actions.iter_mut().flatten().enumerate() {
            if !action.allowed_by(archive) {
                problems.add_in_list(ACTIONS, place, "webhook", Text::WrongWebAddress);
            }
            let is_wrong = !find_action(archive, &mut connection, actor, old, action).await?;
            if let Some(id) = action.id.filter(|_| is_wrong) {
                problems.add_in_list(ACTIONS, place, "id", unknown(Kind::WorkflowAction, id));
            }
        }
        // The process for templates can need its time.
        drop(connection);
        let mut new = Vec::new();
        for (place, action) in input.actions.iter_mut().flatten().enumerate() {
            let old = old.and_then(|old| old.actions.iter().find(|old| Some(old.id) == action.id));
            if let Some(old) = old {
                action.note_stored(&archive.action_secrets(actor, old), old);
            }
            new.extend(action.new_title(old).map(|title| (place, title.to_owned())));
        }
        for (place, message) in titles::wrong(archive, actor, new).await? {
            problems.add_in_list(ACTIONS, place, titles::FIELD, message);
        }
        Ok(problems.into_result(())?)
    }

    async fn check(
        connection: &mut Connection,
        actor: &Actor,
        old: Option<&Self>,
        new: Option<&Self>,
    ) -> Result<(), Error> {
        if !actor.is_superuser()
            && old
                .into_iter()
                .chain(new)
                .flat_map(|workflow| &workflow.actions)
                .any(WorkflowAction::sends_mail)
        {
            return Err(Error::Forbidden(Text::WorkflowMailAdmin));
        }
        if !actor.is_superuser()
            && old
                .into_iter()
                .chain(new)
                .flat_map(|workflow| &workflow.actions)
                .any(WorkflowAction::sends_webhook)
        {
            return Err(Error::Forbidden(Text::WorkflowWebhookAdmin));
        }
        let Some(new) = new else {
            return Ok(());
        };
        let mut problems = Problems::default();
        for (place, trigger) in new.triggers.iter().enumerate() {
            let old = old.and_then(|old| old.triggers.iter().find(|old| old.id == trigger.id));
            let wrong = trigger.problems(connection, actor, old).await?;
            problems.extend_in_list(TRIGGERS, place, wrong);
        }
        for (place, action) in new.actions.iter().enumerate() {
            let old = old.and_then(|old| old.actions.iter().find(|old| old.id == action.id));
            let wrong = action.problems(connection, actor, old).await?;
            problems.extend_in_list(ACTIONS, place, wrong);
        }
        Ok(problems.into_result(())?)
    }

    async fn save_parts(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        let (triggers, actions) = old.map_or((&[][..], &[][..]), |old| {
            (&old.triggers[..], &old.actions[..])
        });
        if let Some(old) = old
            && (!self.is_enabled
                || (old.mail_revision.is_some() && self.mail_revision != old.mail_revision)
                || (old.webhook_revision.is_some()
                    && self.webhook_revision != old.webhook_revision))
        {
            cancel_deliveries(change.connection, id).await?;
        }
        save_all(change, id, triggers, &self.triggers).await?;
        save_all(change, id, actions, &self.actions).await
    }
}

/// Whether the actor may see a trigger or an action. A workflow shows its own ones, and only
/// the path of the parts shows those without a workflow.
fn sees(actor: &Actor, part: Kind, workflow: Option<i64>) -> bool {
    let views = |kind| actor.may(Right::To(Action::View, kind));
    views(part) || workflow.is_some() && views(Kind::Workflow)
}

/// Looks up the ID of a trigger that the workflow does not have. In a new workflow it can
/// be the one of another workflow: a script reads a workflow, and creates it again with
/// another name. Then the new trigger has all values of the old one that the request does
/// not name, because a lost filter would mean more documents. A trigger without a workflow
/// works in the same way. The result is `false` if the ID means nothing.
async fn find_trigger(
    connection: &mut Connection,
    actor: &Actor,
    old: Option<&Workflow>,
    input: &mut WorkflowTriggerInput,
) -> Result<bool, Error> {
    let Some(id) = input.id else {
        return Ok(true);
    };
    if old.is_some_and(|old| old.triggers.iter().any(|known| known.id == id)) {
        return Ok(true);
    }
    match WorkflowTrigger::one(connection, id).await? {
        Some(found) if found.workflow_id.is_none() || old.is_none() => {
            if !sees(actor, Kind::WorkflowTrigger, found.workflow_id) {
                return Ok(false);
            }
            input.model = Model::Like(Box::new(found.into_model()));
        }
        // It can come from another installation. The request has all values then.
        None if old.is_none() => {}
        _ => return Ok(false),
    }
    input.id = None;
    Ok(true)
}

/// The same for an action. A new workflow gets only the values in the request, as in
/// v3.6.3.
async fn find_action(
    archive: &Archive,
    connection: &mut Connection,
    actor: &Actor,
    old: Option<&Workflow>,
    input: &mut WorkflowActionInput,
) -> Result<bool, Error> {
    let (Some(id), Some(old)) = (input.id, old) else {
        input.id = None;
        return Ok(true);
    };
    if old.actions.iter().any(|known| known.id == id) {
        return Ok(true);
    }
    let found = WorkflowAction::one(connection, id).await?;
    let found = found.filter(|found| found.workflow_id.is_none());
    let Some(found) = found.filter(|_| sees(actor, Kind::WorkflowAction, None)) else {
        return Ok(false);
    };
    // Its passwords are sealed for its own ID. Unreadable ones cannot come along.
    let Ok(model) = found.to_model(archive.seal()?) else {
        return Ok(false);
    };
    input.model = Model::Like(Box::new(model));
    input.id = None;
    Ok(true)
}

/// Locks the workflow of a trigger or an action. Every change of a workflow begins with
/// this lock, so that two changes cannot break the rules between the parts together.
pub(super) async fn hold_workflow_of(
    connection: &mut Connection,
    part: Kind,
    id: i64,
) -> Result<(), Error> {
    let workflow = Query::select()
        .column(Alias::new("workflow_id"))
        .from(Alias::new(part.place().table))
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .take();
    let lock = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(Kind::Workflow.place().table))
        .and_where(Expr::col(Alias::new("id")).in_subquery(workflow))
        .lock(LockType::Update)
        .take();
    connection.fetch_all::<(i64,)>(&lock).await?;
    Ok(())
}

/// Changes a row, or adds one for the ID 0. The result is the ID.
pub(super) async fn write_row(
    connection: &mut Connection,
    table: &'static str,
    id: i64,
    values: Vec<(&'static str, Expr)>,
) -> Result<i64, Error> {
    let values = values
        .into_iter()
        .map(|(name, value)| (Alias::new(name), value));
    if id == 0 {
        let (columns, values): (Vec<_>, Vec<_>) = values.unzip();
        let insert = Query::insert()
            .into_table(Alias::new(table))
            .columns(columns)
            .values_panic(values)
            .take();
        return Ok(connection.insert(&insert).await?);
    }
    let update = Query::update()
        .table(Alias::new(table))
        .values(values)
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .take();
    connection.execute(&update).await?;
    Ok(id)
}
