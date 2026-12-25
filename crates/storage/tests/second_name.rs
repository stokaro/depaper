//! A file gets a second name before the first one goes, so that a record in the
//! database always leads to it.

mod common;

use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::time::{Duration, SystemTime};

use common::{TestMedia, content, names, tree};
use depaper_storage::{Error, Extra, Folder, Identity, MediaLock, NameRemoved, SecondName};

const LIMIT: Duration = Duration::from_secs(20);
const FOLDER: Folder = Folder::Originals;

fn identity(media: &TestMedia, name: &str) -> Identity {
    Identity::of(&fs::metadata(media.path(FOLDER, name)).unwrap())
}

fn originals(media: &TestMedia) -> Vec<String> {
    names(&media.store.folder(FOLDER))
}

fn start(media: &TestMedia) -> MediaLock {
    media.store.lock(LIMIT).unwrap()
}

#[test]
fn both_names_lead_to_the_file_until_one_goes() {
    let media = TestMedia::new();
    media.put(FOLDER, "old/deep/a.pdf", b"content");
    let known = identity(&media, "old/deep/a.pdf");
    let lock = start(&media);
    let added = lock.add_name(FOLDER, "old/deep/a.pdf", "new/a.pdf", true);
    assert_eq!(added.unwrap(), SecondName::Linked);
    for name in ["old/deep/a.pdf", "new/a.pdf"] {
        assert_eq!(media.read(FOLDER, name).unwrap(), b"content");
        assert_eq!(identity(&media, name), known);
    }

    let old = ("old/deep/a.pdf", Extra::Known(&known));
    let removed = lock.remove_name(FOLDER, old, ("new/a.pdf", &known));
    assert_eq!(removed.unwrap(), NameRemoved::Yes);
    assert_eq!(originals(&media), ["new", "new/a.pdf"]);
    let again = lock.remove_name(FOLDER, old, ("new/a.pdf", &known));
    assert_eq!(again.unwrap(), NameRemoved::WasMissing);
    assert_eq!(media.read(FOLDER, "new/a.pdf").unwrap(), b"content");
}

#[test]
fn the_new_name_can_go_again() {
    let media = TestMedia::new();
    media.put(FOLDER, "old/a.pdf", b"content");
    let before = tree(&media.store.folder(FOLDER));
    let known = identity(&media, "old/a.pdf");
    let lock = start(&media);
    lock.add_name(FOLDER, "old/a.pdf", "new/deep/a.pdf", true)
        .unwrap();
    // After an interruption, nobody knows whether this is a link or a copy.
    let new = ("new/deep/a.pdf", Extra::Copy);
    let removed = lock.remove_name(FOLDER, new, ("old/a.pdf", &known));
    assert_eq!(removed.unwrap(), NameRemoved::Yes);
    assert_eq!(content(tree(&media.store.folder(FOLDER))), content(before));
}

#[test]
fn a_taken_name_stays_with_its_file() {
    let media = TestMedia::new();
    media.put(FOLDER, "old/a.pdf", b"content");
    // The same content is not the same file. It can belong to somebody else.
    media.put(FOLDER, "same.pdf", b"content");
    media.put(FOLDER, "other.pdf", b"other");
    fs::create_dir(media.path(FOLDER, "folder.pdf")).unwrap();
    symlink("nowhere", media.path(FOLDER, "link.pdf")).unwrap();
    fs::hard_link(
        media.path(FOLDER, "old/a.pdf"),
        media.path(FOLDER, "backup.pdf"),
    )
    .unwrap();
    let before = originals(&media);
    let lock = start(&media);
    for name in [
        "same.pdf",
        "other.pdf",
        "folder.pdf",
        "link.pdf",
        "backup.pdf",
    ] {
        match lock.add_name(FOLDER, "old/a.pdf", name, true) {
            Err(Error::AlreadyExists { path }) => assert_eq!(path, media.path(FOLDER, name)),
            other => panic!("{name}: {other:?}"),
        }
    }
    match lock.add_name(FOLDER, "old/a.pdf", "other.pdf/a.pdf", true) {
        Err(Error::NotAFolder { .. }) => {}
        other => panic!("{other:?}"),
    }
    match lock.add_name(FOLDER, "missing.pdf", "new/a.pdf", true) {
        Err(Error::Missing { path }) => assert_eq!(path, media.path(FOLDER, "missing.pdf")),
        other => panic!("{other:?}"),
    }
    assert_eq!(originals(&media), before);
    assert_eq!(media.read(FOLDER, "other.pdf").unwrap(), b"other");
}

#[test]
fn only_the_known_file_goes_and_only_beside_the_kept_one() {
    let media = TestMedia::new();
    media.put(FOLDER, "old.pdf", b"content");
    let known = identity(&media, "old.pdf");
    let lock = start(&media);
    lock.add_name(FOLDER, "old.pdf", "new.pdf", true).unwrap();

    // Somebody replaces the file at the old name.
    fs::remove_file(media.path(FOLDER, "old.pdf")).unwrap();
    media.put(FOLDER, "old.pdf", b"other");
    let old = ("old.pdf", Extra::Known(&known));
    let removed = lock.remove_name(FOLDER, old, ("new.pdf", &known));
    assert_eq!(removed.unwrap(), NameRemoved::OtherFile);
    assert_eq!(media.read(FOLDER, "old.pdf").unwrap(), b"other");

    // The caller can be wrong about a file that has another content.
    let other = identity(&media, "old.pdf");
    let old = ("old.pdf", Extra::Known(&other));
    let removed = lock.remove_name(FOLDER, old, ("new.pdf", &known));
    assert_eq!(removed.unwrap(), NameRemoved::OtherFile);

    // Without the kept file, the other one can be the last.
    let kept = ("new.pdf", &other);
    assert!(lock.remove_name(FOLDER, old, kept).is_err());
    fs::remove_file(media.path(FOLDER, "new.pdf")).unwrap();
    match lock.remove_name(FOLDER, old, ("new.pdf", &known)) {
        Err(Error::Missing { .. }) => {}
        other => panic!("{other:?}"),
    }
    assert_eq!(originals(&media), ["old.pdf"]);
}

/// Somebody can store one file twice, perhaps for other people. On one disk, a
/// move never leaves two files, so none of these is a copy that Depaper made.
#[test]
fn the_same_content_on_one_disk_is_not_a_copy() {
    let media = TestMedia::new();
    let time = SystemTime::now() - Duration::from_secs(1000);
    let put = |name: &str, content: &[u8], time: SystemTime| {
        let file = fs::File::open(media.put(FOLDER, name, content)).unwrap();
        file.set_modified(time).unwrap();
    };
    put("old.pdf", b"content", time);
    put("copy.pdf", b"content", time);
    put("own.pdf", b"content", time + Duration::from_secs(60));
    put("damaged.pdf", b"CONTENT", time);
    let known = identity(&media, "old.pdf");
    let lock = start(&media);
    for (name, expected) in [
        ("copy.pdf", NameRemoved::OtherFile),
        ("own.pdf", NameRemoved::OtherFile),
        ("damaged.pdf", NameRemoved::OtherFile),
        ("missing.pdf", NameRemoved::WasMissing),
        ("old.pdf", NameRemoved::SameName),
    ] {
        let extra = (name, Extra::Copy);
        let removed = lock.remove_name(FOLDER, extra, ("old.pdf", &known));
        assert_eq!(removed.unwrap(), expected, "{name}");
    }
    let all = ["copy.pdf", "damaged.pdf", "old.pdf", "own.pdf"];
    assert_eq!(originals(&media), all);
}

/// Where the disk takes two spellings for one name, the removal of "the other
/// one" would remove the file.
#[test]
fn two_spellings_of_one_name_never_lose_the_file() {
    for (old, new) in [
        ("invoice.pdf", "Invoice.pdf"),
        ("acme/a.pdf", "Acme/a.pdf"),
        ("Ma\u{308}rz.pdf", "M\u{e4}rz.pdf"),
        ("a.pdf", "a.pdf"),
    ] {
        let media = TestMedia::new();
        media.put(FOLDER, old, b"content");
        let known = identity(&media, old);
        let lock = start(&media);
        let extra = (old, Extra::Known(&known));
        match lock.add_name(FOLDER, old, new, true).unwrap() {
            SecondName::Linked => {
                let removed = lock.remove_name(FOLDER, extra, (new, &known));
                assert_eq!(removed.unwrap(), NameRemoved::Yes);
            }
            SecondName::Refused => {
                let removed = lock.remove_name(FOLDER, extra, (new, &known));
                assert_eq!(removed.unwrap(), NameRemoved::SameName);
                lock.move_file(FOLDER, old, new).unwrap();
            }
            copied => panic!("{copied:?}"),
        }
        assert_eq!(media.read(FOLDER, new).unwrap(), b"content");
        assert_eq!(fs::metadata(media.path(FOLDER, new)).unwrap().nlink(), 1);
    }
}

#[test]
fn nothing_outside_the_folder_gets_a_name_or_loses_one() {
    let media = TestMedia::new();
    media.put(FOLDER, "a.pdf", b"content");
    let outside = media.directory.path().join("outside.pdf");
    fs::write(&outside, "secret").unwrap();
    let known = identity(&media, "a.pdf");
    let lock = start(&media);
    for name in ["../../../outside.pdf", "/outside.pdf", "", "x/.."] {
        for (from, to) in [(name, "new.pdf"), ("a.pdf", name)] {
            let added = lock.add_name(FOLDER, from, to, true);
            assert!(matches!(added, Err(Error::NameRefused { .. })), "{added:?}");
        }
        let removed = lock.remove_name(FOLDER, (name, Extra::Copy), ("a.pdf", &known));
        assert!(matches!(removed, Err(Error::NameRefused { .. })));
    }
    let unfinished = format!(".depaper-tmp-{}", "0".repeat(32));
    let added = lock.add_name(FOLDER, "a.pdf", &unfinished, true);
    assert!(matches!(added, Err(Error::NameRefused { .. })), "{added:?}");
    assert_eq!(originals(&media), ["a.pdf"]);
    assert_eq!(fs::read(&outside).unwrap(), b"secret");
}
