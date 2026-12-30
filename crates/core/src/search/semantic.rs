//! A derived passage index, independent of the full-text search. Workers
//! never hold a database connection across a model request.
mod passages;
mod record;
pub(crate) use passages::Passage;
mod related;
mod worker;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use depaper_database::sea_query::{Alias, ExprTrait, Query};
use depaper_search::Stamp;
use depaper_search::vectors::{Snapshot, Writer};
use serde::{Deserialize, Serialize};

use super::{SearchIndex, blocking, entries};
use crate::{Actor, AiError, Archive, Embeddings, Error, Kind, Models, now};

#[derive(Debug)]
pub(super) struct Settings {
    path: PathBuf,
    may_contact: bool,
    models: Models,
    last_request: Mutex<Option<Instant>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IndexAction {
    Update,
    Rebuild,
    Migrate,
    Compact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexHealth {
    Disabled,
    Waiting,
    Failed(Option<i64>),
    Ready(i64),
}

impl SearchIndex {
    #[must_use]
    pub fn with_embeddings(mut self, path: PathBuf, local: depaper_config::LanguageModel) -> Self {
        // A separate maintenance command can create an index after
        // server startup. Local cleanup has no provider dependency.
        self.1 = Some(Arc::new(Settings {
            path,
            may_contact: local.embedding_approval.is_some(),
            models: Models::new(local),
            last_request: Mutex::default(),
        }));
        self
    }
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u8,
    archive: String,
    confirmation: Option<String>,
    service: Vec<u8>,
    completed: Option<i64>,
    failed: bool,
    dimensions: Option<usize>,
}

impl Manifest {
    fn read(snapshot: &Snapshot) -> Result<Option<Self>, AiError> {
        let bytes = snapshot.manifest().map_err(Error::from)?;
        let value: Option<Self> = bytes
            .map(|b| serde_json::from_slice(&b))
            .transpose()
            .map_err(|_| AiError::Failed)?;
        if value.as_ref().is_some_and(|v| v.version != 1) {
            return Err(AiError::Settings);
        }
        Ok(value)
    }

    fn confirmed(&self, archive: &str, provider: &Embeddings) -> bool {
        self.archive == archive && self.confirmation.as_deref() == Some(provider.confirmation())
    }

    fn accepts(&self, archive: &str, provider: &Embeddings) -> bool {
        self.archive == archive && self.service == provider.fingerprint()
    }
}

pub(crate) async fn identity(archive: &Archive) -> Result<String, Error> {
    let installation = Query::select()
        .columns(["uuid", "takeover_finished_at"].map(Alias::new))
        .from(Alias::new("depaper_installation"))
        .take();
    let mut connection = archive.database().connection().await?;
    let (uuid, takeover): (String, Option<i64>) = connection
        .fetch_optional(&installation)
        .await?
        .ok_or(Error::NotFound)?;
    Ok(format!("{uuid}/{takeover:?}"))
}

async fn current(archive: &Archive, id: i64, stamp: Stamp) -> Result<(), AiError> {
    let mut connection = archive.database().connection().await.map_err(Error::from)?;
    if !entries::current(&mut connection, &Actor::system(), id, stamp).await? {
        return Err(AiError::Archive(Error::ChangedMeanwhile));
    }
    Ok(())
}

impl Settings {
    async fn snapshot(&self) -> Result<Option<Snapshot>, AiError> {
        let path = self.path.clone();
        Ok(blocking(move || match Snapshot::open(&path) {
            Ok(view) => Ok(Some(view)),
            Err(depaper_search::Error::Missing) => Ok(None),
            Err(error) => Err(error),
        })
        .await?)
    }
}

impl Archive {
    fn semantic(&self) -> Option<&Settings> {
        self.search_index()?.1.as_deref()
    }

    pub async fn embedding_status(&self) -> IndexHealth {
        match self.index_health().await {
            Ok(value) => value,
            Err(_) => IndexHealth::Failed(None),
        }
    }

    async fn index_health(&self) -> Result<IndexHealth, AiError> {
        let Some(settings) = self.semantic() else {
            return Ok(IndexHealth::Disabled);
        };
        let Some(provider) = settings.models.embeddings(self).await? else {
            return Ok(IndexHealth::Disabled);
        };
        let source = identity(self).await?;
        let state = settings
            .snapshot()
            .await?
            .as_ref()
            .map(Manifest::read)
            .transpose()?
            .flatten();
        if !state
            .as_ref()
            .is_some_and(|s| s.confirmed(&source, &provider))
        {
            let query = Query::select()
                .expr(Kind::Document.column("id").count())
                .from(Alias::new(Kind::Document.place().table))
                .and_where(Kind::Document.column("deleted_at").is_null())
                .take();
            let (count,): (i64,) = self
                .database()
                .connection()
                .await
                .map_err(Error::from)?
                .fetch_one(&query)
                .await
                .map_err(Error::from)?;
            if u64::try_from(count).ok() != Some(provider.approved_count()) {
                return Ok(IndexHealth::Failed(None));
            }
        }
        if let Some(state) = state
            && state.accepts(&source, &provider)
        {
            if state.failed {
                return Ok(IndexHealth::Failed(state.completed));
            }
            if let Some(time) = state.completed {
                return Ok(IndexHealth::Ready(time));
            }
        }
        Ok(IndexHealth::Waiting)
    }

    /// None means disabled. Only update and rebuild can contact a provider.
    pub async fn index_embeddings(&self, action: IndexAction) -> Result<Option<usize>, AiError> {
        let Some(settings) = self.semantic() else {
            return Ok(None);
        };
        let Some(provider) = settings.models.embeddings(self).await? else {
            return Ok(None);
        };
        let path = settings.path.clone();
        if matches!(action, IndexAction::Compact | IndexAction::Migrate) {
            let Some(view) = settings.snapshot().await? else {
                return Ok(Some(0));
            };
            // This is the first Depaper format. A current index has nothing
            // to migrate. Never open a foreign index or assume its schema.
            let _manifest = Manifest::read(&view)?;
            drop(view);
            if action == IndexAction::Compact {
                blocking(move || match Writer::open(&path) {
                    Ok(writer) => writer.compact(),
                    Err(depaper_search::Error::Busy) => Ok(()),
                    Err(error) => Err(error),
                })
                .await?;
            }
            return Ok(Some(0));
        }
        let (mut writer, view) = blocking(move || {
            let writer = Writer::open(&path)?;
            let view = writer.snapshot()?;
            Ok((writer, view))
        })
        .await?;
        let source = identity(self).await?;
        let last = Manifest::read(&view)?;
        let (active, trash) = self.index_members().await?;
        // Later incremental updates and rebuilds at the same destination
        // can include documents added after the initial confirmation.
        let confirmed = last
            .as_ref()
            .is_some_and(|v| v.confirmed(&source, &provider));
        if !confirmed && active.len() as u64 != provider.approved_count() {
            return Err(AiError::Settings);
        }
        let old = last.filter(|v| v.accepts(&source, &provider));
        let fresh = old.is_none() || action == IndexAction::Rebuild;
        let mut state = old.unwrap_or_else(|| Manifest {
            version: 1,
            archive: source,
            confirmation: None,
            service: provider.fingerprint(),
            completed: None,
            failed: false,
            dimensions: None,
        });
        let mut seen = BTreeMap::new();
        if fresh {
            tracing::info!(
                documents = active.len(),
                "rebuilding the model index sends the active documents to the approved embedding service"
            );
            state.completed = None;
            state.dimensions = None;
        }
        let mut removed = false;
        for (id, stamp) in view.states() {
            let gone = !active.contains_key(&id) && !trash.contains(&id);
            if fresh || gone {
                removed |= gone;
                writer.remove(id);
            } else {
                seen.insert(id, stamp);
            }
        }
        drop(view);
        let mut written = 0;
        let mut result = Ok(());
        'documents: for (id, stamp) in active {
            if seen.get(&id) == Some(&stamp) {
                continue;
            }
            let entry = match self.embedding_entry(id, stamp).await {
                Ok(value) => value,
                Err(Error::ChangedMeanwhile) => continue,
                Err(e) => return Err(e.into()),
            };
            let mut chunks = record::chunks(&entry, provider.chunk_size()).peekable();
            let mut width = state.dimensions;
            let mut part = 0;
            loop {
                // Keep one response in memory. Even a small document can
                // have thousands of vectors with the smallest chunk size.
                let batch = chunks.by_ref().take(16).collect();
                match record::block(self, &provider, &entry, batch, part == 0, width).await {
                    Ok((data, next)) => {
                        width = next;
                        writer = blocking(move || {
                            writer.put(id, stamp, part, &data)?;
                            Ok(writer)
                        })
                        .await?;
                        part += 1;
                        if chunks.peek().is_none() {
                            state.dimensions = width;
                            written += 1;
                            break;
                        }
                    }
                    Err(error) => {
                        // Delete all blocks of this version in the same commit.
                        // A newer stamp will be picked up on the next pass.
                        writer.remove(id);
                        match error {
                            AiError::Archive(Error::ChangedMeanwhile) => {}
                            AiError::Failed => result = Err(error),
                            _ => {
                                result = Err(error);
                                break 'documents;
                            }
                        }
                        break;
                    }
                }
            }
        }
        provider.check(self).await?;
        if state.archive != identity(self).await? {
            return Err(AiError::Settings);
        }
        state.failed = result.is_err();
        // A failed initial connection is not a completed first run.
        if confirmed || !state.failed {
            state.confirmation = Some(provider.confirmation().to_owned());
        }
        if !state.failed {
            state.completed = Some(now());
        }
        let manifest = serde_json::to_vec(&state).map_err(|_| AiError::Failed)?;
        blocking(move || {
            writer.commit(&manifest)?;
            if removed {
                writer.compact()?;
            }
            Ok(())
        })
        .await?;
        result.map(|()| Some(written))
    }

    async fn index_members(&self) -> Result<(BTreeMap<i64, Stamp>, BTreeSet<i64>), Error> {
        let mut connection = self.database().connection().await?;
        let active = entries::all(&mut connection)
            .await?
            .into_iter()
            .filter_map(|(id, stamp)| stamp.map(|s| (id, s)))
            .collect();
        let trash = Query::select()
            .expr(Kind::Document.column("id"))
            .from(Alias::new(Kind::Document.place().table))
            .and_where(Kind::Document.column("deleted_at").is_not_null())
            .take();
        let deleted: Vec<(i64,)> = connection.fetch_all(&trash).await?;
        Ok((active, deleted.into_iter().map(|(id,)| id).collect()))
    }

    async fn embedding_entry(&self, id: i64, stamp: Stamp) -> Result<depaper_search::Entry, Error> {
        let mut connection = self.database().connection().await?;
        let mut found = entries::Entries::read(&mut connection, &[id]).await?;
        found
            .next(&mut connection)
            .await?
            .pop()
            .filter(|v| v.id == id && v.stamp == stamp.stamp && v.modified == stamp.modified)
            .ok_or(Error::ChangedMeanwhile)
    }
}
