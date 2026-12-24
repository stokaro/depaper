//! Files are opened by the name in the database, and never outside the folder.

mod common;

use std::fs;
use std::io::Read;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use common::{TestMedia, names, tree};
use depaper_storage::{Error, Folder, MediaStore, Refusal};

const FOLDERS: [(Folder, &str); 6] = [
    (Folder::Originals, "documents/originals"),
    (Folder::ArchiveFiles, "documents/archive"),
    (Folder::Thumbnails, "documents/depaper-thumbnails"),
    (Folder::OldThumbnails, "documents/thumbnails"),
    (Folder::ShareLinkBundles, "documents/share_link_bundles"),
    (Folder::Logo, "logo"),
];

#[test]
fn an_empty_media_folder_gets_the_missing_folders_and_nothing_else() {
    let media = TestMedia::new();
    let expected = ["documents", "documents/archive", "documents/originals"];
    assert_eq!(names(&media.root), expected);
}

/// A start leaves the media folder of an existing installation as it is. So the
/// folder of Depaper comes with its first file.
#[test]
fn the_folders_of_paperless_are_enough_for_a_start() {
    let directory = tempfile::tempdir().unwrap();
    for folder in ["originals", "archive", "thumbnails"] {
        fs::create_dir_all(directory.path().join("documents").join(folder)).unwrap();
    }
    let before = names(directory.path());
    let store = MediaStore::open(directory.path()).unwrap();
    let missing = store.open_file(Folder::Thumbnails, "0000001.webp");
    assert!(matches!(missing, Err(Error::Missing { .. })), "{missing:?}");
    assert_eq!(names(directory.path()), before);
}

#[test]
fn a_media_folder_that_does_not_exist_is_an_error() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(directory.path().join("file"), "").unwrap();
    for root in ["missing", "file"] {
        let root = directory.path().join(root);
        match MediaStore::open(&root) {
            Err(Error::MediaRootMissing { path }) => assert_eq!(path, root),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(names(directory.path()), ["file"]);
}

#[test]
fn an_existing_installation_stays_as_it_is() {
    let media = TestMedia::new();
    media.put(Folder::Originals, "2024/Kontoauszug März 2024.pdf", b"one");
    media.put(Folder::Originals, "2024/unknown to the database", b"two");
    media.put(Folder::ArchiveFiles, "2024/Rent_v2.pdf", b"three");
    media.put(Folder::OldThumbnails, "0000001.webp", b"four");
    media.put(Folder::ShareLinkBundles, "slug.zip", b"five");
    media.put(Folder::Logo, "logo.svg", b"six");
    fs::write(media.root.join("media.lock"), "").unwrap();
    let before = tree(&media.root);

    let store = MediaStore::open(&media.root).unwrap();
    store
        .open_file(Folder::Originals, "2024/Kontoauszug März 2024.pdf")
        .unwrap();
    store
        .open_file(Folder::Originals, "missing.pdf")
        .unwrap_err();

    assert_eq!(tree(&media.root), before);
}

#[test]
fn each_folder_has_the_place_of_the_contract() {
    let media = TestMedia::new();
    for (folder, path) in FOLDERS {
        assert_eq!(media.store.folder(folder), media.root.join(path));
        media.put(folder, "file", path.as_bytes());
        assert_eq!(media.read(folder, "file").unwrap(), path.as_bytes());
    }
}

#[test]
fn a_name_is_opened_exactly_as_it_is_stored() {
    let media = TestMedia::new();
    let longest = format!("{}.pdf", "x".repeat(251));
    let stored = [
        "0000012.pdf",
        "2024/Äcme & Söhne/Kontoauszug März_01.pdf",
        " x.pdf",
        "a:b?.pdf",
        "back\\slash.pdf",
        "日本語-テスト/emoji 😀.txt",
        "..hidden../...pdf",
        "no extension",
        "a/b/c/d/e/f/g/h.pdf",
        &longest,
    ];
    for name in stored {
        media.put(Folder::Originals, name, name.as_bytes());
        assert_eq!(
            media.read(Folder::Originals, name).unwrap(),
            name.as_bytes()
        );
    }
}

#[test]
fn a_relative_media_folder_is_found_from_the_working_directory() {
    let media = TestMedia::new();
    media.put(Folder::Originals, "a.pdf", b"a");
    // The working directory of the test process is shared, so the relative path
    // starts there and climbs to the root.
    let here = std::env::current_dir().unwrap();
    let up = "../".repeat(here.components().count() - 1);
    let root = media.root.canonicalize().unwrap();
    let relative = Path::new(&up).join(root.strip_prefix("/").unwrap());
    let store = MediaStore::open(&relative).unwrap();
    assert!(store.folder(Folder::Originals).is_absolute());
    store.open_file(Folder::Originals, "a.pdf").unwrap();
}

#[test]
fn names_that_can_lead_out_of_the_folder_are_refused() {
    let media = TestMedia::new();
    // Without the check, this file would be opened.
    fs::write(media.root.join("documents/secret"), "secret").unwrap();
    fs::create_dir(media.path(Folder::Originals, "a")).unwrap();
    let absolute = media.root.join("documents/secret");
    let refused = [
        ("../../../etc/hostname", Refusal::ParentFolder),
        ("../secret", Refusal::ParentFolder),
        ("a/../../secret", Refusal::ParentFolder),
        ("a/..", Refusal::ParentFolder),
        ("..", Refusal::ParentFolder),
        ("/etc/hostname", Refusal::Absolute),
        (absolute.to_str().unwrap(), Refusal::Absolute),
        ("", Refusal::Empty),
        (".", Refusal::Empty),
        ("./", Refusal::Empty),
        ("a\0b", Refusal::ZeroByte),
    ];
    for (folder, _) in FOLDERS {
        for (name, expected) in &refused {
            match media.read(folder, name) {
                Err(Error::NameRefused {
                    folder: found_folder,
                    name: found_name,
                    reason,
                }) => {
                    assert_eq!(found_folder, media.store.folder(folder));
                    assert_eq!(found_name, *name);
                    assert_eq!(reason, *expected);
                }
                other => panic!("{name:?}: {other:?}"),
            }
        }
    }
}

#[test]
fn the_message_for_a_refused_name_cannot_write_its_own_log_line() {
    let media = TestMedia::new();
    let error = media
        .read(Folder::Originals, "../a\nERROR b")
        .unwrap_err()
        .to_string();
    assert!(error.contains(r"../a\nERROR b"), "{error}");
    assert!(!error.contains('\n'), "{error}");
}

#[test]
fn symbolic_links_below_the_folder_are_refused() {
    let media = TestMedia::new();
    let outside = media.directory.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("x.pdf"), "outside").unwrap();
    media.put(Folder::Originals, "2024/real/x.pdf", b"inside");
    let link = |target: &Path, name: &str| {
        let path = media.path(Folder::Originals, name);
        symlink(target, &path).unwrap();
        path
    };
    let cases = [
        ("folder/x.pdf", link(&outside, "folder")),
        ("2024/deep/x.pdf", link(&outside, "2024/deep")),
        ("file.pdf", link(&outside.join("x.pdf"), "file.pdf")),
        // A link that stays inside is refused too: its target can change.
        ("near/x.pdf", link(Path::new("2024/real"), "near")),
        ("dangling.pdf", link(Path::new("nowhere"), "dangling.pdf")),
        ("loop/x.pdf", link(Path::new("loop"), "loop")),
    ];
    for (name, link) in cases {
        match media.read(Folder::Originals, name) {
            Err(Error::NameRefused {
                reason: Refusal::SymbolicLink(path),
                ..
            }) => assert_eq!(path, link),
            other => panic!("{name}: {other:?}"),
        }
    }
}

#[test]
fn the_folders_themselves_may_be_links_of_the_administrator() {
    let media = TestMedia::new();
    let disk = media.directory.path().join("disk");
    let originals = media.path(Folder::Originals, "");
    fs::rename(&originals, &disk).unwrap();
    symlink(&disk, media.root.join("documents/originals")).unwrap();
    let root = media.directory.path().join("link to media");
    symlink(&media.root, &root).unwrap();
    fs::write(disk.join("a.pdf"), "a").unwrap();

    let store = MediaStore::open(&root).unwrap();
    let mut content = String::new();
    store
        .open_file(Folder::Originals, "a.pdf")
        .unwrap()
        .read_to_string(&mut content)
        .unwrap();
    assert_eq!(content, "a");
    assert!(root.is_symlink() && media.root.join("documents/originals").is_symlink());
}

/// Another program replaces a folder by a link while files are opened.
#[test]
fn a_link_that_appears_during_the_opening_is_not_followed() {
    let media = TestMedia::new();
    let outside = media.directory.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("x.pdf"), "outside").unwrap();
    media.put(Folder::Originals, "a/x.pdf", b"inside");
    let [folder, folder_away, link_away] =
        ["a", "b", "link"].map(|name| media.path(Folder::Originals, name));
    symlink(&outside, &link_away).unwrap();

    let stop = AtomicBool::new(false);
    let (mut opened, mut refused) = (0, 0);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !stop.load(Ordering::Relaxed) {
                fs::rename(&folder, &folder_away).unwrap();
                fs::rename(&link_away, &folder).unwrap();
                fs::rename(&folder, &link_away).unwrap();
                fs::rename(&folder_away, &folder).unwrap();
            }
        });
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // Both states must have been seen, or the test proves nothing.
            let limit = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while (opened < 2000 || refused < 200) && std::time::Instant::now() < limit {
                match media.read(Folder::Originals, "a/x.pdf") {
                    Ok(content) => {
                        assert_eq!(content, b"inside");
                        opened += 1;
                    }
                    Err(Error::NameRefused { .. }) => refused += 1,
                    Err(_) => {}
                }
            }
        }));
        stop.store(true, Ordering::Relaxed);
        result.unwrap();
    });
    assert!(opened >= 2000 && refused >= 200, "{opened} {refused}");
}

#[test]
fn a_missing_file_is_told_apart_from_other_errors() {
    let media = TestMedia::new();
    media.put(Folder::Originals, "2024/a.pdf", b"a");
    for name in ["b.pdf", "2024/b.pdf", "2025/a.pdf"] {
        match media.read(Folder::Originals, name) {
            Err(Error::Missing { path }) => assert_eq!(path, media.path(Folder::Originals, name)),
            other => panic!("{name}: {other:?}"),
        }
    }
    let too_long = format!("{}.pdf", "x".repeat(252));
    match media.read(Folder::Originals, &too_long) {
        Err(Error::NameTooLong { .. }) => {}
        other => panic!("{other:?}"),
    }
    match media.read(Folder::Originals, "2024/a.pdf/b.pdf") {
        Err(Error::NotAFolder { path }) => {
            assert_eq!(path, media.path(Folder::Originals, "2024/a.pdf"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn only_regular_files_are_opened() {
    let media = TestMedia::new();
    fs::create_dir(media.path(Folder::Originals, "folder")).unwrap();
    // A named pipe without a writer would stop a careless reader forever.
    let pipe = media.path(Folder::Originals, "pipe");
    assert!(
        Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );
    for name in ["folder", "pipe"] {
        match media.read(Folder::Originals, name) {
            Err(Error::NotAFile { path }) => assert_eq!(path, media.path(Folder::Originals, name)),
            other => panic!("{name}: {other:?}"),
        }
    }
}

/// `ä` as one character, and as `a` with a separate mark. macOS file systems
/// treat both names as equal. Most Linux file systems keep them apart.
const FORMS: [&str; 2] = ["M\u{e4}rz", "Ma\u{308}rz"];

#[test]
fn the_other_unicode_form_of_a_name_is_reported_and_not_opened() {
    for (stored, on_disk) in [(FORMS[0], FORMS[1]), (FORMS[1], FORMS[0])] {
        for (stored, on_disk) in [
            (format!("{stored}.pdf"), format!("{on_disk}.pdf")),
            (format!("{stored}/a.pdf"), format!("{on_disk}/a.pdf")),
        ] {
            let media = TestMedia::new();
            media.put(Folder::Originals, &on_disk, b"found");
            let one_file = media.path(Folder::Originals, &stored).exists();
            match media.read(Folder::Originals, &stored) {
                Ok(content) => assert!(one_file && content == b"found"),
                Err(Error::OtherUnicodeForm { path, found }) => {
                    assert!(!one_file);
                    let first = |name: &str| name.split('/').next().unwrap().to_owned();
                    assert_eq!(path, media.path(Folder::Originals, &first(&stored)));
                    assert_eq!(found, media.path(Folder::Originals, &first(&on_disk)));
                }
                other => panic!("{other:?}"),
            }
        }
    }
}

#[test]
fn two_files_that_differ_only_in_the_unicode_form_are_not_mixed_up() {
    let media = TestMedia::new();
    let [composed, separate] = FORMS.map(|form| format!("{form}.pdf"));
    media.put(Folder::Originals, &composed, b"composed");
    if media.path(Folder::Originals, &separate).exists() {
        return; // This file system has only one name for both.
    }
    media.put(Folder::Originals, &separate, b"separate");
    let read = |name: &str| media.read(Folder::Originals, name).unwrap();
    assert_eq!(read(&composed), b"composed");
    assert_eq!(read(&separate), b"separate");
}
