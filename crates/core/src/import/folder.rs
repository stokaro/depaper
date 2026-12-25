//! What Depaper knows about the files of the consumption folder.
//!
//! The row of a file comes in the transaction that adds its import, so only one
//! of several watchers takes it, and no moment lies between the two. It says what
//! was tried already, until the file is gone. The name alone decides nothing: a
//! scanner can use `scan.pdf` for each paper.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, FromRow};
use depaper_processing::type_of_name;
use depaper_storage::{Identity, SourceFolder};
use depaper_tasks::{Bell, Trigger};

use super::area::{Sum, checksum};
use super::place::{FolderFile, Place, from_text, shown_name, to_text};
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
    /// ended.
    Later,
    /// Depaper has done with this content what it can.
    Known(Known),
    /// It has changed at this moment, or it is not there.
    HasChanged,
}

/// How the import of a file has ended that is still there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    Failed,
    /// The server ended too often during its import. Perhaps the file is the
    /// reason, so also the next start does not try it.
    Interrupted,
    /// The archive has it, and Depaper could not delete it.
    Stored,
}

/// The words in the database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    Waiting,
    Ended(Known),
}

const STATES: [(State, &str); 4] = [
    (State::Waiting, "waiting"),
    (State::Ended(Known::Failed), "failed"),
    (State::Ended(Known::Interrupted), "interrupted"),
    (State::Ended(Known::Stored), "stored"),
];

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
    Compare(Known, String),
}

impl Row {
    fn step(&self, now: &Identity, is_first: bool) -> Step {
        let end = match State::read(&self.state) {
            State::Waiting => return Step::Wait,
            State::Ended(Known::Failed) if is_first => return Step::Take,
            State::Ended(end) => end,
        };
        let then = Identity::from_text(&self.identity);
        if then == *now {
            return Step::Leave(end);
        }
        let is_new = is_first && now.is_put_beside(&then);
        match &self.checksum {
            Some(checksum) if now.has_size_of(&then) && !is_new => {
                Step::Compare(end, checksum.clone())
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
    bell: Bell,
}

impl FolderFiles {
    /// The bell tells the queue of this process about new tasks. The queue of
    /// another one finds them a little later.
    pub fn new(archive: Archive, bell: Bell) -> Self {
        Self { archive, bell }
    }

    pub fn archive(&self) -> &Archive {
        &self.archive
    }

    /// Adds a file of the consumption folder to the queue, unless Depaper knows
    /// it already. The caller has seen that nobody writes to it.
    ///
    /// `is_first` says that this watcher has not offered the file before. Then a
    /// file whose import has failed is tried once more. `values` is only called
    /// for a file that gets an import, and an error there means that the file has
    /// to wait.
    ///
    /// After an error there is no import, and the file is where it was.
    pub async fn offer<V>(
        &self,
        file: &FolderFile,
        values: impl FnOnce() -> V,
        is_first: bool,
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
            Step::Compare(end, before) => Some((end, before)),
            Step::Take => None,
        };
        match (open(file.clone(), known.is_some()).await, known) {
            (Now::Other, _) => return Ok(Offered::HasChanged),
            (Now::Same(Some(now)), Some((end, before))) if now == before => {
                // Somebody has only touched it.
                self.note_identity(row.as_ref(), &file.identity).await?;
                return Ok(Offered::Known(end));
            }
            // The import says in its task why nobody can read the file.
            (Now::Same(_) | Now::Unreadable, _) => {}
        }
        match self.take(file, values().await?, row).await {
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
        old: Option<Row>,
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
        transaction.commit().await?;
        self.bell.ring();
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
            Some((name.to_owned(), State::read(state) != State::Waiting))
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
                .and_where(Expr::col(Alias::new("state")).ne(State::Waiting.word()))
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
    /// The file that the caller saw, with its checksum if somebody needs it.
    Same(Option<String>),
    /// Another one, or none.
    Other,
    Unreadable,
}

/// Opens the file, because many shares tell the news about a file only then.
/// Before, they can show the size and the time of some seconds ago.
async fn open(file: FolderFile, needs_checksum: bool) -> Now {
    let look = move || {
        let (folder, name) = SourceFolder::of_file(&file.folder, &file.name)?;
        let mut content = folder.open_file(name)?;
        let checksum = needs_checksum.then(|| checksum(&mut content, || false));
        let checksum = checksum.transpose()?;
        let is_same = Identity::of(&content.metadata()?) == file.identity;
        Ok::<_, io::Error>(is_same.then_some(checksum))
    };
    match blocking(look).await {
        Ok(Some(checksum)) => Now::Same(checksum),
        Ok(None) => Now::Other,
        Err(error) if error.kind() == ErrorKind::NotFound => Now::Other,
        Err(_) => Now::Unreadable,
    }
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
/// caller has read. If it is another one now, the new one is refused.
async fn begin(
    connection: &mut Connection,
    file: &FolderFile,
    old: Option<Row>,
) -> Result<(), depaper_database::Error> {
    if let Some(Row { id, state, .. }) = old {
        let delete = Query::delete()
            .from_table(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .and_where(Expr::col(Alias::new("state")).eq(state.as_str()))
            .take();
        connection.execute(&delete).await?;
    }
    let path = file.path();
    let insert = Query::insert()
        .into_table(Alias::new(TABLE))
        .columns(["path_key", "path", "identity", "state"].map(Alias::new))
        .values_panic([
            key(&path).into(),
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
    value: &str,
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

pub(super) async fn end(
    connection: &mut Connection,
    place: Option<&Place>,
    end: Known,
) -> Result<(), depaper_database::Error> {
    change(connection, place, "state", State::Ended(end).word()).await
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
    fn only_a_new_content_or_a_start_begins_again() {
        let same = Identity::from_text("7-10-5.000000000");
        let touched = Identity::from_text("7-10-6.000000000");
        let longer = Identity::from_text("7-11-6.000000000");
        let put_again = Identity::from_text("8-10-6.000000000");
        // Some network shares give a file a new number now and then.
        let new_number = Identity::from_text("8-10-5.000000000");
        let compare = |end| Step::Compare(end, SUM.into());
        for end in [Known::Failed, Known::Interrupted, Known::Stored] {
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
        for end in [Known::Interrupted, Known::Stored] {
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
        }
    }
}
