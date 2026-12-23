use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::SystemTime;

use rustix::fs::{
    AtFlags, Dir, DirEntry, FileType, Mode, OFlags, Stat, fstat, openat, renameat, statat, unlinkat,
};
use rustix::io::Errno;
use uuid::Uuid;

use crate::checksum::{CopyError, copy};
use crate::place::{OPEN_FOLDER, Place};
use crate::rename::{rename_new, sync_folder};
use crate::{Error, Folder, MediaLock, Refusal, StoredFile};

const TEMPORARY: &str = ".depaper-tmp-";

/// Whether a file name, without its folder, belongs to an unfinished file of
/// Depaper. Such a file is not a document.
pub fn is_temporary_name(name: &str) -> bool {
    name.strip_prefix(TEMPORARY).is_some_and(|random| {
        random.len() == 32
            && random
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    })
}

impl MediaLock {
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
        let root = self.media.folder(folder);
        let place = Place::new(&root, name)?;
        refuse_temporary(&place)?;
        // The folders for documents exist since the start. If one is gone, its
        // disk is probably not mounted, and a new folder would hide the file.
        if matches!(folder, Folder::ShareLinkBundles | Folder::Logo) {
            self.media.create(folder)?;
        }
        write(&place, source, modified)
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

    /// Removes the unfinished files of interrupted processes. Nobody writes such
    /// a file now, because this process has the lock.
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
fn refuse_temporary(place: &Place) -> Result<(), Error> {
    if is_temporary_name(place.file) {
        return Err(place.refused(Refusal::Temporary));
    }
    Ok(())
}

fn write(
    place: &Place,
    source: &mut impl Read,
    modified: Option<SystemTime>,
) -> Result<StoredFile, Error> {
    let stored = place.create_folder().and_then(|folder| {
        // The last step finds an existing file too. This check saves the copy.
        if place.exists(&folder)? {
            return Err(Error::AlreadyExists { path: place.path() });
        }
        let failed = |source| Error::at(place.path(), source);
        let mut new = NewFile::create(&folder).map_err(failed)?;
        let stored = copy(source, &mut new.file).map_err(|error| match error {
            CopyError::Read(source) => Error::ReadSource(source),
            CopyError::Write(source) => failed(source),
        })?;
        if let Some(modified) = modified {
            let _ = new.file.set_modified(modified);
        }
        new.keep_as(place.file).map_err(failed)?;
        Ok(stored)
    });
    if stored.is_err() {
        place.remove_empty_folders();
    }
    stored
}

/// A file that disappears again unless it gets its final name.
struct NewFile<'a> {
    folder: &'a File,
    file: File,
    name: String,
    kept: bool,
}

impl<'a> NewFile<'a> {
    fn create(folder: &'a File) -> io::Result<Self> {
        let name = format!("{TEMPORARY}{}", Uuid::new_v4().simple());
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
        // The mask of the process applies, so that the files are as readable
        // for backups as those of the existing installation.
        let file = openat(folder, &name, flags, Mode::from(0o666))?;
        Ok(Self {
            folder,
            file: file.into(),
            name,
            kept: false,
        })
    }

    fn keep_as(mut self, name: &str) -> io::Result<()> {
        // First the bytes, then the name. The other order could leave an empty
        // file under the final name after a power failure.
        self.file.sync_all()?;
        rename_new(self.folder, &self.name, self.folder, name)?;
        self.name = name.into();
        sync_folder(self.folder)?;
        self.kept = true;
        Ok(())
    }
}

impl Drop for NewFile<'_> {
    fn drop(&mut self) {
        if !self.kept {
            let _ = unlinkat(self.folder, &self.name, AtFlags::empty());
        }
    }
}

fn rename(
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

fn copy_and_delete(
    from: &Place,
    from_folder: &File,
    to: &Place,
    to_folder: &File,
) -> Result<(), Error> {
    let mut file = from.open_file()?;
    let modified = file.metadata().and_then(|metadata| metadata.modified());
    write(to, &mut file, modified.ok())?;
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

fn is_same(one: &Stat, other: &Stat) -> bool {
    one.st_dev == other.st_dev && one.st_ino == other.st_ino
}

/// Whether the folder has an entry with exactly these bytes. Opening the name
/// does not tell this on a file system that ignores the case.
fn has_entry(folder: &File, name: &str) -> Result<bool, Errno> {
    for entry in Dir::read_from(folder)? {
        if entry?.file_name().to_bytes() == name.as_bytes() {
            return Ok(true);
        }
    }
    Ok(false)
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
