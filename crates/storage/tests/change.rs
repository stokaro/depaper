//! Moves and deletions. A file is never lost and never replaces another one.

mod common;

use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::time::Duration;

use common::{TestMedia, content, names, tree};
use depaper_storage::{Error, Folder};

const LIMIT: Duration = Duration::from_secs(20);

fn move_file(media: &TestMedia, from: &str, to: &str) -> Result<(), Error> {
    let lock = media.store.lock(LIMIT).unwrap();
    lock.move_file(Folder::Originals, from, to)
}

fn delete(media: &TestMedia, name: &str) -> Result<(), Error> {
    let lock = media.store.lock(LIMIT).unwrap();
    lock.delete(Folder::Originals, name)
}

fn originals(media: &TestMedia) -> Vec<String> {
    names(&media.path(Folder::Originals, ""))
}

#[test]
fn a_moved_file_is_the_same_file_under_the_new_name() {
    let media = TestMedia::new();
    let old = media.put(Folder::Originals, "2024/März/a.pdf", b"a");
    let before = fs::metadata(&old).unwrap();
    move_file(&media, "2024/März/a.pdf", "2025/new/Ä.pdf").unwrap();
    let after = fs::metadata(media.path(Folder::Originals, "2025/new/Ä.pdf")).unwrap();
    assert_eq!(after.ino(), before.ino());
    assert_eq!(after.modified().unwrap(), before.modified().unwrap());
    // The empty folders are gone.
    assert_eq!(originals(&media), ["2025", "2025/new", "2025/new/Ä.pdf"]);
}

#[test]
fn a_folder_with_another_file_stays() {
    let media = TestMedia::new();
    media.put(Folder::Originals, "2024/a/x.pdf", b"x");
    media.put(Folder::Originals, "2024/a/y.pdf", b"y");
    media.put(Folder::Originals, "2024/.hidden", b"of the user");
    move_file(&media, "2024/a/x.pdf", "x.pdf").unwrap();
    assert!(originals(&media).contains(&"2024/a/y.pdf".into()));
    delete(&media, "2024/a/y.pdf").unwrap();
    assert_eq!(originals(&media), ["2024", "2024/.hidden", "x.pdf"]);
}

#[test]
fn the_root_folders_stay_when_they_are_empty() {
    let media = TestMedia::new();
    media.put(Folder::Originals, "a.pdf", b"a");
    delete(&media, "a.pdf").unwrap();
    assert!(originals(&media).is_empty());
    media.put(Folder::Originals, "a/b/c.pdf", b"a");
    delete(&media, "a/b/c.pdf").unwrap();
    assert!(originals(&media).is_empty());
}

#[test]
fn a_move_never_replaces_a_file() {
    let media = TestMedia::new();
    media.put(Folder::Originals, "a/x.pdf", b"x");
    media.put(Folder::Originals, "b/y.pdf", b"y");
    fs::create_dir(media.path(Folder::Originals, "folder")).unwrap();
    symlink("nowhere", media.path(Folder::Originals, "link")).unwrap();
    drop(media.store.lock(LIMIT).unwrap());
    let before = tree(&media.root);
    for name in ["b/y.pdf", "folder", "link"] {
        match move_file(&media, "a/x.pdf", name) {
            Err(Error::AlreadyExists { path }) => {
                assert_eq!(path, media.path(Folder::Originals, name));
            }
            other => panic!("{name}: {other:?}"),
        }
    }
    assert_eq!(tree(&media.root), before);
}

#[test]
fn a_failed_move_leaves_everything_as_it_was() {
    let media = TestMedia::new();
    media.put(Folder::Originals, "a/x.pdf", b"x");
    media.put(Folder::Originals, "file", b"y");
    drop(media.store.lock(LIMIT).unwrap());
    let before = content(tree(&media.path(Folder::Originals, "")));
    let long = "x".repeat(256);
    let too_long = format!("new/deep/{long}");
    let targets = [
        "../x.pdf",
        "/x.pdf",
        "file/x.pdf",
        &too_long,
        "new/.depaper-tmp-0123456789abcdef0123456789abcdef",
    ];
    for to in targets {
        move_file(&media, "a/x.pdf", to).unwrap_err();
    }
    match move_file(&media, "missing.pdf", "new/missing.pdf") {
        Err(Error::Missing { path }) => {
            assert_eq!(path, media.path(Folder::Originals, "missing.pdf"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(content(tree(&media.path(Folder::Originals, ""))), before);
}

#[test]
fn a_move_to_the_same_name_changes_nothing() {
    let media = TestMedia::new();
    media.put(Folder::Originals, "a/x.pdf", b"x");
    let before = tree(&media.path(Folder::Originals, ""));
    move_file(&media, "a/x.pdf", "a/x.pdf").unwrap();
    move_file(&media, "a/x.pdf", "a//./x.pdf").unwrap();
    assert_eq!(tree(&media.path(Folder::Originals, "")), before);
}

/// On a file system that ignores the case, both names mean one file.
#[test]
fn the_case_of_a_name_can_change() {
    let media = TestMedia::new();
    media.put(Folder::Originals, "invoice.pdf", b"x");
    move_file(&media, "invoice.pdf", "Invoice.pdf").unwrap();
    assert_eq!(originals(&media), ["Invoice.pdf"]);
    move_file(&media, "Invoice.pdf", "acme/invoice.pdf").unwrap();
    move_file(&media, "acme/invoice.pdf", "Acme/invoice.pdf").unwrap();
    assert_eq!(
        media.read(Folder::Originals, "Acme/invoice.pdf").unwrap(),
        b"x"
    );
    assert_eq!(originals(&media).len(), 2);
}

/// The same for the Unicode form. The file must survive in any case.
#[test]
fn the_unicode_form_of_a_name_can_change() {
    let media = TestMedia::new();
    let [composed, separate] = ["M\u{e4}rz.pdf", "Ma\u{308}rz.pdf"];
    media.put(Folder::Originals, separate, b"x");
    move_file(&media, separate, composed).unwrap();
    assert_eq!(media.read(Folder::Originals, composed).unwrap(), b"x");
    assert_eq!(originals(&media).len(), 1);
}

/// A file system without a rename that keeps existing files needs two steps,
/// and an interruption between them leaves both names.
#[test]
fn a_move_that_was_interrupted_between_its_two_names_can_be_repeated() {
    let media = TestMedia::new();
    let old = media.put(Folder::Originals, "old/x.pdf", b"x");
    let new = media.path(Folder::Originals, "new/x.pdf");
    fs::create_dir(new.parent().unwrap()).unwrap();
    fs::hard_link(&old, &new).unwrap();
    for name in ["old/x.pdf", "new/x.pdf"] {
        assert_eq!(media.read(Folder::Originals, name).unwrap(), b"x");
    }
    move_file(&media, "old/x.pdf", "new/x.pdf").unwrap();
    assert_eq!(originals(&media), ["new", "new/x.pdf"]);
    assert_eq!(media.read(Folder::Originals, "new/x.pdf").unwrap(), b"x");
}

#[test]
fn a_deleted_file_is_gone_and_a_missing_one_is_reported() {
    let media = TestMedia::new();
    media.put(Folder::Originals, "a/x.pdf", b"x");
    delete(&media, "a/x.pdf").unwrap();
    match delete(&media, "a/x.pdf") {
        Err(Error::Missing { .. }) => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn nothing_outside_the_folder_is_moved_or_deleted() {
    let media = TestMedia::new();
    let outside = media.directory.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("x.pdf"), "outside").unwrap();
    media.put(Folder::Originals, "a.pdf", b"a");
    symlink(&outside, media.path(Folder::Originals, "link")).unwrap();
    symlink(
        outside.join("x.pdf"),
        media.path(Folder::Originals, "x.pdf"),
    )
    .unwrap();
    drop(media.store.lock(LIMIT).unwrap());
    let before = tree(media.directory.path());

    let absolute = |name| outside.join(name).to_str().unwrap().to_owned();
    let mut results = Vec::new();
    for name in [
        "link/x.pdf",
        "x.pdf",
        "../../../outside/x.pdf",
        &absolute("x.pdf"),
    ] {
        results.push(delete(&media, name));
        results.push(move_file(&media, name, "b.pdf"));
    }
    for name in ["link/y.pdf", "../../../outside/y.pdf", &absolute("y.pdf")] {
        results.push(move_file(&media, "a.pdf", name));
    }
    for result in results {
        assert!(
            matches!(result, Err(Error::NameRefused { .. })),
            "{result:?}"
        );
    }
    assert_eq!(content(tree(media.directory.path())), content(before));
}

#[test]
fn only_regular_files_are_moved_and_deleted() {
    let media = TestMedia::new();
    fs::create_dir(media.path(Folder::Originals, "folder")).unwrap();
    for result in [
        delete(&media, "folder"),
        move_file(&media, "folder", "other"),
    ] {
        assert!(matches!(result, Err(Error::NotAFile { .. })), "{result:?}");
    }
    assert_eq!(originals(&media), ["folder"]);
}
