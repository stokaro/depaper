//! Numbers about the tasks, for the overview of an administrator and for the
//! badges of the task list.

use std::collections::BTreeMap;

use depaper_database::FromRow;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order};
use depaper_tasks::{Kind as TaskKind, Status as TaskStatus};

use crate::object::{existing, filtered, visible};
use crate::{Action, Actor, Archive, Error, Filter, Kind, Right, TaskRecord};

/// How many of the tasks are in which state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub struct TaskCounts {
    pub all: i64,
    /// Failed or revoked.
    pub needs_attention: i64,
    /// Waiting or running.
    pub in_progress: i64,
    pub completed: i64,
}

/// How many tasks each kind and each trigger has. One without a task is missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskChoices {
    pub kinds: BTreeMap<String, i64>,
    pub triggers: BTreeMap<String, i64>,
}

/// The tasks of one kind within a period.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct TaskSummary {
    #[sqlx(try_from = "String")]
    pub kind: TaskKind,
    pub total: i64,
    pub pending: i64,
    pub succeeded: i64,
    pub failed: i64,
    pub average_duration: Option<f64>,
    pub average_wait: Option<f64>,
    /// When the newest task was added, in microseconds since 1970.
    pub last_run: i64,
    /// When the last one ended with success.
    pub last_success: Option<i64>,
    pub last_failure: Option<i64>,
}

/// The value for tasks in one of these states, and nothing for the others. The
/// functions for a group do not look at nothing.
fn only(status: &[TaskStatus], value: Expr) -> Expr {
    let names = status.iter().map(|status| status.name());
    let is_one = Kind::Task.column("status").is_in(names);
    Expr::case(is_one, value).into()
}

fn count(status: &[TaskStatus]) -> Expr {
    only(status, Kind::Task.column("id")).count()
}

impl Archive {
    /// Counts the tasks that the actor can see and that pass the filters.
    pub async fn count_tasks(
        &self,
        actor: &Actor,
        filters: Vec<Filter<TaskRecord>>,
    ) -> Result<TaskCounts, Error> {
        use TaskStatus::{Failure, Pending, Revoked, Started, Success};
        actor.require(Right::To(Action::View, Kind::Task))?;
        let mut connection = self.database().connection().await?;
        let mut tasks = filtered(&mut connection, actor, &filters).await?;
        for (name, count) in [
            ("all", Kind::Task.column("id").count()),
            ("needs_attention", count(&[Failure, Revoked])),
            ("in_progress", count(&[Pending, Started])),
            ("completed", count(&[Success])),
        ] {
            tasks.expr_as(count, Alias::new(name));
        }
        Ok(connection.fetch_one(&tasks).await?)
    }

    /// Counts the same tasks by kind and by trigger.
    pub async fn count_task_choices(
        &self,
        actor: &Actor,
        filters: Vec<Filter<TaskRecord>>,
    ) -> Result<TaskChoices, Error> {
        actor.require(Right::To(Action::View, Kind::Task))?;
        let mut connection = self.database().connection().await?;
        let mut choices = TaskChoices::default();
        for (name, counts) in [
            ("kind", &mut choices.kinds),
            ("trigger_source", &mut choices.triggers),
        ] {
            let column = || Kind::Task.column(name);
            let mut tasks = filtered(&mut connection, actor, &filters).await?;
            tasks
                .exprs([column(), Kind::Task.column("id").count()])
                .add_group_by([column()]);
            let found: Vec<(String, i64)> = connection.fetch_all(&tasks).await?;
            *counts = found.into_iter().collect();
        }
        Ok(choices)
    }

    /// Describes the tasks that were added at this moment or later, by kind. An
    /// actor who watches the system gets the numbers of all tasks, also without
    /// the right to see tasks.
    pub async fn summarize_tasks(
        &self,
        actor: &Actor,
        since: i64,
    ) -> Result<Vec<TaskSummary>, Error> {
        let mut tasks = if actor.may(Right::ViewSystemMonitoring) {
            existing::<TaskRecord>()
        } else {
            actor.require(Right::To(Action::View, Kind::Task))?;
            visible::<TaskRecord>(actor)
        };
        let column = |name| Kind::Task.column(name);
        let last = |status| only(&[status], column("finished_at")).max();
        for (name, value) in [
            ("kind", column("kind")),
            ("total", column("id").count()),
            ("pending", count(&[TaskStatus::Pending])),
            ("succeeded", count(&[TaskStatus::Success])),
            ("failed", count(&[TaskStatus::Failure])),
            ("average_duration", column("duration_seconds").avg()),
            ("average_wait", column("wait_seconds").avg()),
            ("last_run", column("created_at").max()),
            ("last_success", last(TaskStatus::Success)),
            ("last_failure", last(TaskStatus::Failure)),
        ] {
            tasks.expr_as(value, Alias::new(name));
        }
        tasks
            .and_where(column("created_at").gte(since))
            .add_group_by([column("kind")])
            .order_by_expr(column("kind"), Order::Asc);
        let mut connection = self.database().connection().await?;
        Ok(connection.fetch_all(&tasks).await?)
    }
}
