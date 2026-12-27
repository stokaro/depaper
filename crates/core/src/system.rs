//! How the server is, for the status page and for programs that watch it.
//!
//! One look serves everybody for some seconds, so that many readers do not make a sick server
//! sicker. **So nothing here may depend on who asks:** no number of "my" tasks, and nothing
//! that only some of the readers may see. Everybody with the right to watch the system reads
//! the same words. They never name an account, a document or a file, and never quote the
//! record of a task. A task that has failed appears with its long number, and whoever may
//! see tasks finds the reason there.

use std::future::pending;
use std::panic::resume_unwind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

use depaper_database::Connection;
use depaper_database::sea_query::{
    Alias, Asterisk, Condition, Expr, ExprTrait, Func, Order, Query,
};
use depaper_storage::{Space, space};
use depaper_tasks::{Pulse, QueueState};
use depaper_texts::Text;
use serde_json::Value;
use tokio::sync::{Mutex, oneshot};
use tokio::time::{Instant, timeout, timeout_at};

use crate::import::RESERVE;
use crate::mails::count_mailboxes;
use crate::{
    Error, Imports, SearchState, SearchStatus, TaskKind, TaskStatus, Trigger, now, reasons,
};

/// Each part has so much time, and all of them have it at once. One that hangs says so, and
/// the others are there.
const LONGEST: Duration = Duration::from_secs(3);

/// How long a look counts.
const FRESH: Duration = Duration::from_secs(5);

/// With less free space than this, an administrator should do something. The import refuses
/// new files at [`RESERVE`] already.
const LITTLE: u64 = 4 * RESERVE;

/// The time of the numbers of tasks.
pub const DAYS_OF_TASKS: i64 = 30;

const DAY: i64 = 86_400_000_000;

/// An import that waits so long although no other one runs will not start by itself.
const LONG_WAIT: i64 = 3_600_000_000;

const TASKS: &str = "depaper_tasks";

/// How one part of the server is. Each state but the good one has its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Health {
    Good,
    /// Somebody should look at it, and the rest goes on.
    Warning(Text),
    /// It does not work.
    Broken(Text),
    /// Nobody uses it on this server.
    Off(Text),
}

/// A kind of task that runs again and again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastRun {
    pub health: Health,
    /// The end of the last one with success, in microseconds since 1970.
    pub succeeded_at: Option<i64>,
    /// The end of the last one with any result.
    pub ended_at: Option<i64>,
}

/// The files that wait for their import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitingImports {
    pub health: Health,
    pub number: u64,
    /// When the oldest one came.
    pub since: Option<i64>,
}

/// The tasks of the last [`DAYS_OF_TASKS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TaskNumbers {
    pub total: u64,
    pub pending: u64,
    pub succeeded: u64,
    pub failed: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderName {
    Data,
    Media,
    Scratch,
    /// Depaper takes files from it and deletes them after their import, so its space does not
    /// matter.
    Consumption,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderHealth {
    pub name: FolderName,
    pub health: Health,
    /// Nothing if the folder does not answer.
    pub space: Option<Space>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemStatus {
    pub database: Health,
    pub queue: Health,
    /// Nothing if the server has no search index.
    pub search: Option<SearchState>,
    pub training: LastRun,
    pub file_check: LastRun,
    /// The regular fetch of mails. Somebody who tries a broken account by hand does not
    /// change it.
    pub mails: LastRun,
    pub imports: WaitingImports,
    pub folders: Vec<FolderHealth>,
    /// Missing programs, or no answer before the deadline.
    pub missing_programs: Option<Vec<&'static str>>,
    /// The last ones that the database had in time.
    pub tasks: TaskNumbers,
}

/// Looks at the parts of this server. Clones share one look.
#[derive(Clone)]
pub struct SystemWatch(Arc<Inner>);

struct Inner {
    imports: Imports,
    /// Nothing if this process has no queue.
    pulse: Option<Pulse>,
    /// The kinds of tasks that this server can do.
    jobs: Vec<TaskKind>,
    fetches_mails: bool,
    folders: Vec<Folder>,
    asking_index: Arc<AtomicBool>,
    asking_programs: Arc<AtomicBool>,
    numbers: std::sync::Mutex<TaskNumbers>,
    last: Arc<Mutex<Option<Look>>>,
}

/// A status, and when somebody has looked.
type Look = (Instant, Arc<SystemStatus>);

/// What the database has said in time. The places are shared with the questions, because
/// they can go on for a moment after the end of the time.
struct Answers {
    database: Health,
    records: Arc<OnceLock<Records>>,
    numbers: Arc<OnceLock<TaskNumbers>>,
}

impl SystemWatch {
    pub fn new(
        imports: Imports,
        pulse: Option<Pulse>,
        jobs: Vec<TaskKind>,
        fetches_mails: bool,
        folders: impl IntoIterator<Item = (FolderName, PathBuf)>,
    ) -> Self {
        let folders = folders.into_iter().map(|(name, path)| Folder {
            name,
            path,
            is_asked: Arc::default(),
        });
        Self(Arc::new(Inner {
            imports,
            pulse,
            jobs,
            fetches_mails,
            folders: folders.collect(),
            asking_index: Arc::default(),
            asking_programs: Arc::default(),
            numbers: std::sync::Mutex::default(),
            last: Arc::default(),
        }))
    }

    /// The last look, or a new one if that is too old. Whoever asks meanwhile waits for the
    /// same one.
    pub async fn status(&self) -> Arc<SystemStatus> {
        let mut last = Arc::clone(&self.0.last).lock_owned().await;
        if let Some((time, status)) = &*last
            && time.elapsed() < FRESH
        {
            return Arc::clone(status);
        }
        // The look belongs to nobody. If it ended with the reader who has asked first, its
        // questions to the folders would still be open, and the next look would call the
        // folders silent.
        let inner = Arc::clone(&self.0);
        let look = tokio::spawn(async move {
            let status = Arc::new(inner.look().await);
            *last = Some((Instant::now(), Arc::clone(&status)));
            status
        });
        match look.await {
            Ok(status) => status,
            Err(error) if error.is_panic() => resume_unwind(error.into_panic()),
            // The server ends, and this reader with it.
            Err(_) => pending().await,
        }
    }
}

impl Inner {
    async fn look(&self) -> SystemStatus {
        let end = Instant::now() + LONGEST;
        let imports = self.imports.clone();
        let programs = ask(&self.asking_programs, "program-status", move || {
            imports
                .processing()
                .missing_programs()
                .iter()
                .map(|program| program.name)
                .collect()
        });
        let (answers, folders, search, missing_programs) = tokio::join!(
            self.answers(),
            self.folders(end),
            self.search(end),
            until(end, programs),
        );
        let unknown = || Health::Warning(Text::StatusNotKnown);
        let run = |run: Option<&Runs>, judge: fn(Option<&Ended>) -> Health| LastRun {
            health: run.map_or_else(unknown, |run| judge(run.last.as_ref())),
            succeeded_at: run.and_then(|run| run.succeeded_at),
            ended_at: run.and_then(|run| run.last.as_ref()?.time),
        };
        let records = answers.records.get();
        let training = records.map(|records| &records.training);
        let file_check = records.map(|records| &records.file_check);
        let off = |reason| LastRun {
            health: Health::Off(reason),
            succeeded_at: None,
            ended_at: None,
        };
        let mails = if !self.fetches_mails || records.is_some_and(|records| records.mailboxes == 0)
        {
            off(Text::StatusNoSchedule)
        } else {
            run(records.map(|records| &records.mails), of_mails)
        };
        // Nobody can end a warning about work that this server cannot do.
        let run_of = |kind, last, judge| match self.jobs.contains(&kind) {
            true => run(last, judge),
            false => off(Text::StatusJobOff),
        };
        let consumption = folders
            .iter()
            .find(|folder| folder.name == FolderName::Consumption);
        let is_away = consumption.is_some_and(|folder| folder.space.is_none());
        SystemStatus {
            queue: self.queue(),
            search,
            training: run_of(TaskKind::TrainClassifier, training, of_training),
            file_check: run_of(TaskKind::SanityCheck, file_check, of_file_check),
            mails,
            imports: match records {
                None => WaitingImports {
                    health: if is_away {
                        Health::Broken(Text::StatusConsumptionAway)
                    } else {
                        unknown()
                    },
                    number: 0,
                    since: None,
                },
                Some(records) => records.imports(is_away, now()),
            },
            tasks: self.numbers(answers.numbers.get()),
            missing_programs,
            database: answers.database,
            folders,
        }
    }

    async fn search(&self, end: Instant) -> Option<SearchState> {
        let index = self.imports.archive().search_index()?.clone();
        let answer = ask(&self.asking_index, "index-status", move || index.state());
        Some(until(end, answer).await.unwrap_or(SearchState {
            status: SearchStatus::Failed,
            message: Some(Text::StatusIndexSilent),
            last_change: None,
        }))
    }

    /// All of them are asked at once.
    async fn folders(&self, end: Instant) -> Vec<FolderHealth> {
        let asked: Vec<_> = self.folders.iter().map(|one| (one, one.ask())).collect();
        let mut folders = Vec::new();
        for (folder, answer) in asked {
            folders.push(folder.look(answer, end).await);
        }
        folders
    }

    fn queue(&self) -> Health {
        let Some(pulse) = &self.pulse else {
            return Health::Broken(Text::StatusNoQueue);
        };
        match pulse.state() {
            QueueState::Works => Health::Good,
            QueueState::Fails => Health::Broken(Text::StatusQueueFails),
            QueueState::LockLost => Health::Broken(Text::StatusQueueLockLost),
            QueueState::Silent => Health::Broken(Text::StatusQueueSilent),
        }
    }

    /// Everything that the database knows, with one connection. The questions have an order,
    /// and all of them together have the time. A slow one takes the answers after it away,
    /// and not those before it.
    async fn answers(&self) -> Answers {
        let is_there = Arc::new(OnceLock::new());
        let records = Arc::new(OnceLock::new());
        let numbers = Arc::new(OnceLock::new());
        let places = (
            Arc::clone(&is_there),
            Arc::clone(&records),
            Arc::clone(&numbers),
        );
        let work = |mut connection: Connection| async move {
            let (is_there, records, numbers) = places;
            let one = Query::select().expr(Expr::val(1_i64)).take();
            let _: (i64,) = connection.fetch_one(&one).await?;
            let _ = is_there.set(());
            let _ = records.set(Records::read(&mut connection).await?);
            // It reads one row for each task of a month.
            let _ = numbers.set(TaskNumbers::read(&mut connection).await?);
            Ok(())
        };
        let reading = self.imports.archive().read_within(LONGEST, false, work);
        let database = match timeout(LONGEST, reading).await {
            Ok(Ok(())) => Health::Good,
            // It works, and only some of the answers are missing.
            Ok(Err(Error::TooSlow(_))) | Err(_) if is_there.get().is_some() => Health::Good,
            Ok(Err(Error::TooSlow(_))) | Err(_) => Health::Broken(Text::StatusDatabaseSilent),
            Ok(Err(error)) => {
                tracing::warn!(
                    "the status of the system cannot ask the database: {}",
                    reasons(&error)
                );
                Health::Broken(Text::StatusDatabaseFails)
            }
        };
        Answers {
            database,
            records,
            numbers,
        }
    }

    /// Other programs expect numbers here. So the last ones stay until there are new ones.
    fn numbers(&self, new: Option<&TaskNumbers>) -> TaskNumbers {
        let mut last = self.numbers.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(new) = new {
            *last = *new;
        }
        *last
    }
}

/// Each check can have one thread waiting on the file system, even across
/// timeouts. Detached threads cannot hold up the shutdown of the runtime.
fn ask<T: Send + 'static>(
    busy: &Arc<AtomicBool>,
    name: &'static str,
    read: impl FnOnce() -> T + Send + 'static,
) -> Option<oneshot::Receiver<T>> {
    if busy.swap(true, Ordering::AcqRel) {
        return None;
    }
    // Clear the flag even if the system cannot start another thread.
    struct Running(Arc<AtomicBool>);
    impl Drop for Running {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }
    let guard = Running(Arc::clone(busy));
    let (answer, receiver) = oneshot::channel();
    thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let value = read();
            drop(guard);
            let _ = answer.send(value);
        })
        .ok()?;
    Some(receiver)
}

async fn until<T>(end: Instant, answer: Option<oneshot::Receiver<T>>) -> Option<T> {
    timeout_at(end, answer?).await.ok()?.ok()
}

struct Folder {
    name: FolderName,
    path: PathBuf,
    /// A call into a network share that is away hangs, and nobody can stop it. Until it is
    /// back, there is no second one.
    is_asked: Arc<AtomicBool>,
}

/// Nothing if an older question still has no answer.
type FolderAnswer = Option<oneshot::Receiver<Result<Space, depaper_storage::Error>>>;

impl Folder {
    fn ask(&self) -> FolderAnswer {
        let path = self.path.clone();
        ask(&self.is_asked, "folder-status", move || space(&path))
    }

    async fn look(&self, answer: FolderAnswer, end: Instant) -> FolderHealth {
        let (health, space) = match until(end, answer).await {
            Some(Ok(space)) => (self.judge(space), Some(space)),
            Some(Err(error)) => {
                tracing::debug!("the status of the system: {}", reasons(&error));
                (Health::Broken(Text::StatusFolderGone), None)
            }
            None => (Health::Broken(Text::StatusFolderSilent), None),
        };
        FolderHealth {
            name: self.name,
            health,
            space,
        }
    }

    fn judge(&self, space: Space) -> Health {
        if self.name == FolderName::Consumption {
            return match space.is_writable {
                true => Health::Good,
                false => Health::Warning(Text::StatusFolderKeepsFiles),
            };
        }
        let megabytes = space.free >> 20;
        match space {
            Space {
                is_writable: false, ..
            } => Health::Broken(Text::StatusFolderReadOnly),
            Space { free, .. } if free < RESERVE => Health::Broken(match self.name {
                // The import looks only at this one before it takes a file.
                FolderName::Data => Text::StatusFolderFull { megabytes },
                _ => Text::StatusFolderLittle { megabytes },
            }),
            Space { free, .. } if free < LITTLE => {
                Health::Warning(Text::StatusFolderLittle { megabytes })
            }
            _ => Health::Good,
        }
    }
}

fn of_training(last: Option<&Ended>) -> Health {
    match last {
        None => Health::Warning(Text::StatusNoTraining),
        Some(last) if last.has_failed => Health::Broken(Text::StatusTrainingFailed {
            task: last.task.clone(),
        }),
        Some(_) => Health::Good,
    }
}

/// Only a run of the schedule fails because of damaged files. So the numbers decide, and
/// they are in the record of each run that came to its end.
fn of_file_check(last: Option<&Ended>) -> Health {
    let Some(last) = last else {
        return Health::Warning(Text::StatusNoFileCheck);
    };
    let task = last.task.clone();
    let documents = last.number("documents_with_errors");
    let problems = last.number("documents_with_warnings") + last.number("global_warnings");
    match (documents, problems) {
        (1.., _) => Health::Broken(Text::StatusFileCheckErrors { documents, task }),
        _ if last.has_failed => Health::Broken(Text::StatusFileCheckFailed { task }),
        (_, 1..) => Health::Warning(Text::StatusFileCheckWarnings { problems, task }),
        _ => Health::Good,
    }
}

/// One wrong password of one user must not make the whole system look broken.
fn of_mails(last: Option<&Ended>) -> Health {
    let Some(last) = last else {
        return Health::Warning(Text::StatusNoMailFetch);
    };
    let task = last.task.clone();
    let (accounts, failed) = (last.number("account_count"), last.number("failed_accounts"));
    match failed {
        _ if last.has_failed => Health::Broken(Text::StatusMailFetchFailed { task }),
        0 => Health::Good,
        _ if failed >= accounts => Health::Broken(Text::StatusNoMailbox { accounts, task }),
        _ => Health::Warning(Text::StatusMailboxesFail {
            failed,
            accounts,
            task,
        }),
    }
}

/// The last tasks of one kind.
#[derive(Debug, Default)]
struct Runs {
    succeeded_at: Option<i64>,
    last: Option<Ended>,
}

/// A task that has come to its end.
#[derive(Debug)]
struct Ended {
    /// The long number, because the page of the tasks shows it and finds it.
    task: String,
    has_failed: bool,
    time: Option<i64>,
    /// The record of its result. Only numbers may leave it, because a text can name a file or
    /// an account.
    result: Value,
}

impl Ended {
    fn number(&self, field: &str) -> u64 {
        self.result[field].as_u64().unwrap_or_default()
    }
}

impl Runs {
    async fn read(connection: &mut Connection, kind: TaskKind) -> Result<Self, Error> {
        Self::read_if(connection, kind, Condition::all()).await
    }

    /// The fetches of the schedule. One that has found another at work did nothing, and says
    /// nothing about the accounts.
    async fn read_mails(connection: &mut Connection) -> Result<Self, Error> {
        let column = |name| Expr::col(Alias::new(name));
        let has_worked = Condition::any()
            .add(column("status").eq(TaskStatus::Failure.name()))
            .add(column("result").like("%\"account_count\"%"));
        let counts = Condition::all()
            .add(column("trigger_source").eq(Trigger::Scheduled.name()))
            .add(has_worked);
        Self::read_if(connection, TaskKind::MailFetch, counts).await
    }

    async fn read_if(
        connection: &mut Connection,
        kind: TaskKind,
        counts: Condition,
    ) -> Result<Self, Error> {
        type Row = (String, String, Option<i64>, Option<String>);
        let column = |name| Expr::col(Alias::new(name));
        let last = |states: &[TaskStatus]| {
            Query::select()
                .columns(["task_id", "status", "finished_at", "result"].map(Alias::new))
                .from(Alias::new(TASKS))
                .and_where(column("kind").eq(kind.name()))
                .and_where(column("status").is_in(states.iter().map(|state| state.name())))
                .cond_where(counts.clone())
                .and_where(column("finished_at").is_not_null())
                .order_by(Alias::new("finished_at"), Order::Desc)
                .order_by(Alias::new("id"), Order::Desc)
                .limit(1)
                .take()
        };
        let any = last(&[TaskStatus::Success, TaskStatus::Failure]);
        let any: Option<Row> = connection.fetch_optional(&any).await?;
        let good = last(&[TaskStatus::Success]);
        let good: Option<Row> = connection.fetch_optional(&good).await?;
        let last = any.map(|(task, status, time, result)| Ended {
            task,
            has_failed: status == TaskStatus::Failure.name(),
            time,
            result: serde_json::from_str(&result.unwrap_or_default()).unwrap_or_default(),
        });
        Ok(Self {
            succeeded_at: good.and_then(|(_, _, time, _)| time),
            last,
        })
    }
}

impl TaskNumbers {
    async fn read(connection: &mut Connection) -> Result<Self, Error> {
        let column = |name| Expr::col(Alias::new(name));
        let since = now() - DAYS_OF_TASKS * DAY;
        // The index has all that `COUNT(*)` needs, and not the IDs.
        let numbers = Query::select()
            .column(Alias::new("status"))
            .expr(Func::count(Expr::col(Asterisk)))
            .from(Alias::new(TASKS))
            .and_where(column("created_at").gte(since))
            .add_group_by([column("status")])
            .take();
        let numbers: Vec<(String, i64)> = connection.fetch_all(&numbers).await?;
        let of = |status: TaskStatus| {
            let one = numbers.iter().find(|(name, _)| name == status.name());
            one.map_or(0, |(_, number)| number.unsigned_abs())
        };
        Ok(Self {
            total: numbers
                .iter()
                .map(|(_, number)| number.unsigned_abs())
                .sum(),
            pending: of(TaskStatus::Pending),
            succeeded: of(TaskStatus::Success),
            failed: of(TaskStatus::Failure),
        })
    }
}

struct Records {
    waiting: u64,
    oldest: Option<i64>,
    is_importing: bool,
    training: Runs,
    file_check: Runs,
    mails: Runs,
    /// The accounts with a rule that is switched on.
    mailboxes: u64,
}

impl Records {
    /// Each question has an index for its rows, because an archive can have many tasks.
    async fn read(connection: &mut Connection) -> Result<Self, Error> {
        let column = |name| Expr::col(Alias::new(name));
        let open = [TaskStatus::Pending, TaskStatus::Started].map(TaskStatus::name);
        let imports = Query::select()
            .column(Alias::new("status"))
            .expr(column("id").count())
            .expr(column("created_at").min())
            .from(Alias::new(TASKS))
            .and_where(column("status").is_in(open))
            .and_where(column("kind").eq(TaskKind::ConsumeFile.name()))
            .add_group_by([column("status")])
            .take();
        let imports: Vec<(String, i64, Option<i64>)> = connection.fetch_all(&imports).await?;
        let waiting = imports
            .iter()
            .find(|(status, ..)| status == TaskStatus::Pending.name());
        Ok(Self {
            waiting: waiting.map_or(0, |(_, number, _)| number.unsigned_abs()),
            oldest: waiting.and_then(|(_, _, oldest)| *oldest),
            is_importing: imports
                .iter()
                .any(|(status, ..)| status == TaskStatus::Started.name()),
            training: Runs::read(connection, TaskKind::TrainClassifier).await?,
            file_check: Runs::read(connection, TaskKind::SanityCheck).await?,
            mails: Runs::read_mails(connection).await?,
            mailboxes: count_mailboxes(connection).await?,
        })
    }

    /// Many waiting files are no problem as long as one of them is being imported.
    fn imports(&self, is_folder_away: bool, now: i64) -> WaitingImports {
        let is_late = self.oldest.is_some_and(|oldest| now - oldest > LONG_WAIT);
        let health = match (is_folder_away, is_late && !self.is_importing) {
            (true, _) => Health::Broken(Text::StatusConsumptionAway),
            (false, true) => Health::Warning(Text::StatusImportsWait),
            (false, false) => Health::Good,
        };
        WaitingImports {
            health,
            number: self.waiting,
            since: self.oldest,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn folder(name: FolderName, path: &str) -> Folder {
        Folder {
            name,
            path: path.into(),
            is_asked: Arc::default(),
        }
    }

    fn space(free: u64) -> Space {
        Space {
            total: 8 << 30,
            free,
            is_writable: true,
        }
    }

    #[test]
    fn little_space_is_a_warning_and_the_border_of_the_import_an_error() {
        let media = folder(FolderName::Media, "/media");
        assert_eq!(media.judge(space(LITTLE)), Health::Good);
        let little = Text::StatusFolderLittle { megabytes: 2047 };
        assert_eq!(media.judge(space(LITTLE - 1)), Health::Warning(little));
        let megabytes = 511;
        let full = Text::StatusFolderFull { megabytes };
        let data = folder(FolderName::Data, "/data");
        assert_eq!(data.judge(space(RESERVE - 1)), Health::Broken(full));
        let little = Text::StatusFolderLittle { megabytes };
        assert_eq!(media.judge(space(RESERVE - 1)), Health::Broken(little));
        let closed = Space {
            is_writable: false,
            ..space(LITTLE)
        };
        let read_only = Health::Broken(Text::StatusFolderReadOnly);
        assert_eq!(media.judge(closed), read_only);
        // The file is in the archive then, and nobody can take it out of the folder.
        let consumption = folder(FolderName::Consumption, "/consume");
        let keeps = Health::Warning(Text::StatusFolderKeepsFiles);
        assert_eq!(consumption.judge(closed), keeps);
        assert_eq!(consumption.judge(space(0)), Health::Good);
    }

    #[tokio::test]
    async fn a_check_that_times_out_cannot_start_another_thread() {
        let busy = Arc::default();
        let (release, wait) = std::sync::mpsc::channel();
        let answer = ask(&busy, "waiting-check", move || wait.recv().unwrap());
        assert!(until(Instant::now(), answer).await.is_none());
        assert!(ask(&busy, "second-check", || 2).is_none());
        release.send(1).unwrap();
        let ready = async {
            while busy.load(Ordering::Acquire) {
                tokio::task::yield_now().await;
            }
        };
        timeout(LONGEST, ready).await.unwrap();
        let answer = ask(&busy, "next-check", || 3);
        assert_eq!(until(Instant::now() + LONGEST, answer).await, Some(3));
    }

    #[tokio::test]
    async fn a_folder_that_hangs_is_asked_only_once() {
        let end = || Instant::now() + LONGEST;
        let here = folder(FolderName::Data, "/");
        let answer = here.look(here.ask(), end()).await;
        assert!(answer.space.is_some(), "{answer:?}");
        // As if the thread of the last question still waited for a share.
        here.is_asked.store(true, Ordering::Release);
        assert!(here.ask().is_none());
        let answer = here.look(None, end()).await;
        assert_eq!(answer.health, Health::Broken(Text::StatusFolderSilent));
        let gone = folder(FolderName::Data, "/no/such/folder");
        let answer = gone.look(gone.ask(), end()).await;
        assert_eq!(answer.health, Health::Broken(Text::StatusFolderGone));
    }

    #[test]
    fn the_numbers_of_the_file_check_decide() {
        let ended = |has_failed, result| Ended {
            task: "17".into(),
            has_failed,
            time: None,
            result,
        };
        let task = || "17".to_owned();
        let errors = Text::StatusFileCheckErrors {
            documents: 3,
            task: task(),
        };
        let warnings = Text::StatusFileCheckWarnings {
            problems: 5,
            task: task(),
        };
        let failed = Text::StatusFileCheckFailed { task: task() };
        let clean = json!({ "documents_checked": 9, "documents_with_errors": 0 });
        let of_errors = json!({ "documents_with_errors": 3, "documents_with_warnings": 1 });
        let of_warnings = json!({ "documents_with_warnings": 4, "global_warnings": 1 });
        for (last, expected) in [
            (ended(false, clean), Health::Good),
            (
                ended(true, of_errors.clone()),
                Health::Broken(errors.clone()),
            ),
            // Somebody has started it by hand.
            (ended(false, of_errors), Health::Broken(errors)),
            (ended(false, of_warnings), Health::Warning(warnings)),
            (
                ended(true, json!({ "error_message": "3" })),
                Health::Broken(failed),
            ),
        ] {
            assert_eq!(of_file_check(Some(&last)), expected, "{last:?}");
        }
        let never = Health::Warning(Text::StatusNoFileCheck);
        assert_eq!(of_file_check(None), never);
    }

    #[test]
    fn one_broken_mailbox_is_a_warning_and_all_of_them_an_error() {
        let ended = |has_failed, accounts, failed| Ended {
            task: "9".into(),
            has_failed,
            time: None,
            result: json!({ "account_count": accounts, "failed_accounts": failed }),
        };
        let task = || "9".to_owned();
        let some = Text::StatusMailboxesFail {
            failed: 1,
            accounts: 3,
            task: task(),
        };
        let none = Text::StatusNoMailbox {
            accounts: 3,
            task: task(),
        };
        for (last, expected) in [
            (ended(false, 3, 0), Health::Good),
            (ended(false, 3, 1), Health::Warning(some)),
            (ended(false, 3, 3), Health::Broken(none)),
            (
                ended(true, 0, 0),
                Health::Broken(Text::StatusMailFetchFailed { task: task() }),
            ),
        ] {
            assert_eq!(of_mails(Some(&last)), expected, "{last:?}");
        }
    }

    #[test]
    fn waiting_files_are_a_problem_only_if_nothing_moves() {
        let hour = LONG_WAIT;
        let records = |oldest: Option<i64>, is_importing| Records {
            waiting: u64::from(oldest.is_some()) * 10_000,
            oldest,
            is_importing,
            training: Runs::default(),
            file_check: Runs::default(),
            mails: Runs::default(),
            mailboxes: 0,
        };
        let late = Health::Warning(Text::StatusImportsWait);
        for (oldest, is_importing, expected) in [
            (None, false, Health::Good),
            (Some(hour), false, Health::Good),
            // Ten thousand new files need a day, and the last one waits so long.
            (Some(0), true, Health::Good),
            (Some(0), false, late),
        ] {
            let found = records(oldest, is_importing).imports(false, hour + 1);
            assert_eq!(found.health, expected, "{oldest:?} {is_importing}");
        }
        let away = records(None, false).imports(true, hour);
        assert_eq!(away.health, Health::Broken(Text::StatusConsumptionAway));
    }
}
