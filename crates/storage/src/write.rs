use std::collections::HashSet;
use std::ffi::{CStr, OsStr};
use std::fs::{File, Metadata, TryLockError};
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rustix::fs::{
    AtFlags, Dir, DirEntry, FileType, Mode, OFlags, Stat, fstat, openat, renameat, statat, unlinkat,
};
use rustix::io::Errno;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::checksum::{CopyError, copy};
use crate::marker::mark;
use crate::names::{new_thumbnail_name, thumbnail_name};
use crate::place::{OPEN_FILE, OPEN_FOLDER, Place};
use crate::rename::{rename_new, sync_folder};
use crate::{Error, Folder, MediaLock, Refusal, StoredFile, is_look_name};

const TEMPORARY: &str = ".depaper-tmp-";

pub(crate) fn temporary_name() -> String {
    format!("{TEMPORARY}{}", Uuid::new_v4().simple())
}

/// Whether a file name, without its folder, belongs to an unfinished file of
/// Depaper. Such a file is not a document.
pub fn is_temporary_name(name: &str) -> bool {
    if is_look_name(name.as_ref()) {
        return true;
    }
    name.strip_prefix(TEMPORARY).is_some_and(|random| {
        random.len() == 32
            && random
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    })
}

fn publish_recorded(
    mut files: Vec<PreparedFile>,
    mut sync: impl FnMut(&Entry) -> Result<(), Error>,
) -> Result<(), Error> {
    // Keep the order and the exclusion of other writers, even on file
    // systems where checking and renaming take two separate calls.
    for file in &mut files {
        file.entry.give_name()?;
        // Only recovery can decide whether a named copy is safe to remove.
        file.entry.is_kept = true;
    }
    // Give the file system all the changes before asking it to commit
    // any directory. Check every open handle, even for repeated paths.
    for file in &files {
        sync(&file.entry)?;
    }
    Ok(())
}

impl MediaLock {
    /// Publishes a batch whose files and identities are already in the recovery
    /// journal. As with separate calls to [`PreparedFile::keep`], a failure
    /// can leave a prefix under its final names. The journal must cover the
    /// whole batch until this succeeds and the database owns the files.
    pub fn keep_recorded(&self, files: Vec<PreparedFile>) -> Result<(), Error> {
        publish_recorded(files, Entry::sync_name)
    }

    /// Stores the bytes of `source` under a new name. The file keeps the time
    /// `modified` if the file system allows it.
    ///
    /// When this returns, the file is complete and durable, and the database
    /// can refer to it. After an error, there is no file. An interruption can
    /// leave an unfinished file with a temporary name, never one under `name`.
    pub fn store(
        &self,
        folder: Folder,
        name: &str,
        source: &mut impl Read,
        modified: Option<SystemTime>,
    ) -> Result<StoredFile, Error> {
        self.prepare(folder, name, source, modified)?.keep(self)
    }

    /// The first half of [`MediaLock::store`]: the file is complete and
    /// durable, but it has a temporary name. The caller can write down which
    /// file it is before anybody finds it under `name`.
    pub fn prepare(
        &self,
        folder: Folder,
        name: &str,
        source: &mut impl Read,
        modified: Option<SystemTime>,
    ) -> Result<PreparedFile, Error> {
        let root = self.media.folder(folder);
        let place = Place::new(&root, name)?;
        refuse_temporary(&place)?;
        if folder == Folder::OldThumbnails {
            return Err(place.refused(Refusal::ReadOnlyFolder));
        }
        // The folders for originals and archive files exist since the start. If
        // one is gone, its disk is probably not mounted, and a new folder would
        // hide the file. The other folders begin with their first file.
        let is_there = matches!(folder, Folder::Originals | Folder::ArchiveFiles);
        if !is_there && self.media.create(folder)? {
            // If this is not possible now, the next start does it.
            let _ = mark(&root);
        }
        prepare(&place, source, modified)
    }

    /// The first `count` free names of the series `base`, `base_01`, `base_02`
    /// and so on, each with its number. Numbers below `from` are left out.
    ///
    /// Everything in the folder takes a name, also a broken link. So does a name
    /// that looks the same in another Unicode form: its file can belong to a
    /// document that has this form in the database.
    ///
    /// The names stay free only as long as the caller has the lock and nobody
    /// else writes into the folder.
    ///
    /// # Errors
    ///
    /// If no file can have such a name, for example because a part of it is a
    /// symbolic link or is too long for the file system.
    pub fn free_names(
        &self,
        folder: Folder,
        base: &str,
        extension: &str,
        from: u32,
        count: usize,
    ) -> Result<Vec<(u32, String)>, Error> {
        let root = self.media.folder(folder);
        let names = (from..).map(|number| match number {
            0 => (number, format!("{base}{extension}")),
            _ => (number, format!("{base}_{number:02}{extension}")),
        });
        let first = format!("{base}{extension}");
        let place = Place::new(&root, &first)?;
        let open = match place.open_folder() {
            // The first file creates it.
            Err(Error::Missing { .. }) => None,
            open => Some(open?),
        };
        let looks_like = match &open {
            Some(open) if !place.file.is_ascii() => composed_names(open, &place)?,
            _ => HashSet::new(),
        };
        let mut free = Vec::with_capacity(count);
        for (number, name) in names {
            let place = Place::new(&root, &name)?;
            refuse_temporary(&place)?;
            let is_taken = match &open {
                Some(open) => {
                    place.exists(open)?
                        || looks_like.contains(&place.file.nfc().collect::<String>())
                }
                None => false,
            };
            if !is_taken {
                free.push((number, name));
            }
            if free.len() == count {
                break;
            }
        }
        Ok(free)
    }

    /// Whether this disk has two names here, and not two forms of one. Ask it
    /// for names that differ only in their case or in the Unicode form.
    ///
    /// Only the list of the folder can show it: the other name is there, exactly
    /// as it is written, and this one is there too, or nothing is found under it.
    /// The number of a file shows nothing, because some network disks invent one
    /// for each name. If the file with the other name is missing, nobody knows,
    /// and the answer is no.
    ///
    /// # Errors
    ///
    /// If the folder cannot be read.
    pub fn tells_apart(&self, folder: Folder, name: &str, other: &str) -> Result<bool, Error> {
        let root = self.media.folder(folder);
        // Nobody can have a file with a name that is refused.
        let (Ok(name), Ok(other)) = (Place::new(&root, name), Place::new(&root, other)) else {
            return Ok(false);
        };
        name.is_apart_from(&other)
    }

    /// Gives a stored file another name in the same folder, and removes the
    /// folders that are empty then.
    ///
    /// After an error, the file has its old name. After an interruption, it has
    /// the old name, the new one, or both. If both are one file, the same call
    /// completes the move. Between two disks they are two complete copies, and
    /// the same call reports that the new name exists.
    pub fn move_file(&self, folder: Folder, from: &str, to: &str) -> Result<(), Error> {
        let root = self.media.folder(folder);
        let from = Place::new(&root, from)?;
        let to = Place::new(&root, to)?;
        refuse_temporary(&to)?;
        let from_folder = from.open_folder()?;
        let file = from.stat(&from_folder)?;
        let moved = to
            .create_folder()
            .and_then(|to_folder| rename(&from, &from_folder, &file, &to, &to_folder));
        match moved {
            Ok(()) => from.remove_empty_folders(),
            Err(_) => to.remove_empty_folders(),
        }
        moved
    }

    /// Gives the file with the [`new_thumbnail_name`] of this version the place of
    /// its thumbnail, whatever is there. Depaper replaces no other file. It can draw
    /// a thumbnail again at any time.
    ///
    /// At each moment, a complete thumbnail is at the place. After an error or an
    /// interruption, it is the old one or the new one.
    pub fn replace_thumbnail(&self, id: i64) -> Result<(), Error> {
        let root = self.media.folder(Folder::Thumbnails);
        let (from, to) = (new_thumbnail_name(id), thumbnail_name(id));
        let (from, to) = (Place::new(&root, &from)?, Place::new(&root, &to)?);
        let folder = from.open_folder()?;
        from.stat(&folder)?;
        renameat(&folder, from.file, &folder, to.file)
            .map_err(|errno| Error::at(to.path(), errno))?;
        sync_folder(&folder).map_err(|source| Error::at(to.path(), source))
    }

    /// Deletes a file for good, and the folders that are empty then.
    pub fn delete(&self, folder: Folder, name: &str) -> Result<(), Error> {
        let root = self.media.folder(folder);
        let place = Place::new(&root, name)?;
        let parent = place.open_folder()?;
        place.stat(&parent)?;
        unlinkat(&parent, place.file, AtFlags::empty())
            .map_err(|errno| Error::at(place.path(), errno))?;
        sync_folder(&parent).map_err(|source| Error::at(place.path(), source))?;
        place.remove_empty_folders();
        Ok(())
    }

    /// Removes the empty folders above a file that is gone. An interrupted
    /// deletion can have left them.
    pub fn remove_empty_folders(&self, folder: Folder, name: &str) -> Result<(), Error> {
        Place::new(&self.media.folder(folder), name)?.remove_empty_folders();
        Ok(())
    }

    /// Removes the unfinished files of interrupted processes. Nobody writes such
    /// a file now, because this process has the lock. Only a [`Draft`](crate::Draft)
    /// of another process can be there, and it stays.
    pub fn remove_leftovers(&self) -> Leftovers {
        let mut leftovers = Leftovers::default();
        for folder in Folder::ALL {
            let path = self.media.folder(folder);
            match File::open(&path) {
                Ok(open) => leftovers.remove_in(&open, &path),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(source) => leftovers.skipped.push(Error::at(path, source)),
            }
        }
        leftovers
    }
}

/// What [`MediaLock::remove_leftovers`] did.
#[derive(Debug, Default)]
pub struct Leftovers {
    pub removed: u64,
    /// Why some folders or files stayed as they are. A folder such as
    /// `lost+found`, which only the administrator can read, does not end the
    /// search.
    pub skipped: Vec<Error>,
}

/// A document with a temporary name would later be deleted as a leftover.
pub(crate) fn refuse_temporary(place: &Place) -> Result<(), Error> {
    if is_temporary_name(place.file) {
        return Err(place.refused(Refusal::Temporary));
    }
    Ok(())
}

fn prepare(
    place: &Place,
    source: &mut impl Read,
    modified: Option<SystemTime>,
) -> Result<PreparedFile, Error> {
    let prepared = place.create_folder().and_then(|folder| {
        // The last step finds an existing file too. This check saves the copy.
        if place.exists(&folder)? {
            return Err(Error::AlreadyExists { path: place.path() });
        }
        PreparedFile::write(place, folder, source, modified)
    });
    if prepared.is_err() {
        place.remove_empty_folders();
    }
    prepared
}

/// A complete file with a temporary name. It disappears again unless
/// [`PreparedFile::keep`] gives it its final name.
#[derive(Debug)]
pub struct PreparedFile {
    entry: Entry,
    file: File,
    stored: StoredFile,
}

impl PreparedFile {
    fn write(
        place: &Place,
        folder: File,
        source: &mut impl Read,
        modified: Option<SystemTime>,
    ) -> Result<Self, Error> {
        let failed = |source| Error::at(place.path(), source);
        let temporary = temporary_name();
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
        // The mask of the process applies, so that the files are as readable
        // for backups as those of the existing installation.
        let file = openat(&folder, &temporary, flags, Mode::from(0o666))
            .map_err(|errno| failed(errno.into()))?;
        let mut file = File::from(file);
        let entry = Entry::new(place, folder, temporary);
        let stored = copy(source, &mut file).map_err(|error| match error {
            CopyError::Read(source) => Error::ReadSource(source),
            CopyError::Write(source) => failed(source),
        })?;
        if let Some(modified) = modified {
            let _ = file.set_modified(modified);
        }
        // First the bytes, then the name. The other order could leave an empty
        // file under the final name after a power failure.
        file.sync_all().map_err(failed)?;
        Ok(Self {
            entry,
            file,
            stored,
        })
    }

    /// What the file contains.
    pub fn stored(&self) -> &StoredFile {
        &self.stored
    }

    /// What the system knows about the file. Its number, its size and its time
    /// stay the same when it gets the final name.
    pub fn metadata(&self) -> Result<Metadata, Error> {
        let metadata = self.file.metadata();
        metadata.map_err(|source| Error::at(self.entry.path(), source))
    }

    /// Gives the file its final name. If there is a file with this name, it
    /// stays, and the result is an error.
    pub fn keep(self, _lock: &MediaLock) -> Result<StoredFile, Error> {
        self.finish()
    }

    fn finish(mut self) -> Result<StoredFile, Error> {
        self.entry.finish()?;
        Ok(self.stored)
    }

    /// The same for a file whose source goes after this. It first reads all of
    /// the copy again and compares it.
    ///
    /// The system forgets the bytes in its memory before that, so they come from
    /// the disk or from the file server. These can have a memory of their own,
    /// and nobody outside can see that.
    fn finish_checked(self, source: &Place) -> Result<StoredFile, Error> {
        let to = self.entry.path();
        let failed = |error: io::Error| Error::at(&to, error);
        let (folder, name) = (&self.entry.folder, &*self.entry.current);
        let copy = openat(folder, name, OPEN_FILE, Mode::empty());
        let mut copy = File::from(copy.map_err(|errno| failed(errno.into()))?);
        forget_content(&copy);
        let found = self::copy(&mut copy, &mut io::sink());
        let found = found.map_err(|(CopyError::Read(e) | CopyError::Write(e))| failed(e))?;
        if found != self.stored {
            return Err(Error::BadCopy {
                path: source.path(),
                copy: to,
            });
        }
        self.finish()
    }
}

/// The name of a new file, which disappears unless it becomes the final one.
#[derive(Debug)]
pub(crate) struct Entry {
    pub root: PathBuf,
    /// The final name below the root.
    pub name: String,
    folder: File,
    /// The name in the folder now.
    pub current: String,
    is_kept: bool,
}

impl Entry {
    /// For a file with a temporary name in the folder.
    pub fn new(place: &Place, folder: File, temporary: String) -> Self {
        Self {
            root: place.root.into(),
            name: place.name.into(),
            folder,
            current: temporary,
            is_kept: false,
        }
    }

    pub fn path(&self) -> PathBuf {
        self.root.join(&self.name)
    }

    pub fn finish(&mut self) -> Result<(), Error> {
        self.give_name()?;
        self.sync_name()?;
        self.is_kept = true;
        Ok(())
    }

    fn give_name(&mut self) -> Result<(), Error> {
        let name = Place::new(&self.root, &self.name)?.file.to_owned();
        rename_new(&self.folder, &self.current, &self.folder, &name)
            .map_err(|errno| Error::at(self.path(), errno))?;
        self.current = name;
        Ok(())
    }

    fn sync_name(&self) -> Result<(), Error> {
        sync_folder(&self.folder).map_err(|source| Error::at(self.path(), source))
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        if self.is_kept {
            return;
        }
        let _ = unlinkat(&self.folder, &self.current, AtFlags::empty());
        if let Ok(place) = Place::new(&self.root, &self.name) {
            place.remove_empty_folders();
        }
    }
}

pub(crate) fn rename(
    from: &Place,
    from_folder: &File,
    file: &Stat,
    to: &Place,
    to_folder: &File,
) -> Result<(), Error> {
    let failed = |errno| Error::at(to.path(), errno);
    let folder = |folder: &File| fstat(folder).map_err(failed);
    if is_same(&folder(from_folder)?, &folder(to_folder)?) && from.file == to.file {
        return Ok(());
    }
    match rename_new(from_folder, from.file, to_folder, to.file) {
        Ok(()) => {}
        Err(Errno::NOENT) => return Err(Error::Missing { path: from.path() }),
        Err(Errno::EXIST) => {
            let existing = to.stat(to_folder);
            if !existing.is_ok_and(|existing| is_same(&existing, file)) {
                return Err(Error::AlreadyExists { path: to.path() });
            }
            join_names(from, from_folder, file, to, to_folder)?;
        }
        // A folder below the root can be another disk.
        Err(Errno::XDEV) => return copy_and_delete(from, from_folder, to, to_folder),
        Err(errno) => return Err(failed(errno)),
    }
    // The new name first. After a power failure, the file has at least one.
    let durable = sync_folder(to_folder).and_then(|()| sync_folder(from_folder));
    durable.map_err(|source| {
        let _ = rename_new(to_folder, to.file, from_folder, from.file);
        Error::at(to.path(), source)
    })
}

/// Completes a move when both names already mean the same file.
fn join_names(
    from: &Place,
    from_folder: &File,
    file: &Stat,
    to: &Place,
    to_folder: &File,
) -> Result<(), Error> {
    let failed = |errno| Error::at(to.path(), errno);
    if !has_entry(to_folder, to.file).map_err(failed)? {
        // The file system ignores the case or the Unicode form. There is one
        // entry, and only its spelling changes.
        return renameat(from_folder, from.file, to_folder, to.file).map_err(failed);
    }
    if file.st_nlink > 1 && has_entry(from_folder, from.file).map_err(failed)? {
        // An interrupted move left two entries.
        sync_folder(to_folder).map_err(|source| Error::at(to.path(), source))?;
        return unlinkat(from_folder, from.file, AtFlags::empty()).map_err(failed);
    }
    Err(Error::AlreadyExists { path: to.path() })
}

/// Lets the next read of a file come from the disk, as far as the system allows
/// it. Only bytes that are on the disk already can be forgotten.
fn forget_content(file: &File) {
    #[cfg(target_os = "linux")]
    let _ = rustix::fs::fadvise(file, 0, None, rustix::fs::Advice::DontNeed);
    #[cfg(target_vendor = "apple")]
    let _ = rustix::fs::fcntl_nocache(file, true);
}

/// Stores a copy of a file, which stays. The copy is complete, on the disk, and
/// read again.
pub(crate) fn copy_file(from: &Place, to: &Place) -> Result<(StoredFile, Metadata), Error> {
    let mut file = from.open_file()?;
    let modified = file.metadata().and_then(|metadata| metadata.modified());
    let copy = prepare(to, &mut file, modified.ok())?;
    let metadata = copy.metadata()?;
    Ok((copy.finish_checked(from)?, metadata))
}

fn copy_and_delete(
    from: &Place,
    from_folder: &File,
    to: &Place,
    to_folder: &File,
) -> Result<(), Error> {
    copy_file(from, to)?;
    if let Err(errno) = unlinkat(from_folder, from.file, AtFlags::empty()) {
        let _ = unlinkat(to_folder, to.file, AtFlags::empty());
        return Err(Error::at(from.path(), errno));
    }
    // The file has its new name, and the copy is durable. Without this step, a
    // power failure can bring the old copy back, which is no reason to report
    // that the move failed.
    let _ = sync_folder(from_folder);
    Ok(())
}

/// The names in a folder, each in the Unicode form in which one character is one
/// code point.
fn composed_names(folder: &File, place: &Place) -> Result<HashSet<String>, Error> {
    let failed = |errno| Error::at(place.path(), errno);
    let mut names = HashSet::new();
    for entry in Dir::read_from(folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        if let Ok(name) = entry.file_name().to_str() {
            names.insert(name.nfc().collect());
        }
    }
    Ok(names)
}

pub(crate) fn is_same(one: &Stat, other: &Stat) -> bool {
    one.st_dev == other.st_dev && one.st_ino == other.st_ino
}

/// Whether the folder has an entry with exactly these bytes. Opening the name
/// does not tell this on a file system that ignores the case.
pub(crate) fn has_entry(folder: &File, name: &str) -> Result<bool, Errno> {
    for entry in Dir::read_from(folder)? {
        if entry?.file_name().to_bytes() == name.as_bytes() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether another process still writes this [`Draft`](crate::Draft).
fn is_in_work(folder: &File, name: &CStr) -> bool {
    // A file server can lock only a file that is open for writing.
    let flags = OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = openat(folder, name, flags, Mode::empty()).map(File::from);
    file.is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

/// Deletes the unfinished files in one folder, and not those below it.
pub(crate) fn remove_leftovers_in(path: &Path) -> Result<u64, Error> {
    let failed = |errno| Error::at(path, errno);
    let folder = File::open(path).map_err(|source| Error::at(path, source))?;
    let entries = Dir::read_from(&folder).and_then(Iterator::collect::<Result<Vec<_>, _>>);
    let mut removed = 0;
    for entry in entries.map_err(failed)? {
        let name = entry.file_name();
        if !name.to_str().is_ok_and(is_temporary_name) {
            continue;
        }
        let stat = statat(&folder, name, AtFlags::SYMLINK_NOFOLLOW).map_err(failed)?;
        if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile {
            unlinkat(&folder, name, AtFlags::empty()).map_err(failed)?;
            removed += 1;
        }
    }
    Ok(removed)
}

impl Leftovers {
    fn remove_in(&mut self, folder: &File, path: &Path) {
        // The list is complete before the first change, because a change can
        // make the system skip entries.
        let entries = Dir::read_from(folder).and_then(Iterator::collect::<Result<Vec<_>, _>>);
        let entries = match entries {
            Ok(entries) => entries,
            Err(errno) => return self.skipped.push(Error::at(path, errno)),
        };
        for entry in entries {
            let name = entry.file_name();
            if [&b"."[..], b".."].contains(&name.to_bytes()) {
                continue;
            }
            let path = path.join(OsStr::from_bytes(name.to_bytes()));
            if let Err(errno) = self.remove_entry(folder, &entry, &path) {
                self.skipped.push(Error::at(path, errno));
            }
        }
    }

    fn remove_entry(&mut self, folder: &File, entry: &DirEntry, path: &Path) -> Result<(), Errno> {
        let name = entry.file_name();
        let kind = match entry.file_type() {
            // Some file systems do not tell the kind in the list.
            FileType::Unknown => {
                let stat = statat(folder, name, AtFlags::SYMLINK_NOFOLLOW)?;
                FileType::from_raw_mode(stat.st_mode)
            }
            known => known,
        };
        match kind {
            FileType::RegularFile if name.to_str().is_ok_and(is_temporary_name) => {
                if is_in_work(folder, name) {
                    return Ok(());
                }
                unlinkat(folder, name, AtFlags::empty())?;
                self.removed += 1;
            }
            FileType::Directory => {
                let flags = OPEN_FOLDER | OFlags::NOFOLLOW;
                let child = openat(folder, name, flags, Mode::empty())?;
                let before = self.removed;
                self.remove_in(&child.into(), path);
                if self.removed > before {
                    // It stays if it contains something else.
                    let _ = unlinkat(folder, name, AtFlags::REMOVEDIR);
                }
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_recorded_batch_has_all_its_names_before_sync_and_keeps_them_on_error() {
        let directory = tempfile::tempdir().unwrap();
        let paths = ["first/a", "second/b", "first/c"];
        for failure in [None, Some(0), Some(1), Some(2)] {
            let root = directory.path();
            let files = paths.map(|name| {
                let place = Place::new(root, name).unwrap();
                prepare(&place, &mut name.as_bytes(), None).unwrap()
            });
            let mut visits = Vec::new();
            let result = publish_recorded(Vec::from(files), |entry| {
                for name in paths {
                    assert_eq!(fs::read(root.join(name)).unwrap(), name.as_bytes());
                }
                let index = visits.len();
                visits.push(entry.name.clone());
                if failure == Some(index) {
                    return Err(Error::at(entry.path(), io::Error::other("sync failed")));
                }
                entry.sync_name()
            });
            assert_eq!(result.is_err(), failure.is_some());
            assert_eq!(visits, paths[..failure.map_or(3, |index| index + 1)]);
            for name in paths {
                let file = root.join(name);
                assert_eq!(fs::read(&file).unwrap(), name.as_bytes());
                fs::remove_file(file).unwrap();
            }
        }
    }

    /// On a file system that ignores the case, both names lead to one entry. To
    /// remove "the old one" would remove the only copy of the document. APFS
    /// renames the file before this function is needed, so it is called here.
    #[test]
    fn two_spellings_of_one_name_never_lose_the_file() {
        for (old, new) in [
            ("invoice.pdf", "Invoice.pdf"),
            ("Ma\u{308}rz.pdf", "M\u{e4}rz.pdf"),
        ] {
            let directory = tempfile::tempdir().unwrap();
            fs::write(directory.path().join(old), "content").unwrap();
            // A copy of the user with a hard link must not change the result.
            fs::hard_link(directory.path().join(old), directory.path().join("copy")).unwrap();
            let from = Place::new(directory.path(), old).unwrap();
            let to = Place::new(directory.path(), new).unwrap();
            let folder = from.open_folder().unwrap();
            let file = from.stat(&folder).unwrap();
            join_names(&from, &folder, &file, &to, &folder).unwrap();
            assert_eq!(fs::read(directory.path().join(new)).unwrap(), b"content");
            assert!(has_entry(&folder, new).unwrap());
            assert!(!has_entry(&folder, old).unwrap());
        }
    }

    #[test]
    fn a_damaged_copy_goes_and_the_file_stays() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("old"), "content").unwrap();
        let from = Place::new(directory.path(), "old").unwrap();
        let to = Place::new(directory.path(), "deep/new").unwrap();
        for damage in ["CONTENT", "cont", ""] {
            let copy = prepare(&to, &mut from.open_file().unwrap(), None).unwrap();
            let unfinished = directory.path().join("deep").join(&copy.entry.current);
            fs::write(unfinished, damage).unwrap();
            let error = copy.finish_checked(&from).unwrap_err();
            let text = error.to_string();
            assert!(matches!(error, Error::BadCopy { .. }), "{text}");
            for name in ["old", "deep/new"] {
                let path = directory.path().join(name);
                assert!(text.contains(path.to_str().unwrap()), "{text}");
            }
            assert!(!directory.path().join("deep").exists());
        }
        let (stored, _) = copy_file(&from, &to).unwrap();
        assert_eq!(stored.size, 7);
        for name in ["old", "deep/new"] {
            let content = fs::read(directory.path().join(name)).unwrap();
            assert_eq!(content, b"content");
        }
    }

    /// Some network file systems report the same number for two files. To end
    /// "the interrupted move" would delete one of them.
    #[test]
    fn two_files_with_one_number_both_stay() {
        let directory = tempfile::tempdir().unwrap();
        for name in ["old", "new"] {
            fs::write(directory.path().join(name), name).unwrap();
        }
        let from = Place::new(directory.path(), "old").unwrap();
        let to = Place::new(directory.path(), "new").unwrap();
        let folder = from.open_folder().unwrap();
        let file = from.stat(&folder).unwrap();
        let joined = join_names(&from, &folder, &file, &to, &folder);
        assert!(
            matches!(joined, Err(Error::AlreadyExists { .. })),
            "{joined:?}"
        );
        for name in ["old", "new"] {
            let content = fs::read(directory.path().join(name)).unwrap();
            assert_eq!(content, name.as_bytes());
        }
    }
}
