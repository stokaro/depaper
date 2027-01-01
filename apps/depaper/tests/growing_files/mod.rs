//! Files that become ten gigabytes when somebody reads them, sent to a real server (#64).
//! They end their own import, with a reason for the user. The server needs little memory and
//! little disk space for them, and everybody else gets an answer during the work.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use depaper_database::System;
use depaper_test_documents::growing;
use serde_json::Value;

use crate::common::TestDatabase;
use crate::installation::{Client, Installation};
use crate::program::get;

const MEGABYTE: u64 = 1 << 20;

/// An answer takes some milliseconds. A computer that runs many tests can stand still for a
/// moment, but nobody waits for the end of an import.
const LONGEST_ANSWER: Duration = Duration::from_secs(5);

/// The PDF needs the most time, because qpdf writes all of its content anew. It took a minute
/// on a fast computer.
const LONGEST_IMPORT: Duration = Duration::from_secs(900);

/// The server itself never reads such a file, so it needs not more than for others.
const MOST_OF_SERVER: u64 = 400 * MEGABYTE;

/// A child process can take one gigabyte, and a few small programs run beside it.
const MOST_OF_CHILDREN: u64 = 1500 * MEGABYTE;

/// The copy of the file itself, and the files of the work. A program may write a file of
/// four gigabytes, and none of them comes near that.
const MOST_ON_DISK: u64 = 1500 * MEGABYTE;

/// What others see during the imports, and what the server uses.
#[derive(Debug, Default)]
struct Seen {
    answers: usize,
    slowest: Duration,
    server: u64,
    children: u64,
    disk: u64,
}

/// Asks the server as a monitor and as a reader do, until the work is over.
fn ask(client: &Client, server: u32, scratch: &Path, is_over: &AtomicBool) -> Seen {
    let mut seen = Seen::default();
    while !is_over.load(Ordering::Relaxed) {
        let start = Instant::now();
        let health = get(&client.address, "/healthz");
        assert!(health.starts_with("HTTP/1.1 200"), "{health}");
        let after = start.elapsed();
        let list = client.json("/api/documents/?fields=id,title", &[]);
        assert!(list["results"].is_array(), "{list}");
        seen.slowest = seen.slowest.max(after).max(start.elapsed() - after);
        seen.answers += 1;
        let (own, children) = memory(server);
        seen.server = seen.server.max(own);
        seen.children = seen.children.max(children);
        seen.disk = seen.disk.max(size(scratch));
        std::thread::sleep(Duration::from_millis(20));
    }
    seen
}

/// The bytes of all files below a folder. They come and go during the work.
fn size(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let sizes = entries.map(|entry| match entry.metadata() {
        Ok(data) if data.is_dir() => size(&entry.path()),
        Ok(data) => data.len(),
        Err(_) => 0,
    });
    sizes.sum()
}

/// The memory of a process, and of all processes below it. Other systems than Linux do not
/// say it, and have no limit for it either.
fn memory(process: u32) -> (u64, u64) {
    let number = |status: &str, name: &str| -> Option<u64> {
        let line = status.lines().find_map(|line| line.strip_prefix(name))?;
        line.split_whitespace().next()?.parse().ok()
    };
    let mut processes = Vec::new();
    for entry in fs::read_dir("/proc").into_iter().flatten().flatten() {
        // A process can end at any moment, and then its file is gone.
        let Ok(status) = fs::read_to_string(entry.path().join("status")) else {
            continue;
        };
        if let (Some(id), Some(parent)) = (number(&status, "Pid:"), number(&status, "PPid:")) {
            let kilobytes = number(&status, "VmRSS:").unwrap_or_default();
            processes.push((id, parent, kilobytes * 1024));
        }
    }
    let of = |wanted: u64| processes.iter().find(|(id, ..)| *id == wanted);
    let own = of(process.into()).map_or(0, |(.., bytes)| *bytes);
    let mut family = vec![u64::from(process)];
    let mut children = 0;
    while let Some(next) = family.pop() {
        for (id, parent, bytes) in &processes {
            if *parent == next {
                family.push(*id);
                children += bytes;
            }
        }
    }
    (own, children)
}

/// Uploads the file, and watches the server until the import ends.
fn import(client: &Client, server: u32, scratch: &Path, file: &growing::Named) -> Value {
    let (name, content) = file;
    let is_over = AtomicBool::new(false);
    let start = Instant::now();
    let (record, seen) = std::thread::scope(|scope| {
        let others = scope.spawn(|| ask(client, server, scratch, &is_over));
        let record = scope.spawn(|| {
            let task = client.upload(name, content).unwrap();
            client.end_of(&task, LONGEST_IMPORT)
        });
        let record = record.join();
        is_over.store(true, Ordering::Relaxed);
        (record.unwrap(), others.join().unwrap())
    });
    println!(
        "{name}: {:?}, {seen:?}, {}",
        start.elapsed(),
        record["result"]
    );
    assert!(
        seen.answers > 0 && seen.slowest < LONGEST_ANSWER,
        "{name}: {seen:?}"
    );
    assert!(seen.server < MOST_OF_SERVER, "{name}: {seen:?}");
    assert!(seen.children < MOST_OF_CHILDREN, "{name}: {seen:?}");
    assert!(seen.disk < MOST_ON_DISK, "{name}: {seen:?}");
    assert_eq!(size(scratch), 0, "{name} leaves something behind");
    record
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_grows_to_ten_gigabytes_ends_only_its_own_import() {
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = Installation::new(&database.settings);
    installation
        .command
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("DEPAPER_PDFIUM", crate::programs().pdfium);
    let server = installation.start();
    let client = installation.client(&server);
    let scratch = installation.folder.path().join("scratch");
    // With little content, they are usual documents. So the size alone is why the others fail.
    let small = growing::files(20_000).into_iter();
    for file in small.chain([("order.eml", growing::mail(20_000))]) {
        let record = import(&client, server.process.id(), &scratch, &file);
        assert_eq!(record["status"], "SUCCESS", "{}: {record}", file.0);
    }
    for file in growing::files(growing::SIZE) {
        let record = import(&client, server.process.id(), &scratch, &file);
        let (name, content) = file;
        assert_eq!(record["status"], "FAILURE", "{name}: {record}");
        let uploads = fs::read_dir(installation.uploads_folder()).unwrap();
        let mut kept = uploads.map(|entry| fs::read(entry.unwrap().path()).unwrap());
        assert!(kept.any(|kept| kept == content), "{name} is lost");
    }
    // A mail is more than its picture and its attachment, which nobody opens.
    let mail = ("order.eml", growing::mail(growing::SIZE));
    let record = import(&client, server.process.id(), &scratch, &mail);
    assert_eq!(record["status"], "SUCCESS", "{record}");
}
