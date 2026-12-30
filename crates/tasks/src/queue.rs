use std::collections::{HashMap, HashSet};
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use depaper_database::sea_query::Alias;
use depaper_database::{Connection, Database, Presence, escaped};
use tokio::sync::{Notify, watch};
use tokio::task::{JoinError, JoinSet};
use tokio::time::{Instant, sleep, sleep_until};
use tracing::Instrument;
use uuid::Uuid;

use crate::claim::{self, Rest, Started};
use crate::error::chain;
use crate::jobs::Timetable;
use crate::keeper::{Held, Keeper};
use crate::pulse::{Pulse, QueueState};
use crate::{Cause, Error, Failure, Jobs, Kind, Outcome, Status, Task, Unfinished, private_input};

/// How often a process looks for tasks that another one has added.
const LOOK: Duration = Duration::from_secs(2);

/// How often a process looks for tasks of processes that are gone.
const CARE: Duration = Duration::from_secs(5);

/// How long the queue waits after a failure of the database.
const PAUSE: Duration = Duration::from_secs(2);

/// Says why the work has failed in the log of this work, because the reason belongs there. The
/// log of the queue has the rest.
macro_rules! tell_failure {
    ($kind:expr, $($words:tt)*) => {
        match $kind {
            Kind::ConsumeFile => tracing::warn!(target: "paperless.consumer", $($words)*),
            Kind::MailFetch => tracing::warn!(target: "paperless.mail", $($words)*),
            _ => tracing::warn!($($words)*),
        }
    };
}

/// The log files name the task in each line of its work.
fn span_of(task: &Task) -> tracing::Span {
    tracing::info_span!("task", id = task.task_id)
}

/// The tasks that the queue does not take in their usual order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Waiting {
    /// Nobody can do these now: their private input begins with one of these texts.
    pub inputs: Vec<String>,
    /// The numbers of tasks that come after all others.
    pub last: Vec<i64>,
}

/// Does the work of the tasks.
pub trait Work: Send + Sync + 'static {
    /// The kinds of tasks that this work can do. Others stay in the queue.
    fn kinds(&self) -> &[Kind];

    /// Does the work of one task. It ends early when [`Running::stopped`] is
    /// ready. Its files and child processes are its own business, also then.
    fn run(&self, task: Running) -> impl Future<Output = Result<Outcome, Unfinished>> + Send;

    /// Which tasks stay in the queue, while the others go on. The queue asks before
    /// each start.
    fn waiting(&self) -> Waiting;

    /// The words for the record when the queue ends a task.
    fn explain(&self, task: &Task, cause: Cause) -> Failure {
        Failure::new(cause.error_type(), cause.message(task))
    }

    /// Adds what follows from a failure to the transaction that writes it. The
    /// queue calls it for each failure that it writes itself, unless the task
    /// starts again. After [`Running::fail`], this is the business of the work.
    /// The words are the ones of the record. `was_interrupted` says that the server
    /// ended or lost its database during the last attempt.
    ///
    /// There is no default, so that a type around another `Work` cannot forget
    /// to pass it on.
    fn failed(
        &self,
        connection: &mut Connection,
        task: &Task,
        words: &str,
        was_interrupted: bool,
    ) -> impl Future<Output = Result<(), depaper_database::Error>> + Send;

    /// Whether an attempt counts that ended with the server or with the connection to
    /// the database. A task that has not begun with its content cannot be the reason. It
    /// waits in the queue again, with the same number of the attempt.
    fn counts(
        &self,
        connection: &mut Connection,
        task: &Task,
    ) -> impl Future<Output = Result<bool, depaper_database::Error>> + Send;

    /// Starts to remove what ended tasks left behind, and does not wait for it.
    /// The queue calls it when it starts, and after each end that it wrote.
    fn clean_up(&self) {}
}

/// The work of the caller, and the jobs.
struct Everything<W> {
    work: W,
    jobs: Arc<Jobs>,
    kinds: Vec<Kind>,
}

impl<W: Work> Work for Everything<W> {
    fn kinds(&self) -> &[Kind] {
        &self.kinds
    }

    async fn run(&self, task: Running) -> Result<Outcome, Unfinished> {
        match self.jobs.run(&task) {
            Some(job) => Ok(job.await?),
            None => self.work.run(task).await,
        }
    }

    fn waiting(&self) -> Waiting {
        self.work.waiting()
    }

    fn explain(&self, task: &Task, cause: Cause) -> Failure {
        if self.work.kinds().contains(&task.kind) {
            return self.work.explain(task, cause);
        }
        Failure::new(cause.error_type(), cause.message(task))
    }

    async fn failed(
        &self,
        connection: &mut Connection,
        task: &Task,
        words: &str,
        was_interrupted: bool,
    ) -> Result<(), depaper_database::Error> {
        match self.work.kinds().contains(&task.kind) {
            true => {
                self.work
                    .failed(connection, task, words, was_interrupted)
                    .await
            }
            false => Ok(()),
        }
    }

    async fn counts(
        &self,
        connection: &mut Connection,
        task: &Task,
    ) -> Result<bool, depaper_database::Error> {
        match self.work.kinds().contains(&task.kind) {
            true => self.work.counts(connection, task).await,
            false => Ok(true),
        }
    }

    fn clean_up(&self) {
        self.work.clean_up();
    }
}

/// Tells the queue of this process about a new task.
#[derive(Clone, Debug, Default)]
pub struct Bell(Arc<Notify>);

impl Bell {
    /// Call it after the commit. Nothing is lost without it, the task only
    /// waits a little longer.
    pub fn ring(&self) {
        self.0.notify_one();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// How many tasks this process runs at the same time, without those that have
    /// [places of their own](Kind::own_places).
    pub at_once: usize,
    /// How long one task may run, if it has [a limit](Kind::has_no_time_limit).
    pub time: Duration,
    pub patience: Patience,
}

/// How long the queue waits for others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patience {
    /// A process that does not know for this time whether its lock is there
    /// stops its work.
    pub own_lock: Duration,
    /// When a lock is gone for this time, the work of its process starts
    /// again. It is longer than `own_lock`, so that the process has stopped
    /// before. The difference is the time for the end of its programs.
    ///
    /// This is only for database servers, where a restart takes all locks. With
    /// SQLite the lock is gone when the process is.
    pub other_lock: Duration,
    /// How long the running tasks may go on when the server stops.
    pub stop: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            own_lock: Duration::from_secs(20),
            other_lock: Duration::from_secs(30),
            stop: Duration::from_secs(4),
        }
    }
}

/// A task in the hands of this process.
#[derive(Clone, Debug)]
pub struct Running {
    task: Task,
    process: Uuid,
    stop: watch::Receiver<bool>,
}

impl std::ops::Deref for Running {
    type Target = Task;

    fn deref(&self) -> &Task {
        &self.task
    }
}

impl Running {
    /// Commit the file and its result before an import script uses the API.
    /// Retain the audience until the task ends. No second worker should
    /// repeat an external action when its result is uncertain.
    pub async fn await_import_script(
        &self,
        connection: &mut Connection,
        result: &Outcome,
    ) -> Result<(), Error> {
        if self.kind != Kind::ConsumeFile || !self.hold_for_step(connection).await? {
            return Err(Error::Lost);
        }
        let input = private_input(connection, self.id).await?;
        let mut input: serde_json::Value = input
            .and_then(|input| serde_json::from_str(&input).ok())
            .filter(serde_json::Value::is_object)
            .unwrap_or_else(|| serde_json::json!({}));
        input["committed_import"] = serde_json::Value::Object(result.fields.clone());
        crate::write_private_input(connection, self.id, Some(&input.to_string())).await?;
        Ok(())
    }

    /// A lost reply to the commit must not cause another insertion.
    pub async fn committed_import(
        &self,
        connection: &mut Connection,
    ) -> Result<Option<Outcome>, depaper_database::Error> {
        let input = private_input(connection, self.id).await?;
        let object = input.and_then(|input| serde_json::from_str::<serde_json::Value>(&input).ok());
        let Some(result) = object
            .as_ref()
            .and_then(|value| value.get("committed_import"))
            .and_then(serde_json::Value::as_object)
        else {
            return Ok(None);
        };
        let mut outcome = Outcome::default();
        outcome.fields.clone_from(result);
        Ok(Some(outcome))
    }

    /// Is ready when the work must end: its time is over, the server stops, or
    /// another server could take the work.
    pub async fn stopped(&self) {
        let mut stop = self.stop.clone();
        // The queue keeps the sender until the work has ended.
        if stop.wait_for(|stop| *stop).await.is_err() {
            std::future::pending().await
        }
    }

    /// Writes the success in the transaction with the result of the work. When
    /// it fails with [`Error::Lost`], the caller must not commit: the work
    /// belongs to somebody else, or its time is over.
    pub async fn succeed(
        &self,
        connection: &mut Connection,
        outcome: &Outcome,
    ) -> Result<(), Error> {
        let is_written = self.end(connection, Status::Success, outcome).await?;
        if is_written { Ok(()) } else { Err(Error::Lost) }
    }

    /// Writes the failure in the transaction with what follows from it. It
    /// fails with [`Error::Lost`] like [`Running::succeed`]. A failure without
    /// consequences needs no call, because the queue writes the one that
    /// [`Work::run`] returns.
    pub async fn fail(&self, connection: &mut Connection, failure: &Failure) -> Result<(), Error> {
        let is_written = self.end(connection, Status::Failure, &failure.0).await?;
        if is_written { Ok(()) } else { Err(Error::Lost) }
    }

    /// Whether the record has the success. The answer to a commit can be lost
    /// with the connection, and then nobody knows whether it happened.
    pub async fn has_succeeded(
        &self,
        connection: &mut Connection,
    ) -> Result<bool, depaper_database::Error> {
        claim::has_status(connection, self.task.id, Status::Success).await
    }

    /// Whether this process still has the work. Otherwise its time is over, or
    /// another server has taken it, and perhaps works on it now.
    pub async fn is_ours(
        &self,
        connection: &mut Connection,
    ) -> Result<bool, depaper_database::Error> {
        claim::is_held(connection, self.task.id, &self.process.to_string(), false).await
    }

    /// Keep a task that commits in steps from writing after the queue ends it.
    /// Call in the transaction of one step, before changing the document.
    ///
    /// # Errors
    ///
    /// The database could not check the claim.
    pub async fn hold_for_step(
        &self,
        connection: &mut Connection,
    ) -> Result<bool, depaper_database::Error> {
        let held =
            claim::is_held(connection, self.task.id, &self.process.to_string(), true).await?;
        Ok(held && !*self.stop.borrow())
    }

    async fn end(
        &self,
        connection: &mut Connection,
        status: Status,
        outcome: &Outcome,
    ) -> Result<bool, depaper_database::Error> {
        let process = self.process.to_string();
        // Only an import that the server interrupted still needs its private
        // input.
        let end = claim::end(&self.task, Some(&process), status, outcome)
            .value(Alias::new("private_input"), None::<String>)
            .take();
        Ok(connection.execute(&end).await? > 0)
    }
}

/// Runs tasks, and looks after the tasks of processes that are gone.
pub struct Queue<W> {
    database: Database,
    keeper: Keeper,
    work: Arc<Everything<W>>,
    timetable: Timetable,
    limits: Limits,
    bell: Bell,
    pulse: Pulse,
    running: JoinSet<Ended>,
    /// The tasks in `running`, by their numbers.
    kinds: HashMap<i64, Kind>,
    /// Tasks that this process stopped, and whose record is still open.
    open: HashMap<i64, Open>,
    /// Processes without a lock, and since when.
    gone: HashMap<Uuid, Instant>,
    next_care: Instant,
    end: watch::Sender<bool>,
}

/// What is left when a task of this process has ended.
struct Ended {
    id: i64,
    /// Nothing when the record has its end.
    open: Option<Open>,
}

/// What the record of a task still needs. The queue writes it itself, because the
/// task could start again before its place is free.
#[derive(Clone, Copy)]
enum Open {
    Interrupted(Cause),
    /// See [`Unfinished::Waits`].
    Waits,
}

impl<W: Work> Queue<W> {
    /// Closes the records of processes that are gone. No task starts yet.
    pub async fn open(
        database: Database,
        work: W,
        jobs: Jobs,
        limits: Limits,
        bell: Bell,
    ) -> Result<Self, depaper_database::Error> {
        let kinds = work.kinds().iter().copied().chain(jobs.kinds()).collect();
        let jobs = Arc::new(jobs);
        let mut queue = Self {
            keeper: Keeper::start(&database).await?,
            timetable: Timetable::open(&database, jobs.clone()).await?,
            database,
            work: Arc::new(Everything { work, jobs, kinds }),
            limits,
            bell,
            pulse: Pulse::new(),
            running: JoinSet::new(),
            kinds: HashMap::new(),
            open: HashMap::new(),
            gone: HashMap::new(),
            next_care: Instant::now(),
            end: watch::channel(false).0,
        };
        queue.care().await?;
        queue.work.clean_up();
        Ok(queue)
    }

    pub fn pulse(&self) -> Pulse {
        self.pulse.clone()
    }

    /// Runs tasks until `stop` is ready. Then the running ones have a short
    /// time to end, and the others are closed as interrupted. The caller limits
    /// the time of the whole, because the database can be slow. The next start
    /// closes what is left.
    pub async fn run(mut self, stop: impl Future<Output = ()>) {
        let mut stop = pin!(stop);
        let mut is_failing = false;
        loop {
            let pause = match self.start_tasks().await {
                Ok(()) => {
                    if std::mem::take(&mut is_failing) {
                        tracing::info!("the queue works again");
                    }
                    self.pulse.beat(match self.is_lock_lost() {
                        true => QueueState::LockLost,
                        false => QueueState::Works,
                    });
                    LOOK
                }
                Err(error) => {
                    // The other processes could not take their locks either.
                    self.gone.clear();
                    self.pulse.beat(QueueState::Fails);
                    if !std::mem::replace(&mut is_failing, true) {
                        let reason = chain(&error);
                        tracing::error!("the queue does not work, no task starts: {reason}");
                    }
                    PAUSE
                }
            };
            tokio::select! {
                () = &mut stop => break,
                () = self.bell.0.notified(), if !is_failing => {}
                Some(ended) = self.running.join_next() => self.forget(ended),
                () = sleep(pause) => {}
            }
        }
        self.wind_up().await;
    }

    async fn wind_up(mut self) {
        let end = sleep(self.limits.patience.stop);
        let mut end = pin!(end);
        while !self.running.is_empty() {
            tokio::select! {
                Some(ended) = self.running.join_next() => self.forget(ended),
                () = &mut end => break,
            }
        }
        let silent = self.timetable.end();
        tokio::select! {
            () = silent => {}
            () = &mut end => {}
        }
        self.end.send_replace(true);
        while let Some(ended) = self.running.join_next().await {
            self.forget(ended);
        }
        if let Err(error) = self.care().await {
            tracing::warn!("cannot close the interrupted tasks: {}", chain(&error));
        }
    }

    /// `supervise` catches everything, so there is always a number.
    fn forget(&mut self, ended: Result<Ended, JoinError>) {
        match ended {
            Ok(Ended { id, open }) => {
                self.kinds.remove(&id);
                self.open.extend(open.map(|open| (id, open)));
            }
            Err(error) => tracing::error!("a task ended without a word: {error}"),
        }
    }

    async fn start_tasks(&mut self) -> Result<(), depaper_database::Error> {
        if self.next_care <= Instant::now() || !self.open.is_empty() {
            self.care().await?;
            self.next_care = Instant::now() + CARE;
        }
        self.timetable.look(&self.database).await?;
        while !self.is_lock_lost() {
            let kinds = self.kinds_with_place();
            if kinds.is_empty() {
                break;
            }
            let waiting = self.work.waiting();
            let next = claim::next(&self.database, self.keeper.process, &kinds, &waiting).await?;
            let Some(task) = next else { break };
            self.start(task);
        }
        Ok(())
    }

    /// The kinds of tasks for which this process has a free place. Some kinds have
    /// [places of their own](Kind::own_places).
    fn kinds_with_place(&self) -> Vec<Kind> {
        let running = || self.kinds.values();
        let usual = running().filter(|kind| kind.own_places().is_none());
        let usual = usual.count();
        let has_place = |kind: &Kind| match kind.own_places() {
            Some(places) => running().filter(|other| *other == kind).count() < places,
            None => usual < self.limits.at_once,
        };
        let kinds = self.work.kinds().iter().copied();
        kinds.filter(has_place).collect()
    }

    /// Another process could close a new task at once.
    fn is_lock_lost(&self) -> bool {
        self.keeper.watch().is_lost(self.limits.patience.own_lock)
    }

    /// Looks at all running tasks. No record stays in the status `started` when
    /// nobody works on it.
    async fn care(&mut self) -> Result<(), depaper_database::Error> {
        let started = claim::started(&self.database).await?;
        let own = self.keeper.process;
        let mut living = HashSet::from([own]);
        for process in started.iter().filter_map(Started::process) {
            if !living.contains(&process) && !self.is_gone(process).await? {
                living.insert(process);
            }
        }
        for started in &started {
            if started.process() == Some(own) {
                self.care_for_own(started).await?;
            } else if started
                .process()
                .is_none_or(|process| !living.contains(&process))
            {
                self.close(started, Cause::ServerEnded).await?;
            }
        }
        self.open.clear();
        Ok(())
    }

    async fn is_gone(&mut self, process: Uuid) -> Result<bool, depaper_database::Error> {
        if !Presence::is_gone(&self.database, process).await? {
            self.gone.remove(&process);
            return Ok(false);
        }
        if !Presence::can_break(&self.database) {
            return Ok(true);
        }
        let since = *self.gone.entry(process).or_insert_with(Instant::now);
        Ok(since.elapsed() >= self.limits.patience.other_lock)
    }

    async fn care_for_own(&mut self, started: &Started) -> Result<(), depaper_database::Error> {
        if self.kinds.contains_key(&started.id) {
            return Ok(());
        }
        match self.open.get(&started.id) {
            Some(Open::Interrupted(cause)) => return self.close(started, *cause).await,
            Some(Open::Waits) => return claim::put_back(&self.database, started).await,
            None => {}
        }
        // The answer to the claim of a task can be lost with the connection.
        // Then the record says that this process works on it, and nobody does.
        let mut connection = self.database.connection().await?;
        let process = started.claimed_by.as_deref();
        if let Some(task) = claim::read(&mut connection, started.id, process).await? {
            drop(connection);
            self.start(task);
        }
        Ok(())
    }

    async fn close(&self, started: &Started, cause: Cause) -> Result<(), depaper_database::Error> {
        let closed = claim::close(&self.database, started, cause, &*self.work).await?;
        let Some((task, rest)) = closed else {
            return Ok(());
        };
        self.work.clean_up();
        let _span = span_of(&task).entered();
        if rest == Rest::SameTask {
            tracing::info!(task = task.task_id, "a task waits in the queue again");
        } else {
            tell_failure!(
                task.kind,
                task = task.task_id,
                kind = task.kind.name(),
                attempt = task.attempt,
                starts_again = rest == Rest::NewTask,
                "a task was interrupted: {}",
                escaped(cause.message(&task))
            );
        }
        Ok(())
    }

    fn start(&mut self, task: Task) {
        self.kinds.insert(task.id, task.kind);
        let span = span_of(&task);
        let (stop, stopped) = watch::channel(false);
        let running = Running {
            task,
            process: self.keeper.process,
            stop: stopped,
        };
        let supervisor = Supervisor {
            database: self.database.clone(),
            work: self.work.clone(),
            running,
            stop,
            limits: self.limits,
            held: self.keeper.watch(),
            end: self.end.subscribe(),
        };
        self.running.spawn(supervisor.run().instrument(span));
    }
}

/// Runs one task, and writes its end into the record.
struct Supervisor<W> {
    database: Database,
    work: Arc<W>,
    running: Running,
    stop: watch::Sender<bool>,
    limits: Limits,
    held: Held,
    /// Whether the server ends.
    end: watch::Receiver<bool>,
}

impl<W: Work> Supervisor<W> {
    async fn run(self) -> Ended {
        let start = Instant::now();
        let mut server_end = self.end.clone();
        let task = &self.running;
        let id = task.id;
        tracing::info!(
            task = task.task_id,
            kind = task.kind.name(),
            attempt = task.attempt,
            "a task starts"
        );
        // A panic ends only this inner task.
        let mut run = tokio::spawn({
            let (work, running) = (self.work.clone(), self.running.clone());
            async move { work.run(running).await }.in_current_span()
        });
        let time_limit = Cause::TimeLimit(self.limits.time);
        let has_limit = !task.kind.has_no_time_limit();
        let cause = tokio::select! {
            end = &mut run => Err(end),
            () = sleep_until(start + self.limits.time), if has_limit => Ok(time_limit),
            () = self.held.clone().lost(self.limits.patience.own_lock) => Ok(Cause::DatabaseLost),
            () = async { _ = server_end.wait_for(|end| *end).await } => Ok(Cause::ServerEnded),
        };
        let end = match cause {
            Err(end) => end,
            Ok(cause) => {
                self.stop.send_replace(true);
                if cause == time_limit {
                    // The record comes first, so that the work cannot succeed
                    // anymore.
                    let mut end = Err(Failure::new(
                        cause.error_type(),
                        cause.message(&self.running),
                    ));
                    let (is_written, own_end) =
                        tokio::join!(self.write(&mut end, Some(cause)), run);
                    self.work.clean_up();
                    // The work can have written its end just before.
                    let end = match own_end {
                        Ok(Ok(outcome)) if !is_written => Ok(outcome),
                        Ok(Err(Unfinished::Failed(failure))) if !is_written => Err(failure),
                        _ => end,
                    };
                    log_end(&self.running, start, &end);
                    return Ended { id, open: None };
                }
                // The place of the task is free when the work has really ended.
                let end = run.await;
                if !matches!(end, Ok(Ok(_) | Err(Unfinished::Waits))) {
                    let open = Some(Open::Interrupted(cause));
                    return Ended { id, open };
                }
                end
            }
        };
        let end = match end {
            Ok(Ok(outcome)) => Ok(Ok(outcome)),
            Ok(Err(Unfinished::Failed(failure))) => Ok(Err(failure)),
            Ok(Err(Unfinished::Waits)) => {
                tracing::info!(task = task.task_id, "a task waits in the queue again");
                let open = Some(Open::Waits);
                return Ended { id, open };
            }
            Err(defect) => Err(defect),
        };
        self.finish(start, end).await;
        Ended { id, open: None }
    }

    async fn finish(&self, start: Instant, end: Result<Result<Outcome, Failure>, JoinError>) {
        let cause = end.is_err().then_some(Cause::Defect);
        let mut end = match end {
            Ok(end) => end,
            Err(error) => {
                tracing::error!(
                    task = self.running.task_id,
                    "a task ended with a defect: {}",
                    escaped(error)
                );
                Err(Failure::new(
                    Cause::Defect.error_type(),
                    Cause::Defect.message(&self.running),
                ))
            }
        };
        let is_written = self.write(&mut end, cause).await;
        if is_written && end.is_err() {
            self.work.clean_up();
        }
        log_end(&self.running, start, &end);
    }

    /// Changes nothing when the record has its end already, and then the result is
    /// `false`. Without a database it waits, because a record must not stay in the
    /// status `started`.
    async fn write(&self, end: &mut Result<Outcome, Failure>, cause: Option<Cause>) -> bool {
        let mut is_failing = false;
        loop {
            let written = async {
                let mut transaction = self.database.begin().await?;
                let is_written = match end {
                    Ok(outcome) => {
                        self.running
                            .end(&mut transaction, Status::Success, outcome)
                            .await?
                    }
                    Err(failure) => {
                        // The end clears the input. An import can commit a document
                        // between the stop signal and this transaction.
                        let private_input = if self.running.kind == Kind::ConsumeFile {
                            crate::hold_private_input(&mut transaction, self.running.id).await?
                        } else {
                            private_input(&mut transaction, self.running.id).await?
                        };
                        let task = Task {
                            private_input,
                            ..self.running.task.clone()
                        };
                        if let Some(cause) = cause {
                            *failure = self.work.explain(&task, cause);
                        }
                        let written = self
                            .running
                            .end(&mut transaction, Status::Failure, &failure.0)
                            .await?;
                        if written {
                            self.work
                                .failed(&mut transaction, &task, failure.message(), false)
                                .await?;
                        }
                        written
                    }
                };
                transaction.commit().await?;
                Ok::<_, depaper_database::Error>(is_written)
            };
            let error = match written.await {
                Ok(is_written) => return is_written,
                Err(error) => error,
            };
            if matches!(error, depaper_database::Error::StatementTooLarge { .. })
                && let Err(failure) = end
                && failure.omit_failure_list()
            {
                tracing::warn!(
                    task = self.running.task_id,
                    "the list of failed documents is too long for the database"
                );
                continue;
            }
            if !std::mem::replace(&mut is_failing, true) {
                tracing::error!(
                    task = self.running.task_id,
                    "cannot write the end of a task, the next attempt follows: {}",
                    chain(&error)
                );
            }
            sleep(PAUSE).await;
        }
    }
}

fn log_end(task: &Task, start: Instant, end: &Result<Outcome, Failure>) {
    let seconds = start.elapsed().as_secs_f32();
    match end {
        Ok(_) => tracing::info!(task = task.task_id, seconds, "a task succeeded"),
        Err(failure) => {
            // The task owner still sees the full reason in the task record.
            let reason = if task.hides_details() {
                "See the private task record"
            } else {
                failure.message()
            };
            tell_failure!(
                task.kind,
                task = task.task_id,
                seconds,
                "a task failed: {}",
                escaped(reason)
            );
        }
    }
}
