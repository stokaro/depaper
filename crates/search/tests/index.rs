//! An index keeps what it got, and says when it cannot be used.

mod common;

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::path::PathBuf;

use common::{TestIndex, entry, index};
use depaper_search::{Entry, Error, Folder, Index, Language, SMALLEST_MEMORY};

const ENGLISH: Option<Language> = Some(Language::English);

fn files(index: &TestIndex) -> Vec<PathBuf> {
    let files = fs::read_dir(index.folder.path()).unwrap();
    files.map(|file| file.unwrap().path()).collect()
}

/// The ID and the stamp of each entry.
fn stamps(index: &Index) -> Vec<(i64, i64)> {
    let stamps = index.stamps().unwrap().into_iter();
    stamps.map(|(id, stamp)| (id, stamp.stamp)).collect()
}

#[test]
fn an_entry_replaces_the_old_one() {
    let mut index = index(ENGLISH);
    index.put([entry(1, "old", ""), entry(2, "other", "")]);
    index.put([Entry {
        stamp: 5,
        ..entry(1, "new", "")
    }]);
    assert!(index.query("old").is_empty());
    assert_eq!(index.query("new"), [1]);
    assert_eq!(stamps(&index.index), [(1, 5), (2, 0)]);
    index.writer.remove(1);
    index.writer.commit().unwrap();
    assert_eq!(stamps(&index.index), [(2, 0)]);
}

#[test]
fn the_last_of_several_changes_counts() {
    let mut index = index(ENGLISH);
    index.put((1..=20).map(|stamp| Entry {
        stamp,
        ..entry(1, &format!("t{stamp}"), "")
    }));
    assert_eq!(stamps(&index.index), [(1, 20)]);
    assert_eq!(index.query("t20"), [1]);
    assert!(index.query("t19").is_empty());
}

#[test]
fn nothing_is_visible_before_the_commit() {
    let mut index = index(ENGLISH);
    index.writer.put(&entry(1, "early", "")).unwrap();
    assert!(index.index.is_empty());
    index.writer.commit().unwrap();
    assert_eq!(index.index.len(), 1);
}

/// Without a commit, the next writer begins with the state before.
#[test]
fn an_interrupted_writer_leaves_the_old_state() {
    let mut index = index(ENGLISH);
    index.put([entry(1, "first", "")]);
    index.writer.put(&entry(2, "second", "")).unwrap();
    let TestIndex {
        folder,
        index,
        writer,
        ..
    } = index;
    drop(writer);
    drop(index);
    let index = Index::open(folder.path(), ENGLISH, "").unwrap();
    assert_eq!(stamps(&index), [(1, 0)]);
    let mut writer = index.writer(SMALLEST_MEMORY, 1).unwrap();
    writer.put(&entry(3, "third", "")).unwrap();
    writer.commit().unwrap();
    assert_eq!(stamps(&index), [(1, 0), (3, 0)]);
}

#[test]
fn only_one_writer_works_at_a_time() {
    let index = index(ENGLISH);
    let other = Index::open(index.folder.path(), ENGLISH, "").unwrap();
    assert!(matches!(other.writer(SMALLEST_MEMORY, 1), Err(Error::Busy)));
    drop(index.writer);
    let mut writer = other.writer(SMALLEST_MEMORY, 1).unwrap();
    writer.put(&entry(1, "a", "")).unwrap();
    writer.commit().unwrap();
    // The first index does not notice it by itself.
    assert_eq!(index.index.len(), 0);
    index.index.refresh().unwrap();
    assert_eq!(index.index.len(), 1);
}

#[test]
fn another_language_or_version_needs_a_new_index() {
    let index = index(ENGLISH);
    let folder = index.folder.path();
    let problem = Index::open(folder, Some(Language::German), "")
        .err()
        .unwrap();
    assert_eq!(
        problem.to_string(),
        "the search index is for english and not for german"
    );
    let problem = Index::open(folder, None, "").err().unwrap();
    assert!(matches!(problem, Error::Outdated(_)), "{problem}");
    let problem = Index::open(folder, ENGLISH, "another").err().unwrap();
    assert_eq!(
        problem.to_string(),
        "the search index is of another archive"
    );
    Index::open(folder, ENGLISH, "").unwrap();
    // Version 1 has other base forms of Arabic words.
    for version in [0, 1] {
        let text = format!(r#"{{"version":{version},"language":"english","archive":""}}"#);
        fs::write(folder.join("depaper.json"), text).unwrap();
        let problem = Index::open(folder, ENGLISH, "").err().unwrap();
        let expected = "the search index is from another version of Depaper";
        assert_eq!(problem.to_string(), expected, "{version}");
    }
}

#[test]
fn a_damaged_index_is_an_error() {
    let mut index = index(ENGLISH);
    index.put((1..=50).map(|id| entry(id, "title", &format!("content {id}"))));
    assert_eq!(index.index.damaged_files().unwrap(), Vec::<String>::new());
    for file in files(&index) {
        let name = file.file_name().unwrap().to_str().unwrap().to_owned();
        if name.starts_with('.') || name.ends_with(".lock") {
            continue;
        }
        let old = fs::read(&file).unwrap();
        if name.contains('.') && !name.ends_with(".json") && old.len() > 1 {
            // One wrong byte in the middle.
            let mut new = old.clone();
            let middle = new.len() / 2;
            new[middle] ^= 0xff;
            fs::write(&file, &new).unwrap();
            let opened = Index::open(index.folder.path(), ENGLISH, "");
            let damaged = opened.and_then(|index| index.damaged_files());
            assert!(
                !damaged.is_ok_and(|files| files.is_empty()),
                "a wrong byte in {name}"
            );
        }
        fs::remove_file(&file).unwrap();
        let opened = Index::open(index.folder.path(), ENGLISH, "");
        let damaged = opened.and_then(|index| index.damaged_files());
        assert!(
            damaged.is_err() || name.ends_with("managed.json"),
            "{name} is missing"
        );
        fs::write(&file, old).unwrap();
    }
    Index::open(index.folder.path(), ENGLISH, "").unwrap();
}

/// The files are open, so a search does not need their names.
#[test]
fn a_search_goes_on_without_the_folder() {
    let mut index = index(ENGLISH);
    index.put([entry(1, "title", "content")]);
    fs::remove_dir_all(index.folder.path()).unwrap();
    assert_eq!(index.query("title"), [1]);
    assert_eq!(index.text("itle"), [1]);
    assert_eq!(index.index.last_change(), None);
    assert!(index.writer.commit().is_err());
}

#[test]
fn many_small_commits_become_few_files() {
    let mut index = index(ENGLISH);
    for id in 1..=40 {
        index.put([entry(id, "title", &format!("content {id}"))]);
        index.writer.tidy().unwrap();
    }
    while index.writer.tidy().unwrap() {
        std::thread::yield_now();
    }
    index.writer.commit().unwrap();
    let parts: BTreeSet<_> = files(&index)
        .iter()
        .filter(|file| file.extension().is_some_and(|name| name == "term"))
        .map(|file| file.file_stem().unwrap().to_owned())
        .collect();
    assert!(parts.len() < 12, "{}", parts.len());
    assert_eq!(index.query("title").len(), 40);
    assert!(index.index.last_change().is_some());
}

/// The entries of old changes leave the disk.
#[test]
fn many_changes_of_one_document_need_little_space() {
    let mut index = index(ENGLISH);
    for stamp in 1..=60 {
        let content = "some words of a text ".repeat(20);
        index.put([Entry {
            stamp,
            ..entry(1, "title", &content)
        }]);
        index.writer.tidy().unwrap();
    }
    while index.writer.tidy().unwrap() {
        std::thread::yield_now();
    }
    index.writer.commit().unwrap();
    assert_eq!(stamps(&index.index), [(1, 60)]);
    let size: u64 = files(&index)
        .iter()
        .map(|file| file.metadata().unwrap().len())
        .sum();
    assert!(size < 100_000, "{size}");
}

/// All words of the index, also those of entries that are gone, and the number
/// of files that only say which entries are gone.
fn words_on_the_disk(index: &TestIndex) -> (BTreeSet<String>, usize) {
    let engine = tantivy::Index::open_in_dir(index.folder.path()).unwrap();
    let mut words = BTreeSet::new();
    for part in engine.reader().unwrap().searcher().segment_readers() {
        for (field, entry) in engine.schema().fields() {
            if !entry.is_indexed() || !entry.field_type().is_str() {
                continue;
            }
            let part = part.inverted_index(field).unwrap();
            let mut terms = part.terms().stream().unwrap();
            while terms.advance() {
                words.insert(String::from_utf8_lossy(terms.key()).into_owned());
            }
        }
    }
    let marks = files(index).into_iter();
    let marks = marks.filter(|file| file.extension().is_some_and(|name| name == "del"));
    (words, marks.count())
}

/// Somebody who removes a document for good does not expect its words on the
/// disk.
#[test]
fn a_clean_index_has_no_text_of_removed_entries() {
    let mut index = index(ENGLISH);
    let content = |id| match id {
        7 => "The secret word is zyzzogeton".to_owned(),
        _ => format!("content {id}"),
    };
    index.put((1..=50).map(|id| entry(id, "title", &content(id))));
    let has_word = |index: &TestIndex| {
        let (words, _) = words_on_the_disk(index);
        words.iter().any(|word| word.contains("zyzzogeton"))
    };
    let finish = |index: &mut TestIndex| {
        while index.writer.tidy().unwrap() {
            std::thread::yield_now();
        }
    };
    index.writer.remove(7);
    index.writer.commit().unwrap();
    finish(&mut index);
    // One of fifty entries is too little for the usual work.
    assert!(has_word(&index));
    assert_eq!(words_on_the_disk(&index).1, 1);
    assert_eq!(index.index.cleaned_until(), 0);

    index.writer.clean(12);
    finish(&mut index);
    assert!(!has_word(&index));
    assert_eq!(words_on_the_disk(&index).1, 0);
    assert_eq!(index.index.cleaned_until(), 12);
    assert_eq!(index.query("title").len(), 49);
    assert!(index.index.damaged_files().unwrap().is_empty());
    // The files of the old parts are gone too.
    let parts: BTreeSet<_> = files(&index)
        .iter()
        .filter(|file| file.extension().is_some_and(|name| name == "term"))
        .map(|file| file.file_stem().unwrap().to_owned())
        .collect();
    assert_eq!(parts.len(), 1);

    // Without anything to do, only the value changes.
    index.writer.clean(13);
    assert!(!index.writer.tidy().unwrap());
    assert_eq!(index.index.cleaned_until(), 13);
}

/// `/dev/full` is a disk without space, but the engine needs a folder. A file
/// that cannot grow is the next best thing, so the folder loses its rights.
#[cfg(unix)]
#[test]
fn a_failed_commit_keeps_the_old_state() {
    use std::os::unix::fs::PermissionsExt;

    let mut index = index(ENGLISH);
    index.put([entry(1, "old", "")]);
    let folder = index.folder.path().to_owned();
    let set_mode = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
    set_mode(0o500);
    let is_root = OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join("x"))
        .is_ok();
    let result = index
        .writer
        .put(&entry(2, "new", ""))
        .and_then(|()| index.writer.commit());
    set_mode(0o700);
    assert!(is_root || result.is_err());
    assert_eq!(index.query("old"), [1]);
    drop(index.writer);
    let opened = Index::open(&folder, ENGLISH, "").unwrap();
    assert_eq!(opened.damaged_files().unwrap(), Vec::<String>::new());
    let mut writer = opened.writer(SMALLEST_MEMORY, 1).unwrap();
    writer.put(&entry(3, "after", "")).unwrap();
    writer.commit().unwrap();
    assert!(stamps(&opened).contains(&(3, 0)));
}

fn folder(path: &std::path::Path) -> Folder {
    Folder::new(path.join("search"), ENGLISH, "archive".into())
}

fn indexes(folder: &Folder) -> usize {
    let files = fs::read_dir(folder.path()).unwrap();
    files
        .filter(|file| file.as_ref().unwrap().path().is_dir())
        .count()
}

#[test]
fn a_new_index_counts_when_it_is_published() {
    let place = tempfile::tempdir().unwrap();
    let folder = folder(place.path());
    assert!(matches!(folder.open(), Err(Error::Missing)));
    let first = folder.begin().unwrap();
    assert!(matches!(folder.open(), Err(Error::Missing)));
    let first = first.publish().unwrap();
    assert_eq!(folder.current().as_deref(), Some(first.name()));

    let second = folder.begin().unwrap();
    let mut writer = second.index.writer(SMALLEST_MEMORY, 1).unwrap();
    writer.put(&entry(1, "a", "")).unwrap();
    writer.commit().unwrap();
    drop(writer);
    assert!(folder.open().unwrap().is_empty());
    // Somebody still fills it, so it stays.
    folder.remove_others().unwrap();
    assert_eq!(indexes(&folder), 2);
    second.publish().unwrap();
    assert_eq!(folder.open().unwrap().len(), 1);
    folder.remove_others().unwrap();
    assert_eq!(indexes(&folder), 1);
    assert_eq!(folder.open().unwrap().len(), 1);
}

/// What a hard kill leaves.
#[test]
fn an_unfinished_index_goes_away() {
    let place = tempfile::tempdir().unwrap();
    let folder = folder(place.path());
    folder.begin().unwrap().publish().unwrap();
    fs::create_dir(folder.path().join("index-1")).unwrap();
    fs::write(folder.path().join("index-1.lock"), "").unwrap();
    fs::create_dir(folder.path().join("something else")).unwrap();
    assert_eq!(indexes(&folder), 3);
    folder.remove_others().unwrap();
    assert_eq!(indexes(&folder), 2);
    assert!(!folder.path().join("index-1.lock").exists());
    folder.open().unwrap();
}

/// A server tries again and again, for example on a full disk.
#[test]
fn a_failed_build_leaves_nothing() {
    let place = tempfile::tempdir().unwrap();
    let folder = folder(place.path());
    let index = folder.begin().unwrap().publish().unwrap();
    let files = || {
        let files = fs::read_dir(folder.path()).unwrap();
        let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
        names.collect::<BTreeSet<_>>()
    };
    let expected = ["current", "folder.lock", index.name()];
    let expected = BTreeSet::from(expected.map(String::from));
    assert_eq!(files(), expected);

    drop(folder.begin().unwrap());
    assert_eq!(files(), expected);
    // The file for the new name cannot be written.
    let new = folder.path().join("current.new");
    fs::create_dir(&new).unwrap();
    for _ in 0..3 {
        assert!(folder.begin().unwrap().publish().is_err());
    }
    fs::remove_dir(new).unwrap();
    assert_eq!(files(), expected);
    assert_eq!(folder.current().as_deref(), Some(index.name()));
}

/// A server can still write into the old index when a command removes it.
#[test]
fn an_index_goes_away_while_somebody_writes_into_it() {
    let place = tempfile::tempdir().unwrap();
    let folder = folder(place.path());
    let mut old = folder.begin().unwrap().publish().unwrap();
    for round in 0..30 {
        let path = folder.path().join(old.name());
        let (started, is_started) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            (0..)
                .take_while(|number| fs::write(path.join(format!("{number}")), "").is_ok())
                .for_each(|number| {
                    if number == 20 {
                        started.send(()).unwrap();
                    }
                });
        });
        is_started.recv().unwrap();
        old = folder.begin().unwrap().publish().unwrap();
        let result = folder.remove_others();
        assert!(result.is_ok(), "{round}: {result:?}");
        assert_eq!(indexes(&folder), 1);
        server.join().unwrap();
    }
}

#[test]
fn an_interrupted_removal_goes_on() {
    let place = tempfile::tempdir().unwrap();
    let folder = folder(place.path());
    let index = folder.begin().unwrap().publish().unwrap();
    fs::create_dir_all(folder.path().join("index-1.old/part")).unwrap();
    folder.remove_others().unwrap();
    assert_eq!(indexes(&folder), 1);
    assert_eq!(folder.current().as_deref(), Some(index.name()));
}

/// The file could name any folder of the computer.
#[test]
fn the_file_names_only_a_folder_beside_it() {
    let place = tempfile::tempdir().unwrap();
    let folder = folder(place.path());
    let index = folder.begin().unwrap().publish().unwrap();
    for name in [
        "",
        "../search",
        "/tmp",
        "index-0",
        &format!("{}/", index.name()),
    ] {
        fs::write(folder.path().join("current"), name).unwrap();
        assert_eq!(folder.current(), None, "{name}");
    }
}
