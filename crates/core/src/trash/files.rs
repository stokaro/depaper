//! The files that have to go. The notes say which ones they are, see
//! [`super::notes`].
//!
//! Everything here can run again after a crash at any place. Before the first
//! file of a version goes, its note says which files are there and which name the
//! original gets. So the next run knows that a file is gone because of this
//! work, and a second copy never appears.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use depaper_database::counted;
use depaper_database::sea_query::{Alias, Expr, Query};
use depaper_storage::{
    Error as StorageError, Folder, Identity, LOCK_LIMIT, MediaLock, MediaStore, TrashFolder,
};

use super::notes::{self, Note, NotedFile};
use super::{FilePlace, Inner, Trash};
use crate::document::holders::{Asker, Holder, OldNames, Question};
use crate::document::parts::FILES;
use crate::import::blocking;
use crate::persistence::concerns_all;
use crate::{Error, reasons};

/// For how many versions one turn has the lock of the media folder. An import
/// can store its files between two turns.
const PORTION: usize = 50;

/// What a look at one file has found.
enum Seen {
    /// The file of the removed version.
    Own(Identity),
    /// Nothing is there.
    Missing,
    /// The file of somebody else.
    Other,
    /// Nobody knows. The file stays, and a later run looks again.
    Unknown(StorageError),
}

/// What a run knows about the media folder.
#[derive(Default)]
struct MediaFolder {
    is_mounted: bool,
    /// Whether the run has looked for the first original.
    has_looked: bool,
}

/// What a run has seen until now.
#[derive(Default)]
pub(super) struct Run {
    folder: MediaFolder,
    /// The versions whose files wait for the end of the old database, and whose
    /// notes have said so before.
    waiting: BTreeSet<i64>,
    /// An export reads the files, so all of them stay for now.
    pub is_exported: bool,
}

/// Files that must stay, whatever a note says.
struct Kept {
    /// The old database names them.
    old: HashSet<FilePlace>,
    /// Something else knows them: a document that is there, or an import.
    in_use: HashSet<FilePlace>,
    /// Something else knows almost the same name, and the folder cannot say
    /// whether both are one file.
    in_doubt: HashSet<FilePlace>,
    /// These versions are there, or there again.
    versions: BTreeSet<i64>,
}

impl NotedFile {
    fn shown(&self, media: &MediaStore) -> String {
        let path = media.folder(self.folder.folder()).join(&self.path);
        depaper_database::escaped(path.display())
    }

    /// Only a file that Depaper knows goes, in every installation. Another one
    /// can be at the place: from an old installation, from an administrator, or
    /// because the server has got the media folder of another archive. In a copy
    /// of the right media folder, the numbers are different, and the content is
    /// the same.
    fn look(&self, media: &MediaStore) -> Seen {
        let found = match self.identity_in(media) {
            Err(StorageError::Missing { .. }) => return Seen::Missing,
            Err(error) => return Seen::Unknown(error),
            Ok(found) => found,
        };
        if self.is(&found) {
            return Seen::Own(found);
        }
        // Depaper notes the checksum of each file that it stores or takes over.
        // Without one, nobody can tell whose file this is.
        let Some(checksum) = &self.checksum else {
            return Seen::Other;
        };
        match media.read_identity(self.folder.folder(), &self.path) {
            Ok((read, content)) if read == found && content == *checksum => Seen::Own(found),
            Ok((read, _)) if read == found => Seen::Other,
            Ok(_) => Seen::Unknown(media.changed(self.folder.folder(), &self.path)),
            Err(error) => Seen::Unknown(error),
        }
    }

    fn identity_in(&self, media: &MediaStore) -> Result<Identity, StorageError> {
        let file = media.open_file(self.folder.folder(), &self.path)?;
        let metadata = file.metadata().map_err(|source| StorageError::Io {
            path: media.folder(self.folder.folder()).join(&self.path),
            source,
        })?;
        Ok(Identity::of(&metadata))
    }

    fn is_original(&self) -> bool {
        self.folder.folder() == Folder::Originals && !self.is_extra
    }

    /// Whether the file is not at its place, and Depaper has not removed it.
    fn is_lost(&self, seen: &Seen) -> bool {
        match seen {
            Seen::Missing => self.begun.is_none(),
            Seen::Other => true,
            Seen::Own(_) | Seen::Unknown(_) => false,
        }
    }

    /// Chooses the name in the folder for removed originals. An earlier run can
    /// have copied the file there already.
    fn choose_name(&mut self, media: &MediaStore, trash: &TrashFolder) -> Result<(), StorageError> {
        if let Some(name) = &self.new_name {
            let content = media.checksum(Folder::Originals, &self.path)?.sha256;
            if trash.has(name, &content)? != Some(false) {
                return Ok(());
            }
        }
        self.new_name = Some(trash.free_name(&self.path)?);
        Ok(())
    }

    /// Moves the original to the folder of the administrator, or deletes the
    /// file.
    fn remove(&self, lock: &MediaLock, trash: Option<&TrashFolder>) -> Result<(), StorageError> {
        let folder = self.folder.folder();
        let (Some(trash), Some(name), true) = (trash, &self.new_name, self.is_original()) else {
            return lock.delete(folder, &self.path);
        };
        match trash.take(lock, folder, &self.path, name) {
            Err(StorageError::AlreadyExists { path }) => {
                let content = lock.media().checksum(folder, &self.path)?.sha256;
                match trash.has(name, &content)? {
                    // The copy of an interrupted run.
                    Some(true) => lock.delete(folder, &self.path),
                    _ => Err(StorageError::AlreadyExists { path }),
                }
            }
            result => result,
        }
    }
}

/// A move of the files can have stopped at a moment when a file has only its
/// other name. Then this one is its place.
fn use_other_names(files: &mut [(NotedFile, Seen)]) {
    for index in 0..files.len() {
        let (file, seen) = &files[index];
        let folder = file.folder;
        if !file.is_extra || !matches!(seen, Seen::Own(_)) {
            continue;
        }
        let place = files
            .iter()
            .position(|(file, _)| file.folder == folder && !file.is_extra);
        // Without one, an earlier run has done its work.
        let Some(place) = place else {
            continue;
        };
        let (file, seen) = &files[place];
        if matches!(seen, Seen::Missing) && file.begun.is_none() {
            files[index].0.is_extra = false;
            files[place].0.is_extra = true;
        }
    }
    // The original comes first.
    files.sort_by_key(|(file, _)| !file.is_original());
}

/// Removes these files, the original first. The result has those that are still
/// there, and the reasons for the log.
fn remove_all(
    lock: &MediaLock,
    trash: Option<&TrashFolder>,
    owner: &str,
    files: Vec<NotedFile>,
) -> (Vec<NotedFile>, Vec<String>) {
    let (mut left, mut problems) = (Vec::new(), Vec::new());
    let mut files = files.into_iter();
    while let Some(file) = files.next() {
        let error = match file.remove(lock, trash) {
            Ok(()) | Err(StorageError::Missing { .. }) => continue,
            Err(error) => reasons(&error),
        };
        let path = file.shown(lock.media());
        let is_original = file.is_original();
        let new_path = trash.zip(file.new_name.as_ref()).filter(|_| is_original);
        let new_path = new_path.map(|(trash, name)| trash.path(name));
        left.push(file);
        let Some(new_path) = new_path else {
            problems.push(format!(
                "cannot delete {path} of a {owner}, and the server tries it again: {error}"
            ));
            continue;
        };
        let new_path = depaper_database::escaped(new_path.display());
        // Without the original, the other files are of no use to anybody. With
        // it, they are what is left of the document.
        left.extend(files);
        let stay = left[1..].iter().map(|file| file.shown(lock.media()));
        let stay: Vec<_> = stay.collect();
        problems.push(format!(
            "cannot move the original {path} of a removed document to {new_path}, so it stays, \
             and with it [{}]; the server tries it again: {error}",
            stay.join(", ")
        ));
        break;
    }
    (left, problems)
}

impl Trash {
    /// Names what is at the places of files that were lost before, or that
    /// somebody has replaced. It stays.
    pub(super) async fn name_lost(&self, files: Vec<NotedFile>) {
        let media = self.0.media.clone();
        let there = blocking(move || {
            let files = files.into_iter().filter(|file| {
                let found = file.identity_in(&media);
                !matches!(found, Err(StorageError::Missing { .. }))
            });
            files.map(|file| file.shown(&media)).collect::<Vec<_>>()
        });
        for path in there.await {
            tracing::warn!(
                "{path} stays, because the file of the removed document was lost or replaced \
                 before, and Depaper does not look at it again"
            );
        }
    }

    /// Does what the notes of these versions say, or all notes. The files that
    /// have to stay for now keep their notes, and the log says why.
    pub(super) async fn remove_files(&self, versions: Option<&[i64]>) {
        if versions.is_some_and(<[i64]>::is_empty) {
            return;
        }
        let _turn = self.0.turn.lock().await;
        match self.0.follow(versions).await {
            Ok(false) => {}
            Ok(true) => self.wait_for_export(),
            Err(error) => tracing::error!(
                "the files of removed documents stay for now, and the server tries it again at its \
                 next start and when it empties the trash: {}",
                reasons(&error)
            ),
        }
    }
}

impl Inner {
    /// The result says whether the files wait for the end of an export.
    async fn follow(&self, versions: Option<&[i64]>) -> Result<bool, Error> {
        let mut connection = self.archive.database().connection().await?;
        let notes = notes::read(&mut connection, versions).await?;
        if notes.is_empty() {
            return Ok(false);
        }
        drop(connection);
        if versions.is_none() {
            self.remove_unfinished_copies(&notes).await?;
        }
        let versions: Vec<_> = notes.iter().map(|note| note.version).collect();
        let mut run = Run::default();
        for portion in versions.chunks(PORTION) {
            // Without the lock, nobody can remove a file, whatever the reason is.
            let lock = self.lock().await?;
            let together = self.follow_these(&lock, portion, &mut run).await;
            drop(lock);
            if run.is_exported {
                return Ok(true);
            }
            let Err(error) = together else {
                continue;
            };
            if concerns_all(&self.archive, &error).await {
                return Err(error);
            }
            // One of them can be the reason, and the others need not wait for it.
            for version in portion {
                let lock = self.lock().await?;
                let alone = self.follow_these(&lock, &[*version], &mut run).await;
                drop(lock);
                let Err(error) = alone else {
                    continue;
                };
                if concerns_all(&self.archive, &error).await {
                    return Err(error);
                }
                tracing::error!(
                    "cannot end the work on the files of the removed version {version}, so its \
                     note stays, and the server goes on with the others; it tries it again at its \
                     next start and with the next run of the schedule: {}",
                    reasons(&error)
                );
            }
        }
        let waiting = run.waiting.len();
        if waiting > 0 {
            tracing::info!(
                "the files of {} that are gone or were read again wait, because the old database \
                 still names them; `depaper old-database report` lists them",
                counted(waiting, "version")
            );
        }
        Ok(run.is_exported)
    }

    /// Does what the notes of these versions say.
    pub(super) async fn follow_these(
        &self,
        lock: &Arc<MediaLock>,
        versions: &[i64],
        run: &mut Run,
    ) -> Result<(), Error> {
        let mut connection = self.archive.database().connection().await?;
        // Another server can have done the work until now.
        let notes = notes::read(&mut connection, Some(versions)).await?;
        drop(connection);
        // The old ones are in use until then.
        let mut notes = self.place_thumbnails(lock, notes).await?;
        // A document that was removed after the start of an export is still in it.
        let media = self.media.clone();
        run.is_exported = blocking(move || media.is_exported()).await?;
        if run.is_exported {
            return Ok(());
        }
        // Only the trash knows where a removed original goes.
        notes.retain(|note| note.renewal.is_some() || !self.only_renewals);
        let kept = self.kept(lock, &notes).await?;
        for note in notes {
            let (version, is_known) = (note.version, note.waits);
            let waits = self.finish_note(lock, note, &kept, &mut run.folder);
            if waits.await? && is_known {
                run.waiting.insert(version);
            }
        }
        Ok(())
    }

    async fn lock(&self) -> Result<Arc<MediaLock>, Error> {
        let media = self.media.clone();
        let lock = blocking(move || media.lock(LOCK_LIMIT)).await?;
        Ok(Arc::new(lock))
    }

    /// A copy to another disk that a crash has interrupted has a name of its
    /// own, and nobody else knows it.
    async fn remove_unfinished_copies(&self, notes: &[Note]) -> Result<(), Error> {
        let mut files = notes.iter().flat_map(|note| &note.files);
        let Some(trash) = self.folder.clone() else {
            return Ok(());
        };
        if files.all(|file| file.new_name.is_none()) {
            return Ok(());
        }
        let lock = self.lock().await?;
        if let Err(error) = blocking(move || trash.remove_leftovers(&lock)).await {
            tracing::warn!("cannot remove unfinished copies: {}", reasons(&error));
        }
        Ok(())
    }

    /// Finds the files of these notes that somebody else has.
    async fn kept(&self, lock: &Arc<MediaLock>, notes: &[Note]) -> Result<Kept, Error> {
        let files = notes.iter().flat_map(|note| &note.files);
        let places: Vec<_> = files.map(NotedFile::place).collect();
        let question = Question {
            lock,
            asker: Asker::Removal,
            old: OldNames::Ask(self.old_files.as_ref()),
        };
        let (mut old, mut in_use) = (HashSet::new(), HashSet::new());
        let (mut in_doubt, database) = (HashSet::new(), self.archive.database());
        for (holder, place, path) in question.holders_by_name(database, &places).await? {
            match holder {
                Holder::OldDatabase => old.insert(place),
                _ if place.1 == path => in_use.insert(place),
                _ => in_doubt.insert(place),
            };
        }
        let id = || Expr::col(Alias::new("id"));
        let versions: Vec<_> = notes.iter().map(|note| note.version).collect();
        let versions = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(FILES))
            .and_where(database.system().id_in_set(id(), &versions))
            .take();
        let mut connection = database.connection().await?;
        let versions: Vec<(i64,)> = connection.fetch_all(&versions).await?;
        Ok(Kept {
            old,
            in_use,
            in_doubt,
            versions: versions.into_iter().map(|(id,)| id).collect(),
        })
    }

    /// Removes the files of one version. The result says whether some of them
    /// wait for the end of the old database.
    async fn finish_note(
        &self,
        lock: &Arc<MediaLock>,
        mut note: Note,
        kept: &Kept,
        folder: &mut MediaFolder,
    ) -> Result<bool, Error> {
        let media = &self.media;
        let files = std::mem::take(&mut note.files);
        let owner = note.owner();
        if kept.versions.contains(&note.version) && note.renewal.is_none() {
            // Somebody has put an older database back, or has taken the old one
            // over again.
            tracing::warn!(
                "the version {} was removed and is there again, so its files stay",
                note.version
            );
            return self.save(&note).await.map(|_| false);
        }
        let (waiting, files): (Vec<_>, Vec<_>) = files
            .into_iter()
            .partition(|file| kept.old.contains(&file.place()));
        if !waiting.is_empty() && !note.waits {
            for file in &waiting {
                tracing::warn!(
                    "{} belongs to a {owner}, but the old database still names it, so it stays until \
                     the old database is gone",
                    file.shown(media)
                );
            }
        }
        note.waits = !waiting.is_empty();
        let waits = note.waits;
        note.files = waiting;

        let mut looked = {
            let (media, files) = (media.clone(), files);
            let looked = move || {
                let looked = files.into_iter().map(|file| {
                    let seen = file.look(&media);
                    (file, seen)
                });
                looked.collect::<Vec<_>>()
            };
            blocking(looked).await
        };
        use_other_names(&mut looked);
        let is_missing =
            |(file, seen): &(NotedFile, Seen)| !file.is_extra && matches!(seen, Seen::Missing);
        if looked.iter().any(is_missing) && !folder.is_mounted {
            self.check_mounted().await?;
            folder.is_mounted = true;
        }
        let mut originals = looked.iter().filter(|(file, _)| file.is_original());
        let original = originals.find(|(file, _)| {
            let place = file.place();
            !kept.in_use.contains(&place) && !kept.in_doubt.contains(&place)
        });
        if let (Some((file, seen)), false) = (original, folder.has_looked) {
            folder.has_looked = true;
            if file.is_lost(seen) {
                tracing::error!(
                    "the first removed document of this run does not have its original at {}, so \
                     perhaps this is the media folder of another archive; Depaper does not look \
                     again for files that it does not find now",
                    file.shown(media)
                );
            }
        }
        let (mut own, mut unknown, mut gone) = (Vec::new(), Vec::new(), Vec::new());
        for (mut file, seen) in looked {
            let path = file.shown(media);
            match seen {
                _ if kept.in_use.contains(&file.place()) => {
                    tracing::warn!("{path} belongs to another document or import now, so it stays");
                }
                // `Rent.pdf` and `rent.pdf` can be one file. While one of them is
                // missing, nobody can say it. The other one has its file again
                // soon, or it goes too.
                Seen::Own(_) | Seen::Unknown(_) if kept.in_doubt.contains(&file.place()) => {
                    tracing::warn!(
                        "{path} belongs to a {owner}, but another document or import has almost \
                         the same name, and perhaps the same file; so it stays, and the server \
                         looks at it again"
                    );
                    unknown.push(file);
                }
                Seen::Own(identity) => {
                    file.begun = Some(identity.as_str().into());
                    own.push(file);
                }
                // An earlier run has removed it, or a move has not made it.
                Seen::Missing if file.begun.is_some() || file.is_extra => {
                    gone.push(file.place());
                }
                Seen::Missing => {
                    tracing::warn!("{path} of a {owner} was missing already");
                }
                Seen::Other => {
                    tracing::warn!(
                        "{path} is not the file of the {owner}, so it stays, and Depaper does not \
                         look at it again"
                    );
                }
                Seen::Unknown(error) => {
                    tracing::error!(
                        "cannot look at {path} of a {owner}, so it stays for now: {}",
                        reasons(&error)
                    );
                    unknown.push(file);
                }
            }
        }
        // The original goes first, or everything stays.
        let blocks = |file: &NotedFile| self.folder.is_some() && file.is_original();
        if unknown.iter().any(blocks) {
            unknown.append(&mut own);
        }
        note.files.append(&mut unknown);
        if let Some(trash) = &self.folder {
            own = self.choose_name(trash, own, &mut note).await;
        }
        // Also one that somebody has removed who was killed after that.
        let gone_places = gone.iter().map(|(folder, _)| *folder);
        let mut going = own
            .iter()
            .map(|file| file.folder.folder())
            .chain(gone_places);
        let frees_name = going.any(|folder| folder == Folder::ArchiveFiles);
        if !gone.is_empty() {
            let lock = Arc::clone(lock);
            let remove = move || {
                for (folder, path) in gone {
                    // Without the folder, there is nothing to do.
                    let _ = lock.remove_empty_folders(folder, &path);
                }
            };
            blocking(remove).await;
        }
        if !own.is_empty() {
            let left = note.files.len();
            note.files.extend(own);
            if !self.save(&note).await? {
                // Somebody has removed the document meanwhile, and its note has
                // these files too.
                return Ok(false);
            }
            let own = note.files.split_off(left);
            let (lock, trash) = (Arc::clone(lock), self.folder.clone());
            let removed = blocking(move || remove_all(&lock, trash.as_ref(), owner, own));
            let (left, problems) = removed.await;
            for problem in problems {
                tracing::error!("{problem}");
            }
            note.files.extend(left);
        }
        // The mark comes before the note goes. With a kill in between, both are there, and
        // the mover waits for the lock.
        if frees_name && note.is_about_other_files() {
            self.look_at_names(note.version).await?;
        }
        if !self.save(&note).await? {
            return Ok(false);
        }
        self.name_archive_file(lock, note).await?;
        Ok(waits)
    }

    /// Chooses the name for the original of a version. If that fails, all files
    /// stay with the note.
    async fn choose_name(
        &self,
        trash: &TrashFolder,
        mut own: Vec<NotedFile>,
        note: &mut Note,
    ) -> Vec<NotedFile> {
        let Some(position) = own.iter().position(NotedFile::is_original) else {
            return own;
        };
        let (media, trash, mut original) =
            (self.media.clone(), trash.clone(), own.remove(position));
        let (original, chosen) = blocking(move || {
            let chosen = original.choose_name(&media, &trash);
            (original, chosen)
        })
        .await;
        own.insert(0, original);
        let Err(error) = chosen else {
            return own;
        };
        let stay: Vec<_> = own.iter().map(|file| file.shown(&self.media)).collect();
        tracing::error!(
            "cannot use the folder for removed originals, so [{}] of a removed document stay; the \
             server tries it again: {}",
            stay.join(", "),
            reasons(&error)
        );
        note.files.append(&mut own);
        own
    }

    /// False if the note is another one meanwhile. Then nothing is written.
    async fn save(&self, note: &Note) -> Result<bool, Error> {
        if note.renewal.is_some() {
            return self.save_renewal(note).await;
        }
        let mut connection = self.archive.database().writer().await?;
        note.save(&mut connection).await?;
        Ok(true)
    }

    /// The place of a volume that is not mounted looks as if all files were gone
    /// already. Then the notes must stay, or nobody removes the files later.
    pub(super) async fn check_mounted(&self) -> Result<(), Error> {
        self.archive.check_media(&self.media).await?;
        let media = self.media.clone();
        // In an archive without documents, there is nothing to compare with. Then
        // the notes wait for its next document.
        match blocking(move || media.has_documents()).await {
            true => Ok(()),
            false => Err(Error::MediaMissing {
                path: self.media.folder(Folder::Originals),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::notes::Part;
    use super::*;

    /// Somebody else can have put a file into the folder after the name was
    /// chosen. Only the copy of an interrupted run lets the original go.
    #[test]
    fn the_original_goes_only_if_its_copy_is_right() {
        for (copy, goes) in [("rent", true), ("of somebody else", false)] {
            let folder = tempfile::tempdir().unwrap();
            let [root, trash] = ["media", "trash"].map(|name| folder.path().join(name));
            fs::create_dir(&root).unwrap();
            fs::create_dir(&trash).unwrap();
            let media = MediaStore::open(&root).unwrap();
            let original = media.folder(Folder::Originals).join("Rent.pdf");
            fs::write(&original, "rent").unwrap();
            fs::write(trash.join("Rent.pdf"), copy).unwrap();
            let file = NotedFile {
                folder: Part::Originals,
                path: "Rent.pdf".into(),
                identity: None,
                checksum: None,
                begun: None,
                new_name: Some("Rent.pdf".into()),
                is_extra: false,
            };
            let lock = media.lock(LOCK_LIMIT).unwrap();
            let result = file.remove(&lock, Some(&TrashFolder::new(trash.clone())));
            assert_eq!(result.is_ok(), goes, "{result:?}");
            assert_eq!(original.exists(), !goes);
            let there = fs::read_to_string(trash.join("Rent.pdf")).unwrap();
            assert_eq!(there, copy);
        }
    }
}
