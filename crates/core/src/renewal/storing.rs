//! The second part of the work: the document gets its new files.
//!
//! 1. A note says that the new files belong to nobody.
//! 2. The files get their names. The new thumbnail waits beside the old one.
//! 3. One transaction gives the document its new text and files, and writes the end of
//!    the task. The note has the old archive file and the new thumbnail from then on.
//! 4. The thumbnail takes the place of the old one, and the old archive file goes.
//!
//! After an interruption, whoever comes next does what the note says: before step 3
//! the new files go, and after it step 4 happens. `trash` does this.

use std::fs::File;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use depaper_processing::ArchiveFile;
use depaper_storage::{
    Error as StorageError, Folder, Identity, MediaLock, PreparedFile, default_name, extension,
    new_thumbnail_name,
};
use depaper_tasks::Outcome;

use super::reading::Reading;
use super::{Caller, Renewals, Trouble};
use crate::document::holders::{Asker, OldNames, Question};
use crate::document::naming::NoName;
use crate::document::renewed::{Renewed, Written, current_version};
use crate::import::{blocking, is_about_the_name, outcome};
use crate::label::lock_these;
use crate::trash::{NewFile, begin_renewal};
use crate::{Actor, Error, StoredVersion, escaped, reasons};

/// Files that are complete and do not have their names yet.
#[derive(Default)]
struct Prepared {
    files: Vec<PreparedFile>,
    archive: Option<NewFile>,
    thumbnail: Option<NewFile>,
}

impl Prepared {
    fn add(
        &mut self,
        file: PreparedFile,
        folder: Folder,
        path: String,
    ) -> Result<NewFile, StorageError> {
        let new = NewFile {
            folder,
            path,
            identity: Identity::of(&file.metadata()?),
            checksum: file.stored().sha256.clone(),
        };
        self.files.push(file);
        Ok(new)
    }

    fn noted(&self) -> Vec<NewFile> {
        let files = [&self.archive, &self.thumbnail];
        files.into_iter().flatten().cloned().collect()
    }
}

/// Copies the files into the media folder, with temporary names.
fn prepare(
    lock: &MediaLock,
    version: i64,
    archive: Option<(&ArchiveFile, String)>,
    thumbnail: Option<&[u8]>,
) -> Result<Prepared, StorageError> {
    let mut prepared = Prepared::default();
    if let Some((archive, name)) = archive {
        let mut source = File::open(archive).map_err(StorageError::ReadSource)?;
        let file = lock.prepare(Folder::ArchiveFiles, &name, &mut source, None)?;
        prepared.archive = Some(prepared.add(file, Folder::ArchiveFiles, name)?);
    }
    if let Some(mut thumbnail) = thumbnail {
        let name = new_thumbnail_name(version);
        // Whoever has the lock has ended the work of everybody before.
        match lock.delete(Folder::Thumbnails, &name) {
            Ok(()) | Err(StorageError::Missing { .. }) => {}
            Err(error) => return Err(error),
        }
        let file = lock.prepare(Folder::Thumbnails, &name, &mut thumbnail, None)?;
        prepared.thumbnail = Some(prepared.add(file, Folder::Thumbnails, name)?);
    }
    Ok(prepared)
}

impl Renewals {
    pub(super) async fn store(
        &self,
        caller: Caller<'_>,
        reading: Reading,
    ) -> Result<Outcome, Trouble> {
        let (document, version) = (reading.version.document_id, reading.version.id);
        let lock = self.imports.wait_for_lock(caller.stop()).await;
        let lock = Arc::new(lock.map_err(Trouble::of_storage)?);
        // An earlier reading can have left something, and it is about the same files.
        self.trash.end_renewal(&lock, version).await;
        let reading = Arc::new(self.look_again(caller, reading).await?);
        let outcome = outcome(document, &reading.missing);
        let stored = self.store_locked(caller, &lock, &reading, &outcome).await;
        // After a success, this gives the thumbnail its place and removes the old
        // archive file. After a failure, it removes the new files.
        self.trash.end_renewal(&lock, version).await;
        drop(lock);
        let archive = self.imports.archive();
        archive.ring();
        stored?;
        archive.follow_names_of(document);
        tracing::info!(document, "read a document again");
        Ok(outcome)
    }

    /// Whether the document is still the one that was read. Somebody could change it
    /// while the engines worked. Its files can have other names.
    async fn look_again(
        &self,
        caller: Caller<'_>,
        mut reading: Reading,
    ) -> Result<Reading, Trouble> {
        let (document, version) = (reading.version.document_id, reading.version.id);
        let archive = self.imports.archive();
        let now = self.persist(caller, document, || async {
            let mut connection = archive.database().connection().await?;
            let current = current_version(&mut connection, document).await?;
            drop(connection);
            match current {
                None => Ok(None),
                Some(current) if current != version => Ok(Some(None)),
                Some(_) => {
                    let system = Actor::system();
                    let again = archive.stored_again(&system, &reading.version).await?;
                    Ok(Some(Some(again)))
                }
            }
        });
        let now: StoredVersion = match now.await? {
            None => return Err(Trouble::NotThere),
            Some(None) => return Err(superseded()),
            Some(Some(now)) => now,
        };
        let place = match reading.folder {
            Folder::ArchiveFiles => now.archive(),
            _ => Some(now.original()),
        };
        let Some(crate::Location::At(folder, path)) = place else {
            return Err(changed());
        };
        let (media, identity) = (self.imports.media().clone(), reading.identity.clone());
        let checksum = reading.checksum.clone();
        let is_same = blocking(move || {
            // A disk without second names gives a file a new number when it moves.
            media.identity(folder, &path).as_ref() == Some(&identity)
                || media
                    .read_identity(folder, &path)
                    .is_ok_and(|(_, found)| found == checksum)
        });
        if !is_same.await {
            return Err(changed());
        }
        reading.version = now;
        Ok(reading)
    }

    async fn store_locked(
        &self,
        caller: Caller<'_>,
        lock: &Arc<MediaLock>,
        reading: &Arc<Reading>,
        outcome: &Outcome,
    ) -> Result<(), Trouble> {
        let mut bases = bases(&reading.version).into_iter().peekable();
        let prepared = loop {
            let Some(base) = bases.next() else {
                unreachable!("there is always a default name");
            };
            let is_last = bases.peek().is_none();
            let error = match self.try_to_keep(caller, lock, reading, &base).await? {
                Ok(prepared) => break prepared,
                Err(error) => error,
            };
            if is_last || !is_about_the_name(&error) {
                return Err(match error {
                    NoName::Storage(error) => Trouble::of_storage(error),
                    error => Trouble::of_server(&format!(
                        "Depaper finds no name for the archive file: {error}."
                    )),
                });
            }
            tracing::warn!(
                document = reading.version.document_id,
                "the archive file cannot have the name {}, so it gets its default name: {}",
                escaped(&base),
                reasons(&error)
            );
        };
        let renewed = Renewed {
            document: reading.version.document_id,
            version: reading.version.id,
            text: reading.text.clone(),
            barcodes: reading.barcodes.clone(),
            old_text: reading.old_text.clone(),
            page_count: reading.page_count,
            archive: prepared.archive,
            thumbnail: prepared.thumbnail,
        };
        self.commit(caller, &renewed, outcome).await
    }

    /// Gives the files their names. Without a success, the note has the ones that are
    /// there, and the caller removes them.
    async fn try_to_keep(
        &self,
        caller: Caller<'_>,
        lock: &Arc<MediaLock>,
        reading: &Arc<Reading>,
        base: &str,
    ) -> Result<Result<Prepared, NoName>, Trouble> {
        let (document, version) = (reading.version.document_id, reading.version.id);
        let database = self.imports.archive().database();
        let name = match &reading.archive {
            None => None,
            Some(_) => {
                let old_files = self.imports.settings().old_files.as_ref();
                let name = self.persist(caller, document, || async {
                    let question = Question {
                        lock,
                        asker: Asker::Nobody,
                        old: OldNames::Ask(old_files),
                    };
                    question.free_archive_name(database, base).await
                });
                match name.await? {
                    Ok(name) => Some(name),
                    Err(error) => return Ok(Err(error)),
                }
            }
        };
        let mut prepared = {
            let (lock, reading) = (Arc::clone(lock), Arc::clone(reading));
            let prepared = blocking(move || {
                let archive = reading.archive.as_ref().zip(name);
                prepare(&lock, version, archive, reading.thumbnail.as_deref())
            });
            match prepared.await {
                Ok(prepared) => prepared,
                Err(error) => return Ok(Err(error.into())),
            }
        };
        let files = prepared.noted();
        if files.is_empty() {
            return Ok(Ok(prepared));
        }
        // The note comes before the names. Otherwise nobody could say later whose
        // files these are.
        let is_there = self.persist(caller, document, || async {
            let mut transaction = database.begin().await?;
            lock_these(&mut transaction, &[document]).await?;
            if current_version(&mut transaction, document).await? != Some(version) {
                return Ok(false);
            }
            begin_renewal(&mut transaction, version, &files).await?;
            transaction.commit().await?;
            Ok(true)
        });
        if !is_there.await? {
            return Err(changed());
        }
        let complete = std::mem::take(&mut prepared.files);
        let lock_of_files = Arc::clone(lock);
        let kept = blocking(move || {
            for file in complete {
                file.keep(&lock_of_files)?;
            }
            Ok::<_, StorageError>(())
        });
        if let Err(error) = kept.await {
            self.trash.end_renewal(lock, version).await;
            return Ok(Err(error.into()));
        }
        Ok(Ok(prepared))
    }

    /// After it, the document has the new files for good.
    async fn commit(
        &self,
        caller: Caller<'_>,
        renewed: &Renewed,
        outcome: &Outcome,
    ) -> Result<(), Trouble> {
        let archive = self.imports.archive();
        let is_unclear = AtomicBool::new(false);
        let written = self.persist(caller, renewed.document, || async {
            let mut transaction = archive.database().begin().await?;
            // Nobody else can write these files, so they say whether an earlier commit
            // happened whose answer was lost.
            lock_these(&mut transaction, &[renewed.document]).await?;
            if is_unclear.load(Ordering::Relaxed) {
                let is_done = match caller {
                    Caller::Task(task, _) => task.has_succeeded(&mut transaction).await?,
                    Caller::Command(_) => renewed.is_written(&mut transaction).await?,
                };
                if is_done {
                    return Ok(Written::Done);
                }
                is_unclear.store(false, Ordering::Relaxed);
            }
            let system = Actor::system();
            let mut change = archive.change(&mut transaction, &system);
            let task = match caller {
                Caller::Task(task, _) => Some((task, outcome)),
                Caller::Command(_) => None,
            };
            let written = renewed.write(&mut change, task).await?;
            if written == Written::Done {
                is_unclear.store(true, Ordering::Relaxed);
                transaction.commit().await?;
            }
            Ok::<_, Error>(written)
        });
        match written.await? {
            Written::Done => Ok(()),
            Written::NotCurrent => Err(changed()),
            Written::Corrected => Err(Trouble::of_document(
                "Somebody has written another text while Depaper read the document, and that one \
                 is newer.",
            )),
            Written::Lost => Err(Trouble::Stopped),
        }
    }
}

/// The names for a new archive file, without their ending. The old one still has the
/// best name, so the new one gets a number behind it for a moment.
fn bases(version: &StoredVersion) -> Vec<String> {
    let own = match version.archive_name() {
        Some(name) => without(name, ".pdf"),
        None => without(
            version.original_name(),
            &extension(&version.mime_type, false),
        ),
    };
    let default = default_name(version.id, "");
    match own == default {
        true => vec![default],
        false => vec![own, default],
    }
}

fn without(name: String, end: &str) -> String {
    match name.strip_suffix(end) {
        Some(base) if !base.is_empty() && !base.ends_with('/') => base.into(),
        _ => name,
    }
}

fn superseded() -> Trouble {
    Trouble::of_document(
        "It got a new version meanwhile, and Depaper has read that one at its import.",
    )
}

fn changed() -> Trouble {
    Trouble::of_document("Somebody changed the document or its file while Depaper read it.")
}
