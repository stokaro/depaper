//! Who looks at the marks: the server after each change, its start, and the
//! command `document_renamer`.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until, timeout};

use super::notes::{self, Backlog, OldName, Part};
use super::plan::{Which, versions};
use super::trouble::Trouble;
use super::{Clean, Inner, Moves, Progress, Wish};
use crate::document::holders::old_data;
use crate::document::naming::Taken;
use crate::{Archive, Error, Kind, reasons};

/// How long a change of documents waits for the files. The answer has the new
/// names then. After this time the move goes on without the request.
const LONGEST_WAIT: Duration = Duration::from_secs(5);

/// Nobody waits for a change of more documents. The time would not be enough.
const MOST_AWAITED: usize = 200;

/// How often a server looks for work that it does not know: from a server that
/// is gone, or after a problem with the folder.
const LOOK_AGAIN: Duration = Duration::from_hours(1);

/// How long the server waits after a problem that no document is the reason of.
/// The pause doubles after each look that fails, up to [`LOOK_AGAIN`].
const FIRST_PAUSE: Duration = Duration::from_mins(1);

/// How long the process for the templates stays without work.
const IDLE: Duration = Duration::from_mins(1);

/// How many documents one step reads.
const PORTION: u64 = 200;

/// How often the command looks for lower numbers.
const MOST_ROUNDS: usize = 5;

/// How many rows a look at the table reads at once.
const ROWS: u64 = 1000;

/// What the worker of a server gets to do.
enum Work {
    These(Request),
    /// A change has marked documents, and nobody waits for them.
    Look,
}

/// Documents of one change.
struct Request {
    documents: Vec<i64>,
    /// Those with new names, perhaps because of another request.
    moved: Vec<i64>,
    taken: Taken,
    /// Gets the moved ones at the end.
    done: Option<oneshot::Sender<Vec<i64>>>,
}

/// When the server looks for all marks.
struct Look {
    at: Instant,
    /// The time until the next look, if one fails.
    pause: Duration,
    /// Nobody could move a file. So marks wait that no request has.
    has_failed: bool,
    /// The open requests have the documents of a look.
    is_open: bool,
}

impl Look {
    fn new(now: Instant) -> Self {
        Self {
            at: now,
            pause: FIRST_PAUSE,
            has_failed: false,
            is_open: false,
        }
    }

    /// Whether it is time for a look.
    fn begin(&mut self, now: Instant) -> bool {
        self.is_open |= now >= self.at;
        if now >= self.at {
            self.at = now + LOOK_AGAIN;
            return true;
        }
        false
    }

    /// No document is left, so an earlier problem is over too.
    fn find_nothing(&mut self) {
        *self = Self {
            at: self.at,
            ..Self::new(self.at)
        };
    }

    /// Nobody can move a file now. Only a look makes the pause longer. A user who
    /// changes many documents in this time must not wait longer because of that.
    fn fail(&mut self, now: Instant) {
        let was_open = std::mem::take(&mut self.is_open);
        if !std::mem::replace(&mut self.has_failed, true) || was_open {
            self.at = self.at.min(now + self.pause);
            self.pause = (self.pause * 2).min(LOOK_AGAIN);
        }
    }

    /// The files of some documents have their names, so the problem is over. The
    /// others do not wait for the end of the pause.
    fn succeed(&mut self, now: Instant) {
        if std::mem::take(&mut self.has_failed) && !self.is_open {
            self.at = now;
        }
        self.pause = FIRST_PAUSE;
    }
}

/// What the clones of an archive share about the names of files.
#[derive(Clone, Default)]
pub(crate) struct Signal(Arc<Shared>);

#[derive(Default)]
struct Shared {
    /// The way to the worker of this server. Without one, for example in a
    /// command, the marks wait in the database for a server.
    worker: OnceLock<mpsc::UnboundedSender<Work>>,
    /// Whether the names of documents without a storage path contain custom
    /// fields.
    has_fields: OnceLock<bool>,
}

impl Signal {
    pub(super) fn tell(&self, has_fields: bool) {
        // Each archive has one rule for the names.
        let _ = self.0.has_fields.set(has_fields);
    }
}

impl std::fmt::Debug for Signal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Signal")
            .field("has_worker", &self.0.worker.get().is_some())
            .finish_non_exhaustive()
    }
}

impl Archive {
    /// Call it after the commit of a change that has marked these documents. It
    /// waits until their files have the right names, but not for long, and not
    /// at all for many documents. The result has the documents whose files have
    /// moved in this time. If somebody else has looked at the names since the
    /// change, for example because of a second change, they count too.
    pub(crate) async fn follow_names(&self, documents: Vec<i64>) -> Vec<i64> {
        if documents.len() > MOST_AWAITED {
            self.follow_names_later();
            return Vec::new();
        }
        let Some(moved) = self.ask_for_names(documents) else {
            return Vec::new();
        };
        let moved = timeout(LONGEST_WAIT, moved).await;
        moved.ok().and_then(Result::ok).unwrap_or_default()
    }

    /// The same for a new document or version, without a wait. A large change does
    /// not hold it up, as it would with [`Self::follow_names_later`].
    pub(crate) fn follow_names_of(&self, document: i64) {
        drop(self.ask_for_names(vec![document]));
    }

    /// The result gets the moved documents. Without one, no worker is there, and
    /// the marks stay.
    fn ask_for_names(&self, documents: Vec<i64>) -> Option<oneshot::Receiver<Vec<i64>>> {
        let worker = self.moves().0.worker.get()?;
        let (done, moved) = oneshot::channel();
        let request = Request {
            documents,
            moved: Vec::new(),
            taken: Taken::new(),
            done: Some(done),
        };
        // Otherwise the server stops.
        worker.send(Work::These(request)).is_ok().then_some(moved)
    }

    /// The same for a change of any documents, without a wait.
    pub(crate) fn follow_names_later(&self) {
        if let Some(worker) = self.moves().0.worker.get() {
            let _ = worker.send(Work::Look);
        }
    }

    /// Whether a changed custom field can change the names of documents without a
    /// storage path. If nobody knows it here, it can.
    pub(crate) fn has_fields_in_names(&self) -> bool {
        self.moves().0.has_fields.get().copied().unwrap_or(true)
    }
}

/// What `document_renamer` has done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Renamed {
    /// The documents that it has looked at.
    pub documents: usize,
    pub moved: usize,
    /// These keep names that do not fit. The log says why.
    pub failed: usize,
    /// These have to wait until the old data is gone.
    pub waiting: usize,
}

impl Moves {
    /// Ends the moves that a stop has interrupted. A server calls this at its
    /// start, before anything else looks at the files.
    pub async fn repair(&self) -> Result<(), Error> {
        let _turn = self.0.turn.lock().await;
        self.0.repair().await
    }

    /// Moves the files of changed documents, until somebody stops it. Only the
    /// first call for an archive gets the work.
    pub async fn run(&self) {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        if self
            .0
            .imports
            .archive()
            .moves()
            .0
            .worker
            .set(sender)
            .is_err()
        {
            return;
        }
        let mut open: Vec<Request> = Vec::new();
        let mut look = Look::new(Instant::now());
        loop {
            while let Ok(work) = receiver.try_recv() {
                take(work, &mut open, &mut look);
            }
            if look.begin(Instant::now()) {
                match self.0.look_for_work().await {
                    Ok(found) => {
                        if found.is_none() {
                            look.find_nothing();
                        }
                        // It also has what is left of the last look.
                        open.retain(|request| request.done.is_some());
                        open.extend(found);
                    }
                    Err(error) => {
                        tracing::error!(
                            "cannot look for files that need another name, and the server tries \
                             it again later: {}",
                            reasons(&error)
                        );
                        look.fail(Instant::now());
                    }
                }
            }
            // The smallest request comes first, so that nobody waits for a large
            // one.
            let next = (0..open.len()).min_by_key(|index| open[*index].documents.len());
            let Some(next) = next else {
                let idle = Instant::now() + IDLE;
                tokio::select! {
                    work = receiver.recv() => {
                        if let Some(work) = work {
                            take(work, &mut open, &mut look);
                        }
                    }
                    () = sleep_until(look.at.min(idle)) => {
                        self.0.turn.lock().await.runner = None;
                    }
                }
                continue;
            };
            match self.0.follow(&mut open[next]).await {
                Ok(()) => look.succeed(Instant::now()),
                Err(error) => {
                    tracing::error!(
                        "the files of changed documents keep their names for now, and the server \
                         tries it again later: {}",
                        reasons(&error)
                    );
                    // Nobody can move a file now. The marks stay, and nobody has
                    // to wait for them.
                    for request in &mut open {
                        request.documents.clear();
                    }
                    look.fail(Instant::now());
                }
            }
            let ended = open.extract_if(.., |request| request.documents.is_empty());
            for Request { moved, done, .. } in ended {
                if let Some(done) = done {
                    let _ = done.send(moved);
                }
            }
        }
    }

    /// Looks at all documents outside the trash, and gives their files the names
    /// that they should have. `show` hears how many of how many are done.
    ///
    /// Somebody can stop it at any time, and a server can work beside it.
    pub async fn rename_all(&self, mut show: impl FnMut(usize, usize)) -> Result<Renamed, Error> {
        let inner = &self.0;
        let mut turn = inner.turn.lock().await;
        // Otherwise the log would say of each file that it is missing.
        let media = inner.imports.media();
        inner.imports.archive().check_media(media).await?;
        inner.repair().await?;
        inner.end_waiting().await?;
        let all = inner.count().await?;
        show(0, all);
        let mut found = Found::default();
        let (mut last, mut documents, mut taken) = (0, 0, Taken::new());
        loop {
            let portion = inner.after(last).await?;
            let Some(newest) = portion.last() else {
                break;
            };
            last = *newest;
            documents += portion.len();
            let mut open = portion;
            while !open.is_empty() {
                let work = inner.work_on(&mut turn, &open, Wish::Names, &mut taken);
                open = found.add(work.await?);
            }
            show(documents, all.max(documents));
        }
        // The lower numbers can be free now. The files with the highest ones get
        // them, so few files move. A second round finds what has changed in the
        // meantime, and there is a limit, because others can work here too.
        for _ in 0..MOST_ROUNDS {
            let mut numbered = std::mem::take(&mut found.numbered);
            numbered.sort_unstable_by_key(|&(number, document)| (Reverse(number), document));
            let mut known = HashSet::new();
            numbered.retain(|(_, document)| known.insert(*document));
            let numbered: Vec<_> = numbered.into_iter().map(|(_, document)| document).collect();
            let (before, mut taken) = (found.count, Taken::new());
            let size = usize::try_from(PORTION).unwrap_or(usize::MAX);
            for portion in numbered.chunks(size) {
                let work = inner.work_on(&mut turn, portion, Wish::Numbers, &mut taken);
                let again = found.add(work.await?);
                found.numbered.extend(again.into_iter().map(|one| (0, one)));
            }
            if found.count == before {
                break;
            }
        }
        turn.runner = None;
        Ok(Renamed {
            documents,
            moved: found.moved.len(),
            failed: found.failed.len(),
            waiting: found.waiting.len(),
        })
    }
}

fn take(work: Work, open: &mut Vec<Request>, look: &mut Look) {
    match work {
        Work::These(request) => open.push(request),
        Work::Look => look.at = Instant::now(),
    }
}

/// What `document_renamer` has found.
#[derive(Default)]
struct Found {
    moved: BTreeSet<i64>,
    failed: BTreeSet<i64>,
    waiting: BTreeSet<i64>,
    /// See [`Progress::numbered`].
    numbered: Vec<(u32, i64)>,
    /// How often files have moved.
    count: usize,
}

impl Found {
    /// Returns the documents that somebody has to look at again.
    fn add(&mut self, progress: Progress) -> Vec<i64> {
        self.count += progress.moved.len();
        self.moved.extend(progress.moved);
        self.failed.extend(progress.failed);
        self.waiting.extend(progress.waiting);
        self.numbered.extend(progress.numbered);
        progress.again
    }
}

impl Inner {
    /// Works on the next documents of a request, for one turn. Then the caller can
    /// look for a request that is more urgent. After an error, the documents have
    /// their marks still.
    async fn follow(&self, request: &mut Request) -> Result<(), Error> {
        let mut turn = self.turn.lock().await;
        let first = turn.size.unwrap_or(super::FIRST_TURN);
        let first = request.documents.len().min(first);
        let documents: Vec<_> = request.documents.drain(..first).collect();
        let taken = &mut request.taken;
        let progress = self.work_on(&mut turn, &documents, Wish::Marked, taken);
        let progress = progress.await?;
        request.moved.extend(progress.moved);
        request.moved.extend(progress.known);
        request.documents.splice(..0, progress.left);
        request.documents.extend(progress.again);
        Ok(())
    }

    /// The marked documents that nobody has asked for.
    async fn look_for_work(&self) -> Result<Option<Request>, Error> {
        let documents = self.backlog().await?;
        Ok((!documents.is_empty()).then(|| Request {
            documents,
            moved: Vec::new(),
            taken: Taken::new(),
            done: None,
        }))
    }

    async fn repair(&self) -> Result<(), Error> {
        let mut last = 0;
        loop {
            let mut connection = self.connection().await?;
            let documents = notes::next(&mut connection, Backlog::Interrupted, last, ROWS).await?;
            drop(connection);
            let Some((newest, _)) = documents.last() else {
                return Ok(());
            };
            last = *newest;
            let documents: Vec<_> = documents.into_iter().map(|(id, _)| id).collect();
            for documents in documents.chunks(super::LARGEST_TURN) {
                let cleaned = self.clean_each(documents, &Clean::default()).await;
                cleaned.map_err(|trouble| trouble.error)?;
            }
        }
    }

    /// The documents that somebody has marked and nobody has looked at.
    async fn backlog(&self) -> Result<Vec<i64>, Error> {
        self.end_waiting().await?;
        let (mut all, mut last) = (Vec::new(), 0);
        loop {
            let mut connection = self.connection().await?;
            let documents = notes::next(&mut connection, Backlog::Open, last, ROWS).await?;
            let Some((newest, _)) = documents.last() else {
                return Ok(all);
            };
            last = *newest;
            all.extend(self.not_given_up(documents));
        }
    }

    /// Looks whether the old data is gone. Then the names that it needed go, and
    /// the documents that waited get new marks. Without old data, only names in
    /// doubt are in this list.
    ///
    /// A problem with the look does not stop the documents that need not wait.
    async fn end_waiting(&self) -> Result<(), Error> {
        match self.try_to_end_waiting().await {
            Err(trouble) if trouble.concerns_all => Err(trouble.error),
            Err(trouble) => {
                tracing::error!(
                    "cannot look whether files still wait for the end of the old data, so they \
                     keep their names for now: {}",
                    reasons(&trouble.error)
                );
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    /// The old data goes as a whole. So if it still names a file of the first
    /// portion, nobody has to look at the others.
    async fn try_to_end_waiting(&self) -> Result<(), Trouble> {
        let mut last = 0;
        loop {
            let mut connection = self.connection().await?;
            let documents = notes::next(&mut connection, Backlog::Waiting, last, ROWS).await?;
            drop(connection);
            let Some((newest, _)) = documents.last() else {
                return Ok(());
            };
            last = *newest;
            let mut documents = self.not_given_up(self.without_known_copies(documents));
            if !self.is_old_data_gone(&documents).await? {
                return Ok(());
            }
            let clean = Clean {
                known: None,
                old_names: true,
            };
            let mut left = Vec::new();
            for documents in documents.chunks(super::LARGEST_TURN) {
                left.extend(self.clean_each(documents, &clean).await?);
            }
            documents.retain(|document| !left.contains(document));
            let archive = self.imports.archive();
            let mut transaction = archive.database().begin().await?;
            notes::end_waiting(&mut transaction, &documents).await?;
            transaction.commit().await?;
        }
    }

    /// Whether the old database names none of the files of these documents, under
    /// the present names and the ones that wait.
    async fn is_old_data_gone(&self, documents: &[i64]) -> Result<bool, Error> {
        let mut connection = self.connection().await?;
        let has_old_data = connection.fetch_optional::<(i32,)>(&old_data()).await?;
        if has_old_data.is_none() {
            return Ok(true);
        }
        let rows = notes::read(&mut connection, documents).await?;
        let versions = versions(&mut connection, documents, Which::All).await?;
        drop(connection);
        let old_names = rows.values().flat_map(|row| &row.old_names);
        let mut places: Vec<_> = old_names.map(OldName::place).collect();
        for version in versions.values().flatten() {
            let parts = [Part::Original, Part::Archive].into_iter();
            places.extend(parts.filter_map(|part| Some((part.folder(), version.path(part)?))));
        }
        let Some(old_files) = &self.imports.settings().old_files else {
            return Ok(false);
        };
        match old_files.named(places).await {
            Ok(named) => Ok(named.is_empty()),
            Err(reason) => {
                tracing::debug!("cannot ask the old database for its files: {reason}");
                Ok(false)
            }
        }
    }

    async fn count(&self) -> Result<usize, Error> {
        let count = Query::select()
            .expr(Expr::col(Alias::new("id")).count())
            .from(Alias::new(Kind::Document.place().table))
            .and_where(Expr::col(Alias::new("deleted_at")).is_null())
            .take();
        let (count,): (i64,) = self.connection().await?.fetch_one(&count).await?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    /// The next documents outside the trash.
    async fn after(&self, last: i64) -> Result<Vec<i64>, Error> {
        let documents = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(Kind::Document.place().table))
            .and_where(Expr::col(Alias::new("id")).gt(last))
            .and_where(Expr::col(Alias::new("deleted_at")).is_null())
            .order_by(Alias::new("id"), Order::Asc)
            .limit(PORTION)
            .take();
        let documents: Vec<(i64,)> = self.connection().await?.fetch_all(&documents).await?;
        Ok(documents.into_iter().map(|(id,)| id).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_mins(1);

    #[test]
    fn only_a_look_makes_the_pause_longer() {
        let start = Instant::now();
        let mut look = Look::new(start);
        assert!(look.begin(start) && !look.begin(start));
        look.succeed(start);
        assert_eq!(look.at, start + LOOK_AGAIN);

        // The disk is away, and a user changes eight documents.
        for second in 0..8 {
            look.fail(start + Duration::from_secs(second));
            assert_eq!(look.at, start + MINUTE);
        }
        let mut now = start;
        for minutes in [1, 2, 4, 8, 16, 32, 60, 60] {
            now += MINUTE * minutes;
            assert_eq!(look.at, now);
            assert!(look.begin(now));
            look.fail(now);
            // One more change, while the next look is far away.
            look.fail(now + MINUTE / 2);
        }
    }

    #[test]
    fn the_first_success_brings_the_next_look() {
        let start = Instant::now();
        let mut look = Look::new(start);
        for _ in 0..5 {
            look.at = start;
            look.begin(start);
            look.fail(start);
        }
        assert_eq!(look.at, start + 16 * MINUTE);
        look.succeed(start + MINUTE);
        assert!(look.begin(start + MINUTE));
        // This look has all the others.
        look.succeed(start + MINUTE);
        look.succeed(start + MINUTE);
        assert_eq!(look.at, start + MINUTE + LOOK_AGAIN);
        look.fail(start + 2 * MINUTE);
        assert_eq!(look.at, start + 3 * MINUTE);
        // The next one finds that somebody else has moved them.
        assert!(look.begin(start + 3 * MINUTE));
        look.find_nothing();
        look.fail(start + 10 * MINUTE);
        assert_eq!(look.at, start + 11 * MINUTE);
    }
}
