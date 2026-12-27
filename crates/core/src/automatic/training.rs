//! Learns from the documents of the archive, for one view after the other.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Func, Order, Query};
use depaper_database::{Connection, FromRow};
use depaper_learning::{
    CHARACTERS, Example, Group, Label, Language, ProcessError, Stop, Trainer, VERSION,
};
use depaper_tasks::{Kind as TaskKind, NewTask, Status, Trigger};
use ring::{digest, hmac};
use serde_json::Map;
use tokio::sync::mpsc;
use tokio::time::sleep;

use super::file::{self, About, Fingerprint, Learned};
use super::labels::{self, Known};
use super::view::{Eyes, Seen, View};
use super::{AutomaticMatching, KINDS, Shared, lock};
use crate::access::column;
use crate::document::{Document, Text, parts};
use crate::import::blocking;
use crate::object::existing;
use crate::{Actor, Archive, Error, Kind, SearchStatus, reasons};

/// How many documents one query reads, without and with their texts.
const WITHOUT_TEXTS: u64 = 2000;
const WITH_TEXTS: u64 = 200;

/// How many views a training looks at. They are among the ones that were needed since the start
/// of the server, and those of the owners of the newest documents.
const MOST_VIEWS: usize = 20;

/// After this, a training begins with no other model for a single user. The next one goes on,
/// and meanwhile these users have their last model or the common one. This is a tenth of the
/// time with the usual schedule.
const LONGEST_FOR_USERS: Duration = Duration::from_mins(6);

/// Between two trainings that do not wait for the schedule, and how many times as long as the
/// last one this is at least.
const REST: Duration = Duration::from_mins(15);
const REST_FOR_EACH_RUN: u32 = 9;

/// How often the first look asks whether the search index is ready.
const LOOK_EVERY: Duration = Duration::from_secs(5);

/// What a training did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trained {
    /// No label uses the automatic matching. If there was a model, it is gone now.
    NoLabels { had_model: bool },
    /// Nothing has changed since the last training.
    Unchanged,
    /// There are new models, one for each group of users who see the same. The numbers of the
    /// documents and labels are the ones of the largest.
    Learned {
        models: usize,
        documents: usize,
        labels: usize,
    },
}

/// How much is left for one model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Training {
    Documents { left: usize, all: usize },
    Labels { left: usize, all: usize },
}

#[derive(FromRow)]
struct Row {
    id: i64,
    modified_at: i64,
    current_file_id: i64,
    correspondent_id: Option<i64>,
    document_type_id: Option<i64>,
    storage_path_id: Option<i64>,
}

/// A document, with the numbers of the labels that are learned.
struct Found {
    row: Row,
    labels: Vec<u32>,
}

/// What a model learns, and how it understands a document.
struct Subject {
    eyes: Eyes,
    /// In their order, so that the place of a label is its number.
    labels: Vec<Label>,
    /// The number of each label that the view sees. Two of the same name have one number.
    numbers: BTreeMap<Label, u32>,
    /// The documents that the view sees now. If somebody gets a right for another one during
    /// the training, it is not learned.
    documents: Vec<i64>,
    seen: Seen,
}

/// What a training would do for a view.
enum Plan {
    NoLabels,
    /// Nobody has checked any document, or there is none.
    NoDocuments,
    Unchanged,
    Learn {
        subject: Box<Subject>,
        fingerprint: Fingerprint,
        documents: usize,
    },
}

/// What a training did for a view.
enum Done {
    NoLabels,
    NoDocuments,
    Unchanged,
    Learned { documents: usize, labels: usize },
}

/// Ends the training when nobody waits for it anymore.
struct StopAtEnd(Stop);

impl Drop for StopAtEnd {
    fn drop(&mut self) {
        self.0.stop();
    }
}

impl Archive {
    /// Learns which labels the documents have, for each view where something has changed since
    /// the last time. An old model stays until the new one is complete, and after every error.
    ///
    /// It is safe to drop this at any time.
    ///
    /// # Errors
    ///
    /// Also if there is no document without an inbox tag, because nobody has checked the
    /// labels of the others yet. If one view fails, the others still have their new models.
    pub async fn learn_labels(&self, progress: impl Fn(Training)) -> Result<Trained, Error> {
        let (automatic, key) = self.automatic().ok_or(Error::NoAutomaticMatching)?;
        let mut connection = self.database().connection().await?;
        if !labels::is_used(&mut connection).await? {
            let folder = automatic.0.folder.clone();
            let had_model = blocking(move || file::remove_all(&folder)).await;
            let had_model = had_model.map_err(|source| automatic.wrong_file(source))?;
            return Ok(Trained::NoLabels { had_model });
        }
        drop(connection);
        let start = Instant::now();
        let mut for_users = Duration::ZERO;
        let (mut models, mut largest, mut has_documents) = (0, (0, 0), false);
        let mut failed = None;
        for eyes in self.candidates(automatic, key).await? {
            if for_users >= LONGEST_FOR_USERS {
                break;
            }
            let begin = Instant::now();
            let is_of_user = matches!(eyes.view, View::User(_));
            automatic.note_look(eyes.view);
            let done = self.learn_view(automatic, key, eyes, &progress).await;
            if is_of_user {
                for_users += begin.elapsed();
            }
            has_documents |= !matches!(done, Ok(Done::NoLabels | Done::NoDocuments));
            match done {
                Ok(Done::Learned { documents, labels }) => {
                    models += 1;
                    largest = largest.max((documents, labels));
                }
                Ok(_) => {}
                // The others can be smaller, and must not wait for this one.
                Err(error @ Error::Learning(_)) => failed = failed.or(Some(error)),
                Err(error) => return Err(error),
            }
        }
        *lock(&automatic.0.last_run) = start.elapsed();
        if let Some(error) = failed {
            return Err(error);
        }
        let (documents, labels) = largest;
        match (models, has_documents) {
            (0, false) => Err(Error::NothingToLearn),
            (0, true) => Ok(Trained::Unchanged),
            _ => Ok(Trained::Learned {
                models,
                documents,
                labels,
            }),
        }
    }

    /// Replaces the model of one view if something has changed.
    async fn learn_view(
        &self,
        automatic: &AutomaticMatching,
        key: &hmac::Key,
        eyes: Eyes,
        progress: impl Fn(Training),
    ) -> Result<Done, Error> {
        let last = automatic.last(key, eyes.view).await;
        let path = file::path(&automatic.0.folder, key, eyes.view);
        let (subject, fingerprint, documents) =
            match self.plan(automatic.0.language, eyes, last).await? {
                Plan::NoLabels => {
                    let removed = blocking(move || file::remove(&path)).await;
                    removed.map_err(|source| automatic.wrong_file(source))?;
                    return Ok(Done::NoLabels);
                }
                Plan::NoDocuments => return Ok(Done::NoDocuments),
                Plan::Unchanged => return Ok(Done::Unchanged),
                Plan::Learn {
                    subject,
                    fingerprint,
                    documents,
                } => (subject, fingerprint, documents),
            };
        let folder = automatic.0.folder.clone();
        let file = blocking(move || file::begin(&folder)).await;
        let file = file.map_err(|source| automatic.wrong_file(source))?;
        let learned = self.learn(automatic, &subject, documents, progress).await;
        let (documents, model) = learned?;
        let labels = subject.labels.len();
        let about = About {
            seen: subject.seen,
            labels: subject.numbers.into_keys().collect(),
            fingerprint,
        };
        let key = key.clone();
        let written = blocking(move || file::write(file, &path, &key, &about, &model)).await;
        written.map_err(|source| automatic.wrong_file(source))?;
        Ok(Done::Learned { documents, labels })
    }

    /// Reads the documents of a view, and lets a process learn from them. The result has their
    /// number and the model.
    async fn learn(
        &self,
        automatic: &AutomaticMatching,
        subject: &Subject,
        all: usize,
        progress: impl Fn(Training),
    ) -> Result<(usize, Vec<u8>), Error> {
        let stop = Stop::new();
        let _guard = StopAtEnd(stop.clone());
        let (to_read, texts) = mpsc::channel(1);
        let (to_tell, steps) = mpsc::unbounded_channel();
        let (shared, labels) = (automatic.clone(), subject.labels.clone());
        let learning = blocking(move || learn(&shared.0, labels, texts, &to_tell, &stop));
        let reading = async {
            // They end with this block. After an error here, the thread must not wait for
            // more documents.
            let (to_read, mut steps) = (to_read, steps);
            let mut read = 0;
            let mut after = 0;
            loop {
                let (last, examples) = self.examples(subject, after).await?;
                read += examples.len();
                // An empty portion is the end. Without a reader, the training has failed, and
                // says why.
                let is_something = !examples.is_empty() || last.is_none();
                if is_something && to_read.send(examples).await.is_err() {
                    break;
                }
                let Some(last) = last else { break };
                after = last;
                let left = all.saturating_sub(read);
                progress(Training::Documents { left, all });
            }
            while let Some(left) = steps.recv().await {
                let all = subject.labels.len();
                progress(Training::Labels { left, all });
            }
            Ok::<_, Error>(read)
        };
        let (model, read) = tokio::join!(learning, reading);
        let read = read?;
        Ok((read, model.map_err(Error::Learning)?))
    }

    /// The views that a training looks at. The common ones come first. Then come the users that
    /// no training has looked at, and then the ones whose last look is the longest time ago,
    /// whatever came of it. So each one has its turn, also if there is no time for all.
    async fn candidates(
        &self,
        automatic: &AutomaticMatching,
        key: &hmac::Key,
    ) -> Result<Vec<Eyes>, Error> {
        let mut connection = self.database().connection().await?;
        let mut views = BTreeMap::new();
        let mut add = |eyes: Eyes| {
            views.entry(eyes.view).or_insert(eyes);
        };
        let needed = lock(&automatic.0.needed).clone();
        for view in needed {
            let eyes = match view {
                View::User(user) => of_owner(&mut connection, Some(user)).await?,
                View::WithoutOwner => of_owner(&mut connection, None).await?,
                View::Everything => Some(Eyes::of_user(&mut connection, &Actor::system()).await?),
            };
            eyes.map(&mut add);
        }
        let newest = || Func::max(Kind::Document.column("id"));
        let owners = existing::<Document>()
            .expr(Kind::Document.column("owner_id"))
            .expr(newest())
            .add_group_by([Kind::Document.column("owner_id")])
            .order_by_expr(newest().into(), Order::Desc)
            .limit(MOST_VIEWS as u64)
            .take();
        let owners: Vec<(Option<i64>, i64)> = connection.fetch_all(&owners).await?;
        for (owner, _) in owners {
            of_owner(&mut connection, owner).await?.map(&mut add);
        }
        // Users without a model of their own need the common one.
        if views.keys().any(|view| matches!(view, View::User(_))) {
            let common = Eyes::of_everybody(&mut connection).await?;
            views.entry(common.view).or_insert(common);
        }
        drop(connection);
        let looked = lock(&automatic.0.looked).clone();
        let (folder, key) = (automatic.0.folder.clone(), key.clone());
        let candidates = blocking(move || {
            // After a start of the server, only the files say something about the past.
            let last_look = |view: View| {
                let of_file = || file::state(&file::path(&folder, &key, view))?.modified();
                looked.get(&view).copied().or_else(of_file)
            };
            let mut views: Vec<_> = views.into_values().collect();
            views.sort_by_cached_key(|eyes| {
                let is_of_user = matches!(eyes.view, View::User(_));
                (is_of_user, last_look(eyes.view))
            });
            views.truncate(MOST_VIEWS);
            views
        });
        Ok(candidates.await)
    }

    /// Looks what a training would do for a view now.
    async fn plan(
        &self,
        language: Option<Language>,
        eyes: Eyes,
        last: Option<Arc<Learned>>,
    ) -> Result<Plan, Error> {
        let mut connection = self.database().connection().await?;
        let known = labels::known(&mut connection, &eyes).await?;
        if known.is_empty() {
            return Ok(Plan::NoLabels);
        }
        let (seen, documents) = eyes.look(&mut connection).await?;
        let subject = Subject::new(eyes, &known, seen, documents);
        let (fingerprint, documents) = self.fingerprint(&subject, language).await?;
        if documents == 0 {
            return Ok(Plan::NoDocuments);
        }
        if let Some(last) = last
            && last.about.fingerprint == fingerprint
        {
            // The documents with an inbox tag are not in the fingerprint, and a right for one
            // of them can be another one now.
            let eyes = &subject.eyes;
            if eyes.may_use(&mut connection, &last.about).await? {
                return Ok(Plan::Unchanged);
            }
        }
        Ok(Plan::Learn {
            subject: Box::new(subject),
            fingerprint,
            documents,
        })
    }

    /// Adds a training to the queue if it has something to do, and says whether it did. The
    /// schedule asks for one again and again, and a list of tasks that did nothing would hide
    /// the others. A training that a user starts has its task in any case.
    ///
    /// The schedule does nothing while the server builds a search index. Both read all documents
    /// and use much memory, and a small computer has no room for that.
    ///
    /// # Errors
    ///
    /// If the database does not work.
    pub async fn plan_training(&self, trigger: Trigger) -> Result<bool, Error> {
        if trigger == Trigger::Scheduled && self.builds_search_index() {
            return Ok(false);
        }
        if !self.has_training_work().await? {
            return Ok(false);
        }
        let kind = TaskKind::TrainClassifier;
        let open = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new("depaper_tasks"))
            .and_where(Expr::col(Alias::new("kind")).eq(kind.name()))
            .and_where(
                Expr::col(Alias::new("status"))
                    .is_in([Status::Pending, Status::Started].map(Status::name)),
            )
            .limit(1)
            .take();
        let mut transaction = self.database().begin().await?;
        // It finds the same, or the next look does.
        if transaction.fetch_optional::<(i64,)>(&open).await?.is_some() {
            return Ok(false);
        }
        let training = NewTask {
            kind,
            trigger,
            owner: None,
            input: Map::new(),
            private_input: None,
        };
        depaper_tasks::add(&mut transaction, &training).await?;
        transaction.commit().await?;
        self.task_bell().ring();
        Ok(true)
    }

    async fn has_training_work(&self) -> Result<bool, Error> {
        let Some((automatic, key)) = self.automatic() else {
            return Ok(false);
        };
        let mut connection = self.database().connection().await?;
        if !labels::is_used(&mut connection).await? {
            // The models have to go.
            return Ok(!automatic.is_empty().await);
        }
        drop(connection);
        for eyes in self.candidates(automatic, key).await? {
            let view = eyes.view;
            let last = automatic.last(key, view).await;
            let has_model = last.is_some();
            let has_work = match self.plan(automatic.0.language, eyes, last).await? {
                Plan::NoLabels => has_model,
                // Only a person can check the first documents, and then the next look finds
                // them.
                Plan::NoDocuments | Plan::Unchanged => false,
                Plan::Learn { .. } => true,
            };
            if has_work {
                return Ok(true);
            }
            automatic.note_look(view);
        }
        Ok(false)
    }

    /// Adds a training to the queue at the start of the server if something is new, for example
    /// after a takeover or after the return of a backup. Later, it does so when somebody needs
    /// what the server has learned, and there is nothing: for the first document of a user, or
    /// after a change of the rights. The first look waits for the search index, which needs
    /// the same documents.
    /// A server runs this as a task of its own, and it has no end.
    pub async fn learn_when_needed(&self) {
        while self.builds_search_index() {
            sleep(LOOK_EVERY).await;
        }
        let Some((automatic, _)) = self.automatic() else {
            return;
        };
        self.begin_to_learn().await;
        loop {
            automatic.0.is_missing.notified().await;
            self.begin_to_learn().await;
            // Somebody who changes the rights all the time must not keep the server busy.
            let last = *lock(&automatic.0.last_run);
            sleep(REST.max(last * REST_FOR_EACH_RUN)).await;
        }
    }

    /// Not for the few entries that follow a normal change.
    fn builds_search_index(&self) -> bool {
        let index = self.search_index();
        index.is_some_and(|index| index.state().status == SearchStatus::Behind)
    }

    async fn begin_to_learn(&self) {
        if let Err(error) = self.plan_training(Trigger::System).await {
            tracing::warn!(
                "cannot begin to learn from the documents, and the next training follows by the \
                 schedule: {}",
                reasons(&error)
            );
        }
    }

    /// What decides about the model, in a short form, and the number of the documents. Equal
    /// ones give the same model.
    async fn fingerprint(
        &self,
        subject: &Subject,
        language: Option<Language>,
    ) -> Result<(Fingerprint, usize), Error> {
        let mut hash = digest::Context::new(&digest::SHA256);
        hash.update(&VERSION.to_le_bytes());
        hash.update(language.map_or("", Language::name).as_bytes());
        let mut add = |numbers: &[i64]| {
            hash.update(&numbers.len().to_le_bytes());
            for number in numbers {
                hash.update(&number.to_le_bytes());
            }
        };
        for (label, number) in &subject.numbers {
            let group = KINDS.iter().position(|(group, _)| *group == label.group);
            let group = group.and_then(|place| i64::try_from(place).ok());
            add(&[group.unwrap_or(-1), label.id, i64::from(*number)]);
        }
        let mut count = 0;
        let mut after = 0;
        loop {
            let mut connection = self.database().connection().await?;
            let (last, found) = subject.find(&mut connection, after, WITHOUT_TEXTS).await?;
            let Some(last) = last else { break };
            after = last;
            count += found.len();
            for Found { row, labels } in &found {
                add(&[row.id, row.modified_at, row.current_file_id]);
                add(&labels.iter().copied().map(i64::from).collect::<Vec<_>>());
            }
        }
        let hash = hash.finish();
        let hash = hash.as_ref().try_into().expect("SHA-256 has 32 bytes");
        Ok((hash, count))
    }

    /// Some documents behind this one, and the ID behind which the next ones are. At the end,
    /// there is none.
    async fn examples(
        &self,
        subject: &Subject,
        after: i64,
    ) -> Result<(Option<i64>, Vec<Example>), Error> {
        let mut connection = self.database().connection().await?;
        let (last, found) = subject.find(&mut connection, after, WITH_TEXTS).await?;
        let files: Vec<_> = found
            .iter()
            .map(|found| found.row.current_file_id)
            .collect();
        let mut texts = match files.is_empty() {
            true => BTreeMap::new(),
            false => parts::texts(&mut connection, Text::Beginning(CHARACTERS), &files).await?,
        };
        let examples = found.into_iter().map(|Found { row, labels }| Example {
            text: texts.remove(&row.current_file_id).unwrap_or_default(),
            labels,
        });
        Ok((last, examples.collect()))
    }
}

impl AutomaticMatching {
    fn wrong_file(&self, source: std::io::Error) -> Error {
        let path = self.0.folder.clone();
        Error::ModelFile { path, source }
    }

    /// Whether there is no model at all. Nobody can use a folder that nobody can read.
    async fn is_empty(&self) -> bool {
        let folder = self.0.folder.clone();
        blocking(move || file::is_empty(&folder))
            .await
            .unwrap_or(true)
    }
}

/// The view that decides about a new document of this owner. A closed account needs none.
async fn of_owner(connection: &mut Connection, owner: Option<i64>) -> Result<Option<Eyes>, Error> {
    let Some(owner) = owner else {
        return Ok(Some(Eyes::of_everybody(connection).await?));
    };
    match Actor::of_user(connection, owner).await? {
        Some(owner) => Ok(Some(Eyes::of_user(connection, &owner).await?)),
        None => Ok(None),
    }
}

/// The work with the process. It ends with this thread, so one thread does all of it. The
/// last portion of the texts is empty.
fn learn(
    shared: &Shared,
    labels: Vec<Label>,
    mut texts: mpsc::Receiver<Vec<Example>>,
    steps: &mpsc::UnboundedSender<usize>,
    stop: &Stop,
) -> Result<Vec<u8>, ProcessError> {
    let Shared {
        program,
        memory,
        language,
        ..
    } = shared;
    let mut trainer = Trainer::start(program, *memory, *language, labels)?;
    loop {
        // Without a last portion, nobody waits for the result.
        let examples = texts.blocking_recv().ok_or(ProcessError::Canceled)?;
        if examples.is_empty() {
            break;
        }
        trainer.read(examples)?;
    }
    while let Some(left) = trainer.go_on()? {
        if stop.is_stopped() {
            return Err(ProcessError::Canceled);
        }
        let _ = steps.send(left as usize);
    }
    trainer.finish()
}

impl Subject {
    fn new(eyes: Eyes, known: &[Known], seen: Seen, documents: Vec<i64>) -> Self {
        let first = labels::first_of_name(known, &eyes);
        let mut labels: Vec<_> = first.values().copied().collect();
        labels.sort_unstable();
        labels.dedup();
        let number = |label: &Label| {
            let place = labels.binary_search(label).ok()?;
            u32::try_from(place).ok()
        };
        let numbers = first.iter();
        let numbers = numbers.filter_map(|(label, first)| Some((*label, number(first)?)));
        Self {
            numbers: numbers.collect(),
            eyes,
            labels,
            documents,
            seen,
        }
    }

    /// Some documents behind this one, and the ID behind which the next ones are. At the end,
    /// there is none.
    async fn find(
        &self,
        connection: &mut Connection,
        after: i64,
        most: u64,
    ) -> Result<(Option<i64>, Vec<Found>), Error> {
        let mut rows = self.rows(connection, after, most).await?;
        let last = rows.last().map(|row| row.id);
        rows.retain(|row| self.documents.binary_search(&row.id).is_ok());
        let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
        let mut tags = match ids.is_empty() {
            true => BTreeMap::new(),
            false => parts::tags(connection, &ids).await?,
        };
        let found = rows.into_iter().map(|row| {
            let tags = tags.remove(&row.id).unwrap_or_default().into_iter();
            let labels = [
                (Group::Correspondent, row.correspondent_id),
                (Group::DocumentType, row.document_type_id),
                (Group::StoragePath, row.storage_path_id),
            ];
            let labels = labels.into_iter();
            let labels = labels.filter_map(|(group, id)| Some(Label { group, id: id? }));
            let group = Group::Tag;
            let labels = labels.chain(tags.map(|id| Label { group, id }));
            // A hidden label is not here. So the document is an example of something else.
            let labels = labels.filter_map(|label| self.numbers.get(&label).copied());
            let mut labels: Vec<_> = labels.collect();
            labels.sort_unstable();
            labels.dedup();
            Found { row, labels }
        });
        Ok((last, found.collect()))
    }

    /// Some documents behind this one that the view sees, and that somebody has checked: they
    /// have no inbox tag. One that the view does not see does not count, because the model
    /// would tell that it is one. All users see the tags of a document without an owner.
    async fn rows(
        &self,
        connection: &mut Connection,
        after: i64,
        most: u64,
    ) -> Result<Vec<Row>, Error> {
        let document = |name| Kind::Document.column(name);
        let is_seen = |kind| -> Condition { self.eyes.condition(kind) };
        let inbox = Query::select()
            .expr(Expr::val(1))
            .from(Alias::new(parts::TAGS))
            .inner_join(
                Alias::new(Kind::Tag.place().table),
                Kind::Tag.column("id").equals((parts::TAGS, "tag_id")),
            )
            .and_where(column(parts::TAGS, "document_id").eq(document("id")))
            .and_where(Kind::Tag.column("is_inbox_tag").eq(true))
            .cond_where(is_seen(Kind::Tag))
            .take();
        let rows = existing::<Document>()
            .exprs(
                [
                    "id",
                    "modified_at",
                    "current_file_id",
                    "correspondent_id",
                    "document_type_id",
                    "storage_path_id",
                ]
                .map(document),
            )
            .cond_where(is_seen(Kind::Document))
            .and_where(document("id").gt(after))
            .and_where(document("id").lte(self.seen.last))
            .and_where(Expr::exists(inbox).not())
            .order_by_expr(document("id"), Order::Asc)
            .limit(most)
            .take();
        Ok(connection.fetch_all(&rows).await?)
    }
}
