//! A second name for a stored file, and the removal of one of the two.
//!
//! Between the two steps, the caller changes the database. So each of its
//! records leads to the file at every moment, and after an error nothing has to
//! move back.

use std::fs::File;

use rustix::fs::{AtFlags, Stat, fstat, linkat, unlinkat};
use rustix::io::Errno;

use crate::checksum;
use crate::place::Place;
use crate::rename::{refuses_links, sync_folder};
use crate::write::{copy_file, has_entry, is_same, refuse_temporary};
use crate::{Error, Folder, Identity, MediaLock, StoredFile};

/// What [`MediaLock::add_name`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecondName {
    /// Both names lead to the same file.
    Linked,
    /// The new name is on another disk, and leads to a copy.
    Copied(StoredFile, Identity),
    /// The file has only its old name, because it cannot have two. The disk has
    /// no links, the system refuses one for this file, or the disk takes both
    /// names for one. [`MediaLock::move_file`] can still work.
    Refused,
}

/// How [`MediaLock::remove_name`] recognizes the file that it may remove.
#[derive(Clone, Copy, Debug)]
pub enum Extra<'a> {
    /// The caller has seen this file, and knows whose it is.
    Known(&'a Identity),
    /// Another name of the kept file, or a copy of it on another disk. This is for
    /// the time after an interruption, when nobody knows how far the work was.
    ///
    /// On one disk, the same content proves nothing: a move never leaves two
    /// files there, but somebody can have stored one file twice.
    Copy,
}

/// What [`MediaLock::remove_name`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameRemoved {
    /// The name is gone now.
    Yes,
    WasMissing,
    /// Another file has this name. It stays.
    OtherFile,
    /// The disk takes both names for one, so there is nothing to remove.
    SameName,
}

impl MediaLock {
    /// Gives a stored file a second name in the same folder. The first one
    /// stays. It never replaces a file, and never takes one over. If the new name
    /// is on another disk, the file is copied, or refused without `may_copy`.
    ///
    /// When this returns, the new name is durable. After an error, there is only
    /// the old one. An interruption can leave both, and a complete copy.
    pub fn add_name(
        &self,
        folder: Folder,
        from: &str,
        to: &str,
        may_copy: bool,
    ) -> Result<SecondName, Error> {
        let root = self.media.folder(folder);
        let from = Place::new(&root, from)?;
        let to = Place::new(&root, to)?;
        refuse_temporary(&to)?;
        let from_folder = from.open_folder()?;
        let file = from.stat(&from_folder)?;
        let added = to
            .create_folder()
            .and_then(|to_folder| add(&from, &from_folder, &file, &to, &to_folder, may_copy));
        if !matches!(added, Ok(SecondName::Linked | SecondName::Copied(..))) {
            to.remove_empty_folders();
        }
        added
    }

    /// Whether the recorded file has two distinct directory entries. A move
    /// can wait for another claim on the second name without taking it over.
    pub fn has_second_name(
        &self,
        folder: Folder,
        kept: &str,
        extra: &str,
        expected: &Identity,
    ) -> Result<bool, Error> {
        let root = self.media.folder(folder);
        let kept = Place::new(&root, kept)?;
        let extra = Place::new(&root, extra)?;
        let kept_folder = kept.open_folder()?;
        let extra_folder = extra.open_folder()?;
        let file = kept.stat(&kept_folder)?;
        let other = extra.stat(&extra_folder)?;
        Ok(Identity::of_stat(&file) == *expected
            && is_linked(&file, &other)
            && other.st_nlink > 1
            && has_two_entries([(&kept, &kept_folder), (&extra, &extra_folder)])?)
    }

    /// Takes one of two names of a file away, and the folders that are empty
    /// then.
    ///
    /// Both files are looked at first, and read if they are two. Nothing happens
    /// unless `kept` has the file that the caller means, and the other one has
    /// the same content. This cannot say whose file the other one is, so the
    /// caller has to know that nobody else has this name.
    ///
    /// # Errors
    ///
    /// If the kept file is missing or is another one, or if the name cannot be
    /// removed. It is there then.
    pub fn remove_name(
        &self,
        folder: Folder,
        (name, expected): (&str, Extra),
        (kept, known): (&str, &Identity),
    ) -> Result<NameRemoved, Error> {
        let root = self.media.folder(folder);
        let name = Place::new(&root, name)?;
        let kept = Place::new(&root, kept)?;
        let kept_folder = kept.open_folder()?;
        let kept_file = kept.stat(&kept_folder)?;
        if Identity::of_stat(&kept_file) != *known {
            return Err(self.media.changed(folder, kept.name));
        }
        let opened = name.open_folder();
        let opened = opened.and_then(|folder| Ok((name.stat(&folder)?, folder)));
        let (file, name_folder) = match opened {
            Err(Error::Missing { .. }) => {
                name.remove_empty_folders();
                return Ok(NameRemoved::WasMissing);
            }
            opened => opened?,
        };
        let names = [(&name, &name_folder), (&kept, &kept_folder)];
        let is_expected = if is_same(&file, &kept_file) {
            if !has_two_entries(names)? {
                return Ok(NameRemoved::SameName);
            }
            is_linked(&file, &kept_file)
        } else {
            let can_be_it = match expected {
                Extra::Known(identity) => Identity::of_stat(&file) == *identity,
                Extra::Copy => {
                    file.st_dev != kept_file.st_dev && looks_like_copy(&file, &kept_file)
                }
            };
            can_be_it && content(&name)? == content(&kept)?
        };
        if !is_expected {
            return Ok(NameRemoved::OtherFile);
        }
        let failed = |errno| Error::at(name.path(), errno);
        unlinkat(&name_folder, name.file, AtFlags::empty()).map_err(failed)?;
        sync_folder(&name_folder).map_err(|source| Error::at(name.path(), source))?;
        name.remove_empty_folders();
        Ok(NameRemoved::Yes)
    }
}

fn add(
    from: &Place,
    from_folder: &File,
    file: &Stat,
    to: &Place,
    to_folder: &File,
    may_copy: bool,
) -> Result<SecondName, Error> {
    match linkat(from_folder, from.file, to_folder, to.file, AtFlags::empty()) {
        Ok(()) => {
            let checked = to.stat(to_folder).and_then(|linked| {
                sync_folder(to_folder).map_err(|source| Error::at(to.path(), source))?;
                // Some network shares make links and cannot tell that both names
                // mean one file. Nobody could end the move safely there.
                Ok(is_linked(&linked, file))
            });
            if matches!(checked, Ok(true)) {
                return Ok(SecondName::Linked);
            }
            let _ = unlinkat(to_folder, to.file, AtFlags::empty());
            checked.map(|_| SecondName::Refused)
        }
        Err(Errno::EXIST) => {
            let found = to.stat(to_folder);
            let is_one_name = match found {
                Ok(found) if is_same(&found, file) => {
                    !has_two_entries([(from, from_folder), (to, to_folder)])?
                }
                _ => false,
            };
            match is_one_name {
                true => Ok(SecondName::Refused),
                false => Err(Error::AlreadyExists { path: to.path() }),
            }
        }
        Err(Errno::NOENT) => Err(Error::Missing { path: from.path() }),
        // A folder below the root can be another disk.
        Err(Errno::XDEV) if !may_copy => Ok(SecondName::Refused),
        Err(Errno::XDEV) => {
            let (stored, metadata) = copy_file(from, to)?;
            Ok(SecondName::Copied(stored, Identity::of(&metadata)))
        }
        Err(errno) if refuses_links(errno) => Ok(SecondName::Refused),
        Err(errno) => Err(Error::at(to.path(), errno)),
    }
}

/// Whether both are one file with several names. Some network shares report the
/// same number for two files, and then the number of the names is 1.
fn is_linked(one: &Stat, other: &Stat) -> bool {
    is_same(one, other) && one.st_nlink > 1
}

/// Whether one file can be a copy that Depaper has made of the other one. It has
/// the size and the time, as exactly as the disk stores it. FAT stores every
/// other second.
fn looks_like_copy(copy: &Stat, file: &Stat) -> bool {
    copy.st_size == file.st_size && copy.st_mtime.abs_diff(file.st_mtime) <= 2
}

fn content(place: &Place) -> Result<StoredFile, Error> {
    let mut file = place.open_file()?;
    checksum::copy(&mut file, &mut std::io::sink()).map_err(
        |(checksum::CopyError::Read(source) | checksum::CopyError::Write(source))| {
            Error::at(place.path(), source)
        },
    )
}

/// Whether the two names of one file are two entries, and not two forms of one
/// name. Without this, the removal of one could take the file away.
fn has_two_entries([one, other]: [(&Place, &File); 2]) -> Result<bool, Error> {
    let failed = |errno| Error::at(other.0.path(), errno);
    let folder = |folder: &File| fstat(folder).map_err(failed);
    if !is_same(&folder(one.1)?, &folder(other.1)?) {
        return Ok(true);
    }
    Ok(one.0.file != other.0.file
        && has_entry(one.1, one.0.file).map_err(failed)?
        && has_entry(other.1, other.0.file).map_err(failed)?)
}
