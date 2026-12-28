//! Decides which user gets which message. All rights are the ones of this
//! moment.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query, SelectStatement};

use super::{Audience, Event, ImportProgress, LiveMessage};
use crate::document::parts::FILES;
use crate::{Access, Action, Actor, Error, ImportStep, Kind, Right, sharing};

/// The documents that some events are about.
pub(super) struct Documents {
    /// The ones that are there.
    found: BTreeMap<i64, Shown>,
    /// An import can end with the number of a later version. This is its
    /// document.
    versions: BTreeMap<i64, i64>,
    deleted: Vec<i64>,
}

#[derive(Clone)]
struct Shown {
    modified_at: i64,
    audience: Audience,
}

/// A user, and what the user can see of these documents.
struct Reader {
    actor: Actor,
    user: i64,
    groups: BTreeSet<i64>,
    visible: BTreeSet<i64>,
    /// The documents in the trash that the user could see before.
    deleted: BTreeSet<i64>,
}

impl Documents {
    pub async fn of(connection: &mut Connection, events: &[Event]) -> Result<Self, Error> {
        let mut ids = BTreeSet::new();
        let mut deleted = BTreeSet::new();
        for event in events {
            match event {
                Event::Import(import) => ids.extend(import.document_id),
                Event::DocumentsChanged { ids: changed } => ids.extend(changed),
                Event::DocumentsDeleted { ids } => deleted.extend(ids),
                Event::DocumentsGone { .. } | Event::BulkOperation { .. } => {}
            }
        }
        let versions = versions(connection, &ids).await?;
        ids.extend(versions.values());
        let ids: Vec<_> = ids.into_iter().collect();
        let mut found = BTreeMap::new();
        if !ids.is_empty() {
            let kind = Kind::Document;
            let read = Query::select()
                .exprs(["id", "modified_at", "owner_id"].map(|name| kind.column(name)))
                .from(Alias::new(kind.place().table))
                .cond_where(kind.exists())
                .and_where(connection.system().id_in_set(kind.column("id"), &ids))
                .take();
            let rows: Vec<(i64, i64, Option<i64>)> = connection.fetch_all(&read).await?;
            let mut grants = sharing::read(connection, "document", &ids).await?;
            for (id, modified_at, owner) in rows {
                let view = grants.remove(&id).unwrap_or_default().view;
                let audience = Audience::new(owner, view);
                found.insert(
                    id,
                    Shown {
                        modified_at,
                        audience,
                    },
                );
            }
        }
        Ok(Self {
            found,
            versions,
            deleted: deleted.into_iter().collect(),
        })
    }

    /// What a user may know about the events, in their order.
    pub async fn messages(
        &self,
        connection: &mut Connection,
        user: i64,
        events: &[Event],
        wants_imports: bool,
    ) -> Result<Vec<LiveMessage>, Error> {
        let Some(actor) = Actor::of_user(connection, user).await? else {
            return Ok(Vec::new());
        };
        let groups = Query::select()
            .column(Alias::new("group_id"))
            .from(Alias::new("depaper_user_groups"))
            .and_where(Expr::col(Alias::new("user_id")).eq(user))
            .take();
        let found: Vec<_> = self.found.keys().copied().collect();
        let mut visible = actor.visible(Kind::Document);
        let mut deleted = in_the_trash(&actor);
        let reader = Reader {
            user,
            groups: ids(connection, &groups).await?,
            visible: among(connection, &mut visible, &found).await?,
            deleted: among(connection, &mut deleted, &self.deleted).await?,
            actor,
        };
        let mut told = BTreeSet::new();
        let mut messages: Vec<_> = events
            .iter()
            .flat_map(|event| reader.messages(self, event, &mut told))
            .collect();
        if wants_imports
            && !messages.is_empty()
            && let Some(tasks) =
                super::imports::imports(connection, &reader.actor, user, &messages).await?
        {
            messages.push(tasks);
        }
        Ok(messages)
    }
}

/// The later versions among these files, with their documents.
async fn versions(
    connection: &mut Connection,
    files: &BTreeSet<i64>,
) -> Result<BTreeMap<i64, i64>, Error> {
    if files.is_empty() {
        return Ok(BTreeMap::new());
    }
    let files: Vec<_> = files.iter().copied().collect();
    let column = |name| Expr::col(Alias::new(name));
    let read = Query::select()
        .columns(["id", "document_id"].map(Alias::new))
        .from(Alias::new(FILES))
        .and_where(connection.system().id_in_set(column("id"), &files))
        .and_where(column("version_number").gt(0))
        .take();
    let versions: Vec<(i64, i64)> = connection.fetch_all(&read).await?;
    Ok(versions.into_iter().collect())
}

/// The documents in the trash that the actor could see before.
fn in_the_trash(actor: &Actor) -> SelectStatement {
    let kind = Kind::Document;
    Query::select()
        .from(Alias::new(kind.place().table))
        .and_where(kind.column("deleted_at").is_not_null())
        .cond_where(actor.condition(Access::See, kind))
        .and_where(Expr::val(may_see(actor)).eq(true))
        .take()
}

fn may_see(actor: &Actor) -> bool {
    actor.may(Right::To(Action::View, Kind::Document))
}

async fn among(
    connection: &mut Connection,
    documents: &mut SelectStatement,
    wanted: &[i64],
) -> Result<BTreeSet<i64>, Error> {
    if wanted.is_empty() {
        return Ok(BTreeSet::new());
    }
    let id = || Kind::Document.column("id");
    let documents = documents
        .expr(id())
        .and_where(connection.system().id_in_set(id(), wanted))
        .take();
    ids(connection, &documents).await
}

async fn ids(
    connection: &mut Connection,
    select: &SelectStatement,
) -> Result<BTreeSet<i64>, Error> {
    let ids: Vec<(i64,)> = connection.fetch_all(select).await?;
    Ok(ids.into_iter().map(|(id,)| id).collect())
}

impl Reader {
    /// A document that changes several times gets one message, because it has the
    /// state of now. `told` has the documents of the events before this one.
    fn messages(
        &self,
        documents: &Documents,
        event: &Event,
        told: &mut BTreeSet<i64>,
    ) -> Vec<LiveMessage> {
        let message = match event {
            Event::Import(import) => self.import(documents, import).map(|shown| {
                // Check the sender before the document's current owner replaces
                // the one at import. Do not reveal the sender to a new owner.
                if import.sender.or(import.audience.owner) == Some(self.user) {
                    LiveMessage::OwnImport(shown)
                } else {
                    LiveMessage::Import(shown)
                }
            }),
            Event::DocumentsChanged { ids } => {
                let changed = ids.iter().filter(|id| told.insert(**id));
                let changed = changed.filter_map(|id| self.changed(documents, *id));
                return changed.collect();
            }
            Event::DocumentsDeleted { ids } => {
                let ids = ids.iter().filter(|id| self.deleted.contains(id));
                let ids: Vec<_> = ids.copied().collect();
                (!ids.is_empty()).then_some(LiveMessage::DocumentsDeleted(ids))
            }
            Event::DocumentsGone { documents } => {
                let seen = documents.iter().filter(|(_, by)| self.could_see(by));
                let ids: Vec<_> = seen.map(|(id, _)| *id).collect();
                (!ids.is_empty()).then_some(LiveMessage::DocumentsDeleted(ids))
            }
            Event::BulkOperation { user, operation } => {
                (*user == self.user).then(|| LiveMessage::BulkOperation(operation.clone()))
            }
        };
        message.into_iter().collect()
    }

    fn changed(&self, documents: &Documents, id: i64) -> Option<LiveMessage> {
        let Shown {
            modified_at,
            audience,
        } = self.document(documents, id)?;
        Some(LiveMessage::DocumentChanged {
            id,
            modified_at,
            audience,
        })
    }

    fn document(&self, documents: &Documents, id: i64) -> Option<Shown> {
        let is_visible = self.visible.contains(&id);
        documents.found.get(&id).filter(|_| is_visible).cloned()
    }

    fn import(&self, documents: &Documents, import: &ImportProgress) -> Option<ImportProgress> {
        let owners = [import.audience.owner, import.sender];
        let is_own = self.actor.is_superuser() || owners.contains(&Some(self.user));
        let Some(id) = import.document_id else {
            let mut shown = match self.will_see(&import.audience) {
                true => Some(import.clone()),
                false => is_own.then(|| self.of_sender(import)),
            }?;
            // The import checked the sender's trash. A workflow can give the
            // new document to a different owner or invite other readers.
            let sender = import.sender.or(import.audience.owner);
            // With no sender or owner the import already used the rights of an ordinary reader.
            if !self.actor.is_superuser() && sender.is_some_and(|id| id != self.user) {
                shown.step = match shown.step {
                    ImportStep::DocumentAlreadyExistsInTrash => ImportStep::DocumentAlreadyExists,
                    ImportStep::AsnAlreadyExistsInTrash => ImportStep::AsnAlreadyExists,
                    other => other,
                };
            }
            return Some(shown);
        };
        // Everybody else hears that the document has changed.
        if let Some(document) = documents.versions.get(&id) {
            let is_visible = self.visible.contains(document);
            return is_own.then(|| ImportProgress {
                document_id: is_visible.then_some(id),
                ..import.clone()
            });
        }
        if let Some(Shown { audience, .. }) = self.document(documents, id) {
            return Some(ImportProgress {
                audience,
                ..import.clone()
            });
        }
        // The owner of the file has followed the import, and hears of its end.
        // The document can belong to somebody else by now, or be gone.
        is_own.then(|| self.of_sender(import))
    }

    /// The message without the document, and without the others who hear of it.
    fn of_sender(&self, import: &ImportProgress) -> ImportProgress {
        let owner = match self.actor.is_superuser() {
            true => import.audience.owner,
            false => Some(self.user),
        };
        ImportProgress {
            document_id: None,
            audience: Audience::new(owner, Default::default()),
            ..import.clone()
        }
    }

    fn could_see(&self, audience: &Audience) -> bool {
        may_see(&self.actor) && self.will_see(audience)
    }

    /// The rule for a document that is not there yet.
    fn will_see(&self, audience: &Audience) -> bool {
        if self.actor.is_superuser() || audience.owner == Some(self.user) {
            return true;
        }
        let is_member = |group| self.groups.contains(group);
        may_see(&self.actor)
            && (audience.owner.is_none()
                || audience.users.contains(&self.user)
                || audience.groups.iter().any(is_member))
    }
}
