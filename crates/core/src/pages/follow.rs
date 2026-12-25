//! What happens after the imports of an operation: the documents whose pages are
//! in new documents now go to the trash.
//!
//! The record of the operation keeps a list of the imports that are not done.
//! Each import takes itself off this list in the transaction that stores its
//! document, and the last one moves the old documents in the same transaction.
//! So at every moment, either the old documents are in the archive, or all new
//! ones are. An import that fails for good removes the list, and the old
//! documents stay.

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_tasks::{Task, hold_private_input, private_input, write_private_input};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::source::{self, Chosen, Rights};
use crate::document::{move_into_trash, these, touch};
use crate::history::{self, Entry, UPDATE};
use crate::label::lock_these;
use crate::{Actor, Archive, Error, Kind};

/// The place of an import among the ones of its operation. The import has it in
/// the part of its record that no client sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Part {
    /// The record of the operation.
    task: i64,
    group: usize,
    part: usize,
}

/// Several new documents, and the old ones that go when all of them are there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Group {
    /// The imports that are not done.
    left: BTreeSet<usize>,
    /// The first one with an archive serial number gives it to the new document.
    /// The others lose theirs.
    old: Vec<Old>,
    /// With several new documents, nobody can say which one gets the number. So
    /// the old document keeps it in the trash.
    gives_number: bool,
}

/// A document that goes when its pages are in new documents.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Old {
    pub document: i64,
    /// Its newest file at the moment that counts for the operation. If it has
    /// another one now, the new documents do not have all of its pages.
    newest: i64,
}

impl Old {
    pub fn of(chosen: &Chosen) -> Self {
        Self {
            document: chosen.document,
            newest: chosen.newest,
        }
    }
}

/// The note in the record of the operation.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Settlement {
    user: i64,
    /// For the history.
    address: Option<IpAddr>,
    rights: Rights,
    groups: BTreeMap<usize, Group>,
}

/// An old document that stays, for the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Kept {
    document_id: i64,
    reason: Reason,
}

/// The names are in the record of the task, for the interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Reason {
    /// Somebody has stored or deleted a version since the operation has read
    /// the document.
    OtherVersion,
    /// The user may not delete it anymore.
    NoRight,
    /// Another document of the same operation has to stay, or it is gone.
    OtherDocument,
}

/// What a finished import has done with the old documents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Settled {
    /// Everything that it had to do.
    Done,
    /// One of them has to stay, so all of them do. The list has only the ones
    /// that the user can see.
    Kept(Vec<Kept>),
    /// Nothing. The new document has another archive serial number in the names
    /// of its files than it can get now.
    OtherNumber,
}

impl Group {
    pub fn new(imports: usize, old: Vec<Old>) -> Self {
        Self {
            left: (0..imports).collect(),
            old,
            gives_number: imports == 1,
        }
    }

    fn documents(&self) -> Vec<i64> {
        self.old.iter().map(|old| old.document).collect()
    }

    /// The place of each import.
    pub fn parts(&self, task: i64, group: usize) -> impl Iterator<Item = Part> {
        let parts = self.left.iter();
        parts.map(move |part| Part {
            task,
            group,
            part: *part,
        })
    }
}

impl Settlement {
    pub fn new(
        user: i64,
        address: Option<IpAddr>,
        rights: Rights,
        groups: BTreeMap<usize, Group>,
    ) -> Self {
        Self {
            user,
            address,
            rights,
            groups,
        }
    }

    /// Leaves the note in the record of an operation that has ended.
    pub async fn write(
        &self,
        connection: &mut Connection,
        task: i64,
    ) -> Result<(), depaper_database::Error> {
        let text = match self.groups.is_empty() {
            true => None,
            false => Some(serde_json::to_string(self).expect("it is JSON")),
        };
        write_private_input(connection, task, text.as_deref()).await
    }

    /// Nothing if an import has failed. A record that somebody has deleted, or
    /// that another version of Depaper has written, is the same.
    fn of(text: Option<String>) -> Option<Self> {
        serde_json::from_str(&text?).ok()
    }

    /// Two imports of one operation wait for each other here.
    async fn hold(
        connection: &mut Connection,
        task: i64,
    ) -> Result<Option<Self>, depaper_database::Error> {
        Ok(Self::of(hold_private_input(connection, task).await?))
    }

    /// The user who started the operation, if these documents may still go: the
    /// user may delete them, and they have no other version. Otherwise the list
    /// says why they stay.
    async fn actor(
        &self,
        connection: &mut Connection,
        group: &Group,
    ) -> Result<Result<Actor, Vec<Kept>>, Error> {
        let Some(actor) = Actor::of_user(connection, self.user).await? else {
            return Ok(Err(Vec::new()));
        };
        let documents = group.documents();
        let is_allowed = match source::require(connection, &actor, self.rights, &documents).await {
            Ok(()) => true,
            Err(Error::NotFound | Error::Forbidden(_)) => false,
            Err(error) => return Err(error),
        };
        let newest = newest_files(connection, &documents).await?;
        let has_other = |old: &Old| newest.get(&old.document) != Some(&old.newest);
        if is_allowed && !group.old.iter().any(has_other) {
            return Ok(Ok(actor.at(self.address)));
        }
        let all: BTreeSet<_> = documents.into_iter().collect();
        let refused = match self.rights.check(&actor) {
            Ok(()) => {
                let access = self.rights.access();
                let all = all.clone();
                actor
                    .without(connection, access, Kind::Document, all)
                    .await?
            }
            Err(_) => all.clone(),
        };
        let hidden = actor.unknown(connection, Kind::Document, all).await?;
        let seen = group.old.iter();
        let seen = seen.filter(|old| !hidden.contains(&old.document));
        let kept = seen.map(|old| Kept {
            document_id: old.document,
            reason: if has_other(old) {
                Reason::OtherVersion
            } else if refused.contains(&old.document) {
                Reason::NoRight
            } else {
                Reason::OtherDocument
            },
        });
        Ok(Err(kept.collect()))
    }
}

/// The archive serial number that the new document will get from an old one. The
/// names of the files can have it, so the import asks before it stores them.
pub(crate) async fn expected_number(
    connection: &mut Connection,
    part: Part,
) -> Result<Option<i64>, Error> {
    let Some(settlement) = Settlement::of(private_input(connection, part.task).await?) else {
        return Ok(None);
    };
    let Some(group) = settlement.groups.get(&part.group) else {
        return Ok(None);
    };
    if !group.gives_number {
        return Ok(None);
    }
    match settlement.actor(connection, group).await? {
        Ok(_) => Ok(number_of(&numbers(connection, &group.documents()).await?)),
        Err(_) => Ok(None),
    }
}

/// Notes that this import is done, in its last transaction and before it writes
/// the new document. If it was the last one, the old documents go now. `number`
/// is the archive serial number that the new document gets from them.
pub(crate) async fn settle(
    archive: &Archive,
    connection: &mut Connection,
    part: Part,
    number: Option<i64>,
) -> Result<Settled, Error> {
    let without_change = match number {
        Some(_) => Settled::OtherNumber,
        None => Settled::Done,
    };
    let Some(mut settlement) = Settlement::hold(connection, part.task).await? else {
        return Ok(without_change);
    };
    let Some(group) = settlement.groups.get_mut(&part.group) else {
        return Ok(without_change);
    };
    group.left.remove(&part.part);
    if !group.left.is_empty() {
        settlement.write(connection, part.task).await?;
        return Ok(without_change);
    }
    let Some(group) = settlement.groups.remove(&part.group) else {
        unreachable!("it was there a moment ago");
    };
    settlement.write(connection, part.task).await?;
    let documents = &group.documents()[..];
    lock_these(connection, documents).await?;
    let actor = match settlement.actor(connection, &group).await? {
        Ok(actor) => actor,
        Err(_) if number.is_some() => return Ok(Settled::OtherNumber),
        Err(kept) => {
            tracing::warn!(
                documents = documents.len(),
                "the original documents stay after a change of their pages: one has another \
                 version now, or it is gone, or the user may not delete all of them anymore"
            );
            return Ok(Settled::Kept(kept));
        }
    };
    if group.gives_number {
        let numbers = numbers(connection, documents).await?;
        if number_of(&numbers) != number {
            return Ok(Settled::OtherNumber);
        }
        take_numbers(archive, connection, &actor, &numbers).await?;
    }
    move_into_trash(connection, documents).await?;
    Ok(Settled::Done)
}

/// Removes the note about the documents that this import was a reason for,
/// because it has failed. They stay.
pub(crate) async fn forget(
    connection: &mut Connection,
    part: Part,
) -> Result<(), depaper_database::Error> {
    if let Some(mut settlement) = Settlement::hold(connection, part.task).await?
        && settlement.groups.remove(&part.group).is_some()
    {
        settlement.write(connection, part.task).await?;
    }
    Ok(())
}

/// The newest file of each of these documents.
async fn newest_files(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<BTreeMap<i64, i64>, Error> {
    let column = |name| Kind::Document.column(name);
    let of_these = connection.system().id_in_set(column("id"), documents);
    let rows = Query::select()
        .expr(column("id"))
        .expr(column("current_file_id"))
        .from(Alias::new(Kind::Document.place().table))
        .and_where(of_these)
        .take();
    let rows: Vec<(i64, i64)> = connection.fetch_all(&rows).await?;
    Ok(rows.into_iter().collect())
}

/// The documents with an archive serial number, in the order of the list.
pub(super) async fn numbers(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<Vec<(i64, i64)>, Error> {
    let number = || Expr::col(Alias::new("archive_serial_number"));
    let id = || Expr::col(Alias::new("id"));
    let of_these = connection.system().id_in_set(id(), documents);
    let rows = Query::select()
        .expr(id())
        .expr(number())
        .from(Alias::new(Kind::Document.place().table))
        .and_where(of_these)
        .and_where(number().is_not_null())
        .take();
    let rows: Vec<(i64, i64)> = connection.fetch_all(&rows).await?;
    let rows: BTreeMap<_, _> = rows.into_iter().collect();
    let numbers = documents.iter();
    let numbers = numbers.filter_map(|id| Some((*id, *rows.get(id)?)));
    Ok(numbers.collect())
}

fn number_of(numbers: &[(i64, i64)]) -> Option<i64> {
    numbers.first().map(|(_, number)| *number)
}

async fn take_numbers(
    archive: &Archive,
    connection: &mut Connection,
    actor: &Actor,
    numbers: &[(i64, i64)],
) -> Result<(), Error> {
    if numbers.is_empty() {
        return Ok(());
    }
    let documents: Vec<_> = numbers.iter().map(|(id, _)| *id).collect();
    let id = Expr::col(Alias::new("id"));
    let of_these = connection.system().id_in_set(id, &documents);
    let update = Query::update()
        .table(Alias::new(Kind::Document.place().table))
        .value(Alias::new("archive_serial_number"), None::<i64>)
        .and_where(of_these)
        .take();
    connection.execute(&update).await?;
    let mut entries = Vec::with_capacity(numbers.len());
    for (document, number) in numbers {
        entries.push(Entry {
            action: UPDATE,
            document: *document,
            changes: without_number(*number),
        });
    }
    let mut change = archive.change(connection, actor);
    history::record_all(&mut change, entries).await?;
    let these = these(connection.system(), &documents);
    touch(connection, these).await
}

/// The change for the history.
pub(crate) fn without_number(number: i64) -> Value {
    json!({ "archive_serial_number": [number.to_string(), history::NOTHING] })
}

/// The place of an import among others, if it has one.
pub(crate) fn part_of(task: &Task) -> Option<Part> {
    let input: Value = serde_json::from_str(task.private_input.as_deref()?).ok()?;
    serde_json::from_value(input.get(PART)?.clone()).ok()
}

/// The name in the private part of the record of an import.
pub(crate) const PART: &str = "part_of";
