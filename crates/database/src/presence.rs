use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::time::Duration;

use sqlx::{AssertSqlSafe, Connection as _, Executor, MySqlConnection, PgConnection};
use tokio::task::spawn_blocking;
use tokio::time::{sleep, timeout};
use uuid::Uuid;

use crate::connection::{Link, Pool};
use crate::file_identity::FileIdentity;
use crate::{Database, Error};

/// How long the database server may take for an answer.
const ANSWER: Duration = Duration::from_secs(10);

/// A server ends the session of a process that says nothing for this time, and
/// its lock with it. A process that ends closes its connection at once. This is
/// for a computer that loses its power or its network.
const SILENCE: Duration = Duration::from_mins(1);

/// How often [`Presence::alone`] keeps its lock, how often it tries to get it, and the
/// pause between two of these.
const KEEP: Duration = Duration::from_secs(2);
const TRIES: usize = 5;
const PAUSE: Duration = Duration::from_millis(100);

/// What follows the name of the database file in the name of a lock file.
const EXTENSION: &str = "process-";

/// Shows the other processes on the same database that this one is running, so
/// that they leave its work alone.
///
/// It is a lock with the random number of the process in its name. The lock
/// ends with the process, however that ends, so nobody has to compare clocks.
///
/// With SQLite it is a lock on a file, which a living process keeps. On a
/// server it belongs to a connection, which can break while the process lives.
/// Then the lock is gone until the next call of [`Presence::keep`], so:
///
/// - The process calls `keep` every few seconds. When it fails for some time,
///   the process stops its work.
/// - Another process waits longer than that before it believes that a lock is
///   gone, see [`Presence::can_break`].
/// - A process checks in the transaction with its result that the work is still
///   its own. The other two rules only save work.
pub struct Presence {
    database: Database,
    id: Uuid,
    holder: Option<Holder>,
}

/// A lock belongs to an open file or to a connection.
enum Holder {
    Sqlite(File),
    Postgres(PgConnection),
    MariaDb(MySqlConnection),
}

/// A work that only one process of an installation does at a moment: its kind, and the
/// ID of the object if each object has a work of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Purpose(pub u8, pub i64);

impl Purpose {
    /// Some databases have the locks of all installations in one place, so the number
    /// of the installation is a part of it.
    async fn id(self, database: &Database) -> Result<Uuid, Error> {
        let installation = crate::installation(database).await?;
        let id = installation.and_then(|found| Uuid::try_parse(&found.uuid).ok());
        let (high, low) = id.unwrap_or_default().as_u64_pair();
        // PostgreSQL gets only the high half. No table has so many rows that an ID
        // reaches the last eight bits.
        let own = u64::from(self.0) << 56 ^ self.1.cast_unsigned();
        Ok(Uuid::from_u64_pair(high ^ own, low))
    }
}

impl Presence {
    /// Chooses the number of this process and takes the lock.
    pub async fn announce(database: &Database) -> Result<Self, Error> {
        let mut presence = Self {
            database: database.clone(),
            id: Uuid::new_v4(),
            holder: None,
        };
        // Another process can look at the new lock file in this moment.
        while presence.holder.is_none() {
            presence.keep().await?;
        }
        if let Pool::Sqlite(_, file) = &database.0 {
            let path = lock_file(&file.path, presence.id);
            if blocking(&path, is_free).await? {
                tracing::warn!(
                    "the file system of {} accepts locks and does not keep them; run only one \
                     Depaper server with this database, or move it to a local disk",
                    path.display()
                );
            }
        }
        Ok(presence)
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    /// Does the work only if no other process of the installation does the same work
    /// now. Otherwise the result is nothing.
    ///
    /// The lock saves work, and is no promise: a process that loses its connection to
    /// the database goes on, and another one can begin. On a server, it needs a
    /// connection of its own.
    pub async fn alone<T>(
        database: &Database,
        purpose: Purpose,
        work: impl Future<Output = T>,
    ) -> Result<Option<T>, Error> {
        let mut presence = Self {
            database: database.clone(),
            id: purpose.id(database).await?,
            holder: None,
        };
        // Another process can look at the lock file in this moment.
        for _ in 0..TRIES {
            presence.keep().await?;
            if presence.holder.is_some() {
                break;
            }
            sleep(PAUSE).await;
        }
        if presence.holder.is_none() {
            return Ok(None);
        }
        let mut work = pin!(work);
        loop {
            tokio::select! {
                result = &mut work => return Ok(Some(result)),
                () = sleep(KEEP) => {}
            }
            tokio::select! {
                result = &mut work => return Ok(Some(result)),
                kept = presence.keep() => if let Err(error) = kept {
                    tracing::debug!("the lock of a work is lost: {error}");
                }
            }
        }
    }

    /// Whether somebody does this work [alone](Self::alone) now.
    pub async fn is_in_work(database: &Database, purpose: Purpose) -> Result<bool, Error> {
        let id = purpose.id(database).await?;
        Ok(!Self::is_gone(database, id).await?)
    }

    /// Says to the server that the process is there, and takes the lock again if
    /// it is lost. After an error, the others may see that the lock is gone.
    pub async fn keep(&mut self) -> Result<(), Error> {
        if let Some(holder) = &mut self.holder {
            let is_held = timeout(ANSWER, holder.is_held(&self.database, self.id)).await;
            if matches!(is_held, Ok(Ok(true))) {
                return Ok(());
            }
            self.holder = None;
        }
        // Without a new lock, a session that the server has not ended yet still
        // holds the old one. The next call takes the lock.
        self.holder = Holder::take(&self.database, self.id).await?;
        Ok(())
    }

    /// Whether a living process can lose its lock for a while.
    pub fn can_break(database: &Database) -> bool {
        !matches!(database.0, Pool::Sqlite(..))
    }

    /// Whether nobody holds the lock of the process with this number.
    pub async fn is_gone(database: &Database, id: Uuid) -> Result<bool, Error> {
        if let Pool::Sqlite(_, file) = &database.0 {
            return blocking(&lock_file(&file.path, id), is_unlocked).await;
        }
        let mut connection = database.connection().await?;
        match &mut connection.0 {
            Link::Sqlite(_) => unreachable!("handled above"),
            Link::Postgres(held) => Ok(!holds_postgres_lock(held.raw(), number(id), "TRUE").await?),
            Link::MariaDb(held) => {
                let sql = format!("SELECT IS_USED_LOCK('{}') IS NULL", mariadb_name(id));
                Ok(sqlx::query_scalar(AssertSqlSafe(sql))
                    .fetch_one(held.raw())
                    .await?)
            }
        }
    }
}

/// A process that is killed leaves its lock file, and the next one removes it.
impl Drop for Presence {
    fn drop(&mut self) {
        let (Some(Holder::Sqlite(file)), Pool::Sqlite(_, database)) =
            (&self.holder, &self.database.0)
        else {
            return;
        };
        let path = lock_file(&database.path, self.id);
        let is_own = |file: &File| {
            let own = FileIdentity::of(&file.metadata()?);
            io::Result::Ok(own == FileIdentity::of(&std::fs::metadata(&path)?))
        };
        // The lock is still there, so nobody else looks at the file as at one
        // of an ended process.
        if is_own(file).unwrap_or(false) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

impl Holder {
    /// The result is nothing when somebody else holds the lock.
    async fn take(database: &Database, id: Uuid) -> Result<Option<Self>, Error> {
        match &database.0 {
            Pool::Sqlite(_, file) => {
                remove_old_lock_files(&file.path).await?;
                let path = lock_file(&file.path, id);
                Ok(blocking(&path, lock).await?.map(Self::Sqlite))
            }
            Pool::Postgres(pool) => {
                let options = pool.connect_options();
                let mut connection = within_limit(PgConnection::connect_with(&options)).await?;
                let sql = format!("SET idle_session_timeout = {}", SILENCE.as_millis());
                connection.execute(AssertSqlSafe(sql)).await?;
                let is_locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
                    .bind(number(id))
                    .fetch_one(&mut connection)
                    .await?;
                Ok(is_locked.then_some(Self::Postgres(connection)))
            }
            Pool::MariaDb(pool) => {
                let options = pool.connect_options();
                let mut connection = within_limit(MySqlConnection::connect_with(&options)).await?;
                let sql = format!("SET SESSION wait_timeout = {}", SILENCE.as_secs());
                connection.execute(AssertSqlSafe(sql)).await?;
                let sql = format!("SELECT GET_LOCK('{}', 0) = 1", mariadb_name(id));
                let is_locked: bool = sqlx::query_scalar(AssertSqlSafe(sql))
                    .fetch_one(&mut connection)
                    .await?;
                Ok(is_locked.then_some(Self::MariaDb(connection)))
            }
        }
    }

    async fn is_held(&mut self, database: &Database, id: Uuid) -> Result<bool, Error> {
        match self {
            // The lock belongs to the file and not to its path.
            Self::Sqlite(file) => {
                let Pool::Sqlite(_, database) = &database.0 else {
                    return Ok(false);
                };
                let own = file.metadata().map(|metadata| FileIdentity::of(&metadata));
                let found = FileIdentity::at(&lock_file(&database.path, id)).await;
                Ok(matches!((own, found), (Ok(own), Ok(found)) if own == found))
            }
            Self::Postgres(connection) => {
                holds_postgres_lock(connection, number(id), "pid = pg_backend_pid()").await
            }
            Self::MariaDb(connection) => {
                let name = mariadb_name(id);
                let sql = format!("SELECT COALESCE(IS_USED_LOCK('{name}') = CONNECTION_ID(), 0)");
                Ok(sqlx::query_scalar(AssertSqlSafe(sql))
                    .fetch_one(connection)
                    .await?)
            }
        }
    }
}

async fn within_limit<T>(
    connect: impl Future<Output = Result<T, sqlx::Error>>,
) -> Result<T, Error> {
    let connected = timeout(ANSWER, connect).await;
    Ok(connected.unwrap_or_else(|_| Err(sqlx::Error::Io(io::ErrorKind::TimedOut.into())))?)
}

/// The number of the PostgreSQL lock. 60 bits of it are random, so it differs
/// from the numbers of other programs.
fn number(id: Uuid) -> i64 {
    id.as_u64_pair().0.cast_signed()
}

async fn holds_postgres_lock(
    connection: &mut PgConnection,
    number: i64,
    condition: &'static str,
) -> Result<bool, Error> {
    let sql = format!(
        "SELECT EXISTS (SELECT 1 FROM pg_locks WHERE locktype = 'advisory' AND granted \
         AND objsubid = 1 AND (classid::bigint << 32) + objid::bigint = $1 \
         AND database = (SELECT oid FROM pg_database WHERE datname = current_database()) \
         AND {condition})"
    );
    Ok(sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(number)
        .fetch_one(connection)
        .await?)
}

/// MariaDB locks belong to the whole server.
fn mariadb_name(id: Uuid) -> String {
    format!("depaper_process_{}", id.simple())
}

fn lock_file(database: &Path, id: Uuid) -> PathBuf {
    database.with_extension(format!("{EXTENSION}{id}"))
}

/// The files of processes that ended.
async fn remove_old_lock_files(database: &Path) -> Result<(), Error> {
    let start = database.with_extension(EXTENSION);
    let remove = |start: &Path| {
        let (Some(folder), Some(start)) = (start.parent(), start.file_name()) else {
            return Ok(());
        };
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name();
            if name
                .as_encoded_bytes()
                .starts_with(start.as_encoded_bytes())
            {
                is_unlocked(&entry.path())?;
            }
        }
        Ok(())
    };
    blocking(&start, remove).await
}

/// The result is nothing when somebody looks at the file, or has just removed
/// it.
fn lock(path: &Path) -> io::Result<Option<File>> {
    let file = File::options().create(true).append(true).open(path)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            std::thread::sleep(Duration::from_millis(10));
            return Ok(None);
        }
        Err(TryLockError::Error(error)) => return Err(error),
    }
    let own = FileIdentity::of(&file.metadata()?);
    match std::fs::metadata(path) {
        Ok(found) if FileIdentity::of(&found) == own => Ok(Some(file)),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether no process holds the lock. Two processes can look at the same time,
/// because both take a shared lock.
fn is_free(path: &Path) -> io::Result<bool> {
    look(path, |_| Ok(()))
}

/// The same, and removes a file that is of no use anymore.
fn is_unlocked(path: &Path) -> io::Result<bool> {
    look(path, |path| std::fs::remove_file(path))
}

fn look(path: &Path, when_free: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<bool> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(error) => return Err(error),
    };
    match file.try_lock_shared() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(false),
        Err(TryLockError::Error(error)) => return Err(error),
    }
    // Nobody else can lock the file before its removal, because it is open.
    let result = when_free(path);
    drop(file);
    match result {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(true),
    }
}

async fn blocking<T: Send + 'static>(
    path: &Path,
    work: impl FnOnce(&Path) -> io::Result<T> + Send + 'static,
) -> Result<T, Error> {
    let path = path.to_owned();
    let done = spawn_blocking(move || {
        let result = work(&path);
        result.map_err(|source| Error::LockFile { path, source })
    });
    done.await
        .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
}
