//! The score only selects IDs. The editor reads the examples again,
//! through the document and label permission checks.

use super::record::{Record, Source, similarity};
use super::{Actor, AiError, Archive, Error, Manifest, entries, identity};
use depaper_search::Stamp;
use depaper_search::vectors::Snapshot;
use std::collections::BTreeMap;

pub(super) fn read(
    view: &Snapshot,
    id: i64,
    stamp: Stamp,
    part: u64,
) -> Result<Option<Record>, AiError> {
    let Some(bytes) = view.get(id, stamp, part).map_err(Error::from)? else {
        return Ok(None);
    };
    let row: Record = serde_json::from_slice(&bytes).map_err(|_| AiError::Failed)?;
    if row.id != id || row.modified != stamp.modified {
        return Err(AiError::Failed);
    }
    Ok(Some(row))
}

impl Archive {
    pub(crate) async fn indexed_examples(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<Option<Vec<i64>>, AiError> {
        let Some(settings) = self.semantic() else {
            return Ok(None);
        };
        let Some(provider) = settings.models.embeddings(self).await? else {
            return Ok(None);
        };
        let Some(view) = settings.snapshot().await? else {
            settings.missing(self).await;
            return Ok(None);
        };
        let Some(state) = Manifest::read(&view)? else {
            settings.missing(self).await;
            return Ok(None);
        };
        if !state.accepts(&identity(self).await?, &provider) {
            settings.missing(self).await;
            return Ok(None);
        }
        let visible = {
            let mut connection = self.database().connection().await.map_err(Error::from)?;
            entries::visible_states(&mut connection, actor).await?
        };
        let allowed: BTreeMap<_, _> = visible
            .into_iter()
            .filter_map(|(id, v)| v.map(|s| (id, s)))
            .collect();
        let picked = tokio::task::spawn_blocking(move || nearest(view, &allowed, id))
            .await
            .map_err(|_| AiError::Failed)??;
        provider.check(self).await?;
        Ok(picked)
    }
}

fn nearest(
    view: Snapshot,
    allowed: &BTreeMap<i64, Stamp>,
    id: i64,
) -> Result<Option<Vec<i64>>, AiError> {
    let Some(stamp) = allowed.get(&id) else {
        return Ok(None);
    };
    let Some(query) = read(&view, id, *stamp, 0)? else {
        return Ok(None);
    };
    let Some(first) = query.pieces.iter().find(|p| p.source == Source::Body) else {
        return Ok(None);
    };
    let mut scores = Vec::new();
    for (other, stamp) in view.states() {
        if other == id || allowed.get(&other) != Some(&stamp) {
            continue;
        }
        let mut best = 0.0_f64;
        let mut part = 0;
        while let Some(row) = read(&view, other, stamp, part)? {
            for score in row
                .pieces
                .iter()
                .filter(|p| p.source == Source::Body)
                .filter_map(|p| similarity(&first.vector, &p.vector))
            {
                best = best.max(score);
            }
            part += 1;
        }
        if best > 0.0 {
            scores.push((other, best));
        }
    }
    scores.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    Ok(Some(scores.into_iter().take(5).map(|p| p.0).collect()))
}
