//! Puts the files of an export into the media folder, before its records get into the database.
//!
//! Either everything of an export is in the archive at the end, or nothing. The media folder and
//! the database are two systems, so this goes the way of every other import: a
//! [note](ExportNote) names the files before they are there, and the transaction that creates
//! the documents deletes the notes. If the import does not come so far, whoever finds the notes
//! removes copies only after verifying the backup.
//!
//! The server can run meanwhile. It sees with the lock [`RESTORE`] that the import still works,
//! and leaves the notes alone.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query, Value};
use depaper_database::{Connection, Database, Presence, Purpose, Transaction, escaped};
use depaper_storage::{
    Error as StorageError, ExportSource, ExportedContent, Folder, Identity, LOCK_LIMIT, LOCK_RETRY,
    MediaLock, MediaStore, PreparedFile, free_space,
};
use futures_util::TryStreamExt;
use futures_util::future::join_all;

use crate::document::holders::{Asker, OldNames, Question};
use crate::import::{ExportNote, OwnFile, blocking, delete_note};
use crate::search::update_later;
use crate::{Archive, Error, FilePlace, OldFiles, reasons};

/// Only one process imports an export at a moment.
const RESTORE: Purpose = Purpose(4, 0);

/// So many versions get their files under one lock. Everybody else waits for it meanwhile.
const PORTION: usize = 20;

/// Bound the open source files and the blocking workers waiting for disk writes.
const COPIES_AT_ONCE: usize = 16;

/// After so much work, the others get a turn.
const TURN: Duration = Duration::from_secs(5);

/// How many files a message names.
const NAMED: usize = 5;

/// Why the files of an export cannot get into the archive.
#[derive(Debug, thiserror::Error)]
pub enum RestoreError {
    #[error(
        "cannot read or place {0} in the media folder. Check the bundle folder for an existing file or a permissions problem. Nothing was imported"
    )]
    Bundle(String),

    #[error(
        "{0} has another content in the export than its record says, so the export is damaged, \
         or it was interrupted; nothing was imported"
    )]
    Content(String),

    #[error("the export does not have {what}, or nobody can read it, and nothing was imported")]
    Unreadable {
        what: String,
        #[source]
        source: StorageError,
    },

    #[error("{what} cannot get its place in the media folder, and nothing was imported")]
    Place {
        what: String,
        #[source]
        source: StorageError,
    },

    #[error(
        "something in this archive has the name of {0} already, and nothing was imported; import \
         an export only into an empty archive"
    )]
    Taken(String),

    #[error(
        "the files of the export need {} MB, and the disk of the media folder has only {} MB; \
         nothing was imported",
        wanted.div_ceil(1_000_000),
        free / 1_000_000
    )]
    NoRoom { wanted: u64, free: u64 },

    #[error("somebody has removed the notes about the files of this import, so it ends here")]
    NotesLost,

    #[error(
        "a share link in the export still has a packing task here. Wait for it to finish and try again. Nothing was imported"
    )]
    Packing,
}

/// The files of a version of a document, or of something else.
#[derive(Clone, Debug, Default)]
pub struct RestoredFiles {
    /// The number of the version.
    pub version: Option<i64>,
    pub files: Vec<RestoredFile>,
    /// The files that the version had, and that the export does not have.
    pub left_out: Vec<Folder>,
}

#[derive(Clone, Debug)]
pub struct RestoredFile {
    /// How a message names the file. The name of the file of a share link is a secret, so it is
    /// not a part of this.
    pub what: String,
    /// The name in the export.
    pub from: String,
    pub folder: Folder,
    /// The name in this folder.
    pub to: String,
    /// The SHA-256 of the content, if the export says it.
    pub checksum: Option<String>,
}

impl RestoredFile {
    fn place(&self) -> FilePlace {
        (self.folder, self.to.clone())
    }
}

/// What an import needs to know about this archive.
#[derive(Clone, Debug)]
pub struct Restore {
    archive: Archive,
    noted: InterruptedRestores,
    source: ExportSource,
    export: PathBuf,
    zip_checksum: Option<String>,
}

/// The files of imports that did not come to their end, because somebody killed them.
#[derive(Clone, Debug)]
pub struct InterruptedRestores {
    database: Database,
    media: MediaStore,
    old_files: OldFiles,
}

/// The files that have their places already.
#[derive(Debug, Default)]
pub struct Restored {
    attempt: uuid::Uuid,
    notes: usize,
    names: HashSet<(Folder, i64)>,
    pub files: usize,
    /// The versions whose record names a thumbnail that is missing.
    pub without_thumbnail: usize,
    last_turn: Option<Instant>,
}

impl Restored {
    /// Remember only keys for the names we actually wrote into our own notes.
    /// A collision costs a full lookup and never makes a name look free.
    fn recorded(&mut self, note: &ExportNote) {
        self.notes += 1;
        self.names.extend(
            note.files
                .iter()
                .map(|(file, ..)| (file.folder, depaper_database::path_key(&file.name))),
        );
    }

    fn asking(&self, places: &[FilePlace]) -> Asker {
        let overlaps = |(folder, name): &FilePlace| {
            self.names
                .contains(&(*folder, depaper_database::path_key(name)))
        };
        if self.notes == 0 || self.attempt.is_nil() || places.iter().any(overlaps) {
            Asker::Nobody
        } else {
            Asker::Restoring {
                attempt: self.attempt,
                first: -i64::try_from(self.notes).unwrap_or(i64::MAX),
            }
        }
    }
}

impl Restore {
    /// `export` is the file that says that the export is there: its manifest, or the ZIP file.
    pub fn new(
        archive: &Archive,
        media: MediaStore,
        old_files: OldFiles,
        source: ExportSource,
        export: PathBuf,
        zip_checksum: Option<String>,
    ) -> Self {
        Self {
            archive: archive.clone(),
            noted: InterruptedRestores::new(archive, media, old_files),
            source,
            export,
            zip_checksum,
        }
    }

    /// The database for the records.
    pub fn database(&self) -> &Database {
        &self.noted.database
    }

    /// Does the work if no other import of an export runs, and otherwise returns nothing. After
    /// an error, remove only copies that still have a verified source.
    ///
    /// # Errors
    ///
    /// The one of the work, or the database does not answer.
    pub async fn alone<T, E: From<Error>>(
        &self,
        work: impl AsyncFnOnce(&mut Restored) -> Result<T, E>,
    ) -> Result<Option<T>, E> {
        let all = async {
            // An earlier import can have ended in the middle.
            self.noted.remove_noted(Unsure::Forget, None).await?;
            let mut restored = Restored {
                attempt: uuid::Uuid::new_v4(),
                ..Restored::default()
            };
            let result = work(&mut restored).await;
            if result.is_err()
                && let Err(error) = self
                    .noted
                    .remove_noted(Unsure::Forget, Some(restored.attempt))
                    .await
            {
                tracing::warn!(
                    "cannot remove the files of this import now, so call the command again later: \
                     {}",
                    reasons(&error)
                );
            }
            result
        };
        let done = Presence::alone(self.database(), RESTORE, all).await;
        done.map_err(|error| E::from(error.into()))?.transpose()
    }

    /// Looks whether all of these files are in the export and can get their places, and returns
    /// their size in bytes. This changes nothing.
    pub async fn check(&self, versions: &[RestoredFiles]) -> Result<u64, Error> {
        let mut size = 0;
        for portion in versions.chunks(PORTION) {
            let files: Vec<_> = portion.iter().flat_map(|one| &one.files).cloned().collect();
            let lock = Arc::new(self.noted.lock().await?);
            self.expect_free(&lock, &files, None).await?;
            let this = self.clone();
            size += blocking(move || {
                files.iter().try_fold(0, |size, file| {
                    let Some(opened) = this.open(file)? else {
                        return Ok(size);
                    };
                    let free = this.noted.media.check_free(file.folder, &file.to);
                    free.map_err(|source| RestoreError::place(file, source))?;
                    Ok::<_, RestoreError>(size + opened.size)
                })
            })
            .await?;
        }
        Ok(size)
    }

    /// Whether the disk of the media folder has room for so many bytes. Nobody can promise it,
    /// because others write there too.
    pub fn check_space(&self, wanted: u64) -> Result<(), Error> {
        let free = free_space(&self.noted.media.folder(Folder::Originals))?;
        match free < wanted {
            true => Err(RestoreError::NoRoom { wanted, free }.into()),
            false => Ok(()),
        }
    }

    /// Copies the files to their places, and compares them with their records.
    pub async fn store(
        &self,
        restored: &mut Restored,
        versions: &[RestoredFiles],
    ) -> Result<(), Error> {
        for portion in versions.chunks(PORTION) {
            let begin = *restored.last_turn.get_or_insert_with(Instant::now);
            if begin.elapsed() > TURN {
                // Whoever waits for the lock looks for it now and then.
                tokio::time::sleep(LOCK_RETRY * 2).await;
                restored.last_turn = Some(Instant::now());
            }
            self.store_portion(restored, portion).await?;
        }
        Ok(())
    }

    async fn store_portion(
        &self,
        restored: &mut Restored,
        portion: &[RestoredFiles],
    ) -> Result<(), Error> {
        let mut left_out = Vec::new();
        let mut files = Vec::new();
        for one in portion {
            files.extend(one.files.iter().map(|file| (one.version, file.clone())));
            let folders = one.left_out.iter();
            left_out.extend(folders.filter_map(|folder| Some((one.version?, *folder))));
        }
        let lock = Arc::new(self.noted.lock().await?);
        let names: Vec<_> = files.iter().map(|(_, file)| file.clone()).collect();
        self.expect_free(&lock, &names, Some(restored)).await?;
        // A failed copy can remove an empty subfolder that another worker
        // just opened. The media roots themselves always stay in place.
        let limit = if files.iter().any(|(_, file)| file.to.contains('/')) {
            1
        } else {
            COPIES_AT_ONCE
        };
        // Only the private copies can overlap. Wait for every worker in the
        // group, even after an error, and examine its results in input order.
        let mut copies = files.into_iter().map(|(version, file)| {
            let (this, own_lock) = (self.clone(), Arc::clone(&lock));
            blocking(move || {
                this.prepare(&own_lock, &file)
                    .map(|ready| (version, file, ready))
            })
        });
        let mut done = Vec::with_capacity(copies.len());
        while copies.len() > 0 {
            let group = join_all(copies.by_ref().take(limit)).await;
            let failed = group.iter().any(Result::is_err);
            done.extend(group);
            if failed {
                break;
            }
        }
        // On error, dropping temporary files also does disk I/O.
        let (prepared, without) = blocking(move || {
            let (mut prepared, mut without) = (Vec::new(), Vec::new());
            for result in done {
                let (version, file, ready) = result?;
                match ready {
                    Some(ready) => prepared.push((version, ready, file.from)),
                    None => without.extend(version.map(|version| (version, file.folder))),
                }
            }
            Ok::<_, Error>((prepared, without))
        })
        .await?;
        restored.without_thumbnail += without.len();
        left_out.extend(without);
        let note = ExportNote {
            attempt: restored.attempt,
            export: self.export.clone(),
            zip_checksum: self.zip_checksum.clone(),
            files: prepared
                .iter()
                .map(|(version, (file, own), from)| {
                    (
                        own.clone(),
                        *version,
                        file.stored().sha256.clone(),
                        from.clone(),
                    )
                })
                .collect(),
            left_out,
        };
        let number = -i64::try_from(restored.notes + 1).unwrap_or(i64::MAX);
        note.write(&mut self.database().writer().await?, number)
            .await?;
        restored.recorded(&note);
        restored.files += prepared.len();
        blocking(move || {
            let files = prepared.into_iter().map(|(_, (file, _), _)| file).collect();
            lock.keep_recorded(files)
        })
        .await?;
        Ok(())
    }

    /// The result is nothing for a thumbnail that is missing. Depaper can draw it again.
    fn open(&self, file: &RestoredFile) -> Result<Option<ExportedContent>, RestoreError> {
        match self.source.open(&file.from) {
            Ok(opened) => Ok(Some(opened)),
            Err(StorageError::Missing { .. }) if file.folder == Folder::Thumbnails => Ok(None),
            Err(source) => Err(RestoreError::unreadable(file, source)),
        }
    }

    /// Copies a file, which has a temporary name then. The result is nothing for a thumbnail
    /// that is missing.
    fn prepare(
        &self,
        lock: &MediaLock,
        file: &RestoredFile,
    ) -> Result<Option<(PreparedFile, OwnFile)>, Error> {
        let Some(mut opened) = self.open(file)? else {
            return Ok(None);
        };
        let prepared = lock.prepare(file.folder, &file.to, &mut opened.file, opened.modified);
        let prepared = prepared.map_err(|source| match source {
            StorageError::ReadSource(_) => RestoreError::unreadable(file, source),
            source => RestoreError::place(file, source),
        })?;
        let sum = &prepared.stored().sha256;
        if file.checksum.as_ref().is_some_and(|wanted| wanted != sum) {
            return Err(RestoreError::Content(file.what.clone()).into());
        }
        let metadata = prepared.metadata();
        let metadata = metadata.map_err(|source| RestoreError::place(file, source))?;
        let own = OwnFile {
            folder: file.folder,
            name: file.to.clone(),
            identity: Identity::of(&metadata),
        };
        Ok(Some((prepared, own)))
    }

    /// Whoever gives a file a name takes one that nothing knows.
    async fn expect_free(
        &self,
        lock: &Arc<MediaLock>,
        files: &[RestoredFile],
        restored: Option<&Restored>,
    ) -> Result<(), Error> {
        let places: Vec<_> = files.iter().map(RestoredFile::place).collect();
        let asker = restored.map_or(Asker::Nobody, |saved| saved.asking(&places));
        let holders = self.noted.holders(lock, asker, &places).await?;
        let Some(place) = holders.first() else {
            return Ok(());
        };
        let file = files.iter().find(|file| file.place() == *place);
        let what = file.map_or_else(|| "a file of the export".into(), |file| file.what.clone());
        Err(RestoreError::Taken(what).into())
    }

    /// The last work in the transaction that has created the documents: the files belong to them
    /// now.
    pub async fn finish(
        &self,
        restored: &Restored,
        transaction: &mut Transaction,
        bundles: &[i64],
    ) -> Result<(), Error> {
        self.archive.seal_configuration_in(transaction).await?;
        self.archive.seal_restored_accounts(transaction).await?;
        self.archive.seal_restored_workflows(transaction).await?;
        if crate::bundle::packing_any(transaction, bundles).await? {
            return Err(RestoreError::Packing.into());
        }
        let numbers = ExportNote::numbers(transaction).await?;
        if numbers.len() != restored.notes {
            return Err(RestoreError::NotesLost.into());
        }
        for number in numbers {
            let note = ExportNote::of(transaction, number).await?;
            let note = note
                .filter(|note| note.attempt == restored.attempt)
                .ok_or(RestoreError::NotesLost)?;
            write_identities(transaction, note).await?;
            delete_note(transaction, number).await?;
        }
        // A records-only restore can also change the fields of documents already
        // here. Refresh the whole index and keep each stamp increasing.
        let documents = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new("depaper_documents"))
            .take();
        update_later(transaction, documents).await
    }

    /// Whether this archive has a document, also one in the trash.
    pub async fn has_documents(&self) -> Result<bool, Error> {
        let one = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new("depaper_documents"))
            .limit(1)
            .take();
        let mut connection = self.database().connection().await?;
        let one: Option<(i64,)> = connection.fetch_optional(&one).await?;
        Ok(one.is_some())
    }
}

impl InterruptedRestores {
    /// Before startup, account for original files in an otherwise empty
    /// installation. Never remove anything here. Recovery will take the
    /// media lock and repeat the checks before removing any copies.
    pub async fn verified_originals(
        snapshot: &mut depaper_database::Snapshot,
        media: &MediaStore,
        export: &Path,
    ) -> Result<HashSet<(String, Identity)>, depaper_database::Error> {
        let query = "SELECT note FROM depaper_unfinished_imports WHERE task_id < 0";
        let mut rows = snapshot.rows::<(String,)>(query.into());
        let mut verified = VerifiedZip::default();
        let mut copies = HashSet::new();
        let mut attempt = None;
        while let Some((text,)) = rows.try_next().await? {
            let Some(note) = ExportNote::read(&text) else {
                return Ok(HashSet::new());
            };
            if note.export != export || *attempt.get_or_insert(note.attempt) != note.attempt {
                return Ok(HashSet::new());
            }
            let store = media.clone();
            let check = blocking(move || {
                if !verified.still_backed_up(&note) {
                    return None;
                }
                for (file, _, checksum, _) in note.files {
                    if file.folder != Folder::Originals || !file.is_there(&store).ok()? {
                        continue;
                    }
                    if store.checksum(file.folder, &file.name).ok()?.sha256 != checksum {
                        return None;
                    }
                    // Storage ignores redundant separators and current-directory
                    // components. A directory listing never contains them.
                    let name = file
                        .name
                        .split('/')
                        .filter(|part| !["", "."].contains(part))
                        .collect::<Vec<_>>()
                        .join("/");
                    copies.insert((depaper_database::folded_path(&name), file.identity));
                }
                Some((verified, copies))
            })
            .await;
            let Some(checked) = check else {
                return Ok(HashSet::new());
            };
            (verified, copies) = checked;
        }
        Ok(copies)
    }

    pub fn new(archive: &Archive, media: MediaStore, old_files: OldFiles) -> Self {
        Self {
            database: archive.database().clone(),
            media,
            old_files,
        }
    }

    /// The start of the server removes these files, unless an import still works.
    pub async fn remove(&self) -> Result<(), Error> {
        if self.numbers().await?.is_empty() {
            return Ok(());
        }
        let remove = self.remove_noted(Unsure::Wait, None);
        Presence::alone(&self.database, RESTORE, remove).await?;
        Ok(())
    }

    async fn numbers(&self) -> Result<Vec<i64>, Error> {
        Ok(ExportNote::numbers(&mut self.database.connection().await?).await?)
    }

    async fn lock(&self) -> Result<MediaLock, Error> {
        let media = self.media.clone();
        Ok(blocking(move || media.lock(LOCK_LIMIT)).await?)
    }

    /// Something else can know the names of these files.
    async fn holders(
        &self,
        lock: &Arc<MediaLock>,
        asker: Asker,
        places: &[FilePlace],
    ) -> Result<Vec<FilePlace>, Error> {
        let question = Question {
            lock,
            asker,
            old: OldNames::Ask(Some(&self.old_files)),
        };
        let holders = question.holders(&self.database, places).await?;
        Ok(holders.into_iter().map(|(_, place)| place).collect())
    }

    /// Deletes the files of an import that has not come to its end.
    async fn remove_noted(&self, unsure: Unsure, attempt: Option<uuid::Uuid>) -> Result<(), Error> {
        let mut verified = VerifiedZip::default();
        for number in self.numbers().await? {
            if !self
                .remove_files_of(number, unsure, attempt, &mut verified)
                .await?
            {
                break;
            }
        }
        Ok(())
    }

    /// Returns whether to go on with the next note.
    async fn remove_files_of(
        &self,
        number: i64,
        unsure: Unsure,
        attempt: Option<uuid::Uuid>,
        verified: &mut VerifiedZip,
    ) -> Result<bool, Error> {
        let lock = Arc::new(self.lock().await?);
        // Keep the row until this cleanup or the final restore transaction wins.
        let mut transaction = self.database.begin().await?;
        let note = ExportNote::of(&mut transaction, number).await?;
        if let Some(own) = attempt
            && note.as_ref().is_none_or(|note| note.attempt != own)
        {
            return Ok(true);
        }
        let Some(note) = note else {
            tracing::warn!(
                "cannot read a note about the files of an interrupted import, so they stay in the \
                 media folder without a document"
            );
            delete_note(&mut transaction, number).await?;
            transaction.commit().await?;
            return Ok(true);
        };
        let mut seen = verified.clone();
        let (safe, note, seen) = blocking(move || (seen.still_backed_up(&note), note, seen)).await;
        *verified = seen;
        // Without the export, one of them can be the last copy: the database is perhaps an old
        // backup, and does not know the documents yet.
        if safe {
            let places: Vec<_> = note.files.iter().map(|(file, ..)| file.place()).collect();
            let known = self.holders(&lock, Asker::Import(number), &places).await?;
            let known: HashSet<_> = known.into_iter().collect();
            let (media, lock) = (self.media.clone(), Arc::clone(&lock));
            blocking(move || {
                note.files.iter().try_for_each(|(file, _, checksum, _)| {
                    file.delete_restored(&media, &lock, &known, checksum)
                })
            })
            .await?;
        } else if unsure == Unsure::Wait {
            tracing::warn!(
                "cannot verify all files of the interrupted import against {}. The server keeps the copies in the media folder. Restore the original backup before retrying",
                escaped(note.export.display())
            );
            return Ok(false);
        } else {
            let files: Vec<_> = note.files.into_iter().map(|(file, ..)| file).collect();
            tracing::warn!(
                "cannot verify the contents of the interrupted import against {}. Keeping {} in the media folder without a document, for example {}",
                escaped(note.export.display()),
                crate::counted(files.len(), "file"),
                shown(&files)
            );
        }
        delete_note(&mut transaction, number).await?;
        transaction.commit().await?;
        Ok(true)
    }
}

/// Remember a verified ZIP for the rest of this cleanup, while its identity stays the same.
#[derive(Clone, Default)]
struct VerifiedZip(Option<(PathBuf, Identity, String)>);

impl VerifiedZip {
    fn still_backed_up(&mut self, note: &ExportNote) -> bool {
        let Some(parent) = note.export.parent() else {
            return false;
        };
        let Some(name) = note.export.file_name().and_then(|name| name.to_str()) else {
            return false;
        };
        let source = ExportSource::new(parent);
        let Ok(mut backup) = source.open(name) else {
            return false;
        };
        let Some(expected) = &note.zip_checksum else {
            if name != "manifest.json" {
                return false;
            }
            return note.files.iter().all(|(_, _, checksum, from)| {
                let Ok(mut file) = source.open(from) else {
                    return false;
                };
                depaper_storage::StoredFile::copy_from(&mut file.file, &mut std::io::sink())
                    .is_ok_and(|stored| stored.sha256 == *checksum)
            });
        };
        let Ok(meta) = backup.file.metadata() else {
            return false;
        };
        let id = Identity::of(&meta);
        if self.0.as_ref().is_some_and(|(path, known, checksum)| {
            path == &note.export && *known == id && checksum == expected
        }) {
            return true;
        }
        let Ok(stored) =
            depaper_storage::StoredFile::copy_from(&mut backup.file, &mut std::io::sink())
        else {
            return false;
        };
        if stored.sha256 != *expected
            || !backup
                .file
                .metadata()
                .is_ok_and(|after| Identity::of(&after) == id)
        {
            return false;
        }
        self.0 = Some((note.export.clone(), id, stored.sha256));
        true
    }
}

/// What to do with files whose export is not there. One of them can be the last copy.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unsure {
    /// Somebody who sees the export has to decide.
    Wait,
    /// They stay, and the note goes.
    Forget,
}

/// Some names for a message. Those of share links are secrets.
fn shown(files: &[OwnFile]) -> String {
    let files = files
        .iter()
        .filter(|file| file.folder != Folder::ShareLinkBundles);
    let names = files.map(|file| escaped(format!("{}/{}", file.folder.path(), file.name)));
    let names = names.take(NAMED).map(|name| name.to_string());
    names.collect::<Vec<_>>().join(", ")
}

/// Notes at the versions which files they have, and which ones the export left out.
async fn write_identities(connection: &mut Connection, note: ExportNote) -> Result<(), Error> {
    #[derive(Default)]
    struct Row {
        original: Option<String>,
        archive: Option<String>,
        thumbnail: Option<String>,
        thumbnail_checksum: Option<String>,
    }
    let mut rows: BTreeMap<i64, Row> = BTreeMap::new();
    for (file, version, checksum, _) in note.files {
        let Some(version) = version else { continue };
        let row = rows.entry(version).or_default();
        let identity = Some(file.identity.as_str().to_owned());
        match file.folder {
            Folder::Originals => row.original = identity,
            Folder::ArchiveFiles => row.archive = identity,
            Folder::Thumbnails => {
                (row.thumbnail, row.thumbnail_checksum) = (identity, Some(checksum));
            }
            _ => {}
        }
    }
    let with_thumbnail: Vec<_> = rows
        .iter()
        .filter(|(_, row)| row.thumbnail.is_some())
        .map(|(id, _)| *id)
        .collect();
    if !rows.is_empty() {
        let columns = [
            "file_id",
            "original",
            "archive",
            "thumbnail",
            "thumbnail_checksum",
        ];
        let mut insert = Query::insert();
        insert
            .into_table(Alias::new("depaper_file_identities"))
            .columns(columns.map(Alias::new));
        for (id, row) in rows {
            let texts = [
                row.original,
                row.archive,
                row.thumbnail,
                row.thumbnail_checksum,
            ];
            let texts = texts.map(|text| Expr::value(Value::from(text)));
            insert.values_panic([Expr::value(id)].into_iter().chain(texts));
        }
        connection.execute(&insert).await?;
    }
    let files = || {
        let mut update = Query::update();
        update.table(Alias::new("depaper_document_files"));
        update
    };
    if !with_thumbnail.is_empty() {
        let mut update = files();
        update
            .value(Alias::new("has_own_thumbnail"), true)
            .and_where(Expr::col(Alias::new("id")).is_in(with_thumbnail));
        connection.execute(&update).await?;
    }
    let mut lost: BTreeMap<i64, Vec<&str>> = BTreeMap::new();
    for (id, folder) in note.left_out {
        let name = match folder {
            Folder::ArchiveFiles => "archive",
            Folder::Thumbnails => "thumbnail",
            _ => continue,
        };
        lost.entry(id).or_default().push(name);
    }
    for (id, names) in lost {
        let mut update = files();
        update
            .value(Alias::new("lost_files"), names.join(","))
            .value(Alias::new("loss_is_known"), true)
            .and_where(Expr::col(Alias::new("id")).eq(id));
        connection.execute(&update).await?;
    }
    Ok(())
}

impl RestoreError {
    fn unreadable(file: &RestoredFile, source: StorageError) -> Self {
        let what = file.what.clone();
        if file.folder == Folder::ShareLinkBundles {
            return Self::Bundle(what);
        }
        Self::Unreadable { what, source }
    }

    fn place(file: &RestoredFile, source: StorageError) -> Self {
        let what = file.what.clone();
        if file.folder == Folder::ShareLinkBundles {
            return Self::Bundle(what);
        }
        Self::Place { what, source }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_disjoint_batch_can_use_the_shorter_lookup() {
        let attempt = uuid::Uuid::new_v4();
        let mut restored = Restored {
            attempt,
            ..Restored::default()
        };
        let original = |name: &str| (Folder::Originals, name.to_owned());
        let file = OwnFile {
            folder: Folder::Originals,
            name: "Résumé.pdf".into(),
            identity: Identity::from_text("4-5-6.7"),
        };
        let note = ExportNote {
            attempt,
            export: "/backup".into(),
            zip_checksum: None,
            files: vec![(file, Some(1), "ab".into(), "1.pdf".into())],
            left_out: Vec::new(),
        };

        assert_eq!(restored.asking(&[original("next.pdf")]), Asker::Nobody);
        restored.recorded(&note);
        let short = Asker::Restoring { attempt, first: -1 };
        assert_eq!(restored.asking(&[original("next.pdf")]), short);
        assert_eq!(
            restored.asking(&[(Folder::ArchiveFiles, "Résumé.pdf".into())]),
            short
        );
        for name in ["Résumé.pdf", "RÉSUMÉ.PDF", "re\u{301}sume\u{301}.pdf"] {
            assert_eq!(
                restored.asking(&[original("next.pdf"), original(name)]),
                Asker::Nobody
            );
        }
    }
}
