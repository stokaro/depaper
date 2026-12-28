//! Runs workflows some days before or after a date of a document.
//!
//! There is no queue. The documents that are due and have no run yet are the list, and a run
//! is stored in the transaction of its change. So a stop loses nothing, and the next check
//! goes on. The changes of users have a worker of their own and do not wait for this.

use std::collections::BTreeSet;
use std::time::SystemTime;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query, SelectStatement};
use depaper_database::{Connection, counted, escaped};
use time::Duration;

use super::stored::{Cause, StoredRuns, name_of, subject_of};
use super::{Event, Workflows};
use crate::import::day_of;
use crate::object::{lock, one, plain, read, visible};
use crate::workflow::{Workflow, WorkflowTrigger};
use crate::{
    Action, Actor, Archive, Date, Document, DocumentDetails, Editable, Error, Found, Imports, Kind,
    Reading, Right, SharingDetails, WorkflowInput, WorkflowTriggerInput, now, reasons,
};

const DAY: i64 = 24 * 60 * 60 * 1_000_000;

/// A date in a custom field is no reason for a run when the run was due so long ago. An old
/// archive has contracts that ended many years ago.
const OLDEST_FIELD: i64 = 365;

/// How many documents one step reads.
const PORTION: u64 = 500;

/// Runs the workflows with a trigger of type 4.
#[derive(Clone)]
pub struct ScheduledRuns {
    imports: Imports,
}

/// A trigger, and the moment of a check.
struct Check<'a> {
    workflow: &'a Workflow,
    trigger: &'a WorkflowTrigger,
    now: i64,
    today: Date,
}

impl ScheduledRuns {
    pub fn new(imports: Imports) -> Self {
        Self { imports }
    }

    fn archive(&self) -> &Archive {
        self.imports.archive()
    }

    /// Runs each workflow for its due documents. Returns the number of runs.
    ///
    /// # Errors
    ///
    /// The database does not answer. A problem with one document is only in the log.
    pub async fn check(&self) -> Result<usize, Error> {
        let workflows = Workflows::read(self.archive(), Event::Scheduled).await?;
        let mut count = 0;
        let now = now();
        let today = self.day_of(now);
        for workflow in workflows.all() {
            for trigger in &workflow.triggers {
                let check = Check {
                    workflow,
                    trigger,
                    now,
                    today,
                };
                count += self.run(&check).await?;
            }
        }
        Ok(count)
    }

    /// The day of a time, where the server is.
    fn day_of(&self, time: i64) -> Date {
        let time = u64::try_from(time).unwrap_or_default();
        let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_micros(time);
        day_of(time, &self.imports.settings().time_zone)
    }

    async fn run(&self, check: &Check<'_>) -> Result<usize, Error> {
        let workflows = Workflows::scheduled(self.archive(), check.workflow, check.trigger).await?;
        let (id, name) = (check.workflow.id, escaped(&check.workflow.name));
        let mut last = 0;
        let mut count = 0;
        loop {
            let documents = self.portion(check, &Actor::system(), last).await?;
            let Some(newest) = documents.last().map(|found| found.object.id) else {
                break;
            };
            last = newest;
            for found in documents {
                // It comes again at each check.
                if !check.lets_through(&found) {
                    continue;
                }
                match self.run_for(check, &workflows, found.object.id).await {
                    Ok(has_run) => count += usize::from(has_run),
                    // The next check looks at it again.
                    Err(Error::ChangedMeanwhile) => {}
                    Err(error) if error.concerns_all() => return Err(error),
                    Err(error) => tracing::error!(
                        document = found.object.id,
                        workflow = id,
                        "the workflow {name} does not run on its schedule for a document: {}",
                        reasons(&error)
                    ),
                }
            }
        }
        if count > 0 {
            let documents = counted(count, "document");
            tracing::info!(
                workflow = id,
                "the workflow {name} ran on its schedule for {documents}"
            );
        }
        Ok(count)
    }

    /// Counts documents due for the proposed triggers, with no actions or writes.
    /// Use the history of the named workflow when editing, even if it is disabled.
    /// A filter that cannot be evaluated leaves the number unknown.
    ///
    /// # Errors
    ///
    /// The caller cannot edit the schedule, a trigger is invalid, or the database fails.
    pub async fn preview(
        &self,
        actor: &Actor,
        id: Option<i64>,
        triggers: Vec<WorkflowTriggerInput>,
    ) -> Result<Option<usize>, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        actor.require(Right::To(Action::View, Kind::Workflow))?;
        let action = if id.is_some() {
            Action::Change
        } else {
            Action::Add
        };
        actor.require(Right::To(action, Kind::Workflow))?;
        let mut connection = self.archive().database().connection().await?;
        let old = if let Some(id) = id {
            Some(
                one(
                    &mut connection,
                    &plain::<Workflow>(actor),
                    id,
                    visible::<Workflow>(actor),
                )
                .await?
                .object,
            )
        } else {
            None
        };
        let input = WorkflowInput {
            name: Some(String::from("Preview")),
            triggers: Some(triggers),
            actions: Some(Vec::new()),
            ..WorkflowInput::default()
        };
        let workflow = Workflow::changed(old.as_ref(), input)?;
        Workflow::check(&mut connection, actor, old.as_ref(), Some(&workflow)).await?;
        // An unchanged query can name a field that has since been deleted.
        // The editor permits keeping it, but a failed query is no proof of zero matches.
        for trigger in &workflow.triggers {
            if let Some(query) = trigger.filter_custom_field_query.as_deref() {
                let Ok(query) = crate::document::FieldQuery::read(query) else {
                    return Ok(None);
                };
                let today = time::OffsetDateTime::now_utc().date();
                match query
                    .condition(&Actor::system(), &mut connection, today)
                    .await
                {
                    Ok(_) => {}
                    Err(Error::WrongQuery(_)) => return Ok(None),
                    Err(error) => return Err(error),
                }
            }
        }
        drop(connection);

        let now = now();
        let today = self.day_of(now);
        let runs = StoredRuns(self.imports.clone());
        let mut seen = BTreeSet::new();
        for trigger in &workflow.triggers {
            if trigger.kind != Event::Scheduled as i32 {
                continue;
            }
            let check = Check {
                workflow: &workflow,
                trigger,
                now,
                today,
            };
            let workflows = Workflows::scheduled(self.archive(), &workflow, trigger).await?;
            let simple = trigger.rule().is_none() && trigger.filter_custom_field_query.is_none();
            let mut last = 0;
            loop {
                let documents = self.portion(&check, actor, last).await?;
                if documents.is_empty() {
                    break;
                }
                for found in documents {
                    last = found.object.id;
                    if seen.contains(&last) || !check.lets_through(&found) {
                        continue;
                    }
                    if simple {
                        seen.insert(last);
                        continue;
                    }
                    let evaluated = runs.evaluate(&workflows, last, actor).await?;
                    if evaluated.unanswered {
                        return Ok(None);
                    }
                    if evaluated.changed.is_some() {
                        seen.insert(last);
                    }
                }
            }
        }
        Ok(Some(seen.len()))
    }

    /// The next of these documents, in the order of their IDs.
    async fn portion(
        &self,
        check: &Check<'_>,
        actor: &Actor,
        last: i64,
    ) -> Result<Vec<Found<Document>>, Error> {
        let reading = Reading {
            actor,
            order: &[],
            sharing: SharingDetails::GRANTS,
            details: DocumentDetails::default(),
        };
        let id = || Kind::Document.column("id");
        let rows = visible::<Document>(actor)
            .and_where(id().in_subquery(check.documents()))
            .and_where(id().gt(last))
            .order_by_expr(id(), Order::Asc)
            .limit(PORTION)
            .take();
        let mut connection = self.archive().database().connection().await?;
        let mut found = read::<Document>(&mut connection, &reading, rows).await?;
        found.sort_by_key(|found| found.object.id);
        Ok(found)
    }

    async fn run_for(
        &self,
        check: &Check<'_>,
        workflows: &Workflows,
        document: i64,
    ) -> Result<bool, Error> {
        let runs = StoredRuns(self.imports.clone());
        let Some(changed) = runs.run(workflows, document).await?.changed else {
            return Ok(false);
        };
        let these = check.documents();
        let id = Expr::col((Alias::new("these"), Alias::new("id")));
        let due = Query::select()
            .expr(Expr::val(1))
            .from_subquery(these, Alias::new("these"))
            .and_where(id.eq(document))
            .take();
        runs.write(
            &changed,
            &Due {
                due,
                workflows,
                document,
            },
        )
        .await?;
        Ok(true)
    }
}

/// Finds the document if it is still due. Another server can have done the work.
struct Due<'a> {
    due: SelectStatement,
    workflows: &'a Workflows,
    document: i64,
}

impl Cause for Due<'_> {
    const EVENT: Event = Event::Scheduled;

    async fn holds(&self, connection: &mut Connection) -> Result<bool, Error> {
        // Serialize competing checks before reading the last run. This must
        // precede the actions, since a change can move the modified date.
        lock::<Document>(connection, self.document).await?;
        if !self.workflows.still_enabled(connection).await? {
            return Ok(false);
        }
        let due = connection.fetch_optional::<(i32,)>(&self.due).await?;
        Ok(due.is_some())
    }
}

impl Check<'_> {
    /// The filters that need no text and no query. The others cost more.
    fn lets_through(&self, found: &Found<Document>) -> bool {
        let name = name_of(&found.object);
        self.trigger.is_for(&subject_of(found), &name, true)
    }

    /// The IDs of these documents, in a column with the name `id`. The caller also filters for visible documents.
    fn documents(&self) -> SelectStatement {
        let WorkflowTrigger {
            schedule_offset_days: offset,
            schedule_is_recurring: repeats,
            schedule_interval_days: interval,
            schedule_date_field: field,
            ..
        } = self.trigger;
        let offset = i64::from(*offset);
        let runs = |since: Option<i64>| {
            let column = |name| Expr::col((Alias::new("run"), Alias::new(name)));
            let runs = Query::select()
                .expr(Expr::val(1))
                .from_as(Alias::new("depaper_workflow_runs"), Alias::new("run"))
                .and_where(column("workflow_id").eq(self.workflow.id))
                .and_where(column("trigger_kind").eq(Event::Scheduled as i32))
                .and_where(
                    column("document_id").eq(Expr::col((Alias::new("dated"), Alias::new("id")))),
                )
                .and_where_option(since.map(|since| column("run_at").gt(since)))
                .take();
            Expr::exists(runs)
        };
        // A run that was missed does not come again for each interval.
        let since = repeats.then(|| {
            self.now
                .saturating_sub(i64::from(std::cmp::max(*interval, 1)).saturating_mul(DAY))
        });
        let has_run = runs(since);
        let date = || Expr::col((Alias::new("dated"), Alias::new("date")));
        // A very large offset can put a boundary outside the calendar.
        // Clamping it to a valid date could match the first or last day.
        let latest = || match day_before(self.today, offset) {
            Some(day) => date().lte(day),
            None => Expr::val(offset < 0),
        };
        let (documents, is_due) = match &**field {
            field @ ("added" | "modified") => {
                let column = if field == "added" {
                    "added_at"
                } else {
                    "modified_at"
                };
                let latest = self.now.saturating_sub(offset.saturating_mul(DAY));
                (dated(column), date().lte(latest))
            }
            "created" => (dated("created"), latest()),
            _ => {
                let days = offset + OLDEST_FIELD;
                let earliest = match day_before(self.today, days) {
                    Some(day) => date().gte(day),
                    None => Expr::val(days > 0),
                };
                let is_due = latest().and(earliest);
                let field = self.trigger.references.one("schedule_date_custom_field");
                (with_field(field.unwrap_or_default()), is_due)
            }
        };
        Query::select()
            .expr_as(
                Expr::col((Alias::new("dated"), Alias::new("id"))),
                Alias::new("id"),
            )
            .from_subquery(documents, Alias::new("dated"))
            .and_where(is_due)
            .and_where(has_run.not())
            .take()
    }
}

/// Each document outside of the trash with one of its dates.
fn dated(date: &'static str) -> SelectStatement {
    let column = |name| Expr::col(Alias::new(name));
    Query::select()
        .expr_as(column("id"), Alias::new("id"))
        .expr_as(column(date), Alias::new("date"))
        .from(Alias::new(Kind::Document.place().table))
        .and_where(column("deleted_at").is_null())
        .take()
}

/// The documents that have a date in this custom field.
fn with_field(field: i64) -> SelectStatement {
    let column = |name| Expr::col(Alias::new(name));
    Query::select()
        .expr_as(column("document_id"), Alias::new("id"))
        .expr_as(column("date_value"), Alias::new("date"))
        .from(Alias::new("depaper_custom_field_values"))
        .and_where(column("field_id").eq(field))
        .and_where(column("date_value").is_not_null())
        .take()
}

fn day_before(day: Date, days: i64) -> Option<Date> {
    day.checked_sub(Duration::days(days))
        .filter(|date| (1..=9999).contains(&date.year()))
}
