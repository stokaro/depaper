//! What Depaper knows about the files of the consumption folder.
//!
//! The row of a file comes in the transaction that adds its import, so only one
//! of several watchers takes it, and no moment lies between the two. It says what
//! was tried already, until the file is gone. The name alone decides nothing: a
//! scanner can use `scan.pdf` for each paper.

use std::fs::File;
use std::io::{self, ErrorKind};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Query, Value};
use depaper_database::{Connection, FromRow};
use depaper_processing::{lacks_end, type_of_name};
use depaper_storage::{Identity, SourceFolder, invented_name, is_remote, removal_identity};
use depaper_tasks::Trigger;

use super::area::{Sum, checksum};
use super::place::{FolderFile, Place, from_text, shown_name, to_text};
use super::removals::Superfluous;
use super::values::clean_name;
use super::{Described, ImportValues, blocking, write_task};
use crate::{Actor, Archive, Error};

const TABLE: &str = "depaper_folder_files";

/// What became of a file that a watcher has offered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offered {
    /// Its import waits in the queue. This is the number of the task.
    Taken(String),
    /// Nobody can say it before the import of another file with this name has
    /// ended. Or it is imported, and it is going to be deleted.
    Later,
    /// Depaper has done with this content what it can.
    Known(Known),
    /// It has changed at this moment, or it is not there.
    HasChanged,
    /// It ends in the middle, as if somebody still writes it. Offer it again after this
    /// time if nobody has changed it.
    WithoutEnd(Duration),
}

/// How long nobody may change a file without an end before its import. A scanner can make a
/// pause between two pages, and after the import, what it writes into the same open file
/// is lost.
const LONGEST_PAUSE: Duration = Duration::from_mins(5);

/// How the import of a file has ended that is still there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    Failed,
    /// An unmatched pass must not become the first pass of another scan.
    Unpaired,
    /// The server ended too often during its import. Perhaps the file is the
    /// reason, so also the next start does not try it.
    Interrupted,
    /// The archive has it, and Depaper could not delete it.
    Stored,
    /// It was imported, and Depaper does not delete it, because the archive has no
    /// copy of its own now.
    Kept,
}

/// The words in the database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    Waiting,
    /// The document is stored, and the file is going to be deleted, see
    /// [`removals`](super::removals).
    Imported,
    Ended(Known),
}

const STATES: [(State, &str); 7] = [
    (State::Waiting, "waiting"),
    (State::Imported, "imported"),
    (State::Ended(Known::Failed), "failed"),
    (State::Ended(Known::Unpaired), "unpaired"),
    (State::Ended(Known::Interrupted), "interrupted"),
    (State::Ended(Known::Stored), "stored"),
    (State::Ended(Known::Kept), "kept"),
];

/// Nobody forgets these files, also when they seem to be gone.
const OPEN: [State; 2] = [State::Waiting, State::Imported];

impl State {
    fn word(self) -> &'static str {
        let found = STATES.iter().find(|(state, _)| *state == self);
        found.map_or_else(|| unreachable!("all states have a word"), |(_, word)| word)
    }

    /// A word that nobody knows is no reason to leave a file alone.
    fn read(word: &str) -> Self {
        let found = STATES.iter().find(|(_, known)| *known == word);
        found.map_or(Self::Ended(Known::Failed), |(state, _)| *state)
    }
}

#[derive(FromRow)]
struct Row {
    id: i64,
    identity: String,
    checksum: Option<String>,
    state: String,
}

/// What follows from a row.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Take,
    Wait,
    Leave(Known),
    /// Only the content can tell, and it had this checksum.
    Compare(State, String),
}

impl Row {
    fn step(&self, now: &Identity, is_first: bool) -> Step {
        let state = State::read(&self.state);
        let then = Identity::from_text(&self.identity);
        match state {
            State::Waiting => return Step::Wait,
            State::Ended(Known::Failed) if is_first => return Step::Take,
            // It is going to be deleted.
            State::Imported if then == *now => return Step::Wait,
            State::Ended(end) if then == *now => return Step::Leave(end),
            State::Imported | State::Ended(_) => {}
        }
        // An imported file goes also if another program has given it a new time.
        let is_new = is_first && state != State::Imported && now.is_put_beside(&then);
        match &self.checksum {
            Some(checksum) if now.has_size_of(&then) && !is_new => {
                Step::Compare(state, checksum.clone())
            }
            // The last import did not come to its content, or it is another one.
            _ => Step::Take,
        }
    }
}

/// The way of the files in the consumption folder to their import. It can be in
/// another process than the queue.
#[derive(Clone)]
pub struct FolderFiles {
    archive: Archive,
    two_sided: Option<(String, bool)>,
}

/// What a name of Depaper in the folder is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Leftover {
    /// A file that is going to be deleted. The server that runs does it, see
    /// [`removals`](super::removals).
    Expected,
    /// Perhaps the server is at work.
    Waits,
    /// A second name of a file. Only this name is gone.
    Gone,
    /// The database does not know the file. It has this name below the folder again.
    Back(PathBuf),
}

impl FolderFiles {
    /// The queue of this process hears about a new task at once, and the one of
    /// another process finds it a little later.
    pub fn new(archive: Archive) -> Self {
        Self {
            archive,
            two_sided: None,
        }
    }

    /// Remember the watcher's choice on each task. A separate worker
    /// can run in another process with different settings.
    pub fn with_two_sided(mut self, marker: Option<String>, tiff: bool) -> Self {
        self.two_sided = marker.map(|name| (name, tiff));
        self
    }

    pub fn marks_two_sided(&self, component: &std::ffi::OsStr) -> bool {
        self.two_sided
            .as_ref()
            .is_some_and(|(name, _)| component == name.as_str())
    }

    pub fn archive(&self) -> &Archive {
        &self.archive
    }

    /// Adds a file of the consumption folder to the queue, unless Depaper knows
    /// it already. The caller has seen that nobody writes to it.
    ///
    /// `is_first` says that this watcher has not offered the file before. Then a
    /// file whose import has failed is tried once more. `still` is the time for which
    /// the caller has seen the file without a change. `values` is only called
    /// for a file that gets an import, and an error there means that the file has
    /// to wait.
    ///
    /// After an error there is no import, and the file is where it was.
    pub async fn offer<V>(
        &self,
        file: &FolderFile,
        values: impl FnOnce() -> V,
        is_first: bool,
        still: Duration,
    ) -> Result<Offered, Error>
    where
        V: Future<Output = Result<ImportValues, Error>>,
    {
        let mut connection = self.archive.database().connection().await?;
        let row = find(&mut connection, file).await?;
        drop(connection);
        let step = row.as_ref().map(|row| row.step(&file.identity, is_first));
        let known = match step.unwrap_or(Step::Take) {
            Step::Wait => return Ok(Offered::Later),
            Step::Leave(end) => return Ok(Offered::Known(end)),
            Step::Compare(state, before) => Some((state, before)),
            Step::Take => None,
        };
        match (open(file.clone(), known.is_some(), still).await, known) {
            (Now::Other, _) => return Ok(Offered::HasChanged),
            (Now::Same(Some(now), _), Some((state, before))) if now == before => {
                // Somebody has only touched it.
                self.note_identity(row.as_ref(), &file.identity).await?;
                return Ok(match state {
                    State::Waiting | State::Imported => Offered::Later,
                    State::Ended(end) => Offered::Known(end),
                });
            }
            (Now::Same(_, Some(wait)), _) => return Ok(Offered::WithoutEnd(wait)),
            // The import says in its task why nobody can read the file.
            (Now::Same(_, None) | Now::Unreadable, _) => {}
        }
        let hidden = match &row {
            Some(row) => hidden_name(file, row).await,
            None => Ok(None),
        };
        // The deletion of the file before has not ended, and nobody knows its state.
        let Ok(hidden) = hidden else {
            return Ok(Offered::Later);
        };
        let old = row.map(|row| (row, hidden));
        match self.take(file, values().await?, old).await {
            Ok(task) => Ok(Offered::Taken(task)),
            // Another watcher was faster.
            Err(Error::Database(error)) if error.is_unique_violation() => Ok(Offered::Later),
            Err(error) => Err(error),
        }
    }

    async fn take(
        &self,
        file: &FolderFile,
        values: ImportValues,
        old: Option<(Row, Option<PathBuf>)>,
    ) -> Result<String, Error> {
        let name = clean_name(&shown_name(&file.name));
        let described = Described {
            // Ten thousand files can come at once, so nobody reads them here. The
            // import looks at the content of each one.
            media_type: type_of_name(&name).into(),
            name,
            place: Place::Folder(file.clone()),
            trigger: Trigger::FolderConsume,
        };
        let mut transaction = self.archive.database().begin().await?;
        begin(&mut transaction, file, old).await?;
        let actor = Actor::system();
        let added = write_task(&mut transaction, &actor, described, values.into()).await?;
        if let Some((marker, tiff)) = &self.two_sided
            && let Some(parent) = file.name.parent()
            && parent.iter().any(|name| self.marks_two_sided(name))
        {
            let folder = key(&file.folder.join(parent));
            super::work::hold_scanner(&mut transaction, &folder).await?;
            let side = Query::insert()
                .into_table(Alias::new("depaper_scan_sides"))
                .columns(
                    [
                        "arrival",
                        "arrived_at",
                        "task_id",
                        "folder_key",
                        "marker",
                        "tiff",
                    ]
                    .map(Alias::new),
                )
                .values_panic([
                    added.id.into(),
                    crate::now().into(),
                    added.id.into(),
                    folder.into(),
                    marker.as_str().into(),
                    (*tiff).into(),
                ])
                .take();
            transaction.execute(&side).await?;
        }
        transaction.commit().await?;
        self.archive.task_bell().ring();
        Ok(added.task_id)
    }

    async fn note_identity(&self, row: Option<&Row>, now: &Identity) -> Result<(), Error> {
        let Some(row) = row else { return Ok(()) };
        let update = Query::update()
            .table(Alias::new(TABLE))
            .value(Alias::new("identity"), now.as_str())
            .and_where(Expr::col(Alias::new("id")).eq(row.id))
            .and_where(Expr::col(Alias::new("identity")).eq(row.identity.as_str()))
            .take();
        self.archive
            .database()
            .writer()
            .await?
            .execute(&update)
            .await?;
        Ok(())
    }

    /// Looks at a file that has a name of Depaper, so `name` is one for which
    /// [`is_removal_name`](depaper_storage::is_removal_name) is true. A file that no
    /// import has left there gets its own name back. This neither reads nor deletes a
    /// file: everybody who may write to the folder can give such a name.
    ///
    /// `is_abandoned` says that nobody else works on it, because it had this name for
    /// some time.
    pub async fn finish(
        &self,
        folder: &Path,
        name: &Path,
        is_abandoned: bool,
    ) -> Result<io::Result<Leftover>, Error> {
        let (root, own) = (folder.to_owned(), name.to_owned());
        let look = move || {
            let (folder, own) = SourceFolder::of_file(&root, &own)?;
            folder.is_back(own)
        };
        if blocking(look).await.unwrap_or_default() {
            return Ok(Ok(Leftover::Gone));
        }
        let mut connection = self.archive.database().connection().await?;
        if is_expected(&mut connection, folder, name).await? {
            return Ok(Ok(Leftover::Expected));
        }
        drop(connection);
        if !is_abandoned {
            return Ok(Ok(Leftover::Waits));
        }
        let (root, own) = (folder.to_owned(), name.to_owned());
        let release = move || {
            let (folder, name) = SourceFolder::of_file(&root, &own)?;
            Ok(Leftover::Back(own.with_file_name(folder.release(name)?)))
        };
        Ok(blocking(release).await)
    }

    /// The names of the files below this folder that Depaper has taken, and
    /// whether the import of each one has ended.
    pub async fn taken(&self, folder: &Path) -> Result<Vec<(PathBuf, bool)>, Error> {
        let mut connection = self.archive.database().connection().await?;
        let rows = Query::select()
            .columns(["path", "state"].map(Alias::new))
            .from(Alias::new(TABLE))
            .take();
        let rows: Vec<(String, String)> = connection.fetch_all(&rows).await?;
        let files = rows.iter().filter_map(|(path, state)| {
            let path = from_text(path)?;
            let name = path.strip_prefix(folder).ok()?;
            Some((name.to_owned(), !OPEN.contains(&State::read(state))))
        });
        Ok(files.collect())
    }

    /// Forgets the ends of these imports, because the files are gone. The next
    /// file with such a name is a new one.
    pub async fn forget(&self, folder: &Path, names: &[PathBuf]) -> Result<(), Error> {
        // MariaDB and SQLite limit the number of values in a statement.
        for names in names.chunks(500) {
            let keys = names.iter().map(|name| key(&folder.join(name)));
            let delete = Query::delete()
                .from_table(Alias::new(TABLE))
                .and_where(Expr::col(Alias::new("path_key")).is_in(keys))
                .and_where(Expr::col(Alias::new("state")).is_not_in(OPEN.map(State::word)))
                .take();
            self.archive
                .database()
                .writer()
                .await?
                .execute(&delete)
                .await?;
        }
        Ok(())
    }
}

/// What is at the place of a file now.
enum Now {
    /// The file that the caller saw, with its checksum if somebody needs it, and with the
    /// time that it has to wait for its end.
    Same(Option<String>, Option<Duration>),
    /// Another one, or none.
    Other,
    Unreadable,
}

/// The name for a file whose deletion has not ended, if this row belongs to one.
/// Another file has its old name now. This reads the names in the folder.
async fn hidden_name(file: &FolderFile, row: &Row) -> io::Result<Option<PathBuf>> {
    if State::read(&row.state) != State::Imported {
        return Ok(None);
    }
    let (file, then) = (file.clone(), Identity::from_text(&row.identity));
    let look = move || {
        let (folder, name) = SourceFolder::of_file(&file.folder, &file.name)?;
        let own = folder.unfinished(name, &then)?;
        let invented = own.and_then(|own| invented_name(&own));
        Ok(invented.map(|name| file.name.with_file_name(name)))
    };
    blocking(look).await
}

/// Opens the file, because many shares tell the news about a file only then.
/// Before, they can show the size and the time of some seconds ago.
async fn open(file: FolderFile, needs_checksum: bool, still: Duration) -> Now {
    let look = move || {
        let (folder, name) = SourceFolder::of_file(&file.folder, &file.name)?;
        let mut content = folder.open_file(name)?;
        let checksum = needs_checksum.then(|| checksum(&mut content, || false));
        let checksum = checksum.transpose()?;
        let still = still.max(unchanged_for(&content, SystemTime::now())?);
        let left = LONGEST_PAUSE
            .checked_sub(still)
            .filter(|left| !left.is_zero());
        let wait = match left {
            Some(left) if lacks_end(&mut content)? => Some(left),
            _ => None,
        };
        let is_same = Identity::of(&content.metadata()?) == file.identity;
        Ok::<_, io::Error>(is_same.then_some((checksum, wait)))
    };
    match blocking(look).await {
        Ok(Some((checksum, wait))) => Now::Same(checksum, wait),
        Ok(None) => Now::Other,
        Err(error) if error.kind() == ErrorKind::NotFound => Now::Other,
        Err(_) => Now::Unreadable,
    }
}

/// How long ago somebody changed the file, by the clock of this computer. So a file that
/// was there before the server need not wait again. A share has a clock of its own, which
/// can be wrong, so there the answer is zero.
fn unchanged_for(file: &File, now: SystemTime) -> io::Result<Duration> {
    if is_remote(file) {
        return Ok(Duration::ZERO);
    }
    let metadata = file.metadata()?;
    // No program can set this time, unlike the one of the last change of the content.
    let changed = Duration::from_secs(metadata.ctime().try_into().unwrap_or(0));
    let now = now.duration_since(UNIX_EPOCH);
    Ok(now.unwrap_or_default().saturating_sub(changed))
}

/// No system has a unique index for a long text, so the row has the checksum of
/// the path too.
fn key(path: &Path) -> String {
    let mut sum = Sum::new();
    sum.add(to_text(path).as_bytes());
    sum.checksum()
}

async fn find(
    connection: &mut Connection,
    file: &FolderFile,
) -> Result<Option<Row>, depaper_database::Error> {
    let row = Query::select()
        .columns(["id", "identity", "checksum", "state"].map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("path_key")).eq(key(&file.path())))
        .take();
    connection.fetch_optional(&row).await
}

/// Writes the row of a file whose import begins now. `old` is the row that the
/// caller has read. If it is another one now, the new one is refused. A row whose
/// file is still going to be deleted gets the name for this file instead.
async fn begin(
    connection: &mut Connection,
    file: &FolderFile,
    old: Option<(Row, Option<PathBuf>)>,
) -> Result<(), depaper_database::Error> {
    let path = file.path();
    let path_key = key(&path);
    // A worker can move the old row without changing its number or
    // state. Leave it at the new name if the worker has already done so.
    if let Some((Row { id, state, .. }, Some(hidden))) = &old {
        let path = file.folder.join(hidden);
        let update = Query::update()
            .table(Alias::new(TABLE))
            .value(Alias::new("path_key"), key(&path))
            .value(Alias::new("path"), to_text(&path))
            .and_where(Expr::col(Alias::new("id")).eq(*id))
            .and_where(Expr::col(Alias::new("path_key")).eq(path_key.as_str()))
            .and_where(Expr::col(Alias::new("state")).eq(state.as_str()))
            .take();
        connection.execute(&update).await?;
    } else if let Some((Row { id, state, .. }, None)) = old {
        let delete = Query::delete()
            .from_table(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .and_where(Expr::col(Alias::new("path_key")).eq(path_key.as_str()))
            .and_where(Expr::col(Alias::new("state")).eq(state.as_str()))
            .take();
        connection.execute(&delete).await?;
    }
    let insert = Query::insert()
        .into_table(Alias::new(TABLE))
        .columns(["path_key", "folder", "path", "identity", "state"].map(Alias::new))
        .values_panic([
            path_key.into(),
            to_text(&file.folder).into(),
            to_text(&path).into(),
            file.identity.as_str().into(),
            State::Waiting.word().into(),
        ])
        .take();
    connection.execute(&insert).await?;
    Ok(())
}

/// Changes the row of this file. It does nothing for a file that Depaper has
/// received, and when the name belongs to another file now.
async fn change(
    connection: &mut Connection,
    place: Option<&Place>,
    column: &str,
    value: impl Into<Value>,
) -> Result<(), depaper_database::Error> {
    let Some(Place::Folder(file)) = place else {
        return Ok(());
    };
    let update = Query::update()
        .table(Alias::new(TABLE))
        .value(Alias::new(column), value)
        .and_where(Expr::col(Alias::new("path_key")).eq(key(&file.path())))
        .and_where(Expr::col(Alias::new("identity")).eq(file.identity.as_str()))
        .take();
    connection.execute(&update).await?;
    Ok(())
}

/// Notes which content the import has read.
pub(super) async fn note_content(
    connection: &mut Connection,
    place: &Place,
    checksum: &str,
) -> Result<(), depaper_database::Error> {
    change(connection, Some(place), "checksum", checksum).await
}

/// Notes that the next attempt has read nothing yet.
pub(super) async fn forget_content(
    connection: &mut Connection,
    place: &Place,
) -> Result<(), depaper_database::Error> {
    change(connection, Some(place), "checksum", None::<String>).await
}

/// Whether the import of this file has not come to its content.
pub(super) async fn is_unread(
    connection: &mut Connection,
    place: Option<&Place>,
) -> Result<bool, depaper_database::Error> {
    let Some(Place::Folder(file)) = place else {
        return Ok(false);
    };
    let row = find(connection, file).await?;
    Ok(row.is_some_and(|row| row.identity == file.identity.as_str() && row.checksum.is_none()))
}

pub(super) async fn end(
    connection: &mut Connection,
    place: Option<&Place>,
    end: Known,
) -> Result<(), depaper_database::Error> {
    change(connection, place, "state", State::Ended(end).word()).await
}

/// Writes that the archive has the content of this file, so that the file goes.
/// This belongs into the transaction that stores the document.
pub(super) async fn note_import(
    connection: &mut Connection,
    place: &Place,
) -> Result<(), depaper_database::Error> {
    change(connection, Some(place), "state", State::Imported.word()).await
}

/// The row of a file whose deletion has begun. The import of the next paper can give it
/// another name at any moment, so only its number leads to it. No number comes twice.
#[derive(Clone, Copy, Debug)]
pub(super) struct ImportedRow(i64);

impl ImportedRow {
    /// Nothing if the row of this file has another name now, or is gone.
    pub async fn find(
        connection: &mut Connection,
        file: &FolderFile,
    ) -> Result<Option<Self>, depaper_database::Error> {
        let row = find(connection, file).await?.filter(|row| {
            row.identity == file.identity.as_str() && State::read(&row.state) == State::Imported
        });
        Ok(row.map(|row| Self(row.id)))
    }

    fn is_this(self) -> Condition {
        Condition::all()
            .add(Expr::col(Alias::new("id")).eq(self.0))
            .add(Expr::col(Alias::new("state")).eq(State::Imported.word()))
    }

    /// Notes the name that the file gets now.
    pub async fn follow(
        self,
        connection: &mut Connection,
        next: &FolderFile,
    ) -> Result<(), depaper_database::Error> {
        let path = next.path();
        let update = Query::update()
            .table(Alias::new(TABLE))
            .value(Alias::new("path_key"), key(&path))
            .value(Alias::new("path"), to_text(&path))
            .value(Alias::new("identity"), next.identity.as_str())
            .cond_where(self.is_this())
            .take();
        connection.execute(&update).await?;
        Ok(())
    }

    /// Writes what became of the deletion. Without a reason to stay, the file is gone,
    /// or another one has its name.
    pub async fn end(
        self,
        connection: &mut Connection,
        stays: Option<Known>,
    ) -> Result<(), depaper_database::Error> {
        match stays {
            Some(reason) => {
                let update = Query::update()
                    .table(Alias::new(TABLE))
                    .value(Alias::new("state"), State::Ended(reason).word())
                    .cond_where(self.is_this())
                    .take();
                connection.execute(&update).await?;
            }
            None => {
                let delete = Query::delete()
                    .from_table(Alias::new(TABLE))
                    .cond_where(self.is_this())
                    .take();
                connection.execute(&delete).await?;
            }
        }
        Ok(())
    }
}

/// Whether the file with this name of Depaper is one that has to be deleted.
async fn is_expected(
    connection: &mut Connection,
    folder: &Path,
    own: &Path,
) -> Result<bool, depaper_database::Error> {
    let name = own.file_name().unwrap_or_default();
    let (Some(identity), Some(invented)) = (removal_identity(name), invented_name(name)) else {
        return Ok(false);
    };
    let own = folder.join(own);
    let invented = Expr::col(Alias::new("path_key")).eq(key(&own.with_file_name(invented)));
    let rows = Query::select()
        .column(Alias::new("path"))
        .from(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("state")).eq(State::Imported.word()))
        .and_where(invented.or(Expr::col(Alias::new("identity")).eq(identity.as_str())))
        .take();
    let rows: Vec<(String,)> = connection.fetch_all(&rows).await?;
    let mut paths = rows.iter().filter_map(|(path,)| from_text(path));
    Ok(paths.any(|path| path.parent() == own.parent()))
}

/// The files whose deletion has no end.
pub(super) async fn imported(
    connection: &mut Connection,
) -> Result<Vec<Superfluous>, depaper_database::Error> {
    let rows = Query::select()
        .columns(["folder", "path", "identity", "checksum"].map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("state")).eq(State::Imported.word()))
        .take();
    let rows: Vec<(String, String, String, Option<String>)> = connection.fetch_all(&rows).await?;
    let files = rows
        .into_iter()
        .filter_map(|(folder, path, identity, checksum)| {
            let folder = from_text(&folder)?;
            let name = from_text(&path)?.strip_prefix(&folder).ok()?.to_owned();
            Some(Superfluous {
                file: FolderFile {
                    folder,
                    name,
                    identity: Identity::from_text(&identity),
                },
                checksum: checksum?,
            })
        });
    Ok(files.collect())
}

/// Forgets a file that is not there any more, or that is another one now.
pub(super) async fn forget(
    connection: &mut Connection,
    place: Option<&Place>,
) -> Result<(), depaper_database::Error> {
    let Some(Place::Folder(file)) = place else {
        return Ok(());
    };
    let delete = Query::delete()
        .from_table(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("path_key")).eq(key(&file.path())))
        .and_where(Expr::col(Alias::new("identity")).eq(file.identity.as_str()))
        .take();
    connection.execute(&delete).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use depaper_database::sea_query::Order;
    use depaper_database::{Database, DatabaseSettings};
    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::{ConnectOptions, Connection as _};

    use super::*;

    const SUM: &str = "0f";

    fn row(state: State, checksum: Option<&str>) -> Row {
        Row {
            id: 1,
            identity: "7-10-5.000000000".into(),
            checksum: checksum.map(Into::into),
            state: state.word().into(),
        }
    }

    #[test]
    fn a_file_that_is_old_already_does_not_wait() {
        let mut file = tempfile::tempfile().unwrap();
        io::Write::write_all(&mut file, b"half a file").unwrap();
        // No program can give a file this time, so it is not the one that a copy keeps.
        file.set_modified(UNIX_EPOCH).unwrap();
        let hour = Duration::from_hours(1);
        let now = SystemTime::now();
        assert!(unchanged_for(&file, now).unwrap() < Duration::from_mins(1));
        assert!(unchanged_for(&file, now + hour).unwrap() >= hour);
        // The clock of the computer was wrong.
        assert_eq!(unchanged_for(&file, now - hour).unwrap(), Duration::ZERO);
    }

    #[test]
    fn only_a_new_content_or_a_start_begins_again() {
        let same = Identity::from_text("7-10-5.000000000");
        let touched = Identity::from_text("7-10-6.000000000");
        let longer = Identity::from_text("7-11-6.000000000");
        let put_again = Identity::from_text("8-10-6.000000000");
        // Some network shares give a file a new number now and then.
        let new_number = Identity::from_text("8-10-5.000000000");
        let compare = |end| Step::Compare(State::Ended(end), SUM.into());
        for end in [
            Known::Failed,
            Known::Unpaired,
            Known::Interrupted,
            Known::Stored,
            Known::Kept,
        ] {
            let ended = row(State::Ended(end), Some(SUM));
            assert_eq!(ended.step(&same, false), Step::Leave(end));
            assert_eq!(ended.step(&touched, false), compare(end));
            assert_eq!(ended.step(&new_number, false), compare(end));
            assert_eq!(ended.step(&put_again, false), compare(end));
            assert_eq!(ended.step(&longer, false), Step::Take);
            // The import has not read it.
            let unread = row(State::Ended(end), None);
            assert_eq!(unread.step(&same, false), Step::Leave(end));
            assert_eq!(unread.step(&touched, false), Step::Take);
        }
        let failed = row(State::Ended(Known::Failed), Some(SUM));
        assert_eq!(failed.step(&same, true), Step::Take);
        for end in [
            Known::Interrupted,
            Known::Stored,
            Known::Kept,
            Known::Unpaired,
        ] {
            let ended = row(State::Ended(end), Some(SUM));
            assert_eq!(ended.step(&same, true), Step::Leave(end));
            assert_eq!(ended.step(&touched, true), compare(end));
            assert_eq!(ended.step(&new_number, true), compare(end));
            assert_eq!(ended.step(&put_again, true), Step::Take);
        }
        for is_first in [false, true] {
            for now in [&same, &longer, &put_again] {
                let waiting = row(State::Waiting, None);
                assert_eq!(waiting.step(now, is_first), Step::Wait);
            }
            // The file goes, and the scanner can put the next one there at once.
            let imported = row(State::Imported, Some(SUM));
            assert_eq!(imported.step(&same, is_first), Step::Wait);
            assert_eq!(imported.step(&longer, is_first), Step::Take);
            for now in [&touched, &put_again, &same.only_size()] {
                let compare = Step::Compare(State::Imported, SUM.into());
                assert_eq!(imported.step(now, is_first), compare);
            }
        }
    }

    async fn folder_database() -> (tempfile::TempDir, Database) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("depaper.sqlite3");
        let options = SqliteConnectOptions::new().filename(&path);
        let mut empty = options.create_if_missing(true).connect().await.unwrap();
        let table =
            include_str!("../../../database/layout/sqlite/0000000013_add_folder_files.up.sql");
        sqlx::raw_sql(table).execute(&mut empty).await.unwrap();
        empty.close().await.unwrap();
        let settings = DatabaseSettings::sqlite(path);
        let database = Database::connect(&settings).await.unwrap();
        (directory, database)
    }

    fn two_scans() -> (FolderFile, FolderFile) {
        let first = FolderFile {
            folder: "/scans".into(),
            name: "scan.txt".into(),
            identity: Identity::from_text("7-10-5.000000000"),
        };
        let next = FolderFile {
            identity: Identity::from_text("8-10-6.000000000"),
            ..first.clone()
        };
        (first, next)
    }

    /// The watcher reads the old row. Before it begins a second import,
    /// another server records the new name of the first file.
    #[tokio::test]
    async fn a_new_scan_keeps_the_row_that_moved_while_the_watcher_was_looking() {
        for previous in [None, Some(PathBuf::from("scan-depaper-98765432.txt"))] {
            let (_directory, database) = folder_database().await;
            let mut writer = database.writer().await.unwrap();
            let (first, next) = two_scans();
            let moved = first.renamed("scan-depaper-0123abcd.txt".as_ref());
            begin(&mut writer, &first, None).await.unwrap();
            let place = Place::Folder(first.clone());
            change(&mut writer, Some(&place), "state", State::Imported.word())
                .await
                .unwrap();
            let old = find(&mut writer, &first).await.unwrap().unwrap();
            let removal = ImportedRow::find(&mut writer, &first)
                .await
                .unwrap()
                .unwrap();
            removal.follow(&mut writer, &moved).await.unwrap();
            begin(&mut writer, &next, Some((old, previous)))
                .await
                .unwrap();
            removal.end(&mut writer, Some(Known::Kept)).await.unwrap();
            let kept = find(&mut writer, &moved)
                .await
                .unwrap()
                .expect("the renamed file still has its row");
            assert_eq!(kept.state, State::Ended(Known::Kept).word());
            assert_eq!(kept.identity, moved.identity.as_str());
            let waiting = find(&mut writer, &next).await.unwrap().unwrap();
            assert_eq!(waiting.state, State::Waiting.word());
            assert_eq!(waiting.identity, next.identity.as_str());
            assert_ne!(kept.id, waiting.id);
        }
    }

    #[tokio::test]
    async fn a_worker_finishing_at_the_same_name_requires_a_fresh_read() {
        let (_directory, database) = folder_database().await;
        let mut writer = database.writer().await.unwrap();
        let (first, next) = two_scans();
        begin(&mut writer, &first, None).await.unwrap();
        note_import(&mut writer, &Place::Folder(first.clone()))
            .await
            .unwrap();
        let old = find(&mut writer, &first).await.unwrap().unwrap();
        let worker = ImportedRow::find(&mut writer, &first)
            .await
            .unwrap()
            .unwrap();
        worker.end(&mut writer, Some(Known::Kept)).await.unwrap();
        let error = begin(&mut writer, &next, Some((old, None)))
            .await
            .unwrap_err();
        assert!(error.is_unique_violation());
        let ended = find(&mut writer, &first).await.unwrap().unwrap();
        assert_eq!(ended.state, State::Ended(Known::Kept).word());
        assert_eq!(ended.identity, first.identity.as_str());
        begin(&mut writer, &next, Some((ended, None)))
            .await
            .unwrap();
        let waiting = find(&mut writer, &next).await.unwrap().unwrap();
        assert_eq!(waiting.state, State::Waiting.word());
        assert_eq!(waiting.identity, next.identity.as_str());
    }

    /// The scanner puts the next paper there after the worker has looked at the row, and
    /// before it has written the end.
    #[tokio::test]
    async fn a_deletion_ends_its_row_under_each_name() {
        let (_directory, database) = folder_database().await;
        let mut writer = database.writer().await.unwrap();
        let (first, next) = two_scans();
        let invented = "scan-depaper-0123abcd.txt";
        for stays in [None, Some(Known::Kept)] {
            begin(&mut writer, &first, None).await.unwrap();
            let place = Place::Folder(first.clone());
            let imported = State::Imported.word();
            change(&mut writer, Some(&place), "state", imported)
                .await
                .unwrap();
            let row = ImportedRow::find(&mut writer, &first)
                .await
                .unwrap()
                .unwrap();
            let old = find(&mut writer, &first).await.unwrap().unwrap();
            let old = Some((old, Some(invented.into())));
            begin(&mut writer, &next, old).await.unwrap();
            row.end(&mut writer, stays).await.unwrap();
            let rows = Query::select()
                .columns(["path", "state"].map(Alias::new))
                .from(Alias::new(TABLE))
                .order_by(Alias::new("path"), Order::Asc)
                .take();
            let rows: Vec<(String, String)> = writer.fetch_all(&rows).await.unwrap();
            let row = |name: &str, state: State| {
                (
                    to_text(&Path::new("/scans").join(name)),
                    state.word().to_owned(),
                )
            };
            let kept = stays.map(|end| row(invented, State::Ended(end)));
            let waits = row("scan.txt", State::Waiting);
            assert_eq!(rows, kept.into_iter().chain([waits]).collect::<Vec<_>>());
            let all = Query::delete().from_table(Alias::new(TABLE)).take();
            writer.execute(&all).await.unwrap();
        }
    }
}
