//! Queue the same work for scheduled and incremental updates. Watching a
//! stamp must not make a failing provider retry on every poll.
use super::{AiError, Archive, Duration, Error, Instant, Settings, entries, now};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_tasks::{Kind as TaskKind, NewTask, Status, Trigger};

impl Settings {
    pub(super) async fn missing(&self, archive: &Archive) {
        {
            let mut last = self.last_request.lock().unwrap();
            if last.is_some_and(|v| v.elapsed() < Duration::from_secs(300)) {
                return;
            }
            *last = Some(Instant::now());
        }
        let _ = archive.plan_embeddings(Trigger::System).await;
    }
}

impl Archive {
    pub async fn plan_embeddings(&self, trigger: Trigger) -> Result<bool, AiError> {
        let Some(settings) = self.semantic() else {
            return Ok(false);
        };
        if settings.models.embeddings(self).await?.is_none() {
            return Ok(false);
        }
        let kind = TaskKind::LlmIndex;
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
        let mut transaction = self.database().begin().await.map_err(Error::from)?;
        if transaction
            .fetch_optional::<(i64,)>(&open)
            .await
            .map_err(Error::from)?
            .is_some()
        {
            return Ok(false);
        }
        let task = NewTask {
            kind,
            trigger,
            owner: None,
            input: Default::default(),
            private_input: None,
        };
        depaper_tasks::add(&mut transaction, &task)
            .await
            .map_err(Error::from)?;
        transaction.commit().await.map_err(Error::from)?;
        self.task_bell().ring();
        Ok(true)
    }

    /// The five-minute overlap covers slow commits and clock differences,
    /// the same as for the text index. The nightly run also compares old rows.
    pub async fn watch_embeddings(&self) {
        let Some(settings) = self.semantic() else {
            return;
        };
        // Surface a saved but unsupported backend once on startup.
        if !settings.may_contact {
            let _ = settings.models.embeddings(self).await;
        }
        let mut previous = None;
        let mut failed = false;
        let mut cleanup_failed = false;
        let mut cleanup = Cleanup::default();
        let mut dirty = false;
        let mut recent = std::collections::BTreeMap::new();
        loop {
            if cleanup.poll(settings, self).await.is_err() {
                if !cleanup_failed {
                    tracing::warn!(
                        "cannot remove deleted documents from the local model index. Will retry"
                    );
                }
                cleanup_failed = true;
            } else {
                cleanup_failed = false;
            }
            let poll = async {
                if !settings.may_contact {
                    return Ok(());
                }
                let Some(provider) = settings.models.embeddings(self).await? else {
                    dirty = false;
                    previous = None;
                    recent.clear();
                    return Ok::<(), AiError>(());
                };
                let fingerprint = provider.fingerprint();
                let changed = {
                    let mut connection = self.database().connection().await.map_err(Error::from)?;
                    entries::changed(&mut connection, now() - super::super::LONGEST_CHANGE).await?
                };
                let changed: std::collections::BTreeMap<_, _> = changed.into_iter().collect();
                dirty |= previous.as_ref() != Some(&fingerprint)
                    || changed
                        .iter()
                        .any(|(id, value)| recent.get(id) != Some(value));
                // Keep a pending change even if the running job takes
                // longer than the stamp overlap.
                previous = Some(fingerprint);
                recent = changed;
                if dirty && self.plan_embeddings(Trigger::System).await? {
                    dirty = false;
                }
                Ok(())
            };
            let error = poll.await.is_err();
            if error && !failed {
                tracing::warn!(
                    "cannot plan the model index update. Check the service settings and local approval"
                );
            }
            failed = error;
            tokio::time::sleep(Duration::from_secs(10)).await;
        }
    }
}

// A final deletion must take effect even if AI was turned off or
// permission to contact a service was revoked after creating the index.
#[derive(Default)]
struct Cleanup {
    checked: Option<Instant>,
    recent: std::collections::BTreeSet<(i64, i64)>,
}

impl Cleanup {
    async fn poll(&mut self, settings: &Settings, archive: &Archive) -> Result<(), AiError> {
        if !settings.path.try_exists().map_err(|_| AiError::Failed)? {
            self.checked = None;
            self.recent.clear();
            return Ok(());
        }
        let full = self
            .checked
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(300));
        let removals = {
            let mut connection = archive.database().connection().await.map_err(Error::from)?;
            entries::removals(&mut connection, now() - super::super::LONGEST_CHANGE).await?
        };
        let recent = removals
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>();
        if full || !recent.is_subset(&self.recent) {
            Self::clean(archive, settings).await?;
            if full {
                self.checked = Some(Instant::now());
            }
        }
        self.recent = recent;
        Ok(())
    }

    async fn clean(archive: &Archive, settings: &Settings) -> Result<(), AiError> {
        let path = settings.path.clone();
        let Some(view) = settings.snapshot().await? else {
            return Ok(());
        };
        let source = super::identity(archive).await?;
        let Some(state) = super::Manifest::read(&view)? else {
            return Ok(());
        };
        if state.archive != source {
            return Ok(());
        }
        let query = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(super::Kind::Document.place().table))
            .take();
        let ids: Vec<(i64,)> = archive
            .database()
            .connection()
            .await
            .map_err(Error::from)?
            .fetch_all(&query)
            .await
            .map_err(Error::from)?;
        let present: std::collections::BTreeSet<_> = ids.into_iter().map(|(id,)| id).collect();
        let gone: std::collections::BTreeMap<_, _> = view
            .states()
            .filter(|(id, _)| !present.contains(id))
            .collect();
        if gone.is_empty() {
            return Ok(());
        }
        let header = view
            .manifest()
            .map_err(Error::from)?
            .ok_or(AiError::Failed)?;
        drop(view);
        super::blocking(move || {
            let mut writer = super::Writer::open(&path)?;
            let view = writer.snapshot()?;
            // Another writer may have published a different archive or
            // replaced a record under the same ID while we read the database.
            if view.manifest()?.as_ref() != Some(&header) {
                return Err(depaper_search::Error::Busy);
            }
            for (id, stamp) in view.states() {
                if gone.get(&id) == Some(&stamp) {
                    writer.remove(id);
                }
            }
            drop(view);
            writer.commit(&header)?;
            writer.compact()
        })
        .await?;
        Ok(())
    }
}
