//! Work that Depaper starts by itself, at the times of a schedule.

use std::pin::Pin;
use std::sync::Arc;

use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Query};
use depaper_database::{Connection, Database, Error};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde_json::Map;
use tokio::task::{AbortHandle, JoinSet};

use crate::claim::{column, line_up};
use crate::task::{self, NewTask};
use crate::{Cron, Failure, Kind, Outcome, Running, Schedule, Trigger};

const TABLE: &str = "depaper_job_runs";

/// A clock that goes back by less than this repeats no run. A last run that is
/// further in the future comes from a clock that was wrong, and does not count.
/// Otherwise the job would stop until that time.
const LARGEST_ERROR: SignedDuration = SignedDuration::from_mins(5);

type Boxed<T> = Pin<Box<dyn Future<Output = T> + Send>>;
type Recorded = Box<dyn Fn(Running) -> Boxed<Result<Outcome, Failure>> + Send + Sync>;
type Silent = Box<dyn Fn() -> Boxed<()> + Send + Sync>;
type Clock = Box<dyn Fn() -> Timestamp + Send + Sync>;

/// The regular jobs of a server. The one that does the work of a job adds it
/// here, and the [`Queue`](crate::Queue) does the rest:
///
/// - A run that is due while no server runs is made up once.
/// - Two servers with one database do a run once.
/// - A run of the schedule that still waits when the next one is due is
///   revoked.
///
/// A job that this server sees for the first time runs at its next time.
pub struct Jobs {
    zone: TimeZone,
    clock: Clock,
    recorded: Vec<(Kind, Recorded)>,
    timed: Vec<Timed>,
}

pub(crate) struct Timed {
    /// The name in the table and in the log.
    name: &'static str,
    cron: Cron,
    start: Start,
}

enum Start {
    /// The queue gets a task.
    Task(Kind),
    Silent(Silent),
}

/// No jobs.
impl Default for Jobs {
    fn default() -> Self {
        Self::new(TimeZone::UTC)
    }
}

impl Jobs {
    /// The schedules are in this time zone.
    pub fn new(zone: TimeZone) -> Self {
        Self {
            zone,
            clock: Box::new(Timestamp::now),
            recorded: Vec::new(),
            timed: Vec::new(),
        }
    }

    /// Another clock, for tests.
    #[must_use]
    pub fn with_clock(mut self, clock: impl Fn() -> Timestamp + Send + Sync + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    /// Adds a job whose runs are tasks. A superuser can start some of them by
    /// hand, also without a schedule.
    #[must_use]
    pub fn with<F>(
        mut self,
        kind: Kind,
        schedule: Schedule,
        run: impl Fn(Running) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = Result<Outcome, Failure>> + Send + 'static,
    {
        let run: Recorded = Box::new(move |task| Box::pin(run(task)));
        self.recorded.push((kind, run));
        self.time(kind.name(), schedule, Start::Task(kind))
    }

    /// Adds a small job without a record, which writes to the log itself. The
    /// end of the server can interrupt it at any moment.
    ///
    /// While a run works, this server starts no other one of this job. The job
    /// runs again at its next time. Another server does not know about the run.
    #[must_use]
    pub fn with_silent<F>(
        self,
        name: &'static str,
        schedule: Schedule,
        run: impl Fn() -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = ()> + Send + 'static,
    {
        self.time(
            name,
            schedule,
            Start::Silent(Box::new(move || Box::pin(run()))),
        )
    }

    fn time(mut self, name: &'static str, schedule: Schedule, start: Start) -> Self {
        if let Schedule::At(cron) = schedule {
            self.timed.push(Timed { name, cron, start });
        }
        self
    }

    /// The kinds of tasks that the jobs can do.
    pub fn kinds(&self) -> impl Iterator<Item = Kind> {
        self.recorded.iter().map(|(kind, _)| *kind)
    }

    /// Does the work of a task, if it is one of these.
    pub(crate) fn run(&self, task: &Running) -> Option<Boxed<Result<Outcome, Failure>>> {
        let (_, run) = self.recorded.iter().find(|(kind, _)| *kind == task.kind)?;
        Some(run(task.clone()))
    }
}

/// Whether the schedule has never given out a run of this job. A server notes the first
/// time as soon as it knows the job.
pub async fn is_new_job(database: &Database, kind: Kind) -> Result<bool, Error> {
    let known = Query::select()
        .expr(Expr::val(1))
        .from(Alias::new(TABLE))
        .and_where(column("job").eq(kind.name()))
        .take();
    let mut connection = database.connection().await?;
    let known: Option<(i32,)> = connection.fetch_optional(&known).await?;
    Ok(known.is_none())
}

/// Gives the runs of the jobs out when they are due.
pub(crate) struct Timetable {
    jobs: Arc<Jobs>,
    /// What this process knows about each job with a schedule.
    known: Vec<Known>,
    /// The jobs without a record that run now.
    silent: JoinSet<()>,
    /// The minute of the last look. A schedule has nothing smaller.
    minute: Option<i64>,
}

#[derive(Default)]
struct Known {
    /// The last time that is given out.
    given: Option<Timestamp>,
    /// The last run without a record.
    run: Option<AbortHandle>,
}

impl Timetable {
    /// Forgets the jobs that have no schedule anymore. When they get one again,
    /// nothing was missed.
    pub async fn open(database: &Database, jobs: Arc<Jobs>) -> Result<Self, Error> {
        let names = jobs.timed.iter().map(|job| job.name);
        let others = Query::delete()
            .from_table(Alias::new(TABLE))
            .and_where(column("job").is_not_in(names))
            .take();
        database.writer().await?.execute(&others).await?;
        let time = (jobs.clock)().to_zoned_datetime(jobs.zone.clone());
        for job in &jobs.timed {
            if job.cron.last_until(&time).is_none() {
                tracing::warn!(job = job.name, "the schedule names a day that never comes");
            }
        }
        Ok(Self {
            known: jobs.timed.iter().map(|_| Known::default()).collect(),
            jobs,
            silent: JoinSet::new(),
            minute: None,
        })
    }

    /// Starts what is due. The clock can jump, so this looks at it each time.
    pub async fn look(&mut self, database: &Database) -> Result<(), Error> {
        while let Some(end) = self.silent.try_join_next() {
            if let Err(error) = end {
                tracing::error!("a regular job ended with a defect: {error}");
            }
        }
        let now = (self.jobs.clock)();
        let minute = now.as_second().div_euclid(60);
        if self.minute == Some(minute) {
            return Ok(());
        }
        let time = now.to_zoned_datetime(self.jobs.zone.clone());
        for (job, known) in self.jobs.timed.iter().zip(&mut self.known) {
            let due = job.cron.last_until(&time);
            let Some(new) = due.filter(|due| Some(*due) != known.given) else {
                continue;
            };
            let is_ours = give_out(database, job, new, now).await?;
            known.given = due;
            let Start::Silent(run) = &job.start else {
                continue;
            };
            if !is_ours {
                continue;
            }
            if known.run.as_ref().is_some_and(|run| !run.is_finished()) {
                tracing::warn!(
                    job = job.name,
                    "a regular job is due, but its last run still works"
                );
                continue;
            }
            tracing::debug!(job = job.name, "a regular job starts");
            known.run = Some(self.silent.spawn(run()));
        }
        self.minute = Some(minute);
        Ok(())
    }

    /// Waits for the jobs without a record.
    pub async fn end(&mut self) {
        while self.silent.join_next().await.is_some() {}
    }
}

/// Notes that the job had this time. Returns whether this process does the run,
/// and nobody else.
async fn give_out(
    database: &Database,
    job: &Timed,
    due: Timestamp,
    now: Timestamp,
) -> Result<bool, Error> {
    let due = due.as_microsecond();
    let mut transaction = database.begin().await?;
    line_up(&mut transaction).await?;
    let last = Query::select()
        .expr(column("due_at"))
        .from(Alias::new(TABLE))
        .and_where(column("job").eq(job.name))
        .take();
    let last: Option<(i64,)> = transaction.fetch_optional(&last).await?;
    let mut last = last.map(|(last,)| last);
    if last.is_some_and(|last| last > (now + LARGEST_ERROR).as_microsecond()) {
        tracing::warn!(
            job = job.name,
            "the last run of a regular job lies in the future, so the clock of a server is or \
             was wrong"
        );
        last = None;
    }
    if last.is_some_and(|last| last >= due) {
        return Ok(false);
    }
    let old = Query::delete()
        .from_table(Alias::new(TABLE))
        .and_where(column("job").eq(job.name))
        .take();
    transaction.execute(&old).await?;
    let new = Query::insert()
        .into_table(Alias::new(TABLE))
        .columns(["job", "due_at"].map(Alias::new))
        .values_panic([job.name.into(), due.into()])
        .take();
    transaction.execute(&new).await?;
    // Nobody can have missed a run of a job that is new here. After a wrong
    // clock, nobody knows what was missed.
    let runs = last.is_some();
    if runs && let Start::Task(kind) = job.start {
        revoke(&mut transaction, kind).await?;
        let task = NewTask {
            kind,
            trigger: Trigger::Scheduled,
            owner: None,
            input: Map::new(),
            private_input: None,
        };
        task::add(&mut transaction, &task).await?;
    }
    transaction.commit().await?;
    Ok(runs)
}

/// Drops the run of the schedule that still waits. The next one does its work.
async fn revoke(connection: &mut Connection, kind: Kind) -> Result<(), Error> {
    let tasks = Condition::all()
        .add(column("kind").eq(kind.name()))
        .add(column("trigger_source").eq(Trigger::Scheduled.name()));
    task::revoke_pending(
        connection,
        tasks,
        "This run did not start before the next one was due.",
    )
    .await?;
    Ok(())
}
