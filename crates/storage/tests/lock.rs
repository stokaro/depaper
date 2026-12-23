//! One process at a time changes files in the media folder.

mod common;

use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use common::{TestMedia, child};
use depaper_storage::{Error, MediaStore};

const LONG: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_millis(300);

/// The other process. It takes the lock, says so, and holds it until it is
/// killed. Without the variable it is an empty test.
#[test]
fn another_process() {
    let Some(root) = std::env::var_os(common::CHILD) else {
        return;
    };
    let _lock = MediaStore::open(root.as_ref()).unwrap().lock(LONG).unwrap();
    println!("\nlocked");
    std::thread::sleep(Duration::from_secs(60));
}

struct Holder(Child);

impl Holder {
    fn start(media: &TestMedia) -> Self {
        let mut process = child("another_process", &media.root)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(process.stdout.take().unwrap()).lines();
        assert!(lines.any(|line| line.unwrap() == "locked"));
        Self(process)
    }

    fn kill(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_process_that_waits_gives_up_with_a_reason() {
    let media = TestMedia::new();
    let _holder = Holder::start(&media);
    let start = Instant::now();
    match media.store.lock(SHORT) {
        Err(error @ Error::LockTimeout { .. }) => {
            assert!(error.to_string().contains("another process"), "{error}");
        }
        other => panic!("{other:?}"),
    }
    let waited = start.elapsed();
    assert!(waited >= SHORT && waited < LONG, "{waited:?}");
}

#[test]
fn the_lock_of_a_killed_process_is_free() {
    let media = TestMedia::new();
    let mut holder = Holder::start(&media);
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| media.store.lock(LONG).map(drop));
        holder.kill();
        waiting.join().unwrap().unwrap();
    });
}

#[test]
fn threads_of_one_process_exclude_each_other() {
    let media = TestMedia::new();
    let inside = AtomicU32::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                // A copy of the store is not a way around the lock.
                let store = media.store.clone();
                for _ in 0..5 {
                    let _lock = store.lock(LONG).unwrap();
                    assert_eq!(inside.fetch_add(1, Ordering::SeqCst), 0);
                    std::thread::sleep(Duration::from_millis(1));
                    inside.fetch_sub(1, Ordering::SeqCst);
                }
            });
        }
    });
}

#[test]
fn the_lock_uses_the_file_that_an_installation_already_has() {
    let media = TestMedia::new();
    let path = media.root.join("media.lock");
    fs::write(&path, "").unwrap();
    let before = common::tree(&media.root);
    drop(media.store.lock(LONG).unwrap());
    assert_eq!(common::tree(&media.root), before);
}

/// A lock belongs to the file and not to its name. After the file is replaced,
/// everybody must agree on the new one.
#[test]
fn a_process_does_not_lock_a_file_that_was_replaced() {
    let media = TestMedia::new();
    let _holder = Holder::start(&media);
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| media.store.lock(LONG).unwrap());
        fs::remove_file(media.root.join("media.lock")).unwrap();
        let _lock = waiting.join().unwrap();
        match media.store.lock(SHORT) {
            Err(Error::LockTimeout { .. }) => {}
            other => panic!("{other:?}"),
        }
    });
}

/// The lock must not stay with a program that Depaper started.
#[test]
fn a_child_process_does_not_keep_the_lock() {
    let media = TestMedia::new();
    let lock = media.store.lock(LONG).unwrap();
    let mut program = Command::new("sleep").arg("30").spawn().unwrap();
    drop(lock);
    let next = media.store.lock(LONG);
    program.kill().unwrap();
    program.wait().unwrap();
    next.unwrap();
}
