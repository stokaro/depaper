//! Assemble the sample after the ordinary version and visibility checks.
//! The existing search engine ranks the matches, including label visibility.

use std::collections::HashSet;
use std::time::Instant;

use depaper_database::Connection;
use depaper_database::sea_query::ExprTrait;
use depaper_search::{Entry, Named, Search};

use super::{LONGEST_TEXT, LONGEST_WORK, SearchResult, entries, names};
use crate::document::{Document, Text, parts, version};
use crate::object::visible;
use crate::{Action, Actor, Archive, Error, Kind, Right};

impl Archive {
    /// Find documents like a visible document or one of its versions.
    /// No match can affect the ranking unless the actor has read access.
    pub async fn similar_documents(&self, actor: &Actor, file: i64) -> Result<SearchResult, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        let search = self.search_index().ok_or(Error::NoSearch)?;
        let (index, warning) = search.settle(self).await?;
        let turn = search.0.turns.take(actor.user_id()).await?;
        let reader = actor.clone();
        let (source, mut states, labels) = self
            .read(false, move |mut connection| async move {
                let id = version::main_document(&mut connection, file).await?;
                let source = sample(&mut connection, &reader, id).await?;
                let states = entries::visible_states(&mut connection, &reader).await?;
                let kinds = [Named::Correspondent, Named::DocumentType, Named::Tag];
                let labels = names(&mut connection, &reader, kinds).await?;
                Ok((source, states, labels))
            })
            .await?;
        let until = Instant::now() + LONGEST_WORK;
        let mut result = SearchResult {
            search: None,
            hits: Vec::new(),
            least_relation: None,
            has_note_passages: false,
            until,
            warning,
        };
        let Some(index) = index else {
            return Ok(result);
        };

        // No stale terms when the index is catching up. Keep only the IDs
        // returned by the permission check, excluding the source itself.
        states.sort_unstable();
        let changed = entries::differences(index.clone(), states.clone(), false).await?;
        let stale: HashSet<_> = changed.into_iter().map(|(id, _)| id).collect();
        let mut among: Vec<_> = states
            .into_iter()
            .filter(|(id, stamp)| stamp.is_some() && !stale.contains(id))
            .map(|(id, _)| id)
            .collect();
        let Ok(at) = among.binary_search(&source.id) else {
            return Ok(result);
        };
        among.remove(at);

        let language = search.0.language;
        let find = move || {
            let _turn = turn;
            let words = Search::from_sample(&source, &labels, language);
            index.find(&words, &among, &labels, until)
        };
        match search.result_of(find).await? {
            Ok(found) => result.hits = found,
            Err(warning) => result.warning = Some(warning),
        }
        Ok(result)
    }
}

/// Only fields used for similarity. A long source has the same text limit as
/// passages. Notes, file names and custom fields never supply search terms.
async fn sample(connection: &mut Connection, actor: &Actor, id: i64) -> Result<Entry, Error> {
    let source = visible::<Document>(actor)
        .exprs(
            [
                "title",
                "current_file_id",
                "correspondent_id",
                "document_type_id",
            ]
            .map(|field| Kind::Document.column(field)),
        )
        .and_where(Kind::Document.column("id").eq(id))
        .take();
    let row: Option<(String, i64, Option<i64>, Option<i64>)> =
        connection.fetch_optional(&source).await?;
    let (title, file, correspondent, document_type) = row.ok_or(Error::NotFound)?;
    let tags = parts::tags(connection, &[id])
        .await?
        .remove(&id)
        .unwrap_or_default();
    let content = parts::texts(connection, Text::Beginning(LONGEST_TEXT), &[file])
        .await?
        .remove(&file)
        .unwrap_or_default();
    Ok(Entry {
        id,
        title,
        content,
        correspondent,
        document_type,
        tags,
        ..Entry::default()
    })
}
