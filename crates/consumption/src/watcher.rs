//! The state of each file, from the first look to the end of its import.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io;
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use depaper_database::{counted, escaped};
use depaper_storage::{Apart, Identity, NotApart, mount_of};
use tokio::task::spawn_blocking;
use tokio::time::{Instant, sleep, sleep_until};

use crate::choice::{Choice, Verdict};
use crate::look::{Look, Now, Seen, Strange, look_at};
use crate::notices::{Notice, Notices, is_silent};

/// How often the watcher looks at everything beside the notifications, and
/// compares it with what the archive knows.
const COMPARISON: Duration = Duration::from_mins(5);

/// How often it looks if the system cannot tell it about changes. Linux keeps the
/// content of a folder on an SMB share for 30 to 60 seconds, and each look before
/// the end of this time makes it longer. With this pause, every second look at the
/// latest sees what is there. With 30 seconds, perhaps none does.
const WITHOUT_NOTICES: Duration = Duration::from_secs(45);

/// How long it waits after an error of the archive or of the folder.
const PAUSE: Duration = Duration::from_secs(10);

/// How long all files wait after the archive has refused one of them. If the
/// reason is not the file, nobody needs thousands of tries at once.
const REFUSAL: Duration = Duration::from_secs(1);

/// How long a file waits for the end of another import with the same name, or
/// after a refusal. The next time is longer, because thousands of imports can
/// wait after a restart, and a refusal can have a reason that never passes.
const TURN: Duration = Duration::from_secs(5);

/// How often the watcher offers a file again that has changed during its import, and looks
/// the same afterward. Each time makes a task that fails.
const MOST_CHANGES: u32 = 5;

/// How long a file keeps a name of Depaper before the watcher takes it for the
/// rest of a stopped server. A running one needs some milliseconds.
const ABANDONED: Duration = Duration::from_secs(30);

/// How many times longer than a look the pause after it is, up to `COMPARISON`. The time in
/// the folders of the archive counts once, because the next look usually does not go there.
const SHARE_OF_LOOKS: u32 = 10;

/// How often it asks whether the folder is still in the same mount.
const MOUNT_CHECK: Duration = Duration::from_secs(5);

/// How many threads the watcher leaves behind that hang in a mount that is gone. After
/// them, only a new start helps.
const MOST_OLD: usize = 8;

/// How long a single run waits for files that somebody still writes, beside
/// some times the delay.
const LONGEST_WAIT: Duration = Duration::from_mins(1);

/// How long after its start the watcher can still end the server. Later, people work with
/// it, and a wrong folder stops only the watcher.
const START: Duration = Duration::from_mins(1);

/// How many names of files the log has at once.
const MOST_NAMES: usize = 10;

/// The questions about a folder that did not answer before. The outer error means that it
/// is still away, and the inner one is a reason to take no file from it.
pub type Check = Arc<dyn Fn() -> io::Result<Result<(), String>> + Send + Sync>;

#[derive(Clone)]
pub struct Settings {
    pub folder: PathBuf,
    pub choice: Choice,
    /// How often the watcher looks at the folder. Without it, the system tells
    /// it about changes.
    pub interval: Option<Duration>,
    /// How long nobody may change a file before its import.
    pub delay: Duration,
    /// It knows the folders of the archive itself. If one of them is in the folder,
    /// nothing from there is a new document.
    pub apart: Arc<Apart>,
    /// The folder is away. The watcher asks these questions before it takes the first file,
    /// and it never ends.
    pub check: Option<Check>,
}

/// A file that is complete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Below the folder.
    pub name: PathBuf,
    pub identity: Identity,
    /// For so long, the watcher has seen no change of it.
    pub still: Duration,
}

/// What the archive does with a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The import has it, or this content was tried before.
    Taken,
    /// Another file with this name has an import that has not ended.
    Later,
    /// It is not the file that the watcher saw.
    HasChanged,
    /// It ends in the middle. If nobody changes it, the watcher offers it again after this
    /// time.
    WithoutEnd(Duration),
    /// The archive cannot take this file, for this reason. Others can be
    /// possible.
    Refused(String),
}

/// What a name of Depaper in the folder is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Leftover {
    /// The archive knows the file, and deletes it without the watcher.
    Expected,
    /// Perhaps the archive is at work.
    Waits,
    /// A second name of a file. Only this name is gone.
    Gone,
    /// The archive does not know the file. It has this name below the folder again.
    Back(PathBuf),
}

/// Gets the files. An error means that the archive does nothing at the moment.
/// It has the reason for the log, and the watcher tries it again.
pub trait Archive: Send + Sync {
    /// `is_first` says that this watcher has not offered a file with this name
    /// before, so that a failed import is tried once more.
    fn offer(
        &self,
        file: &Found,
        is_first: bool,
    ) -> impl Future<Output = Result<Answer, String>> + Send;

    /// The names of the files that the archive has taken, and whether the import
    /// of each one has ended.
    fn taken(&self) -> impl Future<Output = Result<Vec<(PathBuf, bool)>, String>> + Send;

    /// Looks at a file that has a name of Depaper. `is_abandoned` says that it had this
    /// name for some time, so that no server is at work any more. After an error, the
    /// watcher tries it again.
    fn finish(
        &self,
        name: &Path,
        is_abandoned: bool,
    ) -> impl Future<Output = Result<Leftover, String>> + Send;

    /// These files are gone. The next one with such a name is a new one.
    fn forget(&self, names: &[PathBuf]) -> impl Future<Output = Result<(), String>> + Send;
}

/// Why the watcher takes nothing from the folder.
#[derive(Debug, thiserror::Error)]
pub enum Away {
    #[error("cannot read the consumption folder {}", folder.display())]
    Unreadable { folder: PathBuf, source: io::Error },
    #[error(
        "the consumption folder leads to the documents of Depaper itself: {} is the folder {}; \
         Depaper would delete the files there after their import, so give the consumption folder \
         a place of its own",
        folder.display(),
        own.display()
    )]
    Ours { folder: PathBuf, own: PathBuf },
    #[error("{0}")]
    Wrong(String),
}

impl Away {
    fn new(folder: &Path, source: io::Error) -> Self {
        match source.downcast::<NotApart>() {
            Ok(NotApart::Same { folder, own }) => Self::Ours { folder, own },
            Ok(unknown) => Self::Unreadable {
                folder: folder.into(),
                source: io::Error::other(unknown),
            },
            Err(source) => Self::Unreadable {
                folder: folder.into(),
                source,
            },
        }
    }
}

pub struct Watcher<A> {
    settings: Arc<Settings>,
    archive: A,
    files: HashMap<PathBuf, File>,
    /// The log has these names already.
    told: HashSet<PathBuf>,
    /// The files that need too many steps of a pattern.
    unclear: HashSet<PathBuf>,
    /// These wait until the archive forgets them.
    gone: Vec<PathBuf>,
    /// The files with a name of Depaper, and when the watcher saw each one first.
    half_deleted: HashMap<PathBuf, Instant>,
    notices: Option<Notices>,
    next_look: Instant,
    /// Before then, no news about folders is a reason for a look.
    earliest_look: Instant,
    next_comparison: Instant,
    next_forgetting: Instant,
    /// Until then, the archive has no time.
    pause: Instant,
    has_tried: bool,
    has_looked: bool,
    /// The first look has found a folder of the archive, and nobody works with the server
    /// yet.
    is_over: bool,
    /// The folder has answered all questions of the settings.
    is_checked: bool,
    /// Why the watcher takes nothing, as the log has it. It is empty for a folder that
    /// nobody can read.
    away: Option<String>,
    /// It grows when the watcher begins to work, and when it begins to wait for news. An
    /// odd number means that it works.
    step: Arc<AtomicU64>,
    /// The log says that all files wait for the archive.
    is_waiting: bool,
}

struct File {
    seen: Seen,
    /// Nobody has changed it since then.
    since: Instant,
    state: State,
    was_offered: bool,
    /// The log says that it waits for its end.
    lacks_end: bool,
    /// How long it waits for its turn the next time.
    turn: Duration,
    /// How often the archive has forgotten it, always with this size and this time.
    changes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Nobody has changed the file since then.
    Quiet(Instant),
    /// Nothing happens before then.
    Again(Instant),
    /// Nothing happens until the file changes.
    Offered,
}

impl<A: Archive> Watcher<A> {
    pub fn new(settings: Settings, archive: A) -> Self {
        let now = Instant::now();
        let is_away = settings.check.is_some();
        Self {
            settings: Arc::new(settings),
            archive,
            files: HashMap::new(),
            told: HashSet::new(),
            unclear: HashSet::new(),
            gone: Vec::new(),
            half_deleted: HashMap::new(),
            notices: None,
            next_look: now,
            earliest_look: now,
            next_comparison: now,
            next_forgetting: now,
            pause: now,
            has_tried: false,
            has_looked: false,
            is_over: false,
            is_checked: !is_away,
            away: is_away.then(String::new),
            step: Arc::default(),
            is_waiting: false,
        }
    }

    /// Watches the folder. The caller can stop it at any moment. It ends only if the
    /// first look finds a folder of the archive itself.
    pub async fn run(mut self) -> Away {
        let folder = escaped(self.settings.folder.display());
        match self.settings.interval {
            Some(interval) => {
                let seconds = interval.as_secs_f64();
                tracing::info!("looking for new documents in {folder} every {seconds} seconds");
            }
            None => {
                tracing::info!("watching {folder} for new documents");
                self.notices = Notices::open()
                    .inspect_err(|error| self.explain_silence(error))
                    .ok();
            }
        }
        let mut old = 0;
        loop {
            let (root, step) = (self.settings.folder.clone(), Arc::clone(&self.step));
            step.store(1, Ordering::Relaxed);
            tokio::select! {
                away = self.go_on() => return away,
                hangs = other_mount(|| mount_of(&root), &step, old < MOST_OLD) => {
                    old += usize::from(hangs);
                }
            }
            self.settings.apart.forget(&root);
            let now = Instant::now();
            (self.next_look, self.earliest_look) = (now, now);
        }
    }

    /// Does the work of the watcher until the first look finds a folder of the archive.
    async fn go_on(&mut self) -> Away {
        loop {
            if self.next_look <= Instant::now()
                && let Err(away) = self.look().await
                && self.is_over
            {
                return away;
            }
            self.forget().await;
            self.offer_all().await;
            let next = self
                .next_offer()
                .map_or(self.next_look, |next| next.min(self.next_look));
            self.step.fetch_add(1, Ordering::Relaxed);
            let notices = tokio::select! {
                () = sleep_until(next) => None,
                notices = next_notices(self.notices.as_mut()) => Some(notices),
            };
            self.step.fetch_add(1, Ordering::Relaxed);
            match notices {
                Some(Ok(notices)) => self.follow(notices).await,
                Some(Err(error)) => {
                    self.explain_silence(&error);
                    self.notices = None;
                }
                None => {}
            }
        }
    }

    /// Offers the files that are there now, and waits for those that somebody
    /// still writes. The result is the number of files that the archive has
    /// taken.
    pub async fn run_once(mut self) -> Result<usize, Away> {
        self.look().await?;
        let end = Instant::now() + LONGEST_WAIT + self.settings.delay * SHARE_OF_LOOKS;
        loop {
            self.offer_all().await;
            for file in self.files.values_mut() {
                // The server does the import that this one waits for.
                if file.was_offered && matches!(file.state, State::Again(_)) {
                    file.state = State::Offered;
                }
            }
            let next_look = (!self.half_deleted.is_empty()).then_some(self.next_look);
            match self.next_offer().into_iter().chain(next_look).min() {
                Some(next) if next <= end => sleep_until(next).await,
                _ => break,
            }
            if next_look.is_some_and(|next| next <= Instant::now()) {
                self.look().await?;
            }
        }
        let (taken, left): (Vec<_>, Vec<_>) = self
            .files
            .iter()
            .partition(|(_, file)| file.state == State::Offered);
        if !left.is_empty() {
            let names = names(left.iter().map(|(name, _)| name.as_path()));
            tracing::warn!(
                "{} not taken, because nothing is in there, somebody still writes there, or the \
                 archive does not take it now: \
                 {names}",
                match left.len() {
                    1 => "1 file was".into(),
                    count => format!("{count} files were"),
                }
            );
        }
        Ok(taken.len())
    }

    /// Looks at everything in the folder.
    async fn look(&mut self) -> Result<(), Away> {
        let start = Instant::now();
        let settings = Arc::clone(&self.settings);
        let known = std::mem::take(&mut self.unclear);
        let mut plan = self.notices.as_ref().map(Notices::plan);
        let is_first = !std::mem::replace(&mut self.has_tried, true);
        let (is_checked, has_looked) = (self.is_checked, self.has_looked);
        let work = move || {
            let root = &settings.folder;
            if let (false, Some(check)) = (is_checked, &settings.check) {
                let answer = match check() {
                    Ok(answer) => answer.map_err(Away::Wrong),
                    Err(source) => Err(Away::new(root, source)),
                };
                if let Err(away) = answer {
                    return (Err(away), known, None, true);
                }
            }
            let look = Look::new(
                root,
                &settings.choice,
                &settings.apart,
                &known,
                !has_looked,
                |folder| {
                    if let Some(plan) = &mut plan {
                        plan.watch(root, folder);
                    }
                },
            );
            let look = look.map_err(|source| Away::new(root, source));
            (look, known, plan, is_silent(root))
        };
        let (look, known, plan, is_silent) = blocking(work).await;
        self.unclear = known;
        let end = Instant::now();
        let is_start = is_first && self.settings.check.is_none() && end - start < START;
        let mut is_told = false;
        if let (Some(notices), Some(plan)) = (&mut self.notices, plan) {
            match notices.follow(plan) {
                Ok(()) => is_told = !is_silent,
                Err(error) => {
                    self.explain_silence(&error);
                    self.notices = None;
                }
            }
        }
        let interval = match self.settings.interval {
            Some(interval) => interval,
            None if is_told && look.is_ok() => COMPARISON,
            None => WITHOUT_NOTICES,
        };
        // A look at very many files takes its time. One at a share that hangs does too,
        // and then nobody wants to wait ten times as long.
        let pause = match &look {
            Ok(look) => {
                let here = (end - start).saturating_sub(look.elsewhere);
                COMPARISON.min(here * SHARE_OF_LOOKS + look.elsewhere)
            }
            Err(_) => Duration::ZERO,
        };
        self.earliest_look = end + pause;
        self.next_look = self.earliest_look.max(end + interval);
        let mut look = match look {
            Ok(look) => look,
            Err(away) => {
                // Perhaps something else is there the next time.
                self.settings.apart.forget(&self.settings.folder);
                let words = match &away {
                    Away::Unreadable { .. } => String::new(),
                    Away::Ours { .. } | Away::Wrong(_) => away.to_string(),
                };
                let is_known = self.away.as_ref() == Some(&words);
                self.away = Some(words);
                match &away {
                    // The caller says it.
                    Away::Ours { .. } if is_start => self.is_over = true,
                    _ if is_known => {}
                    Away::Ours { folder, own } => tracing::error!(
                        "{} is the folder {} of Depaper itself now, so no file from the \
                         consumption folder is imported until something else is there",
                        escaped(folder.display()),
                        escaped(own.display())
                    ),
                    Away::Wrong(reason) => tracing::error!(
                        "no file from the consumption folder is imported: {}",
                        escaped(reason)
                    ),
                    Away::Unreadable { folder, source } => tracing::error!(
                        "cannot read the consumption folder {}, so no file from it is imported \
                         until it is back: {source}",
                        escaped(folder.display())
                    ),
                }
                return Err(away);
            }
        };
        self.is_checked = true;
        if is_start && let Some((name, own)) = look.ours() {
            self.is_over = true;
            return Err(Away::Ours {
                folder: self.settings.folder.join(name),
                own: own.into(),
            });
        }
        if self.away.take().is_some() {
            tracing::info!("the consumption folder is back");
        }
        self.take_over(&look, start);
        let half_deleted = std::mem::take(&mut look.half_deleted);
        self.finish_deletions(half_deleted, start).await;
        if !std::mem::replace(&mut self.has_looked, true) {
            let count = look.files.len();
            if count > 0 {
                tracing::info!("the consumption folder has {}", counted(count, "document"));
            }
            if is_silent && self.settings.interval.is_none() {
                tracing::info!(
                    "the consumption folder is on a share that can change without a notification, \
                     so Depaper looks there every {} seconds; \
                     PAPERLESS_CONSUMER_POLLING_INTERVAL sets another number",
                    WITHOUT_NOTICES.as_secs()
                );
            }
        }
        if self.next_comparison <= start {
            self.compare(&look, start).await;
        }
        Ok(())
    }

    fn take_over(&mut self, look: &Look, now: Instant) {
        for (name, seen) in &look.files {
            self.see(name, seen.clone(), now, false);
        }
        let misses = |name: &PathBuf, file: &File| look.misses(name, file.seen.device);
        for (name, file) in self.files.extract_if(|name, file| misses(name, file)) {
            if file.was_offered {
                self.gone.push(name);
            }
        }
        self.unclear.clone_from(&look.unclear);
        let strange: HashSet<_> = look.strange.iter().map(|(name, _)| name).collect();
        self.told.retain(|name| {
            look.files.contains_key(name)
                || look.unclear.contains(name)
                || strange.contains(name)
                || look.half_deleted.contains(name)
        });
        for (name, strange) in &look.strange {
            self.tell(name, strange);
        }
    }

    /// Gives the files their names back that nobody deletes. They were there at the
    /// look that began at `now`.
    async fn finish_deletions(&mut self, found: Vec<PathBuf>, now: Instant) {
        self.half_deleted.retain(|name, _| found.contains(name));
        for name in found {
            let since = *self.half_deleted.entry(name.clone()).or_insert(now);
            let end = since + ABANDONED;
            let next = match self.archive.finish(&name, end <= now).await {
                Ok(Leftover::Waits) => end,
                Ok(leftover) => {
                    self.half_deleted.remove(&name);
                    self.explain_leftover(&name, leftover).await;
                    continue;
                }
                Err(reason) => {
                    self.tell(&name, &Strange::HalfDeleted(reason));
                    now + WITHOUT_NOTICES
                }
            };
            self.next_look = self.next_look.min(next.max(self.earliest_look));
        }
    }

    async fn explain_leftover(&mut self, name: &Path, leftover: Leftover) {
        let path = escaped(self.settings.folder.join(name).display());
        let back = match leftover {
            Leftover::Back(back) => back,
            Leftover::Gone => {
                return tracing::info!(
                    "removed {path}, the second name of a file, because a server stopped when it \
                     gave this file its name back"
                );
            }
            Leftover::Expected | Leftover::Waits => return,
        };
        tracing::info!(
            "{path} has a name that Depaper uses for deletions, and no import of this file is known, \
             so it has the name {} now",
            escaped(back.display())
        );
        if !self.is_watched(&back) {
            return;
        }
        let (root, file) = (self.settings.folder.clone(), back.clone());
        // Otherwise the next look finds it.
        if let Ok(Now::There(seen)) = blocking(move || look_at(&root, &file)).await {
            self.see(&back, seen, Instant::now(), true);
        }
    }

    /// `is_written` says that somebody has just written to the file.
    fn see(&mut self, name: &Path, seen: Seen, now: Instant, is_written: bool) {
        match self.files.get_mut(name) {
            None => {
                let file = File {
                    seen,
                    since: now,
                    state: State::Quiet(now),
                    was_offered: false,
                    lacks_end: false,
                    turn: TURN,
                    changes: 0,
                };
                self.files.insert(name.into(), file);
            }
            Some(file) => {
                let is_same = file.seen.identity == seen.identity;
                file.seen = seen;
                let is_quiet = matches!(file.state, State::Quiet(_));
                if !is_same {
                    file.changes = 0;
                }
                if !is_same || is_written && is_quiet {
                    file.since = now;
                    file.state = State::Quiet(now);
                }
            }
        }
    }

    /// Finds the files whose rows and whose state do not fit together.
    async fn compare(&mut self, look: &Look, now: Instant) {
        let taken = match self.archive.taken().await {
            Ok(taken) => taken,
            Err(reason) => {
                self.next_comparison = now + PAUSE;
                return self.explain_pause(&reason);
            }
        };
        self.next_comparison = now + COMPARISON;
        for (name, has_ended) in &taken {
            let is_unknown = !self.files.contains_key(name);
            if is_unknown && *has_ended && self.is_watched(name) && look.misses_old(name) {
                self.gone.push(name.clone());
            }
        }
        let taken: HashSet<_> = taken.iter().map(|(name, _)| name).collect();
        let mut unsteady = Vec::new();
        for (name, file) in &mut self.files {
            // Its import has found another file there, or it has just ended, and
            // then the next look at the file says so.
            if file.state != State::Offered || taken.contains(name) {
                continue;
            }
            if file.changes == MOST_CHANGES {
                unsteady.push(name.clone());
                continue;
            }
            file.changes += 1;
            file.state = State::Quiet(now);
        }
        for name in unsteady {
            self.tell(&name, &Strange::Unsteady);
        }
    }

    /// Whether the settings let the watcher see a file with this name.
    fn is_watched(&self, name: &Path) -> bool {
        let choice = &self.settings.choice;
        let mut folders = name.parent().into_iter().flat_map(Path::iter);
        folders.all(|folder| choice.takes_folder(folder))
            && choice.of_file(name.file_name().unwrap_or(OsStr::new(""))) == Verdict::Document
    }

    /// Looks where the system has seen a change.
    async fn follow(&mut self, notices: Vec<Notice>) {
        let mut changed = HashSet::new();
        for notice in notices {
            match notice {
                // Somebody can create very many folders, one by one.
                Notice::Folders => self.next_look = self.earliest_look,
                Notice::Changed(name) => {
                    changed.insert(name);
                }
                Notice::Gone(name) => {
                    self.told.remove(&name);
                    self.unclear.remove(&name);
                    if self
                        .files
                        .remove(&name)
                        .is_some_and(|file| file.was_offered)
                    {
                        self.gone.push(name.clone());
                    }
                    changed.remove(&name);
                }
            }
        }
        let choice = &self.settings.choice;
        let mut unclear = Vec::new();
        changed.retain(|name| {
            if self.unclear.contains(name) {
                return false;
            }
            match choice.of_file(name.file_name().unwrap_or(OsStr::new(""))) {
                Verdict::Document => true,
                Verdict::Something => false,
                Verdict::Unclear(pattern) => {
                    unclear.push((name.clone(), Strange::Unclear(pattern.into())));
                    false
                }
            }
        });
        for (name, strange) in unclear {
            self.tell(&name, &strange);
        }
        if changed.is_empty() {
            return;
        }
        let now = Instant::now();
        let root = self.settings.folder.clone();
        let look = move || {
            let files = changed.into_iter().map(|name| {
                let found = look_at(&root, &name);
                (name, found)
            });
            files.collect::<Vec<_>>()
        };
        for (name, found) in blocking(look).await {
            match found {
                Ok(Now::There(seen)) => self.see(&name, seen, now, true),
                Ok(Now::Gone(device)) => self.lose(&name, device),
                // The next look says what is wrong.
                Err(_) => {}
            }
        }
    }

    /// Nothing is at this name, and its folder is on this device.
    fn lose(&mut self, name: &Path, device: u64) {
        let Some(file) = self.files.get_mut(name) else {
            return;
        };
        if file.seen.device != device {
            file.state = State::Again(Instant::now() + WITHOUT_NOTICES);
        } else if self.files.remove(name).is_some_and(|file| file.was_offered) {
            self.gone.push(name.into());
        }
    }

    async fn forget(&mut self) {
        if self.gone.is_empty() || self.next_forgetting > Instant::now() {
            return;
        }
        match self.archive.forget(&self.gone).await {
            Ok(()) => self.gone.clear(),
            Err(reason) => {
                self.next_forgetting = Instant::now() + PAUSE;
                self.explain_pause(&reason);
            }
        }
    }

    /// Somebody is going to write to an empty file, so it has no time.
    fn due(&self, file: &File) -> Option<Instant> {
        match file.state {
            _ if file.seen.identity.is_empty() => None,
            State::Quiet(since) => Some(since + self.settings.delay),
            State::Again(then) => Some(then),
            State::Offered => None,
        }
    }

    fn next_offer(&self) -> Option<Instant> {
        let next = self.files.values().filter_map(|file| self.due(file)).min();
        next.map(|next| next.max(self.pause))
    }

    /// Offers every file that nobody has changed for the delay. The ones that
    /// came first are the first ones. A file that the archive did not take goes
    /// behind all others, so it never holds them up for longer than a pause.
    async fn offer_all(&mut self) {
        let now = Instant::now();
        if self.pause > now {
            return;
        }
        let files = self.files.iter();
        let mut due: Vec<_> = files
            .filter_map(|(name, file)| Some((self.due(file).filter(|due| *due <= now)?, name)))
            .collect();
        due.sort_unstable();
        let due: Vec<_> = due.into_iter().map(|(_, name)| name.clone()).collect();
        for name in due {
            if let Err(reason) = self.offer(&name).await {
                self.pause = Instant::now() + PAUSE;
                if let Some(file) = self.files.get_mut(&name) {
                    file.state = State::Again(self.pause);
                }
                self.explain_pause(&reason);
            }
            if self.pause > Instant::now() {
                return;
            }
        }
    }

    async fn offer(&mut self, name: &Path) -> Result<(), String> {
        let (root, path) = (self.settings.folder.clone(), name.to_owned());
        let found = blocking(move || look_at(&root, &path)).await;
        let now = Instant::now();
        let seen = match found {
            Ok(Now::There(seen)) => seen,
            Ok(Now::Gone(device)) => {
                self.lose(name, device);
                return Ok(());
            }
            Err(error) => {
                self.tell(name, &Strange::Unreadable(error.to_string()));
                if let Some(file) = self.files.get_mut(name) {
                    file.state = State::Again(now + WITHOUT_NOTICES);
                }
                return Ok(());
            }
        };
        let Some(file) = self.files.get_mut(name) else {
            return Ok(());
        };
        if file.seen.identity != seen.identity {
            self.see(name, seen, now, true);
            return Ok(());
        }
        let found = Found {
            name: name.into(),
            identity: seen.identity,
            still: now - file.since,
        };
        let answer = self.archive.offer(&found, !file.was_offered).await?;
        let is_refused = matches!(answer, Answer::Refused(_));
        if !is_refused && std::mem::take(&mut self.is_waiting) {
            tracing::info!("the archive takes files from the consumption folder again");
        }
        if answer == Answer::Taken {
            self.told.remove(name);
        }
        let now = Instant::now();
        file.state = match answer {
            Answer::Taken => State::Offered,
            Answer::Later | Answer::Refused(_) => State::Again(now + file.turn),
            Answer::WithoutEnd(wait) => State::Again(now + wait),
            Answer::HasChanged => {
                file.since = now;
                State::Quiet(now)
            }
        };
        file.turn = match answer {
            Answer::Later | Answer::Refused(_) => (file.turn * 2).min(COMPARISON),
            Answer::Taken | Answer::HasChanged | Answer::WithoutEnd(_) => TURN,
        };
        if let Answer::WithoutEnd(wait) = answer
            && !std::mem::replace(&mut file.lacks_end, true)
        {
            tracing::info!(
                "{} has no end yet, as if somebody still writes it. Depaper imports it when the \
                 end is there, or after {} more seconds without a change",
                escaped(self.settings.folder.join(name).display()),
                wait.as_secs()
            );
        }
        file.was_offered |= matches!(answer, Answer::Taken | Answer::Later);
        if let Answer::Refused(reason) = answer {
            self.pause = now + REFUSAL;
            self.tell(name, &Strange::Refused(reason));
        }
        Ok(())
    }

    fn explain_pause(&mut self, reason: &str) {
        if !std::mem::replace(&mut self.is_waiting, true) {
            tracing::warn!(
                "the files in the consumption folder wait, because the archive cannot take them \
                 now: {}",
                escaped(reason)
            );
        }
    }

    /// The log names each file once.
    fn tell(&mut self, name: &Path, strange: &Strange) {
        if let Strange::Unclear(_) = strange {
            self.unclear.insert(name.into());
        }
        if !self.told.insert(name.into()) {
            return;
        }
        let path = escaped(self.settings.folder.join(name).display());
        match strange {
            Strange::Link => tracing::warn!(
                "{path} is a link, and Depaper follows no links in the consumption folder; put the \
                 file there, or mount the folder there"
            ),
            Strange::NoFile => {
                tracing::warn!("{path} is not a regular file, so it is not imported");
            }
            Strange::OfArchive => tracing::error!(
                "{path} belongs to an archive, so Depaper imports nothing from there and from the \
                 folders below; give the consumption folder a place of its own"
            ),
            Strange::Ours(own) => tracing::error!(
                "{path} is the folder {} of Depaper itself, so Depaper imports nothing from there \
                 and from the folders below; take this mount or link out of the consumption folder",
                escaped(own.display())
            ),
            Strange::Unclear(pattern) => tracing::warn!(
                "{path} is not imported, because the pattern {pattern:?} in \
                 PAPERLESS_CONSUMER_IGNORE_PATTERNS needs too many steps for its name; write the \
                 pattern in a simpler way, or give the file another name"
            ),
            Strange::Unsteady => tracing::warn!(
                "{path} has changed during each of its last {} imports, and had its old size and \
                 time afterward, so it is not tried again before the next start; let the other \
                 program write the file somewhere else, and move it here when it is complete",
                MOST_CHANGES + 1
            ),
            Strange::Unreadable(reason) => tracing::warn!("cannot read {path}: {reason}"),
            Strange::HalfDeleted(reason) => tracing::error!(
                "a server stopped before it deleted {path}, and Depaper can neither delete the file \
                 now nor give it its name back: {reason}; the old name is at the end of this one"
            ),
            Strange::Refused(reason) => tracing::error!(
                "{path} waits, because the archive does not take it: {}; Depaper tries it again \
                 now and then, and goes on with the other files",
                escaped(reason)
            ),
        }
    }

    fn explain_silence(&self, reason: &io::Error) {
        tracing::warn!(
            "the system cannot tell about all changes in the consumption folder, so Depaper looks \
             there every {} seconds: {reason}",
            WITHOUT_NOTICES.as_secs()
        );
    }
}

/// Never ready without notifications.
async fn next_notices(notices: Option<&mut Notices>) -> io::Result<Vec<Notice>> {
    match notices {
        Some(notices) => notices.next().await,
        None => std::future::pending().await,
    }
}

/// Is ready when something else is mounted at the folder. The result says whether the
/// watcher hangs in the old mount, which can be for ever. If it may not hang, nothing is
/// ready before the watcher goes on.
async fn other_mount(number: impl Fn() -> Option<u64>, step: &AtomicU64, may_hang: bool) -> bool {
    let mount = number();
    let mut then = None;
    loop {
        sleep(MOUNT_CHECK).await;
        if number() == mount {
            then = None;
            continue;
        }
        let now = step.load(Ordering::Relaxed);
        if now.is_multiple_of(2) {
            return false;
        }
        if then.replace(now) == Some(now) && may_hang {
            return true;
        }
    }
}

fn names<'a>(all: impl ExactSizeIterator<Item = &'a Path>) -> String {
    let more = all.len().saturating_sub(MOST_NAMES);
    let names = all.take(MOST_NAMES).map(|name| escaped(name.display()));
    let more = (more > 0).then(|| format!("and {more} more"));
    names.chain(more).collect::<Vec<_>>().join(", ")
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let result = spawn_blocking(work).await;
    result.unwrap_or_else(|error| resume_unwind(error.into_panic()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nobody;

    impl Archive for Nobody {
        async fn offer(&self, _: &Found, _: bool) -> Result<Answer, String> {
            unreachable!()
        }

        async fn taken(&self) -> Result<Vec<(PathBuf, bool)>, String> {
            unreachable!()
        }

        async fn finish(&self, _: &Path, _: bool) -> Result<Leftover, String> {
            unreachable!()
        }

        async fn forget(&self, _: &[PathBuf]) -> Result<(), String> {
            unreachable!()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn another_mount_ends_a_watcher_that_hangs() {
        let step = AtomicU64::new(1);
        let mount = AtomicU64::new(5);
        let number = || Some(mount.load(Ordering::Relaxed));
        let limit = MOUNT_CHECK * 100;
        let wait = async |may_hang| {
            let change = async {
                sleep(MOUNT_CHECK / 2).await;
                mount.fetch_add(1, Ordering::Relaxed);
                std::future::pending::<()>().await;
            };
            let (start, other) = (Instant::now(), other_mount(number, &step, may_hang));
            let hangs = tokio::select! {
                hangs = tokio::time::timeout(limit, other) => hangs.ok(),
                () = change => None,
            };
            (hangs, start.elapsed().as_secs())
        };
        assert_eq!(wait(true).await, (Some(true), 10));
        assert_eq!(wait(false).await.0, None);
        // It waits for news, and has left nothing in the old mount.
        step.store(2, Ordering::Relaxed);
        assert_eq!(wait(false).await, (Some(false), 5));
        // The same mount says nothing about a watcher that is slow.
        step.store(1, Ordering::Relaxed);
        assert!(
            tokio::time::timeout(limit, other_mount(number, &step, true))
                .await
                .is_err()
        );
        // It is slow, and goes on.
        let end = async {
            for _ in 0..20 {
                sleep(MOUNT_CHECK / 2).await;
                step.fetch_add(2, Ordering::Relaxed);
            }
            step.store(2, Ordering::Relaxed);
            std::future::pending::<()>().await;
        };
        let start = Instant::now();
        let hangs = tokio::select! {
            (hangs, _) = wait(true) => hangs,
            () = end => None,
        };
        assert_eq!(hangs, Some(false));
        assert!(start.elapsed() >= MOUNT_CHECK * 10);
    }

    /// The folder of the server is there instead of the share, and says nothing
    /// about the files on the share.
    #[tokio::test]
    async fn a_file_on_a_share_that_is_away_is_not_gone() {
        let settings = Settings {
            folder: "/consume".into(),
            choice: Choice::new(["pdf"], &[], &[], false).unwrap(),
            interval: None,
            delay: Duration::ZERO,
            apart: Arc::default(),
            check: None,
        };
        let mut watcher = Watcher::new(settings, Nobody);
        let (name, share, now) = (Path::new("a.pdf"), 7, Instant::now());
        let seen = Seen {
            identity: Identity::from_text("1-2-3.4"),
            device: share,
        };
        watcher.see(name, seen, now, false);
        watcher.files.get_mut(name).unwrap().was_offered = true;
        watcher.lose(name, 8);
        assert!(watcher.gone.is_empty());
        assert!(matches!(watcher.files[name].state, State::Again(then) if then > now));
        watcher.lose(name, share);
        assert_eq!(watcher.gone, [name]);
        assert!(watcher.files.is_empty());
    }
}
