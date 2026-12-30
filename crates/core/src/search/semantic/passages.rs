//! Rank one block at a time and retain only the best five. An index hit
//! is never proof of either the current text or a user's access to it.

use super::record::{self, Source};
use super::{
    Actor, AiError, Archive, BTreeMap, BTreeSet, Embeddings, Error, Kind, Manifest, Stamp, entries,
    identity, related,
};
use crate::{Action, Right};
use depaper_database::sea_query::ExprTrait;
use depaper_search::vectors::Snapshot;

pub(crate) struct Passage {
    pub id: i64,
    pub text: String,
    stamp: Stamp,
    source: Source,
}

struct Allowed {
    documents: BTreeMap<i64, Stamp>,
    notes: bool,
    fields: BTreeSet<i64>,
}

async fn fields(archive: &Archive, actor: &Actor) -> Result<BTreeSet<i64>, Error> {
    // Links in the text index are a space-separated list of target IDs.
    // They are not prose and can point outside the reader's scope.
    let kind = Kind::CustomField;
    let mut query = actor.visible(kind);
    query
        .expr(kind.column("id"))
        .and_where(kind.column("data_type").ne("documentlink"));
    let mut conn = archive.database().connection().await?;
    let rows: Vec<(i64,)> = conn.fetch_all(&query).await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

fn notes(actor: &Actor) -> bool {
    actor.may(Right::To(Action::View, Kind::Note))
}

impl Archive {
    pub(crate) async fn chat_passages(
        &self,
        actor: &Actor,
        scope: Option<i64>,
        provider: &Embeddings,
        encode: impl Future<Output = Result<Vec<f32>, AiError>> + Send,
    ) -> Result<Vec<Passage>, AiError> {
        let Some(settings) = self.semantic() else {
            return Ok(Vec::new());
        };
        let Some(view) = settings.snapshot().await? else {
            settings.missing(self).await;
            return Ok(Vec::new());
        };
        let Some(state) = Manifest::read(&view)? else {
            settings.missing(self).await;
            return Ok(Vec::new());
        };
        let archive = identity(self).await?;
        if !state.accepts(&archive, provider) || !state.confirmed(&archive, provider) {
            settings.missing(self).await;
            return Ok(Vec::new());
        }
        if state.dimensions.is_none() {
            return Ok(Vec::new());
        }
        let visible = {
            let mut conn = self.database().connection().await.map_err(Error::from)?;
            entries::visible_states(&mut conn, actor).await?
        };
        let documents: BTreeMap<_, _> = visible
            .into_iter()
            .filter(|(id, _)| scope.is_none_or(|s| s == *id))
            .filter_map(|(id, v)| v.map(|s| (id, s)))
            .collect();
        if !view
            .states()
            .any(|(id, stamp)| documents.get(&id) == Some(&stamp))
        {
            return Ok(Vec::new());
        }
        let allowed = Allowed {
            documents,
            notes: notes(actor),
            fields: fields(self, actor).await?,
        };
        let query = encode.await?;
        if state.dimensions != Some(query.len()) {
            return Err(AiError::Failed);
        }
        tokio::task::spawn_blocking(move || rank(view, &allowed, &query))
            .await
            .map_err(|_| AiError::Failed)?
    }

    pub(crate) async fn check_passages(
        &self,
        actor: &Actor,
        chosen: &[Passage],
        chunk: usize,
    ) -> Result<(), Error> {
        let visible = fields(self, actor).await?;
        for p in chosen {
            match p.source {
                Source::Note if !notes(actor) => return Err(Error::ChangedMeanwhile),
                Source::Field(id) if !visible.contains(&id) => return Err(Error::ChangedMeanwhile),
                _ => {}
            }
            {
                let mut conn = self.database().connection().await?;
                if !entries::current(&mut conn, actor, p.id, p.stamp).await? {
                    return Err(Error::ChangedMeanwhile);
                }
            }
            let entry = self.embedding_entry(p.id, p.stamp).await?;
            if !record::chunks(&entry, chunk)
                .any(|(source, text)| source == p.source && text == p.text)
            {
                return Err(Error::ChangedMeanwhile);
            }
        }
        Ok(())
    }
}

fn rank(view: Snapshot, allowed: &Allowed, query: &[f32]) -> Result<Vec<Passage>, AiError> {
    let mut best: Vec<(f64, Passage)> = Vec::new();
    for (id, stamp) in view.states() {
        if allowed.documents.get(&id) != Some(&stamp) {
            continue;
        }
        let mut part = 0;
        while let Some(row) = related::read(&view, id, stamp, part)? {
            for piece in row.pieces {
                match piece.source {
                    Source::Note if !allowed.notes => continue,
                    Source::Field(id) if !allowed.fields.contains(&id) => continue,
                    _ => {}
                }
                let score = record::similarity(query, &piece.vector).ok_or(AiError::Failed)?;
                if score <= 0.0 {
                    continue;
                }
                let at = best.partition_point(|(s, _)| *s >= score);
                if at < 5 {
                    best.insert(
                        at,
                        (
                            score,
                            Passage {
                                id,
                                text: piece.text,
                                stamp,
                                source: piece.source,
                            },
                        ),
                    );
                    best.truncate(5);
                }
            }
            part += 1;
        }
    }
    Ok(best.into_iter().map(|(_, p)| p).collect())
}
