//! Folders of users that do not answer.
//!
//! The consumption folder can be on a network share, and a share can hang for hours: a
//! program that reads there gets neither a byte nor an error. Nobody can stop its
//! thread then. So an import goes away from it after a while, and no other one begins
//! to read there. The queue asks [`Shares::waiting`], and leaves their tasks alone.

use std::collections::{HashMap, HashSet};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use depaper_database::escaped;
use depaper_storage::{is_of_the_network, mount_of};
use tokio::time::{Instant, sleep};

use super::blocking;

/// How long a folder may give nothing. A slow one that still sends something goes on.
const LONGEST_SILENCE: Duration = Duration::from_mins(1);

/// How often an import looks whether its folder still sends something.
const LOOK: Duration = Duration::from_secs(1);

/// How long nobody tries a folder again after an error of its network.
const PAUSE: Duration = Duration::from_mins(1);

/// How often an import may be too slow although the folder answers in the end. Then its
/// file is the reason, and it cannot hold up the other ones for ever.
const MOST_TRIES: u32 = 3;

/// How many threads of one folder may hang in mounts that are gone. With more, a new mount
/// has to wait for one of them.
pub(super) const MOST_OLD: usize = 8;

/// How many tasks come after the others. The queue asks for them with each start.
const LONGEST_ROUND: usize = 1000;

/// Why there is no answer from a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoAnswer {
    /// The folder is away. Its files are not the reason, and have to wait.
    Silent,
    /// The caller had no more time, and the folder is not the reason.
    Stopped,
}

/// The folders that did not answer the last time.
pub(super) struct Shares {
    shares: Mutex<HashMap<PathBuf, Share>>,
    mount_of: fn(&Path) -> Option<u64>,
}

impl Default for Shares {
    fn default() -> Self {
        Self {
            shares: Mutex::default(),
            mount_of,
        }
    }
}

struct Share {
    /// The threads that nobody waits for any more, with the tasks of their imports.
    left: Vec<(i64, Arc<Visit>)>,
    /// Nobody tries it before then.
    pause: Instant,
    /// The log has said that it does not answer.
    is_told: bool,
    /// How often the threads of a task came back too late, but with an answer. Each one
    /// took a minute or more, so there are never many of them.
    late: HashMap<i64, u32>,
    /// The threads that hang in a mount that is gone. Perhaps they never come back.
    old: Vec<Arc<Visit>>,
    /// The tasks that ended with an error of the network in this round. One file can
    /// always give it, so the others come first.
    lost: HashSet<i64>,
}

impl Share {
    /// Looks which threads have come back. `mount` is the one that the folder has now: a
    /// thread that hangs in another one says nothing about it.
    fn count(&mut self, mount: impl Fn() -> Option<u64>) {
        let over: Vec<_> = self
            .left
            .extract_if(.., |(_, visit)| visit.is_over())
            .collect();
        for (task, visit) in over {
            if visit.has_answer() {
                *self.late.entry(task).or_default() += 1;
            } else {
                self.lose(task);
            }
        }
        self.old.retain(|visit| !visit.is_over());
        if self.left.is_empty() || self.old.len() >= MOST_OLD {
            return;
        }
        let mount = mount();
        let old = self.left.extract_if(.., |(_, visit)| visit.mount != mount);
        self.old.extend(old.map(|(_, visit)| visit));
    }

    /// Notes an error of the network.
    fn lose(&mut self, task: i64) {
        self.pause = Instant::now() + PAUSE;
        // When it is the turn of a task again, all the others had theirs.
        if self.lost.len() == LONGEST_ROUND || !self.lost.insert(task) {
            self.lost = HashSet::from([task]);
        }
    }

    fn is_silent(&mut self, mount: impl Fn() -> Option<u64>) -> bool {
        self.count(mount);
        !self.left.is_empty() || Instant::now() < self.pause
    }
}

impl Shares {
    /// The folders whose files have to wait now, and the tasks that come after all others.
    pub fn waiting(&self) -> (Vec<PathBuf>, Vec<i64>) {
        let mut shares = self.lock();
        let silent = shares.iter_mut().filter_map(|(folder, share)| {
            let mount = || (self.mount_of)(folder);
            share.is_silent(mount).then_some(folder)
        });
        let silent = silent.cloned().collect();
        let lost = shares.values().flat_map(|share| &share.lost);
        (silent, lost.copied().collect())
    }

    /// Does some work in the folder of a user, in a thread that can wait there. The
    /// error is one of the file, or of the folder without its network. A file that is
    /// too slow several times gives an error as well.
    ///
    /// `stopped` is ready when the caller has no more time. The work can go on for a
    /// moment after [`NoAnswer`], or for hours. It has to end when `Visit::is_left` says
    /// so.
    pub async fn visit<T: Send + 'static>(
        &self,
        file: At<'_>,
        stopped: impl Future<Output = ()>,
        work: impl FnOnce(&Visit) -> io::Result<T> + Send + 'static,
    ) -> Result<io::Result<T>, NoAnswer> {
        let visit = Arc::new(Visit {
            mount: (self.mount_of)(file.folder),
            ..Visit::default()
        });
        let inside = Inside(Arc::clone(&visit));
        let work = blocking(move || {
            let result = work(&inside.0);
            let is_lost = result.as_ref().is_err_and(is_of_the_network);
            inside.0.is_lost.store(is_lost, Ordering::Relaxed);
            result
        });
        let end = tokio::select! {
            result = work => Ok(result),
            () = visit.silence() => Err(NoAnswer::Silent),
            () = stopped => Err(NoAnswer::Stopped),
        };
        match end {
            Ok(Err(error)) if is_of_the_network(&error) && !visit.is_elsewhere() => {
                self.leave(file, None, Some(&error));
                Err(NoAnswer::Silent)
            }
            Ok(result) => {
                self.greet(file);
                Ok(result)
            }
            Err(reason) => {
                visit.is_left.store(true, Ordering::Relaxed);
                if reason == NoAnswer::Stopped && visit.is_elsewhere() {
                    return Err(reason);
                }
                let times = self.leave(file, Some(visit), None);
                // Without a word from the folder, the import has done nothing, and a stop of
                // the server does not count as a try.
                if reason == NoAnswer::Stopped || times < MOST_TRIES {
                    return Err(NoAnswer::Silent);
                }
                let reason = format!(
                    "{MOST_TRIES} times, nothing came for {} seconds, although the folder answers",
                    LONGEST_SILENCE.as_secs()
                );
                Ok(Err(io::Error::new(ErrorKind::TimedOut, reason)))
            }
        }
    }

    /// Notes that a folder does not answer. The log says it once. The result is how often
    /// this happened with this import.
    fn leave(&self, file: At<'_>, left: Option<Arc<Visit>>, error: Option<&io::Error>) -> u32 {
        let At { folder, name, task } = file;
        let now = Instant::now();
        let mut shares = self.lock();
        let share = shares.entry(folder.into()).or_insert_with(|| Share {
            left: Vec::new(),
            pause: now,
            is_told: false,
            late: HashMap::new(),
            old: Vec::new(),
            lost: HashSet::new(),
        });
        share.count(|| (self.mount_of)(folder));
        if error.is_some() {
            share.lose(task);
        }
        share.left.extend(left.map(|visit| (task, visit)));
        let is_new = !std::mem::replace(&mut share.is_told, true);
        let times = share.late.get(&task).map_or(1, |late| late + 1);
        drop(shares);
        if is_new {
            let reason = error.map_or_else(String::new, |error| format!(" ({error})"));
            tracing::error!(
                "{} does not answer{reason}, so the imports of its files wait until it does, and \
                 all others go on; the last file that Depaper read there is {}",
                escaped(folder.display()),
                escaped(name.display())
            );
        }
        times
    }

    /// Notes that a folder has answered.
    fn greet(&self, file: At<'_>) {
        let At { folder, task, .. } = file;
        let mut shares = self.lock();
        let is_back = shares.get_mut(folder).is_some_and(|share| {
            share.lost.remove(&task);
            !share.is_silent(|| (self.mount_of)(folder)) && std::mem::take(&mut share.is_told)
        });
        drop(shares);
        if is_back {
            tracing::info!("{} answers again", escaped(folder.display()));
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<PathBuf, Share>> {
        // Each change is complete at once.
        self.shares.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The file of an import.
#[derive(Clone, Copy)]
pub(super) struct At<'a> {
    pub folder: &'a Path,
    pub name: &'a Path,
    pub task: i64,
}

/// The work of one thread in the folder of a user.
#[derive(Default)]
pub(super) struct Visit {
    /// What was mounted at the folder when the thread began.
    mount: Option<u64>,
    /// It grows with each block that comes from the folder.
    steps: AtomicU64,
    /// The thread does something at another place. Another disk can hang too, and then
    /// the folder is not the reason.
    is_elsewhere: AtomicBool,
    is_left: AtomicBool,
    /// It ended because the network of the folder was away.
    is_lost: AtomicBool,
    is_over: AtomicBool,
}

impl Visit {
    /// Whether nobody waits for the result any more.
    pub fn is_left(&self) -> bool {
        self.is_left.load(Ordering::Relaxed)
    }

    /// Notes that the thread begins something at another place, or that it is back.
    pub fn goes(&self, is_elsewhere: bool) {
        self.steps.fetch_add(1, Ordering::Relaxed);
        self.is_elsewhere.store(is_elsewhere, Ordering::Relaxed);
    }

    /// Reads a file of the folder. What the caller does with a block belongs to another
    /// place.
    pub fn reader<'a, R: Read>(&'a self, file: &'a mut R) -> impl Read + 'a {
        Reader(self, file)
    }

    fn is_over(&self) -> bool {
        // `is_lost` is written before.
        self.is_over.load(Ordering::Acquire)
    }

    fn has_answer(&self) -> bool {
        !self.is_lost.load(Ordering::Relaxed)
    }

    fn is_elsewhere(&self) -> bool {
        self.is_elsewhere.load(Ordering::Relaxed)
    }

    /// Is ready when the folder has given nothing for [`LONGEST_SILENCE`].
    async fn silence(&self) {
        let mut last = (Instant::now(), self.steps.load(Ordering::Relaxed));
        while last.0.elapsed() < LONGEST_SILENCE {
            sleep(LOOK).await;
            let steps = self.steps.load(Ordering::Relaxed);
            if steps != last.1 || self.is_elsewhere() {
                last = (Instant::now(), steps);
            }
        }
    }
}

/// Says that the thread has come back, also after a panic.
struct Inside(Arc<Visit>);

impl Drop for Inside {
    fn drop(&mut self) {
        self.0.is_over.store(true, Ordering::Release);
    }
}

struct Reader<'a, R>(&'a Visit, &'a mut R);

impl<R: Read> Read for Reader<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.is_elsewhere.store(false, Ordering::Relaxed);
        self.0.steps.fetch_add(1, Ordering::Relaxed);
        let read = self.1.read(buffer);
        self.0.steps.fetch_add(1, Ordering::Relaxed);
        // After the last block, the caller looks at the file again.
        let has_block = matches!(read, Ok(count) if count > 0);
        self.0.is_elsewhere.store(has_block, Ordering::Relaxed);
        read
    }
}

#[cfg(test)]
mod tests {
    use std::future::pending;
    use std::io::Cursor;
    use std::sync::mpsc::{Receiver, channel};

    use tokio::time::{advance, pause, resume};

    use super::*;

    const FOLDER: &str = "/consume";

    fn at(folder: &str) -> At<'_> {
        At {
            folder: folder.as_ref(),
            name: "scan.pdf".as_ref(),
            task: 7,
        }
    }

    fn silent(shares: &Shares) -> Vec<PathBuf> {
        shares.waiting().0
    }

    /// A file whose blocks come when the test says so.
    struct Slow(Receiver<Vec<u8>>);

    impl Read for Slow {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let block = self.0.recv().map_err(|_| ErrorKind::TimedOut)?;
            buffer[..block.len()].copy_from_slice(&block);
            Ok(block.len())
        }
    }

    /// Gives the other threads and tasks some real time, and then a time that has only
    /// passed on the clock of this test.
    async fn after(time: Duration) {
        resume();
        sleep(Duration::from_millis(50)).await;
        pause();
        advance(time).await;
        tokio::task::yield_now().await;
    }

    fn read_all(visit: &Visit, mut file: impl Read) -> io::Result<Vec<u8>> {
        let mut content = Vec::new();
        visit.reader(&mut file).read_to_end(&mut content)?;
        Ok(content)
    }

    #[tokio::test]
    async fn a_folder_that_hangs_waits_for_its_thread() {
        let shares = Arc::new(Shares::default());
        let (blocks, file) = channel();
        let (is_left, was_left) = channel();
        pause();
        let visit = tokio::spawn({
            let shares = Arc::clone(&shares);
            async move {
                let work = move |visit: &Visit| {
                    let content = read_all(visit, Slow(file));
                    is_left.send(visit.is_left()).unwrap();
                    content
                };
                shares.visit(at(FOLDER), pending(), work).await
            }
        });
        // It is slow, and this takes much longer than the longest silence.
        for _ in 0..5 {
            blocks.send(b"some".into()).unwrap();
            after(LONGEST_SILENCE / 2).await;
            assert!(!visit.is_finished() && silent(&shares).is_empty());
        }
        after(LONGEST_SILENCE).await;
        after(LOOK).await;
        assert_eq!(visit.await.unwrap().unwrap_err(), NoAnswer::Silent);
        assert_eq!(silent(&shares), [Path::new(FOLDER)]);
        // Time alone is no reason to send another thread there.
        after(PAUSE * 100).await;
        assert_eq!(silent(&shares), [Path::new(FOLDER)]);

        // Another folder is not away.
        let other = shares.visit(at("/other"), pending(), |_| Ok(5));
        assert_eq!(other.await.unwrap().unwrap(), 5);
        assert_eq!(silent(&shares), [Path::new(FOLDER)]);

        blocks.send(Vec::new()).unwrap();
        assert!(was_left.recv().unwrap());
        while !silent(&shares).is_empty() {
            after(Duration::ZERO).await;
        }
        let next = shares.visit(at(FOLDER), pending(), |_| Ok(6));
        assert_eq!(next.await.unwrap().unwrap(), 6);
        assert!(!shares.lock()[Path::new(FOLDER)].is_told);
    }

    /// Reads a file whose folder answers after too long a time.
    async fn read_late(shares: &Arc<Shares>, answer: io::Result<()>) -> Option<ErrorKind> {
        let (go_on, wait) = channel::<()>();
        let visit = tokio::spawn({
            let shares = Arc::clone(shares);
            async move {
                let work = move |_: &Visit| {
                    let _ = wait.recv();
                    answer
                };
                shares.visit(at(FOLDER), pending(), work).await
            }
        });
        after(LONGEST_SILENCE).await;
        after(LONGEST_SILENCE).await;
        let end = visit.await.unwrap();
        // The others wait in each case until the thread is back.
        assert_eq!(silent(shares), [Path::new(FOLDER)]);
        drop(go_on);
        while !silent(shares).is_empty() {
            after(PAUSE / 4).await;
        }
        match end {
            Ok(result) => Some(result.unwrap_err().kind()),
            Err(reason) => {
                assert_eq!(reason, NoAnswer::Silent);
                None
            }
        }
    }

    #[tokio::test]
    async fn a_file_that_is_always_too_slow_fails() {
        let shares = Arc::new(Shares::default());
        pause();
        // The network was away, and the file is not the reason. Perhaps another one can be
        // read, so this one comes last.
        for _ in 0..MOST_TRIES + 1 {
            let lost = io::Error::from_raw_os_error(TIMED_OUT);
            assert_eq!(read_late(&shares, Err(lost)).await, None);
            assert_eq!(shares.waiting().1, [at(FOLDER).task]);
        }
        for _ in 1..MOST_TRIES {
            assert_eq!(read_late(&shares, Ok(())).await, None);
        }
        let end = read_late(&shares, Ok(())).await;
        assert_eq!(end, Some(ErrorKind::TimedOut));
    }

    #[tokio::test]
    async fn a_lost_network_is_no_error_of_the_file() {
        let shares = Shares::default();
        let visit = async |error: ErrorKind| {
            let fails = move |visit: &Visit| read_all(visit, Broken(error));
            shares.visit(at(FOLDER), pending(), fails).await
        };
        pause();
        // The file is the reason, so the caller has to say so.
        let error = visit(ErrorKind::PermissionDenied)
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::PermissionDenied);
        assert!(silent(&shares).is_empty());
        for _ in 0..2 {
            assert_eq!(
                visit(ErrorKind::TimedOut).await.unwrap_err(),
                NoAnswer::Silent
            );
            assert_eq!(silent(&shares), [Path::new(FOLDER)]);
            advance(PAUSE).await;
            assert_eq!(shares.waiting(), (Vec::new(), vec![at(FOLDER).task]));
        }
        visit(ErrorKind::PermissionDenied)
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(shares.waiting(), (Vec::new(), Vec::new()));
    }

    /// The error of the network comes when nobody waits for it any more.
    #[tokio::test]
    async fn a_late_error_of_the_network_has_a_pause_too() {
        let shares = Shares::default();
        let (go_on, wait) = channel::<()>();
        let (begins, begun) = tokio::sync::oneshot::channel();
        let work = move |_: &Visit| {
            begins.send(()).unwrap();
            let _ = wait.recv();
            Err::<(), _>(io::Error::from_raw_os_error(TIMED_OUT))
        };
        let stopped = async { begun.await.unwrap() };
        let visit = shares.visit(at(FOLDER), stopped, work);
        assert_eq!(visit.await.unwrap_err(), NoAnswer::Silent);
        let visit = Arc::clone(&shares.lock()[Path::new(FOLDER)].left[0].1);
        drop(go_on);
        while !visit.is_over() {
            sleep(Duration::from_millis(1)).await;
        }
        pause();
        assert_eq!(silent(&shares), [Path::new(FOLDER)]);
        advance(PAUSE).await;
        assert!(silent(&shares).is_empty());
    }

    #[tokio::test]
    async fn another_mount_is_another_share() {
        static MOUNT: AtomicU64 = AtomicU64::new(5);
        let shares = Shares {
            mount_of: |_| Some(MOUNT.load(Ordering::Relaxed)),
            ..Shares::default()
        };
        let (go_on, wait) = channel::<()>();
        let (begins, begun) = tokio::sync::oneshot::channel();
        let work = move |_: &Visit| {
            begins.send(()).unwrap();
            wait.recv().map_err(io::Error::other)
        };
        let stopped = async { begun.await.unwrap() };
        let visit = shares.visit(at(FOLDER), stopped, work);
        assert_eq!(visit.await.unwrap_err(), NoAnswer::Silent);
        assert_eq!(silent(&shares), [Path::new(FOLDER)]);
        // `umount -l`, and then `mount`.
        MOUNT.store(6, Ordering::Relaxed);
        assert!(silent(&shares).is_empty());
        let next = shares.visit(at(FOLDER), pending(), |_| Ok(6));
        assert_eq!(next.await.unwrap().unwrap(), 6);
        drop(go_on);
    }

    struct Broken(ErrorKind);

    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(match self.0 {
                ErrorKind::TimedOut => io::Error::from_raw_os_error(TIMED_OUT),
                kind => kind.into(),
            })
        }
    }

    /// The number of `ETIMEDOUT`.
    const TIMED_OUT: i32 = if cfg!(target_os = "linux") { 110 } else { 60 };

    #[tokio::test]
    async fn another_disk_is_no_reason() {
        let shares = Arc::new(Shares::default());
        let (go_on, wait) = channel::<()>();
        pause();
        let visit = tokio::spawn({
            let shares = Arc::clone(&shares);
            async move {
                let work = move |visit: &Visit| {
                    let mut block = [0; 4];
                    let count = visit.reader(&mut Cursor::new("text")).read(&mut block)?;
                    // The disk for the copy hangs.
                    wait.recv().map_err(io::Error::other)?;
                    Ok(count)
                };
                shares.visit(at(FOLDER), pending(), work).await
            }
        });
        after(LONGEST_SILENCE * 2).await;
        after(LONGEST_SILENCE * 2).await;
        assert!(!visit.is_finished() && silent(&shares).is_empty());
        go_on.send(()).unwrap();
        assert_eq!(visit.await.unwrap().unwrap().unwrap(), 4);
    }

    #[tokio::test]
    async fn a_stop_does_not_wait_for_the_folder() {
        let shares = Shares::default();
        let (go_on, wait) = channel::<()>();
        let (begins, begun) = tokio::sync::oneshot::channel();
        let work = move |_: &Visit| {
            begins.send(()).unwrap();
            wait.recv().map_err(io::Error::other)
        };
        // Work that has not begun hangs nowhere.
        let stopped = async { begun.await.unwrap() };
        let visit = shares.visit(at(FOLDER), stopped, work);
        // The file has had no chance, so this is no try.
        assert_eq!(visit.await.unwrap_err(), NoAnswer::Silent);
        assert_eq!(silent(&shares), [Path::new(FOLDER)]);

        let (_other, wait) = channel::<()>();
        let (begins, begun) = tokio::sync::oneshot::channel();
        let work = move |visit: &Visit| {
            visit.goes(true);
            begins.send(()).unwrap();
            wait.recv().map_err(io::Error::other)
        };
        let stopped = async { begun.await.unwrap() };
        let visit = shares.visit(at("/other"), stopped, work);
        assert_eq!(visit.await.unwrap_err(), NoAnswer::Stopped);
        assert_eq!(silent(&shares), [Path::new(FOLDER)]);
        drop(go_on);
    }
}
