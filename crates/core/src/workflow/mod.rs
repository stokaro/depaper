//! Workflows: at some events, they change documents that fit their filters. [`run`] has the
//! events and the actions that work.

mod action;
mod change;
mod deletion;
mod input;
mod references;
pub(crate) mod run;
mod secrets;
mod titles;
mod trigger;

use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Query};
use depaper_database::{Connection, FromRow};

use crate::{Action, Actor, Archive, Column, Error, Filter, Kind, Object, Order, Reading, Right};

pub use action::{WorkflowAction, WorkflowEmail, WorkflowWebhook};
use change::{Parts, hold_workflow_of, write_row};
pub(crate) use deletion::before_deletion;
pub use input::{
    InputSecret, ReferenceField, ReferenceInput, WorkflowActionInput, WorkflowEmailInput,
    WorkflowInput, WorkflowTriggerInput, WorkflowWebhookInput,
};
pub use references::References;
pub use secrets::ActionSecrets;
pub(crate) use secrets::{headers_in_clear, passwords_in_clear, restored_secrets};
pub use trigger::WorkflowTrigger;

/// Triggers, and what happens when one of them fits.
///
/// An old installation can have numbers and words outside of the limits of the API.
/// The same holds for the triggers and the actions.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Workflow {
    pub id: i64,
    pub name: String,
    /// The workflows run in the order of this number.
    pub position: i32,
    pub is_enabled: bool,
    /// An export restore could not recover the history of scheduled runs.
    pub schedule_needs_review: bool,
    /// Only a local administrator can approve mail. A restore carries no approval.
    pub(crate) mail_revision: Option<String>,
    /// Local approval of webhooks is independent of permission to send mail.
    pub(crate) webhook_revision: Option<String>,
    /// Identifies the rule reviewed by the administrator. This is not a grant.
    pub(crate) ai_revision: Option<String>,
    #[sqlx(skip)]
    pub triggers: Vec<WorkflowTrigger>,
    /// In the order in which they run.
    #[sqlx(skip)]
    pub actions: Vec<WorkflowAction>,
}

impl Workflow {
    pub const LONGEST_NAME: usize = 256;
    pub const BY_POSITION: Order<Self> = Order::by("position");

    /// Old and imported actions need an explicit save before they can send anything.
    pub fn mail_needs_review(&self) -> bool {
        self.mail_revision.is_none() && self.actions.iter().any(WorkflowAction::sends_mail)
    }

    pub fn webhook_needs_review(&self) -> bool {
        self.webhook_revision.is_none() && self.actions.iter().any(WorkflowAction::sends_webhook)
    }

    pub fn enabled(is_enabled: bool) -> Filter<Self> {
        Filter::new(move |_, _| {
            let enabled = Self::KIND.column("is_enabled").eq(is_enabled);
            Condition::all().add(enabled)
        })
    }

    /// The workflows with a trigger for this event.
    pub fn with_trigger(kind: i64) -> Filter<Self> {
        Filter::new(move |_, _| {
            let triggers = Query::select()
                .column(Alias::new("workflow_id"))
                .from(Alias::new(Kind::WorkflowTrigger.place().table))
                .and_where(Expr::col(Alias::new("kind")).eq(kind))
                .and_where(Expr::col(Alias::new("workflow_id")).is_not_null())
                .take();
            Condition::all().add(Self::KIND.column("id").in_subquery(triggers))
        })
    }
}

impl Object for Workflow {
    const KIND: Kind = Kind::Workflow;
    type Details = ();

    fn columns(_: &Actor) -> Vec<Column> {
        [
            "id",
            "name",
            "position",
            "is_enabled",
            "schedule_needs_review",
            "mail_revision",
            "webhook_revision",
            "ai_revision",
        ]
        .map(|name| Column::stored(Self::KIND, name))
        .into()
    }

    fn id(&self) -> i64 {
        self.id
    }

    async fn complete(
        connection: &mut Connection,
        _: &Reading<'_, Self>,
        workflows: &mut [Self],
    ) -> Result<(), Error> {
        let ids: Vec<_> = workflows.iter().map(|workflow| workflow.id).collect();
        let mut triggers = WorkflowTrigger::of_workflows(connection, &ids).await?;
        let mut actions = WorkflowAction::of_workflows(connection, &ids).await?;
        for workflow in workflows {
            workflow.triggers = triggers.remove(&workflow.id).unwrap_or_default();
            // A client can remove the last schedule on the trigger endpoint.
            workflow.schedule_needs_review &= workflow
                .triggers
                .iter()
                .any(|trigger| trigger.kind == run::Event::Scheduled as i32);
            workflow.actions = actions.remove(&workflow.id).unwrap_or_default();
        }
        Ok(())
    }
}

/// The types that Depaper runs, with the numbers of the API. It stores the others and leaves them out, so a client
/// has to say which part of a workflow waits.
pub struct RunningParts {
    pub triggers: &'static [i32],
    pub actions: &'static [i32],
}

pub const RUNNING_PARTS: RunningParts = RunningParts {
    triggers: &run::EVENTS,
    actions: &run::ACTIONS,
};

/// Whether somebody may change what workflows do. The actions also have a path of
/// their own, so both rights lead there.
fn may_change_workflows(actor: &Actor) -> bool {
    [Kind::Workflow, Kind::WorkflowAction]
        .into_iter()
        .any(|kind| actor.may(Right::To(Action::Change, kind)))
}

impl Archive {
    /// Enabled workflows with mail actions, and how many still need review.
    pub async fn mail_workflows(&self) -> Result<(i64, i64), Error> {
        let actions = Query::select()
            .column(Alias::new("workflow_id"))
            .from(Alias::new(Kind::WorkflowAction.place().table))
            .and_where(Expr::col(Alias::new("kind")).eq(3))
            .take();
        let count = Query::select()
            .expr(Expr::col(Alias::new("id")).count())
            .expr(Expr::col(Alias::new("mail_revision")).count())
            .from(Alias::new(Kind::Workflow.place().table))
            .and_where(Expr::col(Alias::new("is_enabled")).eq(true))
            .and_where(Expr::col(Alias::new("id")).in_subquery(actions))
            .take();
        let mut connection = self.database().connection().await?;
        let (all, approved): (i64, i64) = connection.fetch_one(&count).await?;
        Ok((all, all - approved))
    }

    /// How many of the workflows that are turned on have an event or an action that Depaper
    /// does not have yet.
    pub async fn waiting_workflows(&self) -> Result<i64, Error> {
        let with = |part: Kind, built: &[i32]| {
            let workflows = Query::select()
                .column(Alias::new("workflow_id"))
                .from(Alias::new(part.place().table))
                .and_where(Expr::col(Alias::new("kind")).is_not_in(built.iter().copied()))
                .and_where(Expr::col(Alias::new("workflow_id")).is_not_null())
                .take();
            Expr::col(Alias::new("id")).in_subquery(workflows)
        };
        let waits =
            with(Kind::WorkflowTrigger, &run::EVENTS).or(with(Kind::WorkflowAction, &run::ACTIONS));
        let count = Query::select()
            .expr(Expr::col(Alias::new("id")).count())
            .from(Alias::new(Kind::Workflow.place().table))
            .and_where(Expr::col(Alias::new("is_enabled")).eq(true))
            .and_where(waits)
            .take();
        let mut connection = self.database().connection().await?;
        let (count,): (i64,) = connection.fetch_one(&count).await?;
        Ok(count)
    }
}
