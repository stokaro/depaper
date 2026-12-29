//! Labels that the server learns from the documents of the archive.
//!
//! `depaper-learning` knows how to learn from texts. This module knows which documents and
//! labels count, what each user may see, and where the models are.
//! `docs/automatic-matching.md` explains it to administrators.

mod file;
mod labels;
mod training;
mod view;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use depaper_database::Connection;
use depaper_learning::{Findings, Group, Label, Language};
use ring::hmac;
use tokio::sync::Notify;

use crate::import::blocking;
use crate::label::MatchAlgorithm;
use crate::matching::Fitting;
use crate::{Actor, Archive, Error, Kind, escaped, now};
use file::{Learned, State};
use view::{Eyes, View};

pub use training::{Trained, Training};

/// How large the models in the memory are together. The last one is there in any case.
const MOST_MEMORY: u64 = 64 << 20;

/// Where the models are, and what the training may use.
#[derive(Clone, Debug)]
pub struct AutomaticMatching(Arc<Shared>);

#[derive(Debug)]
struct Shared {
    folder: PathBuf,
    /// How certain a correspondent, a type or a path must be. 0 is no limit.
    limit: f32,
    language: Option<Language>,
    program: PathBuf,
    memory: u64,
    loaded: Mutex<BTreeMap<View, Loaded>>,
    /// The views that were needed since the start of the server.
    needed: Mutex<BTreeSet<View>>,
    /// When a training has looked at a view for the last time, in microseconds since 1970.
    looked: Mutex<BTreeMap<View, i64>>,
    /// Rings when a view has no model that it may use.
    is_missing: Notify,
    /// How long the last training was.
    last_run: Mutex<Duration>,
}

/// The last file of a view that this process has read.
#[derive(Debug)]
struct Loaded {
    state: Option<State>,
    /// Nothing if the file was not usable.
    learned: Option<Arc<Learned>>,
    used: i64,
}

impl Loaded {
    fn size(&self) -> u64 {
        self.learned.as_ref().map_or(0, |learned| learned.size)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AutomaticMatching {
    /// `program` starts itself for the training, and `memory` is the limit of that process
    /// in bytes. The language is for the forms of words.
    pub fn new(
        folder: PathBuf,
        limit: f32,
        language: Option<Language>,
        program: PathBuf,
        memory: u64,
    ) -> Self {
        Self(Arc::new(Shared {
            folder,
            limit,
            language,
            program,
            memory,
            loaded: Mutex::default(),
            needed: Mutex::default(),
            looked: Mutex::default(),
            is_missing: Notify::new(),
            last_run: Mutex::default(),
        }))
    }

    /// The last model of a view.
    async fn last(&self, key: &hmac::Key, view: View) -> Option<Arc<Learned>> {
        let (automatic, key) = (self.clone(), key.clone());
        blocking(move || automatic.learned(&key, view, true)).await
    }

    /// The same, if the view may still know everything that is in it.
    async fn usable(
        &self,
        key: &hmac::Key,
        connection: &mut Connection,
        eyes: &Eyes,
        touch: bool,
    ) -> Result<Option<Arc<Learned>>, Error> {
        let (automatic, key, view) = (self.clone(), key.clone(), eyes.view);
        let Some(learned) = blocking(move || automatic.learned(&key, view, touch)).await else {
            return Ok(None);
        };
        let may_use = eyes.may_use(connection, &learned.about).await?;
        Ok(may_use.then_some(learned))
    }

    /// The current model of a view. The log says once why a file cannot be used. This blocks
    /// the thread when there is another file than the last time.
    fn learned(&self, key: &hmac::Key, view: View, touch: bool) -> Option<Arc<Learned>> {
        let path = file::path(&self.0.folder, key, view);
        let state = file::state(&path);
        let used = now();
        let mut all = lock(&self.0.loaded);
        if let Some(loaded) = all.get_mut(&view)
            && loaded.state == state
        {
            loaded.used = used;
            if touch && let Some(state) = state.and_then(|state| file::touch(&path, state)) {
                loaded.state = Some(state);
            }
            return loaded.learned.clone();
        }
        let mut learned = None;
        if state.is_some() {
            match file::read(&path, key) {
                Ok(read) => learned = Some(Arc::new(read)),
                Err(problem) => tracing::error!(
                    "cannot use what the server has learned from the documents, so some new ones \
                     get no labels from it until the next training: the file {path:?}: {}",
                    escaped(problem)
                ),
            }
        }
        let loaded = Loaded {
            state,
            learned: learned.clone(),
            used,
        };
        all.insert(view, loaded);
        while all.len() > 1 && all.values().map(Loaded::size).sum::<u64>() > MOST_MEMORY {
            let oldest = all.iter().min_by_key(|(_, loaded)| loaded.used);
            let Some(oldest) = oldest.map(|(view, _)| *view) else {
                break;
            };
            all.remove(&oldest);
        }
        learned
    }

    /// Notes that somebody needs the model of a view, so that the next training looks at it.
    fn need(&self, view: View) {
        lock(&self.0.needed).insert(view);
    }

    fn note_look(&self, view: View) {
        lock(&self.0.looked).insert(view, now());
    }
}

/// The groups of labels, with the kinds of objects that they are.
const KINDS: [(Group, Kind); 4] = [
    (Group::Correspondent, Kind::Correspondent),
    (Group::DocumentType, Kind::DocumentType),
    (Group::StoragePath, Kind::StoragePath),
    (Group::Tag, Kind::Tag),
];

const AUTOMATIC: i32 = MatchAlgorithm::Automatic as i32;

/// Who can see the labels that a text gets.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Reader<'a> {
    User(&'a Actor),
    /// The text is of a document without an owner.
    Everybody,
}

/// What a reader can get from the model. It is good for many texts.
pub(crate) struct AutomaticLabels {
    learned: Arc<Learned>,
    limit: f32,
    /// The ID and the name of the label that the reader gets for each one of the model.
    choices: BTreeMap<Label, (i64, String)>,
}

impl AutomaticLabels {
    /// Nothing if no label uses the automatic matching, or if there is no model for this
    /// reader.
    pub async fn read(
        archive: &Archive,
        connection: &mut Connection,
        reader: Reader<'_>,
    ) -> Result<Option<Self>, Error> {
        Self::selected(archive, connection, reader, Kind::ALL, true).await
    }

    /// Validate the training view again for each use. A preview must not
    /// refresh a classifier file, and unrequested fields need no model.
    pub async fn selected(
        archive: &Archive,
        connection: &mut Connection,
        reader: Reader<'_>,
        kinds: &[Kind],
        touch: bool,
    ) -> Result<Option<Self>, Error> {
        let Some((automatic, key)) = archive.automatic() else {
            return Ok(None);
        };
        if !labels::used_for(connection, kinds).await? {
            return Ok(None);
        }
        let eyes = match reader {
            Reader::User(user) => Eyes::of_user(connection, user).await?,
            Reader::Everybody => Eyes::of_everybody(connection).await?,
        };
        automatic.need(eyes.view);
        let learned = automatic.usable(key, connection, &eyes, touch).await?;
        if learned.is_none() {
            automatic.0.is_missing.notify_one();
        }
        // Everybody may know what the common model knows.
        let learned = match learned {
            None if eyes.view != View::WithoutOwner => {
                let common = automatic
                    .usable(key, connection, &Eyes::common(), touch)
                    .await?;
                tracing::debug!(
                    has_common = common.is_some(),
                    "the server has not learned yet from all that this user can see, so only \
                     the documents without an owner count"
                );
                common
            }
            learned => learned,
        };
        let Some(learned) = learned else {
            return Ok(None);
        };
        let known = labels::known(connection, &eyes).await?;
        let choices = labels::choices(&known, &eyes).into_iter();
        let choices = choices.map(|(label, own)| (label, (own.label.id, own.name.clone())));
        Ok(Some(Self {
            learned,
            limit: automatic.0.limit,
            choices: choices.collect(),
        }))
    }

    /// The labels that this text needs. It needs less than a millisecond for most texts.
    pub fn search(&self, text: &str) -> Findings {
        let mut findings = self.learned.model.predict(text);
        let limit = self.limit;
        findings.single.retain(|found| found.confidence >= limit);
        findings
    }

    /// Adds what the search has found behind the labels that fit already. The log says what
    /// it is, so call it where the log knows for which work this is.
    pub fn add_to(&self, fitting: &mut Fitting, findings: Findings) {
        let mut add = |label: Label, certainty: String| {
            // It can be hidden or gone, or have another algorithm now.
            let Some((id, name)) = self.choices.get(&label) else {
                return;
            };
            let kind = labels::kind(label.group);
            let kind_in_words = kind.in_words();
            tracing::debug!(
                "the {kind_in_words} {} fits by the automatic matching{certainty}",
                escaped(name)
            );
            let place = fitting.of(kind);
            if !place.contains(id) {
                place.push(*id);
            }
        };
        for found in findings.single {
            let certainty = format!(", with a confidence of {:.2}", found.confidence);
            add(found.label, certainty);
        }
        for tag in findings.tags {
            add(tag, String::new());
        }
    }
}
