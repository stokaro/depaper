//! The watcher with real folders. Its clock stands still while nothing happens,
//! and then jumps, except in the tests with notifications of the system.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::symlink;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use depaper_consumption::{
    Answer, Archive, Away, Check, Choice, Found, Leftover, Settings, Watcher,
};
use depaper_storage::{Apart, Identity, OwnFolder, SourceFolder};
use tempfile::TempDir;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout};

const DELAY: Duration = Duration::from_millis(500);

/// Keeps what the watcher says, and gives the answers that a test has chosen.
#[derive(Clone, Default)]
struct Inbox(Arc<Mutex<Known>>);

#[derive(Default)]
struct Known {
    offers: Vec<Offer>,
    /// The next answers. After them, the answer is `Taken`.
    answers: Vec<Result<Answer, String>>,
    /// The answer for this file never changes.
    bad: Option<(PathBuf, Result<Answer, String>)>,
    /// Nothing but an offer works.
    has_no_list: bool,
    taken: HashMap<PathBuf, bool>,
    forgotten: Vec<PathBuf>,
    /// The folder, for a test with names of Depaper.
    folder: PathBuf,
    /// Whether the archive knows the files with such names.
    is_expected: bool,
    /// When the watcher has asked about such a name.
    finished: Vec<(Instant, bool)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Offer {
    name: PathBuf,
    size: u64,
    is_first: bool,
    still: Duration,
    at: Instant,
}

impl Archive for Inbox {
    async fn offer(&self, file: &Found, is_first: bool) -> Result<Answer, String> {
        let mut known = self.0.lock().unwrap();
        known.offers.push(Offer {
            name: file.name.clone(),
            size: file
                .identity
                .as_str()
                .split('-')
                .nth(1)
                .unwrap()
                .parse()
                .unwrap(),
            is_first,
            still: file.still,
            at: Instant::now(),
        });
        let answer = match &known.bad {
            Some((name, answer)) if *name == file.name => answer.clone(),
            _ if known.answers.is_empty() => Ok(Answer::Taken),
            _ => known.answers.remove(0),
        };
        if answer == Ok(Answer::Taken) {
            known.taken.insert(file.name.clone(), true);
        }
        answer
    }

    async fn taken(&self) -> Result<Vec<(PathBuf, bool)>, String> {
        let known = self.0.lock().unwrap();
        if known.has_no_list {
            return Err("no list".into());
        }
        let taken = known.taken.iter();
        Ok(taken.map(|(name, ended)| (name.clone(), *ended)).collect())
    }

    async fn finish(&self, name: &Path, is_abandoned: bool) -> Result<Leftover, String> {
        let mut known = self.0.lock().unwrap();
        known.finished.push((Instant::now(), is_abandoned));
        let folder = SourceFolder::open(&known.folder, Path::new("")).unwrap();
        if folder.is_back(name.as_os_str()).unwrap() {
            return Ok(Leftover::Gone);
        }
        if known.is_expected {
            return Ok(Leftover::Expected);
        }
        if !is_abandoned {
            return Ok(Leftover::Waits);
        }
        let name = folder.release(name.as_os_str()).unwrap();
        Ok(Leftover::Back(name.into()))
    }

    async fn forget(&self, names: &[PathBuf]) -> Result<(), String> {
        let mut known = self.0.lock().unwrap();
        if known.has_no_list {
            return Err("no list".into());
        }
        for name in names {
            known.taken.remove(name);
            known.forgotten.push(name.clone());
        }
        Ok(())
    }
}

impl Inbox {
    fn with(answers: impl IntoIterator<Item = Result<Answer, String>>) -> Self {
        let inbox = Self::default();
        inbox.0.lock().unwrap().answers = answers.into_iter().collect();
        inbox
    }

    fn offers(&self) -> Vec<Offer> {
        self.0.lock().unwrap().offers.clone()
    }

    fn names(&self) -> Vec<String> {
        let offers = self.offers().into_iter();
        offers
            .map(|offer| offer.name.to_str().unwrap().into())
            .collect()
    }

    fn forgotten(&self) -> Vec<PathBuf> {
        self.0.lock().unwrap().forgotten.clone()
    }

    async fn wait_for(&self, count: usize) -> Vec<Offer> {
        self.wait_until(|known| known.offers.len() >= count).await;
        self.offers()
    }

    async fn wait_until(&self, is_done: impl Fn(&Known) -> bool) {
        let done = async {
            while !is_done(&self.0.lock().unwrap()) {
                sleep(Duration::from_millis(10)).await;
            }
        };
        // Shorter than the time between two looks at everything.
        let result = timeout(Duration::from_secs(20), done).await;
        assert!(result.is_ok(), "offered only {:?}", self.names());
    }
}

fn settings(folder: &Path, interval: Option<u64>) -> Settings {
    let patterns = [r"^(?=(a+)+$)\1x".to_owned()];
    Settings {
        folder: folder.into(),
        choice: Choice::new(["pdf"], &patterns, &["private".into()], true).unwrap(),
        interval: interval.map(Duration::from_secs),
        delay: DELAY,
        apart: Arc::default(),
        check: None,
    }
}

/// Runs until the test drops it.
struct Running(JoinHandle<Away>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn watch(settings: Settings, inbox: &Inbox) -> Running {
    Running(tokio::spawn(Watcher::new(settings, inbox.clone()).run()))
}

fn folder() -> TempDir {
    tempfile::tempdir().unwrap()
}

#[tokio::test(start_paused = true)]
async fn a_waiting_file_is_offered_once_after_the_delay() {
    let (root, inbox, start) = (folder(), Inbox::default(), Instant::now());
    fs::create_dir(root.path().join("in")).unwrap();
    for name in ["b.pdf", "a.pdf", "in/c.pdf"] {
        fs::write(root.path().join(name), "text").unwrap();
    }
    for name in ["empty.pdf", "notes.txt", "._a.pdf"] {
        fs::write(root.path().join(name), "").unwrap();
    }
    let _running = watch(settings(root.path(), Some(3)), &inbox);
    sleep(Duration::from_mins(20)).await;
    assert_eq!(inbox.names(), ["a.pdf", "b.pdf", "in/c.pdf"]);
    let offers = inbox.offers();
    assert!(offers.iter().all(|offer| offer.is_first && offer.size == 4));
    assert!(offers.iter().all(|offer| offer.at >= start + DELAY));
    assert!(inbox.forgotten().is_empty());
}

/// The share was away when the server started, and comes back with a mistake.
#[tokio::test(start_paused = true)]
async fn the_questions_of_the_start_come_before_the_first_file() {
    let (root, inbox) = (folder(), Inbox::default());
    fs::write(root.path().join("a.pdf"), "text").unwrap();
    let answers = Arc::new(Mutex::new(vec![
        Err(ErrorKind::TimedOut),
        Ok(Err("the folder is read-only".to_owned())),
        Err(ErrorKind::TimedOut),
        Ok(Ok(())),
    ]));
    let check: Check = {
        let answers = Arc::clone(&answers);
        Arc::new(move || answers.lock().unwrap().remove(0).map_err(io::Error::from))
    };
    let mut settings = settings(root.path(), Some(60));
    settings.check = Some(check);
    let _running = watch(settings, &inbox);
    for left in (0..=3).rev() {
        assert!(inbox.offers().is_empty(), "{left}");
        sleep(Duration::from_secs(50)).await;
        assert_eq!(answers.lock().unwrap().len(), left);
        sleep(Duration::from_secs(10)).await;
    }
    // Nobody asks again.
    sleep(Duration::from_mins(10)).await;
    assert_eq!(inbox.names(), ["a.pdf"]);
}

/// Otherwise, a share that has hung for an hour gets its next look after ten hours.
#[tokio::test]
async fn a_look_that_hangs_makes_no_long_pause() {
    let (root, inbox) = (folder(), Inbox::default());
    fs::write(root.path().join("a.pdf"), "text").unwrap();
    let is_first = AtomicBool::new(true);
    let check: Check = Arc::new(move || {
        if !is_first.swap(false, Ordering::Relaxed) {
            return Ok(Ok(()));
        }
        std::thread::sleep(Duration::from_secs(1));
        Err(ErrorKind::TimedOut.into())
    });
    let mut settings = settings(root.path(), Some(1));
    settings.check = Some(check);
    let start = Instant::now();
    let _running = watch(settings, &inbox);
    while inbox.offers().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(8));
        sleep(Duration::from_millis(50)).await;
    }
}

/// A mount can lead there. The server says it at its start, and later only the log does.
#[tokio::test(start_paused = true)]
async fn nothing_is_taken_from_a_folder_of_depaper() {
    for own in ["", "in", "in/deep"] {
        let (root, inbox) = (folder(), Inbox::default());
        let path = root.path().join(own);
        let mut settings = settings(root.path(), Some(1));
        let folders = vec![OwnFolder {
            path: path.clone(),
            is_closed: true,
        }];
        settings.apart = Arc::new(Apart::new(folders));
        if !own.is_empty() {
            let _running = watch(settings.clone(), &inbox);
            fs::write(root.path().join("a.pdf"), "text").unwrap();
            sleep(Duration::from_secs(10)).await;
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("a.pdf"), "text").unwrap();
            sleep(Duration::from_mins(1)).await;
            assert_eq!(inbox.names(), ["a.pdf"]);
        }
        let inbox = Inbox::default();
        // A folder that was away at the start is no reason to end a server that works.
        let mut late = settings.clone();
        late.check = Some(Arc::new(|| Ok(Ok(()))));
        let mut running = watch(late, &inbox);
        let end = timeout(Duration::from_mins(5), &mut running.0).await;
        assert!(end.is_err(), "{own}: {end:?}");
        drop(running);
        assert!(
            !inbox
                .names()
                .iter()
                .any(|name| Path::new(name).starts_with(own))
        );

        let inbox = Inbox::default();
        let mut running = watch(settings, &inbox);
        match timeout(Duration::from_mins(1), &mut running.0).await {
            Ok(Ok(Away::Ours { folder, own })) => assert_eq!((&folder, &own), (&path, &path)),
            other => panic!("{own}: {other:?}"),
        }
        assert!(inbox.offers().is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn a_change_starts_the_delay_again() {
    let (root, inbox) = (folder(), Inbox::default());
    let path = root.path().join("a.pdf");
    let mut settings = settings(root.path(), Some(1));
    settings.delay = Duration::from_secs(5);
    let _running = watch(settings, &inbox);
    let mut file = File::create(&path).unwrap();
    for _ in 0..10 {
        file.write_all(b"part").unwrap();
        sleep(Duration::from_secs(4)).await;
    }
    let end = Instant::now();
    sleep(Duration::from_secs(20)).await;
    let offers = inbox.offers();
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].size, 40);
    assert!(offers[0].at >= end);

    // An empty file is one that somebody is going to write.
    file.set_len(0).unwrap();
    sleep(Duration::from_mins(1)).await;
    assert_eq!(inbox.offers().len(), 1);
    file.write_all(b"more").unwrap();
    sleep(Duration::from_mins(1)).await;
    let offers = inbox.offers();
    assert_eq!(offers.len(), 2);
}

/// The archive looks into the file, and the watcher counts the time.
#[tokio::test(start_paused = true)]
async fn a_file_without_an_end_waits_for_the_next_change() {
    let (root, start) = (folder(), Instant::now());
    let minute = Duration::from_mins(1);
    let inbox = Inbox::with([
        Ok(Answer::WithoutEnd(minute)),
        Ok(Answer::WithoutEnd(minute)),
        Ok(Answer::Later),
    ]);
    let path = root.path().join("a.pdf");
    fs::write(&path, "the first page").unwrap();
    let _running = watch(settings(root.path(), Some(1)), &inbox);
    sleep(minute / 2).await;
    assert_eq!(inbox.offers().len(), 1);
    // The next page comes. The import needs the delay again, and not the whole time.
    fs::write(&path, "the first page and the second one").unwrap();
    sleep(minute / 2).await;
    assert_eq!(inbox.offers().len(), 2);
    sleep(minute * 2).await;
    let offers = inbox.offers();
    let seconds = |time: Duration| (time.as_secs_f64() * 2.0).round() / 2.0;
    let times: Vec<_> = offers
        .iter()
        .map(|offer| seconds(offer.at - start))
        .collect();
    let still: Vec<_> = offers.iter().map(|offer| seconds(offer.still)).collect();
    // The look after the change can be up to a second later.
    assert_eq!(
        (times[0], still[0], still[1]),
        (0.5, 0.5, 0.5),
        "{times:?} {still:?}"
    );
    assert!((30.5..=31.5).contains(&times[1]), "{times:?}");
    assert_eq!(
        (times[2] - times[1], still[2]),
        (60.0, 60.5),
        "{times:?} {still:?}"
    );
    assert!(offers[..3].iter().all(|offer| offer.is_first));
    // The time goes on while the file waits for its turn.
    assert_eq!(still[3], 65.5, "{times:?} {still:?}");
}

#[tokio::test(start_paused = true)]
async fn the_archive_can_put_a_file_off() {
    let (root, start) = (folder(), Instant::now());
    let inbox = Inbox::with([
        Err("no connection".into()),
        Ok(Answer::HasChanged),
        Ok(Answer::Later),
    ]);
    fs::write(root.path().join("a.pdf"), "text").unwrap();
    let _running = watch(settings(root.path(), Some(1000)), &inbox);
    sleep(Duration::from_mins(5)).await;
    let offers = inbox.offers();
    let times: Vec<_> = offers
        .iter()
        .map(|offer| (offer.at - start).as_millis())
        .collect();
    let firsts: Vec<_> = offers.iter().map(|offer| offer.is_first).collect();
    assert_eq!(firsts, [true, true, true, false], "{times:?}");
    for (index, expected) in [500, 10_500, 11_000, 16_000].into_iter().enumerate() {
        assert!(
            (expected..expected + 100).contains(&times[index]),
            "{times:?}"
        );
    }
}

/// After a restart, thousands of files can wait for their imports.
#[tokio::test(start_paused = true)]
async fn the_watcher_asks_less_and_less_often() {
    let (root, start) = (folder(), Instant::now());
    let inbox = Inbox::with(vec![Ok(Answer::Later); 1000]);
    fs::write(root.path().join("a.pdf"), "text").unwrap();
    let _running = watch(settings(root.path(), Some(1000)), &inbox);
    sleep(Duration::from_hours(1)).await;
    let offers = inbox.offers();
    let times = offers.iter().map(|offer| (offer.at - start).as_secs());
    let expected = [0, 5, 15, 35, 75, 155, 315, 615, 915];
    assert_eq!(times.take(9).collect::<Vec<_>>(), expected);
    assert!(offers.len() < 20);
}

/// Such an answer can have a reason that never passes, and then the others must
/// not wait for it.
#[tokio::test(start_paused = true)]
async fn one_bad_file_waits_alone() {
    let answers = [
        (Ok(Answer::Refused("no".into())), 1, 20),
        (Err("no".into()), 10, 500),
    ];
    for (answer, seconds, most_offers) in answers {
        let (root, inbox) = (folder(), Inbox::default());
        inbox.0.lock().unwrap().bad = Some(("a.pdf".into(), answer));
        let _running = watch(settings(root.path(), Some(1)), &inbox);
        // It is the first one in each order.
        fs::write(root.path().join("a.pdf"), "text").unwrap();
        sleep(Duration::from_secs(1)).await;
        let longest = Duration::from_secs(seconds + 1) + 2 * DELAY;
        for index in 0..100 {
            for name in ["b", "c"] {
                fs::write(root.path().join(format!("{name}{index}.pdf")), "text").unwrap();
            }
            let start = Instant::now();
            inbox
                .wait_until(|known| known.taken.len() == 2 * (index + 1))
                .await;
            assert!(start.elapsed() < longest, "{:?}", start.elapsed());
            sleep(Duration::from_secs(30)).await;
        }
        let bad = inbox.names().iter().filter(|name| *name == "a.pdf").count();
        assert!((2..most_offers).contains(&bad), "{bad}");
    }
}

#[tokio::test(start_paused = true)]
async fn files_do_not_wait_for_the_list_of_the_archive() {
    let (root, inbox) = (folder(), Inbox::default());
    inbox.0.lock().unwrap().has_no_list = true;
    let _running = watch(settings(root.path(), Some(1)), &inbox);
    for index in 0..20 {
        let path = root.path().join("a.pdf");
        fs::write(&path, "text").unwrap();
        let start = Instant::now();
        inbox.wait_for(index + 1).await;
        assert!(start.elapsed() < 2 * Duration::from_secs(1) + DELAY);
        // The archive has to forget this one.
        fs::remove_file(&path).unwrap();
        sleep(Duration::from_secs(3)).await;
    }
    inbox.0.lock().unwrap().has_no_list = false;
    sleep(Duration::from_mins(1)).await;
    assert!(inbox.forgotten().contains(&"a.pdf".into()));
}

/// The archive forgets a file when the import finds something else there, and the
/// watcher has seen nothing of it.
#[tokio::test(start_paused = true)]
async fn a_file_that_the_archive_does_not_know_is_offered_again() {
    let (root, inbox) = (folder(), Inbox::default());
    fs::write(root.path().join("a.pdf"), "text").unwrap();
    let _running = watch(settings(root.path(), Some(3)), &inbox);
    inbox.wait_for(1).await;
    inbox.0.lock().unwrap().taken.clear();
    sleep(Duration::from_mins(6)).await;
    assert_eq!(inbox.offers().len(), 2);
}

/// Each offer is a task that fails, so there is an end.
#[tokio::test(start_paused = true)]
async fn a_file_that_changes_in_each_import_is_not_offered_for_ever() {
    let (root, inbox) = (folder(), Inbox::default());
    let path = root.path().join("a.pdf");
    fs::write(&path, "text").unwrap();
    let _running = watch(settings(root.path(), Some(3)), &inbox);
    let offers = async || {
        for _ in 0..120 {
            inbox.0.lock().unwrap().taken.clear();
            sleep(Duration::from_mins(1)).await;
        }
        inbox.offers().len()
    };
    assert_eq!(offers().await, 6);
    fs::write(&path, "longer text").unwrap();
    assert_eq!(offers().await, 6 + 6);
}

#[tokio::test(start_paused = true)]
async fn a_file_that_is_gone_is_forgotten() {
    let (root, inbox) = (folder(), Inbox::default());
    let path = root.path().join("a.pdf");
    fs::write(root.path().join("other.txt"), "text").unwrap();
    fs::write(&path, "text").unwrap();
    let old = [
        "old.pdf",
        "skipped.txt",
        "private/a.pdf",
        "away/a.pdf",
        "new.pdf",
    ];
    for name in old {
        let has_ended = name != "new.pdf";
        inbox.0.lock().unwrap().taken.insert(name.into(), has_ended);
    }
    let _running = watch(settings(root.path(), Some(3)), &inbox);
    inbox.wait_for(1).await;
    // Somebody deleted this one while no watcher ran. The settings hide two
    // others, and the import of the last one has not ended.
    let forgotten = inbox.forgotten();
    assert!(forgotten.contains(&"old.pdf".into()), "{forgotten:?}");
    for name in ["skipped.txt", "private/a.pdf", "new.pdf", "a.pdf"] {
        assert!(!forgotten.contains(&name.into()), "{forgotten:?}");
    }

    fs::remove_file(&path).unwrap();
    sleep(Duration::from_secs(10)).await;
    assert!(inbox.forgotten().contains(&"a.pdf".into()));
    fs::write(&path, "text").unwrap();
    let offers = inbox.wait_for(2).await;
    assert!(offers[1].is_first);
}

#[tokio::test(start_paused = true)]
async fn an_empty_folder_can_be_a_share_that_is_away() {
    let (root, inbox) = (folder(), Inbox::default());
    inbox.0.lock().unwrap().taken.insert("a.pdf".into(), true);
    let _running = watch(settings(root.path(), Some(3)), &inbox);
    sleep(Duration::from_mins(20)).await;
    assert!(inbox.forgotten().is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_folder_can_disappear_and_come_back() {
    let (root, inbox) = (folder(), Inbox::default());
    let place = root.path().join("consume");
    let away = root.path().join("away");
    fs::create_dir(&place).unwrap();
    fs::write(place.join("a.pdf"), "text").unwrap();
    let _running = watch(settings(&place, Some(3)), &inbox);
    inbox.wait_for(1).await;
    fs::rename(&place, &away).unwrap();
    sleep(Duration::from_mins(20)).await;
    fs::write(away.join("b.pdf"), "text").unwrap();
    fs::rename(&away, &place).unwrap();
    sleep(Duration::from_mins(1)).await;
    assert_eq!(inbox.names(), ["a.pdf", "b.pdf"]);
    assert!(inbox.forgotten().is_empty());
}

/// A program can wait for ever at a pipe, so nobody may open one.
#[tokio::test(start_paused = true)]
async fn strange_things_do_not_stop_the_watcher() {
    let (root, other, inbox) = (folder(), folder(), Inbox::default());
    fs::write(other.path().join("secret.pdf"), "text").unwrap();
    symlink(
        other.path().join("secret.pdf"),
        root.path().join("link.pdf"),
    )
    .unwrap();
    symlink(other.path(), root.path().join("folder")).unwrap();
    symlink("nothing", root.path().join("nothing.pdf")).unwrap();
    let _socket = UnixListener::bind(root.path().join("socket.pdf")).unwrap();
    let pipe = root.path().join("pipe.pdf");
    let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    let unclear = format!("{}.pdf", "a".repeat(60));
    fs::write(root.path().join(unclear), "text").unwrap();
    fs::write(root.path().join("z.pdf"), "text").unwrap();
    let _running = watch(settings(root.path(), Some(3)), &inbox);
    sleep(Duration::from_mins(20)).await;
    assert_eq!(inbox.names(), ["z.pdf"]);
}

#[tokio::test(start_paused = true)]
async fn a_single_run_ends_when_all_files_are_offered() {
    let (root, inbox) = (folder(), Inbox::with([Ok(Answer::Later)]));
    for name in ["a.pdf", "b.pdf"] {
        fs::write(root.path().join(name), "text").unwrap();
    }
    let watcher = Watcher::new(settings(root.path(), None), inbox.clone());
    assert_eq!(watcher.run_once().await.unwrap(), 2);
    assert_eq!(inbox.names(), ["a.pdf", "b.pdf"]);

    let watcher = Watcher::new(settings(&root.path().join("no"), None), inbox.clone());
    let error = watcher.run_once().await.unwrap_err();
    assert!(error.to_string().ends_with("/no"), "{error}");
}

#[tokio::test(start_paused = true)]
async fn a_single_run_does_not_wait_for_ever() {
    let (root, inbox, start) = (folder(), Inbox::default(), Instant::now());
    let path = root.path().join("a.pdf");
    fs::write(&path, "text").unwrap();
    let writer = tokio::spawn(async move {
        loop {
            let mut file = File::options().append(true).open(&path).unwrap();
            file.write_all(b"more").unwrap();
            sleep(DELAY / 2).await;
        }
    });
    let watcher = Watcher::new(settings(root.path(), None), inbox.clone());
    assert_eq!(watcher.run_once().await.unwrap(), 0);
    assert!(start.elapsed() < Duration::from_mins(2));
    writer.abort();
}

/// These need the notifications of the system. The tests do not wait while they
/// change the folder, so the watcher sees only the result.
#[cfg(target_os = "linux")]
mod notifications {
    use super::*;

    /// Starts a watcher that has seen the folder.
    async fn started(root: &Path, inbox: &Inbox) -> Running {
        fs::write(root.join("first.pdf"), "text").unwrap();
        let running = watch(settings(root, None), inbox);
        inbox.wait_for(1).await;
        running
    }

    #[tokio::test]
    async fn a_new_file_is_found_at_once() {
        let (root, inbox) = (folder(), Inbox::default());
        let _running = started(root.path(), &inbox).await;
        let path = root.path().join("a.pdf");
        let mut file = File::create(&path).unwrap();
        for _ in 0..5 {
            sleep(DELAY * 3 / 5).await;
            file.write_all(b"part").unwrap();
        }
        let end = Instant::now();
        let offers = inbox.wait_for(2).await;
        assert_eq!((offers[1].size, offers[1].is_first), (20, true));
        assert!(offers[1].at >= end + DELAY - Duration::from_millis(20));

        // The other name of the same content.
        fs::rename(&path, root.path().join("b.pdf")).unwrap();
        let offers = inbox.wait_for(3).await;
        assert_eq!(offers[2].name, Path::new("b.pdf"));
        assert_eq!(inbox.forgotten(), [PathBuf::from("a.pdf")]);
    }

    /// Without a look at the clock of the file: the size is the same, and a
    /// program can set the time back.
    #[tokio::test]
    async fn a_write_without_a_new_size_starts_the_delay_again() {
        let (root, inbox) = (folder(), Inbox::default());
        let _running = started(root.path(), &inbox).await;
        let path = root.path().join("a.pdf");
        fs::write(&path, "text").unwrap();
        let time = fs::metadata(&path).unwrap().modified().unwrap();
        for _ in 0..5 {
            sleep(DELAY * 3 / 5).await;
            let mut file = File::options().write(true).open(&path).unwrap();
            file.write_all(b"TEXT").unwrap();
            file.set_modified(time).unwrap();
        }
        assert_eq!(inbox.names(), ["first.pdf"]);
        inbox.wait_for(2).await;
    }

    #[tokio::test]
    async fn a_new_folder_has_files_before_somebody_watches_it() {
        let (root, inbox) = (folder(), Inbox::default());
        let _running = started(root.path(), &inbox).await;
        let deep = root.path().join("bills/2024");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("a.pdf"), "text").unwrap();
        fs::write(root.path().join("bills/b.pdf"), "text").unwrap();
        inbox.wait_for(3).await;
        assert_eq!(inbox.names()[1..], ["bills/2024/a.pdf", "bills/b.pdf"]);

        // The new folder has its own watch now.
        fs::write(deep.join("c.pdf"), "text").unwrap();
        inbox.wait_for(4).await;
        // Nobody gets a notification about files in a folder that moves in.
        let outside = folder();
        fs::write(outside.path().join("d.pdf"), "text").unwrap();
        fs::rename(outside.path(), root.path().join("moved")).unwrap();
        inbox.wait_for(5).await;
        assert_eq!(inbox.names()[3..], ["bills/2024/c.pdf", "moved/d.pdf"]);
    }

    #[tokio::test]
    async fn an_overflow_of_the_queue_loses_no_file() {
        let (root, inbox) = (folder(), Inbox::default());
        let _running = started(root.path(), &inbox).await;
        let limit = fs::read_to_string("/proc/sys/fs/inotify/max_queued_events").unwrap();
        let limit: usize = limit.trim().parse().unwrap();
        let path = root.path().join("noise.txt");
        // Equal notifications one after the other count once.
        for _ in 0..=limit / 2 {
            fs::write(&path, "text").unwrap();
            fs::remove_file(&path).unwrap();
        }
        for index in 0..20 {
            fs::write(root.path().join(format!("{index:02}.pdf")), "text").unwrap();
        }
        inbox.wait_for(21).await;
        let expected: Vec<_> = (0..20).map(|index| format!("{index:02}.pdf")).collect();
        assert_eq!(inbox.names()[1..], expected);
    }

    #[tokio::test]
    async fn the_folder_can_be_replaced() {
        let (root, inbox) = (folder(), Inbox::default());
        let place = root.path().join("consume");
        fs::create_dir(&place).unwrap();
        let _running = started(&place, &inbox).await;
        fs::rename(&place, root.path().join("old")).unwrap();
        fs::create_dir(&place).unwrap();
        fs::write(place.join("a.pdf"), "text").unwrap();
        inbox.wait_for(2).await;
        fs::write(place.join("b.pdf"), "text").unwrap();
        inbox.wait_for(3).await;
        assert_eq!(inbox.names(), ["first.pdf", "a.pdf", "b.pdf"]);
    }
}

/// Writes a file whose deletion a server has begun, and returns the name.
fn half_deleted(root: &Path, name: &str, text: &str) -> PathBuf {
    fs::write(root.join(name), text).unwrap();
    let identity = Identity::of(&fs::metadata(root.join(name)).unwrap());
    let own = format!(".depaper_0123abcd_{}_{name}", identity.as_str());
    fs::rename(root.join(name), root.join(&own)).unwrap();
    own.into()
}

fn all_names(root: &Path) -> Vec<String> {
    let entries = fs::read_dir(root).unwrap();
    let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.collect();
    names.sort();
    names
}

/// A server deletes the files that it knows, and the watcher does nothing to them.
#[tokio::test(start_paused = true)]
async fn a_name_of_depaper_goes_if_no_server_knows_the_file() {
    for (interval, is_expected) in [(Some(3), true), (Some(3), false), (Some(1000), false)] {
        let (root, inbox) = (folder(), Inbox::default());
        {
            let mut known = inbox.0.lock().unwrap();
            known.folder = root.path().into();
            known.is_expected = is_expected;
        }
        let own = half_deleted(root.path(), "a.pdf", "text");
        fs::write(root.path().join("b.pdf"), "other").unwrap();
        let start = Instant::now();
        let _running = watch(settings(root.path(), interval), &inbox);
        // Another server can be at work.
        sleep(Duration::from_secs(25)).await;
        assert_eq!(inbox.names(), ["b.pdf"]);
        assert_eq!(all_names(root.path()).len(), 2);
        sleep(Duration::from_secs(15)).await;
        let (left, offered) = match is_expected {
            true => ([own.to_str().unwrap(), "b.pdf"], &["b.pdf"][..]),
            false => (["a.pdf", "b.pdf"], &["b.pdf", "a.pdf"][..]),
        };
        assert_eq!(all_names(root.path()), left);
        assert_eq!(inbox.names(), offered);
        let finished = inbox.0.lock().unwrap().finished.clone();
        let end = finished.iter().find(|(_, is_abandoned)| *is_abandoned);
        if !is_expected {
            let end = end.unwrap().0 - start;
            assert!(end >= Duration::from_secs(30), "{end:?}");
        }
    }
}

/// A server has stopped after it gave the name back, and before the name of Depaper
/// was gone.
#[tokio::test(start_paused = true)]
async fn a_file_with_two_names_loses_only_the_one_of_depaper() {
    for is_expected in [true, false] {
        let (root, inbox) = (folder(), Inbox::default());
        {
            let mut known = inbox.0.lock().unwrap();
            known.folder = root.path().into();
            known.is_expected = is_expected;
        }
        let own = half_deleted(root.path(), "a.pdf", "text");
        fs::hard_link(root.path().join(own), root.path().join("a.pdf")).unwrap();
        let _running = watch(settings(root.path(), Some(1000)), &inbox);
        sleep(Duration::from_secs(1)).await;
        assert_eq!(all_names(root.path()), ["a.pdf"]);
        sleep(Duration::from_mins(5)).await;
        assert_eq!(inbox.names(), ["a.pdf"]);
        assert_eq!(all_names(root.path()), ["a.pdf"]);
    }
}

#[tokio::test(start_paused = true)]
async fn a_single_run_gives_a_file_its_name_back() {
    let (root, inbox) = (folder(), Inbox::default());
    inbox.0.lock().unwrap().folder = root.path().into();
    half_deleted(root.path(), "a.pdf", "text");
    let watcher = Watcher::new(settings(root.path(), None), inbox.clone());
    assert_eq!(watcher.run_once().await.unwrap(), 1);
    assert_eq!(inbox.names(), ["a.pdf"]);
    assert_eq!(all_names(root.path()), ["a.pdf"]);

    // It does not wait for the server.
    fs::remove_file(root.path().join("a.pdf")).unwrap();
    inbox.0.lock().unwrap().is_expected = true;
    half_deleted(root.path(), "b.pdf", "text");
    let start = Instant::now();
    let watcher = Watcher::new(settings(root.path(), None), inbox.clone());
    assert_eq!(watcher.run_once().await.unwrap(), 0);
    assert!(start.elapsed() < Duration::from_secs(1));
}

/// The names that Depaper gives must not wake the watcher again and again.
#[tokio::test]
async fn names_of_depaper_are_no_news() {
    let (root, inbox) = (folder(), Inbox::default());
    inbox.0.lock().unwrap().folder = root.path().into();
    let _running = watch(settings(root.path(), None), &inbox);
    fs::write(root.path().join("b.pdf"), "other").unwrap();
    inbox.wait_for(1).await;
    for index in 0..20 {
        let own = half_deleted(root.path(), &format!("{index}.pdf"), "text");
        sleep(Duration::from_millis(20)).await;
        fs::remove_file(root.path().join(own)).unwrap();
    }
    sleep(2 * DELAY).await;
    assert_eq!(inbox.names(), ["b.pdf"]);
    // Each notice would have been a reason to look at all of them.
    assert!(inbox.0.lock().unwrap().finished.len() <= 2);
}
