use std::fs::File;
use std::io;

use rustix::fs::{AtFlags, RenameFlags, linkat, renameat, renameat_with, statat, unlinkat};
use rustix::io::{Errno, Result};

/// Gives a file a new name, in the same or in another folder. A file that has
/// this name already is kept, and the result is `EXIST`.
///
/// After an interruption, the file has the old name, the new name, or both.
pub(crate) fn rename_new(from_folder: &File, from: &str, to_folder: &File, to: &str) -> Result<()> {
    match renameat_with(from_folder, from, to_folder, to, RenameFlags::NOREPLACE) {
        // NFS and some FUSE file systems cannot do it in one step.
        Err(errno) if is_unsupported(errno) => {}
        done => return done,
    }
    match link_and_unlink(from_folder, from, to_folder, to) {
        // File systems without hard links answer with different errors.
        Err(errno) if refuses_links(errno) => {}
        done => return done,
    }
    check_and_rename(from_folder, from, to_folder, to)
}

pub(crate) fn is_unsupported(errno: Errno) -> bool {
    [Errno::INVAL, Errno::NOSYS, Errno::NOTSUP, Errno::OPNOTSUPP].contains(&errno)
}

/// Whether a file cannot have a second name. This is an answer about one file
/// and not about the disk: Linux refuses a link to a file of another user, with
/// the same error as a file system without links. A file also has a largest
/// number of names.
pub(crate) fn refuses_links(errno: Errno) -> bool {
    is_unsupported(errno) || [Errno::PERM, Errno::MLINK].contains(&errno)
}

/// The system refuses a link to a name that exists.
fn link_and_unlink(from_folder: &File, from: &str, to_folder: &File, to: &str) -> Result<()> {
    linkat(from_folder, from, to_folder, to, AtFlags::empty())?;
    let removed = sync_folder(to_folder)
        .map_err(|error| Errno::from_io_error(&error).unwrap_or(Errno::IO))
        .and_then(|()| unlinkat(from_folder, from, AtFlags::empty()));
    if removed.is_err() {
        let _ = unlinkat(to_folder, to, AtFlags::empty());
    }
    removed
}

/// The last way, for a file system that offers nothing better. The caller has
/// the lock of the media folder, so no other Depaper process can create the
/// name between the two steps. A foreign program could.
fn check_and_rename(from_folder: &File, from: &str, to_folder: &File, to: &str) -> Result<()> {
    match statat(to_folder, to, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(_) => Err(Errno::EXIST),
        Err(Errno::NOENT) => renameat(from_folder, from, to_folder, to),
        Err(errno) => Err(errno),
    }
}

/// Makes the names in a folder durable. Some network file systems have no such
/// function for folders, and there is nothing else to do on them.
pub(crate) fn sync_folder(folder: &File) -> io::Result<()> {
    match folder.sync_all() {
        Err(error) if Errno::from_io_error(&error).is_some_and(is_unsupported) => Ok(()),
        done => done,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    type Rename = fn(&File, &str, &File, &str) -> Result<()>;

    /// The file system of the tests supports the first way, so the others are
    /// called directly.
    const WAYS: [(&str, Rename); 3] = [
        ("rename_new", rename_new),
        ("link_and_unlink", link_and_unlink),
        ("check_and_rename", check_and_rename),
    ];

    #[test]
    fn each_way_moves_a_file_and_keeps_an_existing_one() {
        for (way, rename) in WAYS {
            let directory = tempfile::tempdir().unwrap();
            let path = |name: &str| directory.path().join(name);
            for folder in ["a", "b"] {
                fs::create_dir(path(folder)).unwrap();
            }
            let [a, b] = ["a", "b"].map(|name| File::open(path(name)).unwrap());
            fs::write(path("a/old"), "content").unwrap();

            rename(&a, "old", &b, "new").unwrap();
            assert_eq!(fs::read(path("b/new")).unwrap(), b"content", "{way}");
            assert!(!path("a/old").exists(), "{way}");

            fs::write(path("a/old"), "other").unwrap();
            fs::create_dir(path("b/folder")).unwrap();
            std::os::unix::fs::symlink("nowhere", path("b/link")).unwrap();
            for name in ["new", "folder", "link"] {
                assert_eq!(rename(&a, "old", &b, name), Err(Errno::EXIST), "{way}");
            }
            assert_eq!(fs::read(path("a/old")).unwrap(), b"other", "{way}");
            assert_eq!(fs::read(path("b/new")).unwrap(), b"content", "{way}");
            assert_eq!(
                rename(&a, "missing", &b, "free"),
                Err(Errno::NOENT),
                "{way}"
            );
        }
    }
}
