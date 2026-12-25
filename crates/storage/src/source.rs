//! Folders that belong to users, such as the consumption folder.
//!
//! Anybody who can write there can put a link into them, at any moment. So each
//! folder below the root is opened from the open one before it, no link is
//! followed, and what is known about a file comes from its open folder. The root
//! itself may be a link of the administrator.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path};

use rustix::fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, fstat, openat, statat};
use rustix::io::Errno;

use crate::Identity;
use crate::place::{OPEN_FILE, OPEN_FOLDER};

/// What has a name in a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    File,
    Folder,
    Link,
    /// A pipe, a socket or a device. To open one can block for ever.
    Other,
}

/// An open folder of a user.
#[derive(Debug)]
pub struct SourceFolder(pub(crate) File);

impl SourceFolder {
    /// Opens a folder below the root, or the root itself with an empty name.
    pub fn open(root: &Path, name: &Path) -> io::Result<Self> {
        let mut folder = openat(CWD, root, OPEN_FOLDER, Mode::empty())?;
        for part in name.components() {
            // Everything else could lead out of the root.
            let Component::Normal(part) = part else {
                return Err(io::ErrorKind::InvalidInput.into());
            };
            folder = openat(&folder, part, OPEN_FOLDER | OFlags::NOFOLLOW, Mode::empty())?;
        }
        Ok(Self(folder.into()))
    }

    /// Opens the folder that has the file with this name below the root.
    pub fn of_file<'a>(root: &Path, name: &'a Path) -> io::Result<(Self, &'a OsStr)> {
        let file = name.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        let folder = name.parent().unwrap_or(Path::new(""));
        Ok((Self::open(root, folder)?, file))
    }

    /// The number of the device and the one of the folder there. The first one is
    /// another one when a disk or a share comes or goes. A folder has the same two
    /// numbers behind a bind mount, but not on two network shares.
    pub fn numbers(&self) -> io::Result<(u64, u64)> {
        let folder = self.0.metadata()?;
        Ok((folder.dev(), folder.ino()))
    }

    /// Calls `found` for each entry.
    pub fn each(&self, mut found: impl FnMut(OsString, Entry)) -> io::Result<()> {
        for entry in Dir::read_from(&self.0)? {
            let entry = entry?;
            let name = entry.file_name();
            if [&b"."[..], b".."].contains(&name.to_bytes()) {
                continue;
            }
            let kind = match entry.file_type() {
                // Not every file system says it here.
                FileType::Unknown => match statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW) {
                    Ok(stat) => FileType::from_raw_mode(stat.st_mode),
                    Err(Errno::NOENT) => continue,
                    Err(errno) => return Err(errno.into()),
                },
                kind => kind,
            };
            let kind = match kind {
                FileType::RegularFile => Entry::File,
                FileType::Directory => Entry::Folder,
                FileType::Symlink => Entry::Link,
                _ => Entry::Other,
            };
            found(OsStr::from_bytes(name.to_bytes()).into(), kind);
        }
        Ok(())
    }

    /// What tells whether the file is still the same one. The result is nothing
    /// if no regular file has this name.
    pub fn identity(&self, file: &OsStr) -> io::Result<Option<Identity>> {
        match statat(&self.0, file, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile => {
                Ok(Some(Identity::of_stat(&stat)))
            }
            Ok(_) | Err(Errno::NOENT) => Ok(None),
            Err(errno) => Err(errno.into()),
        }
    }

    /// Whether anything has this name.
    pub fn has(&self, name: &OsStr) -> io::Result<bool> {
        match statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => Ok(true),
            Err(Errno::NOENT) => Ok(false),
            Err(errno) => Err(errno.into()),
        }
    }

    /// Opens a regular file for reading.
    pub fn open_file(&self, file: &OsStr) -> io::Result<File> {
        let file =
            openat(&self.0, file, OPEN_FILE, Mode::empty()).map_err(|errno| match errno {
                Errno::LOOP | Errno::MLINK => io::Error::other("it is a link"),
                errno => errno.into(),
            })?;
        if FileType::from_raw_mode(fstat(&file)?.st_mode) != FileType::RegularFile {
            return Err(io::Error::other("it is not a regular file"));
        }
        Ok(file.into())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::{Imported, Removed};

    #[test]
    fn no_link_leads_out_of_the_root() {
        let place = tempfile::tempdir().unwrap();
        let at = |name: &str| place.path().join(name);
        fs::create_dir_all(at("other/sub")).unwrap();
        fs::write(at("other/sub/secret.pdf"), "secret").unwrap();
        fs::create_dir_all(at("consume/sub")).unwrap();
        fs::write(at("consume/sub/a.pdf"), "a").unwrap();
        symlink("../other/sub", at("consume/link")).unwrap();
        symlink("../other/sub/secret.pdf", at("consume/secret.pdf")).unwrap();
        // Only the administrator can make this one.
        symlink("consume", at("root")).unwrap();
        let root = at("root");

        let (folder, name) = SourceFolder::of_file(&root, "sub/a.pdf".as_ref()).unwrap();
        assert!(folder.open_file(name).is_ok());
        let known = Identity::of(&fs::metadata(at("consume/sub/a.pdf")).unwrap());
        assert_eq!(folder.identity(name).unwrap(), Some(known));

        assert!(SourceFolder::open(&root, "link".as_ref()).is_err());
        assert!(SourceFolder::of_file(&root, "link/secret.pdf".as_ref()).is_err());
        for name in ["../other/sub", "sub/../../other/sub", "/etc"] {
            assert!(SourceFolder::open(&root, name.as_ref()).is_err(), "{name}");
        }
        let (folder, name) = SourceFolder::of_file(&root, "secret.pdf".as_ref()).unwrap();
        assert_eq!(folder.identity(name).unwrap(), None);
        let error = folder.open_file(name).unwrap_err();
        assert_eq!(error.to_string(), "it is a link");
        let secret = Identity::of(&fs::metadata(at("other/sub/secret.pdf")).unwrap());
        let imported = Imported {
            identity: &secret,
            checksum: "",
        };
        let removed = folder.remove(name, imported, &|| true).unwrap();
        assert!(matches!(removed, Removed::Missing), "{removed:?}");
        assert!(at("other/sub/secret.pdf").exists());
        assert!(fs::symlink_metadata(at("consume/secret.pdf")).is_ok());
    }

    #[test]
    fn a_pipe_does_not_stop_the_reader() {
        let place = tempfile::tempdir().unwrap();
        let pipe = place.path().join("x.pdf");
        let status = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(status.unwrap().success());
        fs::create_dir(place.path().join("sub")).unwrap();
        fs::write(place.path().join("a.pdf"), "").unwrap();
        let folder = SourceFolder::open(place.path(), "".as_ref()).unwrap();
        let mut entries = Vec::new();
        folder
            .each(|name, entry| entries.push((name, entry)))
            .unwrap();
        entries.sort_by(|(one, _), (other, _)| one.cmp(other));
        let expected = [
            ("a.pdf", Entry::File),
            ("sub", Entry::Folder),
            ("x.pdf", Entry::Other),
        ];
        assert_eq!(entries, expected.map(|(name, entry)| (name.into(), entry)));
        assert_eq!(folder.identity("x.pdf".as_ref()).unwrap(), None);
        let error = folder.open_file("x.pdf".as_ref()).unwrap_err();
        assert_eq!(error.to_string(), "it is not a regular file");
    }
}
