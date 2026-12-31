//! Publish one ZIP under the export lock. The old file must be the one
//! that was inspected. Even after an atomic rename we check what moved
//! before removing it. Uncertain files stay outside the scratch directory.

use std::fs::File;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

use rustix::fs::{
    AtFlags, CWD, FileType, Mode, OFlags, RenameFlags, Stat, fstat, mkdirat, openat, renameat_with,
    statat, unlinkat,
};
use uuid::Uuid;

use super::guard::Content;
use super::{Cleaned, ExportFile, ExportFolder, Walk};
use crate::place::{OPEN_FILE, OPEN_FOLDER, Place};
use crate::{Error, Identity};

pub struct ZipDraft {
    file: ExportFile,
    open: File,
    before: Stat,
}

impl ZipDraft {
    pub fn reader(&self) -> PathBuf {
        PathBuf::from(format!("/dev/fd/{}", self.open.as_raw_fd()))
    }
}

pub struct ZipPlan {
    name: String,
    replaces: Option<Checked>,
    older: Vec<Checked>,
}

struct Checked {
    name: String,
    before: Stat,
}

impl Checked {
    fn inspect(folder: &ExportFolder, name: &str, verify: &impl Fn(&Path) -> bool) -> Option<Self> {
        let root = &folder.open_root;
        let before = statat(root, name, AtFlags::SYMLINK_NOFOLLOW).ok()?;
        if FileType::from_raw_mode(before.st_mode) != FileType::RegularFile
            || before.st_nlink != 1
            || before.st_dev != fstat(root).ok()?.st_dev
        {
            return None;
        }
        let file = openat(root, name, OPEN_FILE, Mode::empty()).ok()?;
        let checked = Self {
            name: name.into(),
            before,
        };
        // Give the ZIP reader the open file, never a link or a new arrival.
        let path = PathBuf::from(format!("/dev/fd/{}", file.as_raw_fd()));
        (checked.same(&fstat(&file).ok()?) && verify(&path) && checked.unchanged(root))
            .then_some(checked)
    }

    fn same(&self, now: &Stat) -> bool {
        FileType::from_raw_mode(now.st_mode) == FileType::RegularFile
            && now.st_nlink == 1
            && self.before.st_dev == now.st_dev
            && Identity::of_stat(&self.before) == Identity::of_stat(now)
    }

    fn exact(&self, now: &Stat) -> bool {
        self.same(now)
            && self.before.st_ctime == now.st_ctime
            && self.before.st_ctime_nsec == now.st_ctime_nsec
    }

    fn at(&self, folder: &File) -> bool {
        statat(folder, &*self.name, AtFlags::SYMLINK_NOFOLLOW).is_ok_and(|now| self.same(&now))
    }

    fn unchanged(&self, folder: &File) -> bool {
        statat(folder, &*self.name, AtFlags::SYMLINK_NOFOLLOW).is_ok_and(|now| self.exact(&now))
    }

    fn discard(&self, held: &Held<'_>) -> Result<(), Error> {
        let name = self.name.as_str();
        let path = held.path.join(name);
        let now =
            statat(&held.dir, name, AtFlags::SYMLINK_NOFOLLOW).map_err(|e| Error::at(&path, e))?;
        // A rename changes ctime. Device, inode, size and mtime must agree.
        if !self.same(&now) {
            return Err(Error::AlreadyExists { path });
        }
        unlinkat(&held.dir, name, AtFlags::empty()).map_err(|e| Error::at(path, e))
    }
}

/// A stopped exchange can leave the previous backup here. Neither a
/// failed cleanup nor a later export may remove this directory recursively.
struct Held<'a> {
    root: &'a File,
    dir: File,
    path: PathBuf,
    name: String,
}

impl<'a> Held<'a> {
    fn create(folder: &'a ExportFolder) -> Result<Self, Error> {
        let name = format!(".depaper-previous-{}", Uuid::new_v4());
        let path = folder.path().join(&name);
        let root = &folder.open_root;
        mkdirat(root, name.as_str(), Mode::RWXU).map_err(|e| Error::at(&path, e))?;
        let dir = openat(
            root,
            name.as_str(),
            OPEN_FOLDER | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .map_err(|e| Error::at(&path, e))?
        .into();
        Ok(Self {
            root,
            path,
            dir,
            name,
        })
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let _ = unlinkat(self.root, self.name.as_str(), AtFlags::REMOVEDIR);
    }
}

impl ExportFolder {
    /// Look only at direct neighbors. Keep anything that cannot be verified.
    pub fn plan_zip(
        &self,
        name: &str,
        delete: bool,
        verify: impl Fn(&Path) -> bool,
    ) -> Result<ZipPlan, Error> {
        let place = Place::new(&self.root, name)?;
        if place.file != name || !name.to_ascii_lowercase().ends_with(".zip") {
            return Err(Error::NotAFile { path: place.path() });
        }
        let replaces = if place.exists(&self.open_root)? {
            Some(
                Checked::inspect(self, name, &verify)
                    .ok_or_else(|| Error::AlreadyExists { path: place.path() })?,
            )
        } else {
            None
        };
        let mut older = Vec::new();
        if delete {
            self.refuse_archive()?;
            for (file, folder) in Walk::new(self)?.entries(&self.open_root, Path::new(""))? {
                if !folder
                    && file
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
                    && let Some(other) = file.to_str()
                    && other != name
                    && let Some(candidate) = Checked::inspect(self, other, &verify)
                    && !replaces
                        .as_ref()
                        .is_some_and(|old| old.same(&candidate.before))
                {
                    older.push(candidate);
                }
            }
        }
        Ok(ZipPlan {
            name: name.into(),
            replaces,
            older,
        })
    }

    /// Pin the open file through verification and publication.
    pub fn stage_zip(&self, path: PathBuf, open: File) -> Result<ZipDraft, Error> {
        let before = fstat(&open).map_err(|e| Error::at(&path, e))?;
        let file = self.seal_with(path, &open, Content::CheckedLater)?;
        Ok(ZipDraft { file, open, before })
    }

    /// The caller has already checked and synced the new ZIP. Publish it
    /// atomically and sync the directory before touching earlier backups.
    pub fn publish_zip(&self, draft: ZipDraft, plan: ZipPlan) -> Result<Cleaned, Error> {
        self.publish_checked(draft, plan, || self.sync())
    }

    fn publish_checked(
        &self,
        draft: ZipDraft,
        plan: ZipPlan,
        sync: impl FnOnce() -> Result<(), Error>,
    ) -> Result<Cleaned, Error> {
        let ZipPlan {
            name,
            replaces,
            older,
        } = plan;
        let name = name.as_str();
        let root = &self.open_root;
        let path = self.root.join(name);
        let failed = |e| Error::at(&path, e);
        let current = Checked {
            name: name.into(),
            before: draft.before,
        };
        let staged = statat(CWD, &draft.file.path, AtFlags::SYMLINK_NOFOLLOW).map_err(failed)?;
        if !current.exact(&staged) {
            return Err(Error::AlreadyExists {
                path: draft.file.path.clone(),
            });
        }
        let mut cleaned = Cleaned::default();
        let held = Held::create(self)?;
        let mut file = draft.file;
        if let Some(old) = replaces {
            let exchange = || renameat_with(&held.dir, name, root, name, RenameFlags::EXCHANGE);
            renameat_with(CWD, &file.path, &held.dir, name, RenameFlags::NOREPLACE)
                .map_err(failed)?;
            file.is_placed = true;
            if !current.at(&held.dir) || !old.unchanged(root) {
                current.discard(&held)?;
                return Err(Error::AlreadyExists { path });
            }
            if let Err(e) = exchange() {
                current.discard(&held)?;
                return Err(failed(e));
            }
            if let Err(source) = sync() {
                if current.at(root) && old.at(&held.dir) && exchange().is_ok() {
                    current.discard(&held)?;
                    self.sync()?;
                    return Err(source);
                }
                return Err(Error::ZipRecovery {
                    path: held.path.join(name),
                    source: Box::new(source),
                });
            }
            if !current.at(root) {
                return Err(Error::AlreadyExists {
                    path: held.path.join(name),
                });
            }
            if let Err(problem) = old.discard(&held) {
                cleaned.problems.push(problem);
                return Ok(cleaned);
            }
        } else {
            renameat_with(CWD, &file.path, root, name, RenameFlags::NOREPLACE).map_err(failed)?;
            file.is_placed = true;
            sync()?;
        }
        let now = statat(root, name, AtFlags::SYMLINK_NOFOLLOW).map_err(failed)?;
        if !current.same(&now) {
            return Err(Error::AlreadyExists { path });
        }
        let published = Checked {
            name: name.into(),
            before: now,
        };
        for old in older {
            if !published.unchanged(root) {
                cleaned.problems.push(Error::AlreadyExists { path });
                break;
            }
            if !old.unchanged(root) {
                continue;
            }
            let previous = old.name.as_str();
            let moved = renameat_with(root, previous, &held.dir, previous, RenameFlags::NOREPLACE)
                .map_err(|e| Error::at(self.root.join(previous), e));
            match moved.and_then(|()| old.discard(&held)) {
                Ok(()) => cleaned.files += 1,
                Err(problem) => {
                    cleaned.problems.push(problem);
                    break;
                }
            }
        }
        Ok(cleaned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn failed_sync_restores_the_original_name_and_keeps_neighbors() {
        let target = tempfile::tempdir().unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        folder.mark_as_export();
        let name = target.path().join("current.zip");
        let other = target.path().join("other.zip");
        std::fs::write(&name, b"previous").unwrap();
        std::fs::write(&other, b"older").unwrap();
        let (path, mut file) = folder.create().unwrap();
        file.write_all(b"new").unwrap();
        let draft = folder.stage_zip(path, file).unwrap();
        let plan = folder.plan_zip("current.zip", true, |_| true).unwrap();
        let failure = || {
            assert_eq!(std::fs::read(&name).unwrap(), b"new");
            assert_eq!(std::fs::read(&other).unwrap(), b"older");
            Err(Error::DiskFull { path: name.clone() })
        };
        assert!(matches!(
            folder.publish_checked(draft, plan, failure),
            Err(Error::DiskFull { .. })
        ));
        assert_eq!(std::fs::read(name).unwrap(), b"previous");
        assert_eq!(std::fs::read(other).unwrap(), b"older");
        drop(folder);
        assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 2);
    }
}
