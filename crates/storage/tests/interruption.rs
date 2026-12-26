//! A process that dies during a change loses nothing. Power failures are not
//! tested here: only the order of the writes protects against them.

mod common;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::{TestMedia, child, names};
use depaper_storage::{
    Extra, Folder, Identity, MediaLock, MediaStore, NameRemoved, SecondName, is_temporary_name,
};

const LIMIT: Duration = Duration::from_secs(20);
const SIZE: usize = 700_000;

/// The content of a file follows from its number, so that a damaged or
/// exchanged file is found.
fn content(id: usize) -> Vec<u8> {
    (0..SIZE).map(|n| (n / 251 + n + id * 31) as u8).collect()
}

fn first_name(id: usize) -> String {
    format!("in/{}/{id}", id % 3)
}

fn second_name(id: usize) -> String {
    format!("out/{}/{id}", id % 2)
}

/// Every second file gets its new name beside the old one, and the old one goes
/// later.
fn change_name(store: &MediaStore, lock: &MediaLock, id: usize) {
    let (first, second) = (first_name(id), second_name(id));
    if id.is_multiple_of(2) {
        return lock.move_file(Folder::Originals, &first, &second).unwrap();
    }
    let path = |name: &str| store.folder(Folder::Originals).join(name);
    let known = Identity::of(&fs::metadata(path(&first)).unwrap());
    let added = lock
        .add_name(Folder::Originals, &first, &second, true)
        .unwrap();
    assert_eq!(added, SecondName::Linked);
    let first = (&*first, Extra::Known(&known));
    let removed = lock.remove_name(Folder::Originals, first, (&second, &known));
    assert_eq!(removed.unwrap(), NameRemoved::Yes);
}

/// Stores, moves and deletes files until it is killed. It writes a line to the
/// journal when a file is stored, and before it deletes one.
#[test]
fn busy_process() {
    let Some(root) = std::env::var_os(common::CHILD) else {
        return;
    };
    let store = MediaStore::open(root.as_ref()).unwrap();
    let mut journal = File::create(store.folder(Folder::Logo).with_file_name("journal")).unwrap();
    println!("\nready");
    for id in 0..100_000 {
        let lock = store.lock(LIMIT).unwrap();
        let content = content(id);
        lock.store(
            Folder::Originals,
            &first_name(id),
            &mut content.as_slice(),
            None,
        )
        .unwrap();
        journal
            .write_all(format!("stored {id}\n").as_bytes())
            .unwrap();
        change_name(&store, &lock, id);
        if id % 3 == 0 {
            journal
                .write_all(format!("deleting {id}\n").as_bytes())
                .unwrap();
            lock.delete(Folder::Originals, &second_name(id)).unwrap();
        }
    }
}

#[test]
fn a_process_that_is_killed_at_any_moment_loses_no_file() {
    let (mut stored_files, mut leftovers) = (0, 0);
    let mut round = 0;
    // A busy computer can kill every process too early, so the test goes on
    // until files were stored and one was unfinished.
    while round < 40 || stored_files == 0 || leftovers == 0 {
        assert!(round < 1000, "{stored_files} {leftovers}");
        round += 1;
        let media = TestMedia::new();
        let mut process = child("busy_process", &media.root)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(process.stdout.take().unwrap()).lines();
        assert!(lines.any(|line| line.unwrap() == "ready"));
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        std::thread::sleep(Duration::from_micros(u64::from(
            now.subsec_micros() % (60_000 + 1_000 * round),
        )));
        process.kill().unwrap();
        process.wait().unwrap();

        let lock = media.store.lock(LIMIT).unwrap();
        let originals = media.store.folder(Folder::Originals);
        let files: BTreeSet<_> = names(&originals)
            .into_iter()
            .filter(|name| originals.join(name).is_file())
            .collect();
        let mut unfinished = 0;
        for name in &files {
            let file = name.rsplit('/').next().unwrap();
            if is_temporary_name(file) {
                unfinished += 1;
                continue;
            }
            let expected = content(file.parse().unwrap());
            assert!(
                media.read(Folder::Originals, name).unwrap() == expected,
                "{name} is damaged"
            );
        }

        let journal = fs::read_to_string(media.root.join("journal")).unwrap();
        for id in journal
            .lines()
            .filter_map(|line| line.strip_prefix("stored "))
        {
            stored_files += 1;
            let deleted = journal.lines().any(|line| line == format!("deleting {id}"));
            let id = id.parse().unwrap();
            assert!(
                deleted || files.contains(&first_name(id)) || files.contains(&second_name(id)),
                "{id} is lost, there is {files:?}"
            );
        }

        assert!(unfinished <= 1, "{files:?}");
        assert_eq!(lock.remove_leftovers().removed, unfinished);
        assert_eq!(
            names(&originals)
                .iter()
                .filter(|name| originals.join(name).is_file())
                .count() as u64,
            files.len() as u64 - unfinished
        );
        leftovers += unfinished;
    }
}

/// Ends the process without any cleanup after some bytes.
struct Deadly(usize);

impl Read for Deadly {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.0 == 0 {
            std::process::abort();
        }
        let count = buffer.len().min(self.0);
        buffer[..count].fill(b'x');
        self.0 -= count;
        Ok(count)
    }
}

const BYTES: &str = "DEPAPER_STORAGE_TEST_BYTES";

#[test]
fn process_that_dies_during_the_copy() {
    let Some(root) = std::env::var_os(common::CHILD) else {
        return;
    };
    let bytes = std::env::var(BYTES).unwrap().parse().unwrap();
    let lock = MediaStore::open(root.as_ref()).unwrap().lock(LIMIT);
    let _ = lock
        .unwrap()
        .store(Folder::Originals, "2024/a.pdf", &mut Deadly(bytes), None);
}

#[test]
fn an_unfinished_copy_never_has_the_final_name() {
    for bytes in [0, 1, 500_000] {
        let media = TestMedia::new();
        let status = child("process_that_dies_during_the_copy", &media.root)
            .env(BYTES, bytes.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(!status.success());

        let originals = media.store.folder(Folder::Originals);
        let left = names(&originals);
        assert_eq!(left.len(), 2, "{left:?}");
        assert_eq!(left[0], "2024");
        assert!(is_temporary_name(left[1].strip_prefix("2024/").unwrap()));
        let size = fs::metadata(originals.join(&left[1])).unwrap().len();
        assert_eq!(size, bytes as u64);

        // The name is free, and the next import works beside the leftover.
        let lock = media.store.lock(LIMIT).unwrap();
        lock.store(Folder::Originals, "2024/a.pdf", &mut &b"a"[..], None)
            .unwrap();
        assert_eq!(lock.remove_leftovers().removed, 1);
        assert_eq!(names(&originals), ["2024", "2024/a.pdf"]);
        lock.delete(Folder::Originals, "2024/a.pdf").unwrap();
        assert!(names(&originals).is_empty());
    }
}
