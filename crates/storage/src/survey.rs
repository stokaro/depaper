//! A look at all files of the media folder that changes nothing.
//!
//! It can read for hours, so it stays out of the way of everybody else:
//!
//! - It takes no lock. A file can get another name or go at any moment, so the caller
//!   asks again before it believes that something is wrong.
//! - It gives the pages of the files back to the system. Otherwise a large archive would
//!   push everything else out of the memory of the computer. It also does that before it
//!   reads: the memory can still have the right content of a file that the disk has lost.
//! - It leaves the time of the last access as it is, if the system allows that. Only the
//!   owner of a file may ask for this.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, openat, statat};
use rustix::io::Errno;
use sha2::{Digest, Sha256};

use crate::lock::LOCK;
use crate::marker::ARCHIVE_MARKER;
use crate::place::{OPEN_FILE, OPEN_FOLDER, Place};
use crate::write::is_temporary_name;
use crate::{Error, Folder, Identity, MediaStore};

const BUFFER: usize = 256 * 1024;

/// The pages go back to the system after so many bytes.
const PORTION: u64 = 8 << 20;

/// What other programs write into every folder.
const FILES_OF_SYSTEMS: [&str; 4] = [".DS_Store", ".DS_STORE", "Thumbs.db", "desktop.ini"];

/// The folders of network storage and of programs that copy folders, with old and deleted
/// files.
const FOLDERS_OF_SYSTEMS: [&str; 4] = ["@eaDir", "#recycle", ".stfolder", ".stversions"];

/// Linux makes it in the first folder of a disk, and only the administrator of the
/// computer can look into it.
const LOST_AND_FOUND: &str = "lost+found";

/// Something that a walk through the media folder finds.
#[derive(Debug)]
pub enum Found {
    /// A file, a link, or anything else that is no folder.
    File(FoundFile),
    /// Nobody knows what is in it.
    ClosedFolder(Error),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundFile {
    pub path: PathBuf,
    /// Its folder, and its name below that. Nothing if it is in no folder of documents, or
    /// if its name is not a text.
    pub place: Option<(Folder, String)>,
}

impl MediaStore {
    /// The checksum of a file. The result is empty if `goes_on` has said no.
    pub fn quiet_checksum(
        &self,
        folder: Folder,
        name: &str,
        goes_on: impl Fn() -> bool,
    ) -> Result<Option<String>, Error> {
        let root = self.folder(folder);
        let place = Place::new(&root, name)?;
        let failed = |source| Error::at(place.path(), source);
        let mut file = place.open_file_with(|parent, name| {
            let name = name.as_bytes();
            quietly(Some(parent), name, OPEN_FILE)
        })?;
        // These are only wishes, and some file systems do not know them.
        let _ = give_back(&file, 0);
        let mut buffer = vec![0; BUFFER];
        let mut hash = Sha256::new();
        let (mut size, mut given_back) = (0, 0);
        loop {
            if !goes_on() {
                return Ok(None);
            }
            let count = match file.read(&mut buffer) {
                Ok(count) => count,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Err(failed(error)),
            };
            hash.update(&buffer[..count]);
            size += count as u64;
            if count == 0 || size - given_back >= PORTION {
                let _ = give_back(&file, given_back);
                given_back = size;
            }
            if count == 0 {
                break;
            }
        }
        let bytes = hash.finalize();
        Ok(Some(
            bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        ))
    }

    /// Goes through every folder below the media folder, and calls `found` for each file
    /// that does not belong to Depaper itself or to the system. It follows no link, except
    /// for the folders of [`Folder`]. `other` has folders that are nobody's business here.
    ///
    /// It ends early when `found` says no.
    pub fn walk(&self, other: &[PathBuf], mut found: impl FnMut(Found) -> bool) {
        let own: Vec<_> = Folder::ALL.map(|folder| self.folder(folder)).into();
        // A folder with another name for the same place would be a surprise there.
        let other: Vec<_> = other
            .iter()
            .filter_map(|path| path.canonicalize().ok())
            .collect();
        let mut folders = VecDeque::from([self.root().to_path_buf()]);
        while let Some(path) = folders.pop_front() {
            let may_be_link = own.iter().any(|own| own.starts_with(&path));
            if !other.is_empty() && path.canonicalize().is_ok_and(|path| other.contains(&path)) {
                continue;
            }
            let entries = match entries_of(&path, may_be_link) {
                Ok(entries) => entries,
                // Somebody has taken it away in the meantime.
                Err(Error::Missing { .. }) => continue,
                Err(_) if path == self.root().join(LOST_AND_FOUND) => continue,
                Err(error) => match found(Found::ClosedFolder(error)) {
                    true => continue,
                    false => return,
                },
            };
            for Entry { name, is_folder } in entries {
                let text = name.to_str().unwrap_or_default();
                let path = path.join(&name);
                if is_folder || own.iter().any(|own| own.starts_with(&path)) {
                    if !FOLDERS_OF_SYSTEMS.contains(&text) {
                        folders.push_back(path);
                    }
                    continue;
                }
                let is_lock = text == LOCK && path.parent() == Some(self.root());
                let is_known = FILES_OF_SYSTEMS.contains(&text) || text == ARCHIVE_MARKER;
                if is_lock || is_known || is_temporary_name(text) {
                    continue;
                }
                let place = self.place_of(&path);
                if !found(Found::File(FoundFile { path, place })) {
                    return;
                }
            }
        }
    }

    /// What is at a place that [`MediaStore::walk`] has found. Nothing if it is gone.
    pub fn identity_at(path: &Path) -> Option<Identity> {
        Some(Identity::of(&path.symlink_metadata().ok()?))
    }

    fn place_of(&self, path: &Path) -> Option<(Folder, String)> {
        Folder::ALL.into_iter().find_map(|folder| {
            let name = path.strip_prefix(self.folder(folder)).ok()?;
            Some((folder, name.to_str()?.to_owned()))
        })
    }
}

struct Entry {
    name: PathBuf,
    is_folder: bool,
}

fn entries_of(path: &Path, may_be_link: bool) -> Result<Vec<Entry>, Error> {
    use std::os::unix::ffi::OsStrExt;

    let failed = |errno| Error::at(path, errno);
    let flags = match may_be_link {
        true => OPEN_FOLDER,
        false => OPEN_FOLDER | OFlags::NOFOLLOW,
    };
    let folder = quietly(None, path.as_os_str().as_bytes(), flags).map_err(failed)?;
    let mut entries = Vec::new();
    for entry in Dir::read_from(&folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let name = entry.file_name();
        if [&b"."[..], b".."].contains(&name.to_bytes()) {
            continue;
        }
        let kind = match entry.file_type() {
            // Not every file system says it in the list.
            FileType::Unknown => match statat(&folder, name, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat) => FileType::from_raw_mode(stat.st_mode),
                Err(Errno::NOENT) => continue,
                Err(errno) => return Err(failed(errno)),
            },
            kind => kind,
        };
        entries.push(Entry {
            name: std::ffi::OsStr::from_bytes(name.to_bytes()).into(),
            is_folder: kind == FileType::Directory,
        });
    }
    Ok(entries)
}

/// Opens something without a new time of its last access. Only the owner may do that, so
/// for others it is opened as usual.
fn quietly(parent: Option<&File>, name: &[u8], flags: OFlags) -> Result<File, Errno> {
    let open = |flags| match parent {
        Some(parent) => openat(parent, name, flags, Mode::empty()),
        None => openat(CWD, name, flags, Mode::empty()),
    };
    #[cfg(target_os = "linux")]
    match open(flags | OFlags::NOATIME) {
        Err(Errno::PERM) => {}
        opened => return opened.map(File::from),
    }
    open(flags).map(File::from)
}

fn give_back(file: &File, from: u64) -> rustix::io::Result<()> {
    #[cfg(target_os = "linux")]
    rustix::fs::fadvise(file, from, None, rustix::fs::Advice::DontNeed)?;
    #[cfg(not(target_os = "linux"))]
    let _ = (file, from);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    use std::time::{Duration, SystemTime};

    use super::*;

    fn store(files: &[&str]) -> (tempfile::TempDir, MediaStore) {
        let place = tempfile::tempdir().unwrap();
        let media = MediaStore::open(place.path()).unwrap();
        for name in files {
            let path = place.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, name).unwrap();
        }
        (place, media)
    }

    /// The paths below the media folder, in the order of their names. A closed folder ends
    /// with a line.
    fn walk(media: &MediaStore, other: &[PathBuf]) -> Vec<String> {
        let mut all = Vec::new();
        media.walk(other, |found| {
            let (path, is_closed) = match found {
                Found::File(file) => (file.path, false),
                Found::ClosedFolder(Error::PermissionDenied { path }) => (path, true),
                Found::ClosedFolder(error) => panic!("{error}"),
            };
            let name = path.strip_prefix(media.root()).unwrap();
            let end = if is_closed { "/" } else { "" };
            all.push(format!("{}{end}", name.display()));
            true
        });
        all.sort();
        all
    }

    #[test]
    fn a_walk_finds_every_file_that_is_not_of_depaper_or_of_the_system() {
        let temporary = format!("documents/originals/.depaper-tmp-{}", "0a".repeat(16));
        let (place, media) = store(&[
            "media.lock",
            "documents/originals/0000001.pdf",
            "documents/originals/2024/.hidden",
            "documents/originals/2024/media.lock",
            "documents/originals/2024/Thumbs.db",
            "documents/originals/2024/.DS_Store",
            "documents/originals/2024/desktop.ini",
            "documents/originals/@eaDir/a.pdf",
            "documents/thumbnails/0000001.webp",
            "documents/other/a/b/c.txt",
            "documents/#recycle/a.pdf",
            "logo/logo.png",
            "removed/a.pdf",
            "x.txt",
            &temporary,
        ]);
        assert!(media.mark().is_empty());
        let names = [
            "documents/originals/0000001.pdf",
            "documents/originals/2024/.hidden",
            "documents/originals/2024/media.lock",
            "documents/other/a/b/c.txt",
            "documents/thumbnails/0000001.webp",
            "logo/logo.png",
            "x.txt",
        ];
        // Another way to the same folder.
        symlink(place.path().join("removed"), place.path().join("way")).unwrap();
        let other = [place.path().join("way"), place.path().join("nothing")];
        let mut found = walk(&media, &other);
        found.retain(|name| name != "way");
        assert_eq!(found, names);

        let mut places = Vec::new();
        media.walk(&[], |found| {
            if let Found::File(file) = found {
                places.extend(file.place);
            }
            true
        });
        let hidden = (Folder::Originals, "2024/.hidden".to_owned());
        let old = (Folder::OldThumbnails, "0000001.webp".to_owned());
        assert!(places.contains(&hidden) && places.contains(&old));
        assert_eq!(places.len(), 5);
    }

    #[test]
    fn a_walk_ends_when_nobody_wants_more() {
        let (_place, media) = store(&["documents/originals/a", "documents/originals/b"]);
        let count = Cell::new(0);
        media.walk(&[], |_| {
            count.set(count.get() + 1);
            false
        });
        assert_eq!(count.get(), 1);
    }

    /// An administrator can put a folder of documents on another disk. Any other link is
    /// only a file here, because it can lead everywhere, also back to the start.
    #[test]
    fn only_the_folders_of_documents_can_be_links() {
        let (place, media) = store(&["documents/archive/a.pdf"]);
        let disk = tempfile::tempdir().unwrap();
        fs::write(disk.path().join("0000001.pdf"), "x").unwrap();
        let originals = place.path().join("documents/originals");
        fs::remove_dir(&originals).unwrap();
        symlink(disk.path(), &originals).unwrap();
        symlink(place.path(), place.path().join("documents/circle")).unwrap();
        symlink("/nonexistent", place.path().join("broken")).unwrap();
        let names = [
            "broken",
            "documents/archive/a.pdf",
            "documents/circle",
            "documents/originals/0000001.pdf",
        ];
        assert_eq!(walk(&media, &[]), names);
    }

    #[test]
    fn a_folder_that_nobody_can_open_does_not_end_the_walk() {
        let (place, media) = store(&[
            "documents/originals/a/1.pdf",
            "documents/originals/b/2.pdf",
            "lost+found/3",
        ]);
        let closed = |name: &str, mode| {
            let folder = place.path().join(name);
            fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
        };
        closed("documents/originals/a", 0);
        closed("lost+found", 0);
        let is_root = fs::read_dir(place.path().join("lost+found")).is_ok();
        let found = walk(&media, &[]);
        closed("documents/originals/a", 0o755);
        closed("lost+found", 0o755);
        if !is_root {
            assert_eq!(
                found,
                ["documents/originals/a/", "documents/originals/b/2.pdf"]
            );
        }
    }

    #[test]
    fn a_checksum_leaves_no_trace() {
        let (place, media) = store(&["documents/originals/a.pdf"]);
        let path = place.path().join("documents/originals/a.pdf");
        let content = vec![7; 20_000_000];
        fs::write(&path, &content).unwrap();
        // With an access before the last change, every system writes a new time.
        let long_ago = SystemTime::now() - Duration::from_secs(1_000_000);
        let times = fs::FileTimes::new().set_accessed(long_ago);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(times)
            .unwrap();
        let accessed = || {
            path.metadata()
                .map(|file| (file.atime(), file.atime_nsec()))
                .unwrap()
        };
        let before = accessed();
        let known = media.checksum(Folder::Originals, "a.pdf").unwrap().sha256;
        let has_changed = accessed() != before;
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(times)
            .unwrap();
        let found = media
            .quiet_checksum(Folder::Originals, "a.pdf", || true)
            .unwrap();
        assert_eq!(found, Some(known));
        if cfg!(target_os = "linux") {
            assert_eq!(accessed(), before, "a usual read changes it: {has_changed}");
        }

        let left = Cell::new(3);
        let stopped = media.quiet_checksum(Folder::Originals, "a.pdf", || {
            left.set(left.get() - 1);
            left.get() > 0
        });
        assert_eq!((stopped.unwrap(), left.get()), (None, 0));
        let missing = media.quiet_checksum(Folder::Originals, "b.pdf", || true);
        assert!(matches!(missing, Err(Error::Missing { .. })));
    }
}
