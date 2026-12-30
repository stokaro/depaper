//! The change from paperless-ngx v3.6.3 to Depaper: the first start on an old
//! database reads it once and writes the tables of Depaper.
//!
//! docs/decisions/takeover.md has the rules, and docs/database-tables.md
//! explains where the data goes.

// The helpers of the tests know this crate by its name.
#[cfg(test)]
extern crate self as depaper_takeover;

mod bundles;
mod check;
mod copy;
mod error;
mod exported;
mod files;
mod old;
mod portion;
mod replace;
mod versions;
mod way_back;

use std::collections::HashSet;
use std::path::PathBuf;

use depaper_database::{
    Attempt, Database, DatabaseSettings, Meaning, Ptah, SetupLock, Snapshot, System, Takeover,
    is_migrated, migrate, register, settle_encryption,
};

pub use bundles::verify_restored_bundles;
use check::{OldDatabase, place, wait_until_stopped, wait_until_unused};
pub use error::Error;
use error::{EMPTY_FILE, EMPTY_TABLES, HAS_DATA, IGNORE, TAKE_OVER, reasons};
pub use exported::{
    BackupProof, ExportedFile, ExportedScan, ExportedVersion, Mistake, Named, OpenField,
    ProtectFields, Records, can_replace_backup,
};
use portion::Writer;
pub use way_back::named_files;

/// Where an installation has its data. The old and the new one use the same
/// places.
#[derive(Clone, Debug)]
pub struct Places {
    pub database: DatabaseSettings,
    /// An old SQLite database is here, with the name `db.sqlite3`.
    pub data_directory: PathBuf,
    /// The directory `documents` with all files is here.
    pub media_directory: PathBuf,
    /// What will be different for the users, because the settings mean something
    /// else here. The report of the takeover names it.
    pub news: Vec<String>,
}

impl Places {
    /// All connections of a start follow one decision about the encryption.
    async fn settled(&self) -> Result<Self, Error> {
        let database = settle_encryption(&self.database).await?.into_owned();
        Ok(Self {
            database,
            ..self.clone()
        })
    }
}

/// Fails if `prepare` would stop before its first change. This makes no change
/// at all, so it can run while nobody knows yet whether the folders are right.
pub async fn check(places: &Places) -> Result<(), Error> {
    let places = &places.settled().await?;
    wait_until_stopped(places).await?;
    loop {
        // Another start of Depaper can take the old data over at this moment.
        let lock = SetupLock::acquire_existing(&places.database).await?;
        let state = State::read(&places.database).await?;
        match find_archives(places, &state, false).await {
            // It has begun after the look for its lock.
            Err(Error::InUse { .. }) if lock.is_none() && SetupLock::exists(&places.database) => {}
            Ok(Archives::Old(old)) => return old.check(places).await.map(drop),
            result => return result.map(drop),
        }
    }
}

/// Whether Depaper has a history of its documents. This changes nothing.
pub async fn has_history(places: &Places) -> Result<bool, Error> {
    if let DatabaseSettings::Sqlite { file, .. } = &places.database
        && !files::exists(file).await?
    {
        return Ok(false);
    }
    let table = "depaper_history_entries";
    let mut snapshot = Snapshot::open(&places.database).await?;
    let columns = snapshot.columns().await?;
    if !columns.iter().any(|(name, _)| name == table) {
        return Ok(false);
    }
    let first = format!("SELECT id FROM {table} LIMIT 1");
    Ok(!snapshot.all::<(i64,)>(first).await?.is_empty())
}

/// A database that the server can use.
pub struct Prepared {
    pub database: Database,
    /// Whether this start has taken the data of an old installation over.
    pub has_adopted: bool,
}

/// Brings the database to the state that the server needs. On an old
/// installation, this takes the data over. The server may accept requests and
/// start jobs only after it.
pub async fn prepare(places: &Places, ptah: &Ptah, version: &str) -> Result<Prepared, Error> {
    prepare_archive(places, ptah, version, false, async |_| Ok(HashSet::new())).await
}

/// The folded relative name and verified file identity of each original.
pub type RestoredOriginals = HashSet<(String, depaper_storage::Identity)>;

/// A full restore can leave its first batch on disk without any
/// document rows. Only its importer can verify the journal against
/// the same backup. Keep the usual check for every other original.
pub async fn prepare_for_restore(
    places: &Places,
    ptah: &Ptah,
    version: &str,
    verified: impl AsyncFnOnce(&mut Snapshot) -> Result<RestoredOriginals, depaper_database::Error>,
) -> Result<Prepared, Error> {
    prepare_archive(places, ptah, version, false, verified).await
}

/// A records-only import can start with the media files already in place.
/// The next ordinary start still checks them before it serves any files.
pub async fn prepare_for_data_only(
    places: &Places,
    ptah: &Ptah,
    version: &str,
) -> Result<Prepared, Error> {
    prepare_archive(places, ptah, version, true, async |_| Ok(HashSet::new())).await
}

async fn prepare_archive(
    places: &Places,
    ptah: &Ptah,
    version: &str,
    data_only: bool,
    verified: impl AsyncFnOnce(&mut Snapshot) -> Result<RestoredOriginals, depaper_database::Error>,
) -> Result<Prepared, Error> {
    // Without this folder, a first start would leave an empty archive, and the
    // next one would find the documents.
    if !files::is_directory(&places.media_directory).await? {
        return Err(Error::Storage(depaper_storage::Error::MediaRootMissing {
            path: places.media_directory.clone(),
        }));
    }
    let places = &places.settled().await?;
    wait_until_stopped(places).await?;
    let mut lock = SetupLock::acquire(&places.database).await?;
    let state = State::read(&places.database).await?;
    let mut is_beside_old_data = state.mark == Some(Takeover::Declined);
    let archives = match find_archives(places, &state, data_only).await {
        Err(error @ Error::EmptyArchive { .. }) if state.is_migrated && state.documents == 0 => {
            let mut snapshot = Snapshot::open(&places.database).await?;
            let copies = verified(&mut snapshot).await?;
            if copies.is_empty() || files::other_originals(&places.media_directory, copies).await? {
                return Err(error);
            }
            Archives::Own
        }
        other => other?,
    };
    let old = match archives {
        Archives::Old(old) => Some(old.check(places).await?),
        Archives::Both => {
            tracing::warn!(
                "{} has the database of a paperless-ngx installation. Depaper goes on with its \
                 own data and does not use it. To stop this message, run \"{IGNORE}\". To remove \
                 the documents of Depaper and take the old data over, run \"{TAKE_OVER}\"",
                place(places)
            );
            is_beside_old_data = true;
            None
        }
        Archives::Own => None,
    };
    // Nothing has changed before this line.
    let database = prepare_tables(&places.database, ptah).await?;
    lock.check().await?;
    let Some(mut old) = old else {
        register(&mut database.writer().await?, version).await?;
        let is_taken_over = state.mark == Some(Takeover::Finished);
        if !data_only {
            way_back::look(places, &database, is_taken_over, is_beside_old_data).await?;
            bundles::check(places, &database, None).await?;
        }
        return Ok(Prepared {
            database,
            has_adopted: false,
        });
    };

    tracing::info!(
        "taking the data over from {}, which stays unchanged",
        place(places)
    );
    let mut transaction = database.begin().await?;
    register(&mut transaction, version).await?;
    let attempt = Attempt::begin(&mut transaction).await?;
    transaction.commit().await?;

    let mut writer = Writer::new(&database, lock, attempt);
    writer
        .change(async |transaction, _| Ok(transaction.empty_all_tables().await?))
        .await?;
    // If paperless-ngx runs from now on, the next start sees it.
    let seen = way_back::seen(places, &mut old).await?;
    copy::copy(old, &mut writer, &exported::Credentials::Plain).await?;
    way_back::note_files(places, &mut writer, &seen).await?;
    bundles::check(places, &database, Some(&mut writer)).await?;
    writer.finish().await?;
    for news in &places.news {
        tracing::warn!("new with Depaper: {news}");
    }
    Ok(Prepared {
        database,
        has_adopted: true,
    })
}

enum Archives {
    /// The old data has to be taken over.
    Old(OldDatabase),
    /// Depaper has its own data, or there is none.
    Own,
    /// Depaper has its own data, and nobody has decided about the old data.
    Both,
}

/// Looks at the marks of an earlier start and at the old database. The table in
/// docs/decisions/takeover.md has all cases.
async fn find_archives(places: &Places, state: &State, data_only: bool) -> Result<Archives, Error> {
    match state.mark {
        Some(Takeover::Finished | Takeover::Declined) => Ok(Archives::Own),
        None => {
            wait_until_unused(places).await?;
            let old = OldDatabase::find(places).await?;
            if !data_only && old.is_none() && files::has_documents(&places.media_directory).await? {
                return Err(Error::DatabaseMissing {
                    place: place(places),
                    media: places.media_directory.clone(),
                });
            }
            Ok(old.map_or(Archives::Own, Archives::Old))
        }
        Some(Takeover::Started) => {
            wait_until_unused(places).await?;
            match OldDatabase::find(places).await? {
                Some(old) => Ok(Archives::Old(old)),
                None => Err(Error::OldDatabaseGone {
                    place: place(places),
                }),
            }
        }
        Some(Takeover::None) => {
            if OldDatabase::find(places).await?.is_none() {
                // The files are not from Depaper if it never had a document.
                if !data_only
                    && state.last_document == 0
                    && files::has_documents(&places.media_directory).await?
                {
                    return Err(Error::EmptyArchive {
                        place: place(places),
                        media: places.media_directory.clone(),
                    });
                }
                return Ok(Archives::Own);
            }
            if state.documents == 0 {
                return Err(Error::TwoArchives {
                    place: place(places),
                });
            }
            Ok(Archives::Both)
        }
    }
}

/// Writes the mark that Depaper keeps its data and does not look for documents
/// in the old database again. After a takeover, this counts for the documents
/// that are there now. It also ends the messages about files that are lost now.
pub async fn ignore(places: &Places) -> Result<(), Error> {
    let places = &places.settled().await?;
    let _lock = SetupLock::acquire(&places.database).await?;
    let state = State::read(&places.database).await?;
    state.can_decide(places)?;
    let database = Database::connect(&places.database).await?;
    if state.mark == Some(Takeover::Finished) {
        way_back::ignore_documents(places, &database).await?;
    } else {
        Takeover::decline(&mut database.writer().await?).await?;
    }
    way_back::ignore_losses(&database).await?;
    database.close().await;
    Ok(())
}

/// Names every file that the last start did not find, and every document that
/// only the old database has. It changes nothing.
pub async fn report(places: &Places) -> Result<String, Error> {
    let places = &places.settled().await?;
    let state = State::read(&places.database).await?;
    match state.mark {
        None => Err(Error::NoTakeover),
        Some(Takeover::Started) => Err(Error::Unfinished),
        Some(_) if !state.is_migrated => Err(state.not_ready(places)),
        Some(mark) => way_back::report(places, mark == Takeover::Finished).await,
    }
}

/// What the user agrees to lose when the old database is taken over although
/// Depaper has begun.
#[derive(Clone, Copy, Debug, Default)]
pub struct Confirmed {
    pub delete_depaper_data: bool,
    /// Also needed if Depaper took the old database over before.
    pub delete_changes_since_takeover: bool,
}

/// Writes the mark that the next start removes the data of Depaper and takes
/// the old database over.
pub async fn take_over(places: &Places, confirmed: Confirmed) -> Result<(), Error> {
    let places = &places.settled().await?;
    let _lock = SetupLock::acquire(&places.database).await?;
    let state = State::read(&places.database).await?;
    state.can_decide(places)?;
    wait_until_unused(places).await?;
    let Some(old) = OldDatabase::find(places).await? else {
        return Err(Error::NoOldDatabase {
            place: place(places),
        });
    };
    old.check(places).await?;
    if state.mark == Some(Takeover::Finished) {
        if !(confirmed.delete_depaper_data && confirmed.delete_changes_since_takeover) {
            return Err(Error::TakenOverBefore { added: state.added });
        }
    } else if !confirmed.delete_depaper_data {
        return Err(Error::NotConfirmed {
            documents: state.documents,
        });
    }
    way_back::remove_new_names(places).await?;
    let database = Database::connect(&places.database).await?;
    Attempt::begin(&mut database.writer().await?).await?;
    database.close().await;
    Ok(())
}

/// What earlier starts left in the tables of Depaper.
#[derive(Default)]
struct State {
    /// `None` if there is no row about the installation.
    mark: Option<Takeover>,
    /// Whether the tables have the form that this version needs.
    is_migrated: bool,
    /// The highest number that a document or a version ever had.
    last_document: i64,
    documents: i64,
    /// The highest number that a document or a version had at the takeover.
    last_old: Option<i64>,
    /// The documents that are newer than the takeover.
    added: i64,
}

impl State {
    /// Reads without changing or creating anything.
    ///
    /// This comes before the migrations. An older version has made the tables, or
    /// an interrupted start: MariaDB keeps each statement of a migration alone. So
    /// a table or a column can be missing here.
    async fn read(settings: &DatabaseSettings) -> Result<Self, Error> {
        if let DatabaseSettings::Sqlite { file, .. } = settings
            && !files::exists(file).await?
        {
            return Ok(Self::default());
        }
        let mut snapshot = Snapshot::open(settings).await?;
        match Self::of(&mut snapshot).await {
            Ok(state) => Ok(state),
            Err(Error::Database(source)) if is_about_tables(&source) => Err(Error::OwnTables {
                place: settings.to_string(),
                advice: advice(settings).await,
                reason: reasons(&source),
            }),
            Err(error) => Err(error),
        }
    }

    async fn of(snapshot: &mut Snapshot) -> Result<Self, Error> {
        // One migration adds these columns. A start writes the row only after all
        // migrations, so nobody has written a mark if one of them is missing.
        // Another column that is read here one day comes from a later migration.
        // It needs a value for the case that it is missing, because the mark can be
        // there already.
        const MARK: [&str; 3] = ["takeover", "last_document_id", "takeover_last_document_id"];
        let mut state = Self::default();
        let columns = snapshot.columns().await?;
        let has = |table: &str, name: &str| columns.iter().any(|(t, c)| t == table && c == name);
        if MARK.iter().all(|name| has("depaper_installation", name)) {
            let sql = format!("SELECT {} FROM depaper_installation", MARK.join(", "));
            let rows: Vec<(Option<String>, i64, Option<i64>)> = snapshot.all(sql).await?;
            if let Some((mark, last, last_of_takeover)) = rows.into_iter().next() {
                state.mark = Some(Takeover::try_from(mark).map_err(Error::Mark)?);
                state.last_document = last;
                state.last_old = last_of_takeover;
            }
        }
        if has("depaper_documents", "id") {
            let sql = "SELECT count(*) FROM depaper_documents".to_owned();
            state.documents = snapshot.all::<(i64,)>(sql).await?[0].0;
            if let Some(last) = state.last_old {
                let sql = format!("SELECT count(*) FROM depaper_documents WHERE id > {last}");
                state.added = snapshot.all::<(i64,)>(sql).await?[0].0;
            }
        }
        state.is_migrated = is_migrated(snapshot).await?;
        Ok(state)
    }

    fn can_decide(&self, places: &Places) -> Result<(), Error> {
        match self.mark {
            None => Err(Error::NothingToDecide),
            Some(Takeover::Started) => Err(Error::Unfinished),
            Some(_) if !self.is_migrated => Err(self.not_ready(places)),
            Some(_) => Ok(()),
        }
    }

    fn not_ready(&self, places: &Places) -> Error {
        Error::NotReady {
            place: places.database.to_string(),
        }
    }
}

/// Whether the server has answered, and the tables are not as expected. The other
/// errors have their own explanations.
fn is_about_tables(error: &depaper_database::Error) -> bool {
    matches!(error.meaning(), Meaning::Refusal) && !error.is_closed_file()
}

/// What a user can do if the tables of Depaper have a form that nobody expects.
async fn advice(settings: &DatabaseSettings) -> &'static str {
    // In doubt, the tables have something that nobody should remove.
    if !matches!(is_empty(settings).await, Ok(true)) {
        return HAS_DATA;
    }
    match settings {
        DatabaseSettings::Sqlite { .. } => EMPTY_FILE,
        DatabaseSettings::Postgres(_) | DatabaseSettings::MariaDb(_) => EMPTY_TABLES,
    }
}

/// Whether Depaper has no users and no documents. So it is after a first start that did
/// not end.
async fn is_empty(settings: &DatabaseSettings) -> Result<bool, Error> {
    // After an error, PostgreSQL answers nothing more in the same transaction.
    let mut snapshot = Snapshot::open(settings).await?;
    let columns = snapshot.columns().await?;
    for table in ["depaper_users", "depaper_documents"] {
        let exists = match snapshot.system() {
            // The columns have only the tables that this user may read.
            System::Postgres => {
                let sql = format!("SELECT to_regclass('{table}') IS NOT NULL");
                snapshot.all::<(bool,)>(sql).await?[0].0
            }
            System::Sqlite | System::MariaDb => columns.iter().any(|(name, _)| name == table),
        };
        if exists {
            let sql = format!("SELECT count(*) FROM {table}");
            if snapshot.all::<(i64,)>(sql).await?[0].0 > 0 {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Applies the migrations. If one fails, the reason alone helps nobody.
async fn prepare_tables(settings: &DatabaseSettings, ptah: &Ptah) -> Result<Database, Error> {
    match migrate(settings, ptah).await {
        Err(source @ depaper_database::Error::Migration { .. }) => Err(Error::Migration {
            place: settings.to_string(),
            advice: advice(settings).await,
            reason: reasons(&source),
        }),
        result => Ok(result?),
    }
}
