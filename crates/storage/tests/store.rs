//! A new file is complete under its name, or it is not there.

mod common;

use std::fs;
use std::io::{self, Cursor, Read};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use common::{TestMedia, content, names, tree};
use depaper_storage::{Error, Folder, Identity, Refusal, StoredFile, extension, is_temporary_name};

const LIMIT: Duration = Duration::from_secs(20);

#[test]
fn a_recorded_batch_stops_at_a_collision_and_keeps_the_earlier_names() {
    for collision in [false, true] {
        let media = TestMedia::new();
        let lock = media.store.lock(LIMIT).unwrap();
        let folder = Folder::Originals;
        let batch = ["a/one", "b/two", "a/three", "b/four"];
        let files = batch.map(|name| {
            lock.prepare(folder, name, &mut name.as_bytes(), None)
                .unwrap()
        });
        let first = files[0].metadata().unwrap().ino();
        if collision {
            media.put(folder, "a/three", b"unrelated");
        }
        let kept = lock.keep_recorded(Vec::from(files));
        let read = |name| media.read(folder, name).unwrap();
        let found = names(&media.path(folder, ""));
        assert_eq!(
            fs::metadata(media.path(folder, "a/one")).unwrap().ino(),
            first
        );
        assert_eq!(read("a/one"), b"a/one");
        assert_eq!(read("b/two"), b"b/two");
        if collision {
            assert!(kept.is_err());
            assert_eq!(read("a/three"), b"unrelated");
            assert_eq!(found, ["a", "a/one", "a/three", "b", "b/two"]);
        } else {
            kept.unwrap();
            assert_eq!(read("a/three"), b"a/three");
            assert_eq!(read("b/four"), b"b/four");
            assert_eq!(found, ["a", "a/one", "a/three", "b", "b/four", "b/two"]);
        }
    }
}

#[test]
fn a_stored_file_has_the_bytes_and_the_time_of_its_source() {
    let media = TestMedia::new();
    let source = media.directory.path().join("photo.jpeg");
    // More than one buffer, and no multiple of a usual block.
    let content: Vec<u8> = (0..1_234_567_u32).map(|n| (n * 7 / 5) as u8).collect();
    fs::write(&source, &content).unwrap();
    let modified = SystemTime::UNIX_EPOCH + Duration::new(1_000_000_000, 0);
    let mut source = fs::File::options()
        .write(true)
        .read(true)
        .open(&source)
        .unwrap();
    source.set_modified(modified).unwrap();

    let name = format!("2024/Ärzte/photo{}", extension("image/jpeg", false));
    let lock = media.store.lock(LIMIT).unwrap();
    let time = source.metadata().unwrap().modified().ok();
    let stored = lock
        .store(Folder::Originals, &name, &mut source, time)
        .unwrap();

    assert_eq!(name, "2024/Ärzte/photo.jpg");
    assert_eq!(stored.size, content.len() as u64);
    // Calculated with another program.
    assert_eq!(
        stored.sha256,
        "15481484d6990bb3a18592798f93d2e4f06f052c430df069c4da087d9aa5647a"
    );
    assert_eq!(media.read(Folder::Originals, &name).unwrap(), content);
    let metadata = fs::metadata(media.path(Folder::Originals, &name)).unwrap();
    assert_eq!(metadata.modified().unwrap(), modified);
    assert_eq!(
        names(&media.path(Folder::Originals, "")),
        ["2024", "2024/Ärzte", "2024/Ärzte/photo.jpg"]
    );
}

#[test]
fn a_stored_file_has_the_usual_rights_of_the_process() {
    let media = TestMedia::new();
    let usual = media.directory.path().join("usual");
    fs::write(&usual, "").unwrap();
    store(&media, Folder::Originals, "a.pdf", b"a").unwrap();
    let mode = |path| fs::metadata(path).unwrap().permissions().mode();
    assert_eq!(mode(media.path(Folder::Originals, "a.pdf")), mode(usual));
}

#[test]
fn a_checksum_is_compared_with_the_file_on_disk() {
    let media = TestMedia::new();
    let stored = store(&media, Folder::ArchiveFiles, "a.pdf", b"hello world").unwrap();
    let expected = StoredFile {
        sha256: "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9".into(),
        size: 11,
    };
    assert_eq!(stored, expected);
    let check = |sha256: &str| media.store.verify(Folder::ArchiveFiles, "a.pdf", sha256);
    check(&stored.sha256).unwrap();
    assert_eq!(
        media.store.checksum(Folder::ArchiveFiles, "a.pdf").unwrap(),
        expected
    );

    let path = media.put(Folder::ArchiveFiles, "a.pdf", b"hello World");
    match check(&stored.sha256) {
        Err(Error::ChecksumMismatch {
            path: found_path,
            expected,
            found,
        }) => {
            assert_eq!(found_path, path);
            assert_eq!(expected, stored.sha256);
            assert_eq!(
                found,
                media
                    .store
                    .checksum(Folder::ArchiveFiles, "a.pdf")
                    .unwrap()
                    .sha256
            );
        }
        other => panic!("{other:?}"),
    }
    match media.store.checksum(Folder::ArchiveFiles, "b.pdf") {
        Err(Error::Missing { .. }) => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_empty_file_can_be_stored() {
    let media = TestMedia::new();
    let stored = store(&media, Folder::Originals, "empty.txt", b"").unwrap();
    assert_eq!(stored.size, 0);
    assert_eq!(
        stored.sha256,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn an_existing_file_is_never_replaced() {
    let media = TestMedia::new();
    media.put(Folder::Originals, "2024/a.pdf", b"first");
    fs::create_dir(media.path(Folder::Originals, "folder")).unwrap();
    symlink("nowhere", media.path(Folder::Originals, "link")).unwrap();
    let before = tree(&media.root);
    for name in ["2024/a.pdf", "folder", "link"] {
        match store(&media, Folder::Originals, name, b"second") {
            Err(Error::AlreadyExists { path }) => {
                assert_eq!(path, media.path(Folder::Originals, name));
            }
            other => panic!("{name}: {other:?}"),
        }
    }
    let mut after = tree(&media.root);
    after.remove(Path::new("media.lock"));
    assert_eq!(after, before);
}

/// Creates the final name at the last moment, when all bytes are read. A check
/// before the copy cannot see it.
struct Rival<'a> {
    content: Cursor<&'a [u8]>,
    path: PathBuf,
}

impl Read for Rival<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.content.read(buffer)?;
        if count == 0 {
            fs::write(&self.path, "rival")?;
        }
        Ok(count)
    }
}

#[test]
fn a_file_that_appears_during_the_copy_is_not_replaced() {
    let media = TestMedia::new();
    let mut source = Rival {
        content: Cursor::new(b"content"),
        path: media.path(Folder::Originals, "a.pdf"),
    };
    let lock = media.store.lock(LIMIT).unwrap();
    match lock.store(Folder::Originals, "a.pdf", &mut source, None) {
        Err(Error::AlreadyExists { .. }) => {}
        other => panic!("{other:?}"),
    }
    assert_eq!(media.read(Folder::Originals, "a.pdf").unwrap(), b"rival");
    assert_eq!(names(&media.path(Folder::Originals, "")), ["a.pdf"]);
}

/// A source that breaks after some bytes, such as a disk that is removed.
struct Broken(usize);

impl Read for Broken {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.0 == 0 {
            return Err(io::Error::other("the disk is gone"));
        }
        let count = buffer.len().min(self.0);
        self.0 -= count;
        Ok(count)
    }
}

#[test]
fn a_source_that_cannot_be_read_leaves_no_trace() {
    let media = TestMedia::new();
    let lock = media.store.lock(LIMIT).unwrap();
    match lock.store(Folder::Originals, "a/b/c.pdf", &mut Broken(300_000), None) {
        Err(Error::ReadSource(source)) => assert_eq!(source.to_string(), "the disk is gone"),
        other => panic!("{other:?}"),
    }
    assert!(names(&media.path(Folder::Originals, "")).is_empty());
}

#[test]
fn names_that_lead_out_of_the_folder_are_not_written() {
    let media = TestMedia::new();
    let outside = media.directory.path().join("outside");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, media.path(Folder::Originals, "link")).unwrap();
    for name in ["../a.pdf", "/tmp/a.pdf", "link/a.pdf", "link/b/a.pdf", ""] {
        match store(&media, Folder::Originals, name, b"a") {
            Err(Error::NameRefused { .. }) => {}
            other => panic!("{name}: {other:?}"),
        }
    }
    assert!(names(&outside).is_empty());
    assert!(media.path(Folder::Originals, "link").is_symlink());
}

#[test]
fn a_name_may_use_the_255_bytes_of_the_file_system() {
    let media = TestMedia::new();
    let longest = format!("{}/{}.pdf", "f".repeat(255), "x".repeat(251));
    store(&media, Folder::Originals, &longest, b"a").unwrap();
    assert_eq!(media.read(Folder::Originals, &longest).unwrap(), b"a");

    let before = names(&media.path(Folder::Originals, ""));
    for name in [
        format!("new/{}.pdf", "x".repeat(252)),
        format!("new/{}/a.pdf", "f".repeat(256)),
    ] {
        match store(&media, Folder::Originals, &name, b"a") {
            Err(Error::NameTooLong { .. }) => {}
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(names(&media.path(Folder::Originals, "")), before);
}

#[test]
fn a_file_in_the_place_of_a_folder_is_kept() {
    let media = TestMedia::new();
    media.put(
        Folder::Originals,
        "2024",
        b"a document without an extension",
    );
    match store(&media, Folder::Originals, "2024/a.pdf", b"a") {
        Err(Error::NotAFolder { path }) => assert_eq!(path, media.path(Folder::Originals, "2024")),
        other => panic!("{other:?}"),
    }
    assert_eq!(names(&media.path(Folder::Originals, "")), ["2024"]);
}

#[test]
fn both_unicode_forms_are_written_as_they_are_given() {
    let media = TestMedia::new();
    for name in ["M\u{e4}rz/\u{e4}.pdf", "Ju\u{308}li/u\u{308}.pdf"] {
        store(&media, Folder::Originals, name, name.as_bytes()).unwrap();
        assert_eq!(
            media.read(Folder::Originals, name).unwrap(),
            name.as_bytes()
        );
        assert!(names(&media.path(Folder::Originals, "")).contains(&name.to_owned()));
    }
}

#[test]
fn original_scans_have_their_own_folder() {
    let media = TestMedia::new();
    store(&media, Folder::ScanSources, "source", b"first").unwrap();
    assert!(store(&media, Folder::ScanSources, "source", b"second").is_err());
    assert_eq!(media.read(Folder::ScanSources, "source").unwrap(), b"first");
    assert!(names(&media.root).contains(&"documents/depaper-scans/source".to_owned()));
}

#[test]
fn the_folder_for_bundles_appears_with_the_first_bundle() {
    let media = TestMedia::new();
    store(&media, Folder::ShareLinkBundles, "slug.zip", b"zip").unwrap();
    store(&media, Folder::Logo, "logo.svg", b"svg").unwrap();
    let found = names(&media.root);
    assert!(found.contains(&"documents/share_link_bundles/slug.zip".into()));
    assert!(found.contains(&"logo/logo.svg".into()));
}

/// When a disk is not mounted anymore, new documents must not disappear in the
/// empty folder below it.
#[test]
fn a_folder_that_disappears_is_not_created_for_a_document() {
    let media = TestMedia::new();
    fs::remove_dir(media.path(Folder::Originals, "")).unwrap();
    match store(&media, Folder::Originals, "a.pdf", b"a") {
        Err(Error::Missing { path }) => assert_eq!(path, media.store.folder(Folder::Originals)),
        other => panic!("{other:?}"),
    }
    assert!(!media.store.folder(Folder::Originals).exists());
}

#[test]
fn only_leftover_temporary_files_are_removed() {
    let media = TestMedia::new();
    let leftover = ".depaper-tmp-0123456789abcdef0123456789abcdef";
    let similar = [
        ".depaper-tmp-0123456789abcdef0123456789abcdef.pdf",
        ".depaper-tmp-0123456789abcdef0123456789abcdeg",
        ".depaper-tmp-",
        "2024/.hidden",
        "2024/a.pdf",
    ];
    assert!(is_temporary_name(leftover));
    for name in similar {
        assert!(!is_temporary_name(name), "{name}");
        media.put(Folder::Originals, name, b"document");
    }
    // A folder and a link of this name are not files of Depaper.
    fs::create_dir_all(media.path(Folder::Originals, &format!("odd/{leftover}"))).unwrap();
    symlink("nowhere", media.path(Folder::Originals, leftover)).unwrap();
    let outside = media.directory.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join(leftover), "outside").unwrap();
    symlink(&outside, media.path(Folder::Originals, "link")).unwrap();
    fs::create_dir(media.store.folder(Folder::Logo)).unwrap();
    fs::create_dir(media.store.folder(Folder::Thumbnails)).unwrap();
    let before = content(tree(media.directory.path()));

    media.put(Folder::Originals, &format!("2024/{leftover}"), b"half");
    media.put(Folder::Originals, &format!("new/deep/{leftover}"), b"half");
    media.put(Folder::Thumbnails, leftover, b"half");
    media.put(Folder::Logo, leftover, b"half");
    let lock = media.store.lock(LIMIT).unwrap();
    for expected in [4, 0] {
        let leftovers = lock.remove_leftovers();
        assert_eq!(leftovers.removed, expected);
        assert!(leftovers.skipped.is_empty(), "{:?}", leftovers.skipped);
    }

    drop(lock);
    fs::remove_file(media.root.join("media.lock")).unwrap();
    assert_eq!(content(tree(media.directory.path())), before);
}

/// A document with such a name would be deleted as a leftover.
#[test]
fn a_document_cannot_get_the_name_of_a_temporary_file() {
    let media = TestMedia::new();
    let name = "2024/.depaper-tmp-0123456789abcdef0123456789abcdef";
    match store(&media, Folder::Originals, name, b"a") {
        Err(Error::NameRefused {
            reason: Refusal::Temporary,
            ..
        }) => {}
        other => panic!("{other:?}"),
    }
}

/// After a way back, paperless-ngx has other documents under the numbers of
/// Depaper, and it replaces the thumbnails there.
#[test]
fn depaper_writes_nothing_into_the_thumbnails_of_paperless() {
    let media = TestMedia::new();
    match store(&media, Folder::OldThumbnails, "0000001.webp", b"a") {
        Err(Error::NameRefused {
            reason: Refusal::ReadOnlyFolder,
            ..
        }) => {}
        other => panic!("{other:?}"),
    }
    store(&media, Folder::Thumbnails, "0000001.webp", b"a").unwrap();
    assert!(!media.path(Folder::OldThumbnails, "").exists());
}

#[test]
fn a_prepared_file_is_known_before_anybody_finds_it() {
    let media = TestMedia::new();
    let path = media.path(Folder::Originals, "2024/a.pdf");
    let lock = media.store.lock(LIMIT).unwrap();
    let time = Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000));
    let prepare = || lock.prepare(Folder::Originals, "2024/a.pdf", &mut &b"a"[..], time);

    drop(prepare().unwrap());
    let folder = media.path(Folder::Originals, "");
    assert!(names(&folder).is_empty(), "{:?}", names(&folder));

    let prepared = prepare().unwrap();
    assert!(!path.exists());
    let before = prepared.metadata().unwrap();
    assert_eq!(prepared.keep(&lock).unwrap().size, 1);
    let after = fs::metadata(&path).unwrap();
    assert_eq!(before.ino(), after.ino());
    assert_eq!(before.modified().unwrap(), after.modified().unwrap());

    // Another program can take the name in between.
    fs::remove_file(&path).unwrap();
    let prepared = prepare().unwrap_or_else(|error| panic!("{error}"));
    fs::write(&path, "of another program").unwrap();
    let kept = prepared.keep(&lock);
    assert!(matches!(kept, Err(Error::AlreadyExists { .. })), "{kept:?}");
    assert_eq!(fs::read(&path).unwrap(), b"of another program");
    assert_eq!(names(&folder), ["2024", "2024/a.pdf"]);
}

fn store(
    media: &TestMedia,
    folder: Folder,
    name: &str,
    mut content: &[u8],
) -> Result<StoredFile, Error> {
    let lock = media.store.lock(LIMIT).unwrap();
    lock.store(folder, name, &mut content, None)
}

/// A user or another program can replace a file, and its place says nothing
/// then.
#[test]
fn a_file_is_recognized_until_it_is_another_one() {
    let media = TestMedia::new();
    let folder = Folder::Originals;
    let seen = |name| media.store.identity(folder, name);
    let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let write = |name, content| {
        let path = media.put(folder, name, content);
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(modified).unwrap();
    };
    write("2024/a.txt", b"one");
    let first = seen("2024/a.txt").unwrap();
    assert_eq!(seen("2024/a.txt").as_ref(), Some(&first));
    let (identity, checksum) = media.store.read_identity(folder, "2024/a.txt").unwrap();
    assert_eq!(identity, first);
    assert_eq!(
        checksum,
        media.store.checksum(folder, "2024/a.txt").unwrap().sha256
    );

    // The same size and the same time. Files from one ZIP file can have both.
    write("2024/b.txt", b"two");
    let path = |name| media.path(folder, name);
    fs::rename(path("2024/a.txt"), path("c.txt")).unwrap();
    fs::rename(path("2024/b.txt"), path("2024/a.txt")).unwrap();
    assert_ne!(seen("2024/a.txt").unwrap(), first);
    assert_eq!(seen("c.txt").as_ref(), Some(&first));
    write("empty.txt", b"");
    assert!(seen("empty.txt").unwrap().is_empty());
    assert!(!first.is_empty() && !Identity::from_text("").is_empty());

    symlink(path("c.txt"), path("link.txt")).unwrap();
    for name in ["2024", "link.txt", "missing", "../originals/c.txt", ""] {
        assert_eq!(seen(name), None, "{name}");
    }
    assert!(matches!(
        media.store.read_identity(folder, "missing"),
        Err(Error::Missing { .. })
    ));
}
