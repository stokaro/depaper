//! One turn: the files of some documents get their names under one lock.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, OnConflict, Query};
use depaper_database::{Connection, PathColumn};
use depaper_storage::{Identity, MediaLock};

use super::clean::Clean;
use super::files::{self, Given, Way};
use super::notes::{self, Note, NotedMove, OldName, Part};
use super::plan::{self, Candidate, Decision, Which, path_of, versions};
use super::{Inner, Plan, Progress, Turn};
use crate::document::holders::old_data;
use crate::document::naming::{NewName, Taken};
use crate::document::parts::FILES;
use crate::document::stored::IDENTITIES;
use crate::document::these;
use crate::import::blocking;
use crate::live::Event;
use crate::object::{lock_rows, repeated};
use crate::{Error, Kind, now, reasons, search};

/// What happened to the files of one document.
#[derive(Default)]
pub(super) struct Outcome {
    pub mark: Option<i64>,
    /// The moved files, each with a new identity if it is another file now.
    pub moved: Vec<(NotedMove, Option<Identity>)>,
    /// These versions keep names that do not fit.
    pub failed: Vec<i64>,
    pub reasons: BTreeSet<String>,
    /// Whether some files have to wait until the old data is gone.
    pub waits: bool,
    /// Files that have their new names and cannot go back. Their note stays.
    pub stuck: Vec<NotedMove>,
}

impl Outcome {
    /// What happened to the files of one version.
    fn add(&mut self, ready: Ready, given: Given) {
        match given {
            Given::Names(ways) => {
                let moved = ready.files.into_iter().zip(ways).map(|(file, way)| {
                    let mut known = ready.identities.iter();
                    let known = known.find(|(part, _)| *part == file.part);
                    let new = match way {
                        Way::Copied(identity) => Some(identity),
                        Way::WasThere => known.map(|(_, identity)| identity.clone()),
                        Way::Linked | Way::Renamed => None,
                    };
                    (file, new)
                });
                self.moved.extend(moved);
            }
            Given::Waits => self.waits = true,
            Given::Failed(error) => {
                self.failed.push(ready.version);
                self.reasons.insert(reasons(&error));
            }
            Given::Stuck { reason, stays } => {
                self.failed.push(ready.version);
                self.reasons.insert(format!(
                    "{}; and a file has its new name and cannot go back, so the server tries that \
                     again: {}",
                    reasons(&reason),
                    reasons(&stays)
                ));
                self.stuck.extend(ready.files);
            }
        }
    }
}

/// The files of one version that can get their names now.
struct Ready {
    document: i64,
    version: i64,
    files: Vec<NotedMove>,
    /// For the files that Depaper has not seen at their new places.
    identities: Vec<(Part, Identity)>,
    needs_both: bool,
}

impl Inner {
    /// Moves the files of these documents under one lock.
    pub(super) async fn move_files(
        &self,
        lock: &Arc<MediaLock>,
        plans: Vec<Plan>,
        taken: &mut Taken,
        progress: &mut Progress,
    ) -> Result<Vec<(i64, Outcome)>, Error> {
        let (mut outcomes, candidates) = self.look(plans, progress).await?;
        let (documents, candidates): (Vec<_>, Vec<_>) = candidates.into_iter().unzip();
        let places = candidates.iter().flat_map(Candidate::places).collect();
        let files = candidates.iter().map(|file| file.named.clone()).collect();
        let question = self.question(lock);
        let database = self.imports.archive().database();
        let names = question.better_names(database, files, places, taken);
        let (names, holders) = names.await?;
        let of_old = plan::of_old(&holders);

        let mut of_versions: BTreeMap<(i64, i64), Vec<(Candidate, NewName)>> = BTreeMap::new();
        for ((document, candidate), name) in documents.into_iter().zip(candidates).zip(names) {
            let version = candidate.named.version;
            of_versions
                .entry((document, version))
                .or_default()
                .push((candidate, name));
        }
        let mut ready = Vec::new();
        for ((document, version), files) in of_versions {
            let outcome = outcomes.entry(document).or_default();
            let numbers = files
                .iter()
                .filter_map(|(file, new)| file.named.number_after(new));
            let number = numbers.max().filter(|number| *number > 0);
            progress
                .numbered
                .extend(number.map(|number| (number, document)));
            match plan::decide(files, &holders, &of_old) {
                Decision::Nothing => {}
                Decision::Keep(reason) => {
                    outcome.failed.push(version);
                    outcome.reasons.insert(reason);
                }
                Decision::Move {
                    files,
                    identities,
                    needs_both,
                } => ready.push(Ready {
                    document,
                    version,
                    files,
                    identities,
                    needs_both,
                }),
            }
        }
        let noted = self.note(&ready, &outcomes).await?;
        let (ready, changed): (Vec<_>, Vec<_>) = ready
            .into_iter()
            .partition(|ready| noted.contains(&ready.document));
        for Ready { document, .. } in changed {
            if outcomes.remove(&document).is_some() {
                progress.again.push(document);
            }
        }
        let media_lock = Arc::clone(lock);
        let given = blocking(move || {
            let given = ready.into_iter().map(|ready| {
                let given = files::give_names(&media_lock, &ready.files, ready.needs_both);
                (ready, given)
            });
            given.collect::<Vec<_>>()
        });
        for (ready, given) in given.await {
            let outcome = outcomes.entry(ready.document).or_default();
            outcome.add(ready, given);
        }

        let outcomes: Vec<_> = outcomes.into_iter().collect();
        let written = self.commit(&outcomes).await;
        // If the database has the new names, the old ones go now. Otherwise the
        // new ones do.
        let documents: Vec<_> = noted.into_iter().collect();
        let clean = Clean {
            known: Some(of_old),
            old_names: false,
        };
        if let Err(error) = self.clean(lock, &documents, clean).await {
            tracing::warn!(
                "some files have two names for now, and the server looks at them again: {}",
                reasons(&error)
            );
        }
        written.map(|()| outcomes)
    }

    /// Looks at the files whose names are not the best ones. Only the holder of
    /// the lock changes the paths in the database, but another server can have
    /// had it since the plan.
    async fn look(
        &self,
        plans: Vec<Plan>,
        progress: &mut Progress,
    ) -> Result<(BTreeMap<i64, Outcome>, Vec<(i64, Candidate)>), Error> {
        let documents: Vec<_> = plans.iter().map(|plan| plan.document).collect();
        let mut connection = self.connection().await?;
        let rows = notes::read(&mut connection, &documents).await?;
        let mut now = versions(&mut connection, &documents, Which::OutsideTheTrash).await?;
        let has_old_data = connection.fetch_optional::<(i32,)>(&old_data()).await?;
        drop(connection);
        let no_names = Vec::new();
        let (mut outcomes, mut candidates) = (BTreeMap::new(), Vec::new());
        for plan in plans {
            let row = rows.get(&plan.document);
            let has_changed = row.and_then(|row| row.mark) != plan.mark
                || row.is_some_and(|row| row.note.is_some())
                || now.remove(&plan.document).as_ref() != Some(&plan.versions);
            if has_changed {
                progress.again.push(plan.document);
                continue;
            }
            let old_names = row.map_or(&no_names, |row| &row.old_names);
            let names = plan.names.unwrap_or_default();
            for (version, name) in plan.versions.iter().zip(names) {
                let files = version.named(&name).into_iter();
                let files = files.filter(|(_, file)| !file.has_plain_name());
                candidates.extend(files.map(|(part, file)| {
                    let candidate = Candidate::new(version, part, file, old_names);
                    (plan.document, candidate)
                }));
            }
            let outcome = Outcome {
                mark: plan.mark,
                ..Default::default()
            };
            outcomes.insert(plan.document, outcome);
        }
        let media = self.imports.media().clone();
        let candidates = blocking(move || {
            for (_, candidate) in &mut candidates {
                candidate.look(&media, has_old_data.is_some());
            }
            candidates
        });
        Ok((outcomes, candidates.await))
    }

    /// Writes the notes before the first file changes. The result has the
    /// documents that got one: somebody can have changed or removed a document
    /// at this moment.
    async fn note(
        &self,
        ready: &[Ready],
        outcomes: &BTreeMap<i64, Outcome>,
    ) -> Result<BTreeSet<i64>, Error> {
        let mut of_documents: BTreeMap<i64, Vec<NotedMove>> = BTreeMap::new();
        for ready in ready {
            let files = of_documents.entry(ready.document).or_default();
            files.extend(ready.files.iter().cloned());
        }
        if of_documents.is_empty() {
            return Ok(BTreeSet::new());
        }
        let documents: Vec<_> = of_documents.keys().copied().collect();
        repeated(|| async {
            let mut transaction = self.imports.archive().database().begin().await?;
            let there = lock_documents(&mut transaction, &documents).await?;
            let mut rows = notes::read(&mut transaction, &documents).await?;
            // A version can be gone for good, and the note about it does not
            // have the new names.
            let versions = versions(&mut transaction, &documents, Which::All).await?;
            let is_there = |document: i64, file: &NotedMove| {
                path_of(&versions, document, file.version, file.part).as_ref() == Some(&file.from)
            };
            let mut noted = BTreeSet::new();
            for (document, files) in &of_documents {
                let mut row = rows.remove(document).unwrap_or_default();
                let mark = outcomes.get(document).and_then(|outcome| outcome.mark);
                if there.contains_key(document)
                    && row.mark == mark
                    && files.iter().all(|file| is_there(*document, file))
                {
                    row.note = Some(Note {
                        files: files.clone(),
                    });
                    notes::write(&mut transaction, *document, &row).await?;
                    noted.insert(*document);
                }
            }
            transaction.commit().await?;
            Ok(noted)
        })
        .await
    }

    /// Makes the result final: the paths, the time of the change, and the marks.
    pub(super) async fn commit(&self, outcomes: &[(i64, Outcome)]) -> Result<(), Error> {
        let archive = self.imports.archive();
        repeated(|| async {
            let mut transaction = archive.database().begin().await?;
            commit(&mut transaction, outcomes).await?;
            Ok::<_, Error>(transaction.commit().await?)
        })
        .await?;
        if outcomes
            .iter()
            .any(|(_, outcome)| !outcome.moved.is_empty())
        {
            archive.ring();
        }
        Ok(())
    }

    /// Counts the results, and tells the administrator what did not work.
    pub(super) fn report(
        &self,
        turn: &mut Turn,
        outcomes: &[(i64, Outcome)],
        progress: &mut Progress,
    ) {
        for (document, outcome) in outcomes {
            for reason in &outcome.reasons {
                tracing::warn!("the files of the document {document} keep their names: {reason}");
            }
            if !outcome.failed.is_empty() {
                progress.failed.push(*document);
            }
            if !outcome.moved.is_empty() {
                progress.moved.push(*document);
            }
            if outcome.waits {
                progress.waiting.push(*document);
                if !std::mem::replace(&mut turn.has_told, true) {
                    tracing::warn!(
                        "files that the old database names cannot have a second name on this disk, \
                         so they keep their names until the old data is gone; `document_renamer` \
                         says how many documents wait"
                    );
                }
            }
        }
    }
}

/// Locks these documents for the transaction. The result has the time of the
/// last change, and of the last move with the time before it.
pub(super) async fn lock_documents(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<BTreeMap<i64, (i64, Option<i64>, Option<i64>)>, Error> {
    let columns = ["id", "modified_at", "moved_at", "modified_before_move"];
    let rows = Query::select()
        .columns(columns.map(Alias::new))
        .from(Alias::new(Kind::Document.place().table))
        .take();
    let rows: Vec<(i64, i64, Option<i64>, Option<i64>)> =
        lock_rows(connection, &rows, documents).await?;
    let rows = rows.into_iter();
    Ok(rows
        .map(|(id, modified, moved, before)| (id, (modified, moved, before)))
        .collect())
}

/// Writes the results of a turn. A document that somebody has removed in the
/// meantime has no row, and its files are in the note about the removal.
async fn commit(connection: &mut Connection, outcomes: &[(i64, Outcome)]) -> Result<(), Error> {
    let documents: Vec<_> = outcomes.iter().map(|(document, _)| *document).collect();
    let there = lock_documents(connection, &documents).await?;
    let mut rows = notes::read(connection, &documents).await?;
    let versions = versions(connection, &documents, Which::All).await?;
    let mut changed = Vec::new();
    for (document, outcome) in outcomes {
        let Some(&(modified, moved, before)) = there.get(document) else {
            continue;
        };
        let mut is_moved = false;
        for version in versions.get(document).into_iter().flatten() {
            let files = outcome.moved.iter();
            let files = files.filter(|(file, _)| {
                file.version == version.id && version.path(file.part).as_ref() == Some(&file.from)
            });
            let files: Vec<_> = files.collect();
            is_moved |= !files.is_empty();
            let has_old_name = match outcome.failed.contains(&version.id) {
                true => true,
                // The names that wait are not looked at.
                false if outcome.waits => version.has_followed_path,
                false => false,
            };
            if !files.is_empty() || has_old_name != version.has_followed_path {
                write_paths(connection, version.id, &files, has_old_name).await?;
            }
        }
        if is_moved {
            // Another move just before this one is not a change either.
            let before = before
                .filter(|_| moved == Some(modified))
                .unwrap_or(modified);
            let time = Ord::max(now(), modified + 1);
            let update = Query::update()
                .table(Alias::new(Kind::Document.place().table))
                .value(Alias::new("modified_at"), time)
                .value(Alias::new("moved_at"), time)
                .value(Alias::new("modified_before_move"), before)
                .and_where(Expr::col(Alias::new("id")).eq(*document))
                .take();
            connection.execute(&update).await?;
            changed.push(*document);
        }
        let mut row = rows.remove(document).unwrap_or_default();
        let old = row.clone();
        if row.mark == outcome.mark {
            row.waits = outcome.waits;
            row.mark = match outcome.waits {
                true => Some(row.mark.map_or_else(notes::new_mark, Ok)?),
                false => None,
            };
        }
        let is_current = |old: &OldName| {
            outcome.moved.iter().any(|(file, _)| {
                (file.version, file.part, &file.to) == (old.version, old.part, &old.path)
            })
        };
        row.old_names.retain(|old| !is_current(old));
        if let Some(note) = &mut row.note {
            let moved = outcome.moved.iter().map(|(file, _)| file);
            note.files = moved.chain(&outcome.stuck).cloned().collect();
        }
        row.note.take_if(|note| note.files.is_empty());
        if row != old {
            notes::write(connection, *document, &row).await?;
        }
    }
    if changed.is_empty() {
        return Ok(());
    }
    search::update_later(connection, these(connection.system(), &changed)).await?;
    Ok(Event::documents_changed(connection, &changed).await?)
}

pub(super) async fn write_paths(
    connection: &mut Connection,
    version: i64,
    files: &[&(NotedMove, Option<Identity>)],
    has_followed_path: bool,
) -> Result<(), Error> {
    let paths = files.iter().flat_map(|(file, _)| {
        let column = match file.part {
            Part::Original => PathColumn::Original,
            Part::Archive => PathColumn::Archive,
        };
        column.values(Some(&file.to))
    });
    let update = Query::update()
        .table(Alias::new(FILES))
        .values(paths.map(|(name, value)| (Alias::new(name), value.into())))
        .value(Alias::new("has_followed_path"), has_followed_path)
        .and_where(Expr::col(Alias::new("id")).eq(version))
        .take();
    connection.execute(&update).await?;
    for (file, identity) in files {
        let Some(identity) = identity else {
            continue;
        };
        let part = match file.part {
            Part::Original => "original",
            Part::Archive => "archive",
        };
        let again = OnConflict::column(Alias::new("file_id"))
            .update_column(Alias::new(part))
            .to_owned();
        let write = Query::insert()
            .into_table(Alias::new(IDENTITIES))
            .columns(["file_id", part].map(Alias::new))
            .values_panic([version.into(), identity.as_str().into()])
            .on_conflict(again)
            .take();
        connection.execute(&write).await?;
    }
    Ok(())
}
