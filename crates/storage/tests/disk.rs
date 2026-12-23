//! What happens when the disk or the rights do not allow a change.

mod common;

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use common::{TestMedia, content, names, tree};
use depaper_storage::{Error, Folder, MediaStore, free_space};

const LIMIT: Duration = Duration::from_secs(20);

/// Takes rights away and gives them back at the end, so that the folder can be
/// removed.
struct Rights(PathBuf, u32);

impl Rights {
    fn limit(path: PathBuf, mode: u32) -> Self {
        let old = fs::metadata(&path).unwrap().permissions().mode();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        assert!(
            fs::File::open(&path).is_err() || fs::File::create(path.join("probe")).is_err(),
            "run this test as a normal user, because root ignores the rights"
        );
        Self(path, old)
    }
}

impl Drop for Rights {
    fn drop(&mut self) {
        fs::set_permissions(&self.0, fs::Permissions::from_mode(self.1)).unwrap();
    }
}

#[test]
fn a_folder_without_write_permission_stays_as_it_is() {
    let media = TestMedia::new();
    media.put(Folder::Originals, "closed/a.pdf", b"a");
    media.put(Folder::Originals, "open/b.pdf", b"b");
    let lock = media.store.lock(LIMIT).unwrap();
    let before = content(tree(&media.root));
    let rights = Rights::limit(media.path(Folder::Originals, "closed"), 0o555);
    let folder = Folder::Originals;
    let results = [
        lock.store(folder, "closed/new.pdf", &mut &b"n"[..], None)
            .map(drop),
        lock.store(folder, "closed/new/new.pdf", &mut &b"n"[..], None)
            .map(drop),
        lock.move_file(folder, "open/b.pdf", "closed/b.pdf"),
        lock.move_file(folder, "closed/a.pdf", "open/a.pdf"),
        lock.delete(folder, "closed/a.pdf"),
    ];
    for result in results {
        match result {
            Err(Error::PermissionDenied { path }) => {
                assert!(path.starts_with(&media.root), "{path:?}");
            }
            other => panic!("{other:?}"),
        }
    }
    drop(rights);
    assert_eq!(content(tree(&media.root)), before);
}

#[test]
fn a_file_without_read_permission_is_told_apart_from_a_missing_one() {
    let media = TestMedia::new();
    let path = media.put(Folder::Originals, "a.pdf", b"a");
    let _rights = Rights::limit(path.clone(), 0o000);
    match media.store.checksum(Folder::Originals, "a.pdf") {
        Err(Error::PermissionDenied { path: found }) => assert_eq!(found, path),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_unreadable_folder_does_not_end_the_search_for_unfinished_files() {
    let media = TestMedia::new();
    let leftover = ".depaper-tmp-0123456789abcdef0123456789abcdef";
    let unfinished = [
        (Folder::Originals, format!("a/{leftover}")),
        (Folder::Originals, format!("z/{leftover}")),
        (Folder::Thumbnails, leftover.to_owned()),
    ];
    for (folder, name) in &unfinished {
        media.put(*folder, name, b"half");
    }
    let lost = media.path(Folder::Originals, "lost+found");
    fs::create_dir(&lost).unwrap();
    let lock = media.store.lock(LIMIT).unwrap();
    let _rights = Rights::limit(lost.clone(), 0o000);
    let leftovers = lock.remove_leftovers();
    assert_eq!(leftovers.removed, 3);
    match leftovers.skipped.as_slice() {
        [Error::PermissionDenied { path }] => assert_eq!(*path, lost),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_lock_file_of_another_user_is_named() {
    let media = TestMedia::new();
    let path = media.root.join("media.lock");
    fs::write(&path, "").unwrap();
    let _rights = Rights::limit(path.clone(), 0o000);
    match media.store.lock(LIMIT) {
        Err(Error::PermissionDenied { path: found }) => assert_eq!(found, path),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_free_space_of_a_folder_that_does_not_exist_is_an_error() {
    let directory = tempfile::tempdir().unwrap();
    assert!(free_space(directory.path()).unwrap() > 0);
    match free_space(&directory.path().join("missing")) {
        Err(Error::Missing { .. }) => {}
        other => panic!("{other:?}"),
    }
}

/// One of the file systems of `tools/test-disks.sh`.
fn test_disk(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join("depaper-test-disks").join(name);
    let device = |path: &Path| fs::metadata(path).map(|metadata| metadata.dev()).ok();
    assert!(
        device(&path).is_some() && device(&path) != device(&std::env::temp_dir()),
        "{} is not mounted, run `tools/test-disks.sh mount`",
        path.display()
    );
    path
}

/// The tests that use this disk must not fill it for each other.
fn small_disk() -> (PathBuf, MutexGuard<'static, ()>) {
    static USE: Mutex<()> = Mutex::new(());
    let guard = USE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    (test_disk("small"), guard)
}

#[test]
#[ignore = "needs a small disk, run `tools/test-disks.sh mount`"]
fn a_full_disk_leaves_the_old_files_and_no_new_one() {
    let (disk, _guard) = small_disk();
    let media = TestMedia::new_in(&disk);
    let first = vec![1; 1_000_000];
    let folder = Folder::Originals;
    let lock = media.store.lock(LIMIT).unwrap();
    lock.store(folder, "2024/first.pdf", &mut first.as_slice(), None)
        .unwrap();
    let before = content(tree(&media.root));
    let free = free_space(&media.root).unwrap();
    assert!(free > 1_000_000 && free < 4_000_000, "{free}");

    // A little more than the space, and much more.
    for size in [free as usize + 1, 10_000_000] {
        let second = vec![2; size];
        match lock.store(folder, "2025/second.pdf", &mut second.as_slice(), None) {
            Err(error @ Error::DiskFull { .. }) => {
                assert!(error.to_string().contains("free some space"), "{error}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(content(tree(&media.root)), before);
    }

    // A full disk does not stop a deletion, and then there is space again.
    lock.delete(folder, "2024/first.pdf").unwrap();
    let second = vec![2; 1_500_000];
    lock.store(folder, "2025/second.pdf", &mut second.as_slice(), None)
        .unwrap();
}

#[test]
#[ignore = "needs a small disk, run `tools/test-disks.sh mount`"]
fn a_file_can_move_to_a_folder_on_another_disk() {
    let (disk, _guard) = small_disk();
    let media = TestMedia::new();
    // The root of the originals may be a link. Its folder `small` is the disk.
    let originals = media.store.folder(Folder::Originals);
    fs::remove_dir(&originals).unwrap();
    symlink(disk.parent().unwrap(), &originals).unwrap();
    let own = media.directory.path().file_name().unwrap().to_str();
    let own = own.unwrap();
    let here = format!("{own}/a.pdf");
    let there = format!("small/{own}/deep/a.pdf");
    let path = |name: &str| originals.join(name);

    media.put(Folder::Originals, &here, b"content");
    let modified = fs::metadata(path(&here)).unwrap().modified().unwrap();
    let lock = media.store.lock(LIMIT).unwrap();
    lock.move_file(Folder::Originals, &here, &there).unwrap();
    assert!(!path(own).exists());
    assert_eq!(media.read(Folder::Originals, &there).unwrap(), b"content");
    let found = fs::metadata(path(&there)).unwrap().modified().unwrap();
    // The other file system may store whole seconds only.
    let difference = modified.duration_since(found).unwrap();
    assert!(difference < Duration::from_secs(1), "{difference:?}");

    // A file that does not fit stays where it is, and so does one with a rival.
    let large = format!("{own}/large.pdf");
    media.put(Folder::Originals, &large, &vec![3; 5_000_000]);
    let target = format!("small/{own}/new/large.pdf");
    match lock.move_file(Folder::Originals, &large, &target) {
        Err(Error::DiskFull { .. }) => {}
        other => panic!("{other:?}"),
    }
    match lock.move_file(Folder::Originals, &large, &there) {
        Err(Error::AlreadyExists { .. }) => {}
        other => panic!("{other:?}"),
    }
    assert_eq!(fs::metadata(path(&large)).unwrap().len(), 5_000_000);
    assert_eq!(
        names(&path(&format!("small/{own}"))),
        ["deep", "deep/a.pdf"]
    );

    lock.delete(Folder::Originals, &there).unwrap();
    lock.delete(Folder::Originals, &large).unwrap();
    assert!(!path(own).exists() && !path(&format!("small/{own}")).exists());
}

#[test]
#[ignore = "needs a read-only disk, run `tools/test-disks.sh mount`"]
fn a_read_only_disk_can_be_read_and_the_error_names_it() {
    let disk = test_disk("read-only");
    match MediaStore::open(&disk.join("empty")) {
        Err(Error::ReadOnly { path }) => assert_eq!(path, disk.join("empty/documents")),
        other => panic!("{other:?}"),
    }
    let store = MediaStore::open(&disk.join("media")).unwrap();
    let found = store.checksum(Folder::Originals, "a.txt").unwrap();
    assert_eq!(found.size, 8);
    match store.lock(LIMIT) {
        Err(error @ Error::ReadOnly { .. }) => {
            assert!(error.to_string().contains("media.lock"), "{error}");
        }
        other => panic!("{other:?}"),
    }
}

/// The bytes that the disk has received when the function returns are enough to
/// find the document after the power fails. This shows that the order of the
/// writes is right. It does not show that a real disk keeps what it received.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs a disk with a journal, run `tools/test-disks.sh mount`"]
fn a_stored_file_survives_a_power_failure() {
    let media = TestMedia::new_in(&test_disk("journal"));
    let lock = media.store.lock(LIMIT).unwrap();
    let bytes: Vec<u8> = (0..300_000_u32).map(|number| (number / 7) as u8).collect();

    let folder = Folder::Originals;
    lock.store(folder, "2025/a.pdf", &mut bytes.as_slice(), None)
        .unwrap();
    let stored = media.path(folder, "2025/a.pdf");
    assert!(after_power_failure(&stored) == bytes, "the file is damaged");

    lock.move_file(folder, "2025/a.pdf", "2026/b.pdf").unwrap();
    let moved = media.path(folder, "2026/b.pdf");
    assert!(after_power_failure(&moved) == bytes, "the file is damaged");
}

/// Copies the disk as it is at this moment, repairs the copy like a computer at
/// its next start, and reads a file from it.
#[cfg(target_os = "linux")]
fn after_power_failure(file: &Path) -> Vec<u8> {
    use std::process::Command;

    let disk = test_disk("journal");
    let directory = tempfile::tempdir().unwrap();
    let copy = directory.path().join("journal.img");
    fs::copy(disk.with_extension("img"), &copy).unwrap();
    let check = Command::new("/usr/sbin/e2fsck")
        .arg("-fy")
        .arg(&copy)
        .output()
        .unwrap();
    // 1 means that it repaired something.
    assert!(matches!(check.status.code(), Some(0 | 1)), "{check:?}");
    let name = file.strip_prefix(&disk).unwrap().display();
    let read = Command::new("/usr/sbin/debugfs")
        .args(["-R", &format!("cat \"/{name}\"")])
        .arg(&copy)
        .output()
        .unwrap();
    assert!(read.status.success(), "{read:?}");
    read.stdout
}
