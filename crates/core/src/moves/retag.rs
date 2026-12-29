//! Reapply matching rules to existing documents. An administrator runs
//! the command, but only the owner's choices take part in each match.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, ExprTrait, Order, Query};
use depaper_matching::{Answer, Limit, Stop};

use super::{Moves, Wish};
use crate::automatic::{AutomaticLabels, Reader};
use crate::document::creation::viewer_of_new;
use crate::document::naming::Taken;
use crate::document::{EndOfRequest, change_whole};
use crate::import::blocking;
use crate::live::Event;
use crate::matching::{Fitting, LabelRules};
use crate::object::{filtered, visible};
use crate::tree::Tree;
use crate::{
    Access, Actor, Archive, Document, DocumentDetails, DocumentInput, Error, Kind, Label,
    MatchAlgorithm, SharingDetails, SharingInput, Tag, Text, escaped,
};

/// Which documents and labels the administrator wants to reconsider.
#[derive(Default)]
pub struct Retag {
    pub kinds: Vec<Kind>,
    pub id_range: Option<(i64, i64)>,
    pub inbox_only: bool,
    pub suggest: bool,
    pub overwrite: bool,
    pub use_first: bool,
}

/// The difference for one document. Reapplying a label is no change.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Retagged {
    pub id: i64,
    pub added: Vec<(Kind, String)>,
    pub removed: Vec<(Kind, String)>,
}

/// Keep the report bounded even when the archive has many matches.
#[derive(Default)]
pub struct RetagReport {
    pub checked: usize,
    pub messages: Vec<String>,
    pub omitted: usize,
}

impl RetagReport {
    fn note(&mut self, message: impl FnOnce() -> String) {
        if self.messages.len() < 100 {
            self.messages.push(message());
        } else {
            self.omitted += 1;
        }
    }
}

struct Run<'a> {
    archive: &'a Archive,
    program: &'a Path,
    time: Duration,
    moves: Option<&'a Moves>,
}

struct Matches {
    fitting: Fitting,
    unanswered: Vec<(Kind, i64)>,
    has_model: bool,
}

impl Matches {
    fn keep(&self, label: &Label) -> bool {
        !self.has_model && label.match_algorithm() == MatchAlgorithm::Automatic as i32
    }
}

impl Moves {
    /// Each document has its own transaction. A preview uses the same plan.
    pub async fn retag(
        &self,
        choice: &Retag,
        show: impl FnMut(Retagged),
    ) -> Result<RetagReport, Error> {
        let imports = &self.0.imports;
        if !choice.suggest {
            imports.archive().check_media(imports.media()).await?;
        }
        Run {
            archive: imports.archive(),
            program: imports.own_program(),
            time: imports.settings().expression_time,
            moves: (!choice.suggest).then_some(self),
        }
        .execute(choice, show)
        .await
    }
}

impl Retag {
    /// A preview has no access to the file store.
    pub async fn preview(
        &self,
        archive: &Archive,
        program: &Path,
        time: Duration,
        show: impl FnMut(Retagged),
    ) -> Result<RetagReport, Error> {
        Run {
            archive,
            program,
            time,
            moves: None,
        }
        .execute(self, show)
        .await
    }
}

impl Run<'_> {
    async fn execute(
        &self,
        choice: &Retag,
        mut show: impl FnMut(Retagged),
    ) -> Result<RetagReport, Error> {
        let mut result = RetagReport::default();
        if choice.kinds.is_empty() {
            return Ok(result);
        }
        let mut last = 0;
        loop {
            let ids = choice
                .next(&mut self.archive.database().connection().await?, last)
                .await?;
            if ids.is_empty() {
                return Ok(result);
            }
            for (id,) in ids {
                last = id;
                match self.reconsider(id, choice, &mut result).await {
                    Ok(Some(row)) => show(row),
                    Ok(None) => {}
                    Err(Error::ChangedMeanwhile | Error::NotFound) => {
                        tracing::warn!(
                            document = id,
                            "the document changed or disappeared during matching"
                        );
                        continue;
                    }
                    Err(error) => return Err(error),
                }
                result.checked += 1;
            }
        }
    }

    async fn reconsider(
        &self,
        id: i64,
        choice: &Retag,
        result: &mut RetagReport,
    ) -> Result<Option<Retagged>, Error> {
        let archive = self.archive;
        let system = Actor::system();
        let details = DocumentDetails {
            text: Text::All,
            ..Default::default()
        };
        let found = archive
            .get_details::<Document>(&system, id, SharingDetails::default(), details)
            .await?;
        let mut doc = found.object;
        let owner = found.sharing.and_then(|sharing| sharing.owner);
        let mut connection = self.archive.database().connection().await?;
        let Some(viewer) = viewer_of_new(&mut connection, owner).await? else {
            tracing::warn!(document = id, "the owner is inactive, so the labels stay");
            return Ok(None);
        };
        let rules = LabelRules::selected(&mut connection, &viewer, &choice.kinds).await?;
        let reader = owner.map_or(Reader::Everybody, |_| Reader::User(&viewer));
        let automatic = AutomaticLabels::selected(
            archive,
            &mut connection,
            reader,
            &choice.kinds,
            self.moves.is_some(),
        )
        .await?;
        drop(connection);

        let text = std::mem::take(&mut doc.content);
        let end = EndOfRequest(Stop::new());
        let stop = end.0.clone();
        let program = self.program.to_owned();
        let limit = Limit::new(self.time);
        let (rules, answers, predicted) = blocking(move || {
            let answers = rules.search(&text, &program, limit, &stop);
            let predicted = automatic.map(|labels| (labels.search(&text), labels));
            (rules, answers, predicted)
        })
        .await;
        let mut unanswered = Vec::new();
        for (kind, label, answer) in rules.results(&answers) {
            match answer {
                Answer::No => {}
                Answer::Yes(reason) => result.note(|| {
                    format!(
                        "Document {id} matched {} {} by {}",
                        kind.in_words(),
                        escaped(&label.name),
                        escaped(reason)
                    )
                }),
                _ => {
                    unanswered.push((kind, label.id));
                    result.note(|| {
                        format!(
                            "Document {id} could not check {} {}",
                            kind.in_words(),
                            escaped(&label.name)
                        )
                    });
                }
            }
        }
        let has_model = predicted.is_some();
        let mut fitting = rules.fitting(answers);
        if let Some((findings, labels)) = predicted {
            labels.add_to(&mut fitting, findings);
        }

        let mut transaction = archive.database().begin().await?;
        let (input, report) = choice
            .plan(
                &mut transaction,
                &viewer,
                &doc,
                Matches {
                    fitting,
                    unanswered,
                    has_model,
                },
            )
            .await?;
        if report.added.is_empty() && report.removed.is_empty() {
            return Ok(None);
        }
        if let Some(moves) = self.moves {
            let mut change = archive.change(&mut transaction, &system);
            change_whole(&mut change, id, &input, &SharingInput::default()).await?;
            Event::documents_changed(&mut transaction, &[id]).await?;
            transaction.commit().await?;
            archive.ring();
            // The command can run without a server to pick up the mark.
            let mut turn = moves.0.turn.lock().await;
            let mut taken = Taken::new();
            let progress = moves
                .0
                .work_on(&mut turn, &[id], Wish::Marked, &mut taken)
                .await?;
            if !progress.failed.is_empty()
                || !progress.waiting.is_empty()
                || !progress.again.is_empty()
                || !progress.left.is_empty()
            {
                tracing::warn!(
                    document = id,
                    "the labels changed, but some files kept their old names"
                );
            }
        }
        Ok(Some(report))
    }
}

impl Retag {
    async fn next(&self, connection: &mut Connection, last: i64) -> Result<Vec<(i64,)>, Error> {
        let inbox = self.inbox_only.then(|| Document::is_in_inbox(true));
        let mut rows = filtered::<Document>(connection, &Actor::system(), inbox.as_slice()).await?;
        let id = || Kind::Document.column("id");
        if let Some((first, last)) = self.id_range {
            rows.and_where(id().between(first, last));
        }
        rows.expr(id())
            .and_where(id().gt(last))
            .order_by_expr(id(), Order::Asc)
            .limit(100);
        Ok(connection.fetch_all(&rows).await?)
    }

    async fn plan(
        &self,
        connection: &mut Connection,
        viewer: &Actor,
        doc: &Document,
        mut found: Matches,
    ) -> Result<(DocumentInput, Retagged), Error> {
        if self.inbox_only {
            // The batch was read before matching and other documents may
            // have left the inbox while the command worked through it.
            let mut inbox =
                filtered::<Document>(connection, &Actor::system(), &[Document::is_in_inbox(true)])
                    .await?;
            inbox
                .expr(Kind::Document.column("id"))
                .and_where(Kind::Document.column("id").eq(doc.id));
            if connection.fetch_all::<(i64,)>(&inbox).await?.is_empty() {
                return Err(Error::ChangedMeanwhile);
            }
        }
        let mut input = DocumentInput {
            unchanged_since: Some(doc.modified_at),
            ..Default::default()
        };
        let mut report = Retagged {
            id: doc.id,
            ..Default::default()
        };
        for &kind in &self.kinds {
            let (current, value) = match kind {
                Kind::Correspondent => (doc.correspondent_id, &mut input.correspondent_id),
                Kind::DocumentType => (doc.document_type_id, &mut input.document_type_id),
                Kind::StoragePath => (doc.storage_path_id, &mut input.storage_path_id),
                Kind::Tag => {
                    input.tags = self
                        .tags(connection, viewer, doc, &found, &mut report)
                        .await?;
                    continue;
                }
                _ => continue,
            };
            if current.is_some() && !self.overwrite {
                continue;
            }
            if found.unanswered.iter().any(|&(field, _)| field == kind) {
                continue;
            }
            let matches = found.fitting.of(kind);
            let ids: Vec<_> = matches.iter().copied().chain(current).collect();
            let labels = available(connection, viewer, kind, &ids).await?;
            let old = labels.iter().find(|label| Some(label.id) == current);
            if current.is_some()
                && old.is_none_or(|label| {
                    !found.has_model && label.match_algorithm() == MatchAlgorithm::Automatic as i32
                })
            {
                continue;
            }
            let mut candidates = labels.iter().filter(|label| matches.contains(&label.id));
            let first = candidates.next();
            if first.map(|label| label.id) == current
                || (!self.use_first && candidates.next().is_some())
            {
                continue;
            }
            *value = Some(first.map(|label| label.id));
            if let Some(label) = first {
                report.added.push((kind, label.name.clone()));
            }
            if let Some(label) = old {
                report.removed.push((kind, label.name.clone()));
            }
        }
        Ok((input, report))
    }

    async fn tags(
        &self,
        connection: &mut Connection,
        viewer: &Actor,
        doc: &Document,
        found: &Matches,
        report: &mut Retagged,
    ) -> Result<Option<Vec<i64>>, Error> {
        let kind = Kind::Tag;
        let matched = &found.fitting.tags;
        let before: BTreeSet<_> = doc.tags.iter().copied().collect();
        let mut after = before.clone();
        let ids: Vec<_> = doc.tags.iter().chain(matched).copied().collect();
        let labels = available(connection, viewer, kind, &ids).await?;
        let inbox = if self.overwrite {
            let read = Query::select()
                .expr(kind.column("id"))
                .from(Alias::new(kind.place().table))
                .and_where(kind.column("is_inbox_tag").eq(true))
                .take();
            connection.fetch_all::<(i64,)>(&read).await?
        } else {
            Vec::new()
        };
        for label in &labels {
            if matched.contains(&label.id) {
                after.insert(label.id);
            } else if self.overwrite
                && !inbox.contains(&(label.id,))
                && has_rule(label)
                && !found.keep(label)
                && !found.unanswered.contains(&(kind, label.id))
            {
                after.remove(&label.id);
            }
        }
        let tree = Tree::read(connection, visible::<Tag>(&Actor::system()), kind).await?;
        let parents: Vec<_> = after.iter().flat_map(|id| tree.ancestors(*id)).collect();
        after.extend(parents);
        if before == after {
            return Ok(None);
        }
        for (changes, target) in [
            (after.difference(&before), &mut report.added),
            (before.difference(&after), &mut report.removed),
        ] {
            let ids: Vec<_> = changes.copied().collect();
            if ids.is_empty() {
                continue;
            }
            for label in crate::label::read(connection, kind, &ids).await? {
                target.push((kind, label.name));
            }
        }
        Ok(Some(after.into_iter().collect()))
    }
}

fn has_rule(label: &Label) -> bool {
    label.match_algorithm() == MatchAlgorithm::Automatic as i32
        || (label.match_algorithm() != MatchAlgorithm::None as i32 && !label.match_text.is_empty())
}

/// Recheck visibility after the matching worker returns. A label that
/// the owner cannot see must neither be added nor removed.
async fn available(
    connection: &mut Connection,
    viewer: &Actor,
    kind: Kind,
    ids: &[i64],
) -> Result<Vec<Label>, Error> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let read = Query::select()
        .exprs(Label::COLUMNS.map(|name| kind.column(name)))
        .from(Alias::new(kind.place().table))
        .cond_where(kind.exists())
        .cond_where(viewer.condition(Access::See, kind))
        .and_where(connection.system().id_in_set(kind.column("id"), ids))
        .order_by_expr(kind.column("name_sort"), Order::Asc)
        .order_by_expr(kind.column("id"), Order::Asc)
        .take();
    Ok(connection.fetch_all(&read).await?)
}
