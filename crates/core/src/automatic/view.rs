//! Whose eyes a model has.
//!
//! An answer of a model depends on every document and every label that it has learned from.
//! Somebody who asks often enough finds out what they are. So a model learns only what those
//! can see who get its answers. `docs/automatic-matching.md` has more about it.

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Order, Query};
use ring::digest;

use super::file::About;
use super::labels;
use crate::access::column;
use crate::{Access, Action, Actor, Error, Kind, Right, now};

/// Users with the same view share a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum View {
    /// Of superusers, of everybody from whom nothing is hidden, and of the documents without an
    /// owner if only superusers may view documents.
    Everything,
    /// The documents without an owner, which everybody can see, with all of their labels. A
    /// document shows the number of a hidden label too.
    WithoutOwner,
    User(i64),
}

/// A view, and who looks.
#[derive(Clone, Debug)]
pub(super) struct Eyes {
    pub view: View,
    actor: Actor,
}

/// The documents that a view could see at a training, also those with an inbox tag. The ones
/// that were in the trash then are not here, because the model does not know them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Seen {
    /// The time of the training, in microseconds since 1970.
    pub time: i64,
    pub last: i64,
    pub checksum: [u8; 32],
}

/// The numbers of a document that never change. In another archive, or after the return of a
/// backup, another document can have the same ID.
type Mark = (i64, i64);

fn checksum(documents: &[Mark]) -> [u8; 32] {
    let mut hash = digest::Context::new(&digest::SHA256);
    for (id, added_at) in documents {
        hash.update(&id.to_le_bytes());
        hash.update(&added_at.to_le_bytes());
    }
    let hash = hash.finish();
    hash.as_ref().try_into().expect("SHA-256 has 32 bytes")
}

impl Eyes {
    pub async fn of_user(connection: &mut Connection, actor: &Actor) -> Result<Self, Error> {
        let view = match actor.limited_user() {
            Some(user) if hides_something(connection, actor).await? => View::User(user),
            _ => View::Everything,
        };
        let actor = actor.clone();
        Ok(Self { view, actor })
    }

    /// For something that everybody can see who may look at documents at all. Without another
    /// reader than superusers, nothing is hidden from anybody. With one, the answer would need
    /// each object and each reader, so only the documents without an owner count.
    pub async fn of_everybody(connection: &mut Connection) -> Result<Self, Error> {
        let mut has_owners = false;
        for kind in labels::kinds().chain([Kind::Document]) {
            let owned = Condition::all().add(kind.column("owner_id").is_not_null());
            has_owners = has_owners || is_there(connection, kind, owned).await?;
        }
        if has_owners && has_limited_reader(connection).await? {
            return Ok(Self::common());
        }
        Ok(Self {
            view: View::Everything,
            actor: Actor::system(),
        })
    }

    /// The view of the common model. Whoever has no other one gets its answers, because
    /// everybody can see these documents.
    pub fn common() -> Self {
        Self {
            view: View::WithoutOwner,
            actor: Actor::system(),
        }
    }

    /// The user who looks, if it is one.
    pub fn user(&self) -> Option<i64> {
        self.actor.user_id()
    }

    /// Whether names of labels may decide something for this view. Without the permission to
    /// view tags, a user knows only their numbers. And everybody gets the answers of the
    /// common model, which has labels that are hidden from somebody.
    pub fn knows_names(&self, kind: Kind) -> bool {
        self.view != View::WithoutOwner && self.actor.may(Right::To(Action::View, kind))
    }

    /// The rows of this kind that the view sees. It says nothing about the trash.
    pub fn condition(&self, kind: Kind) -> Condition {
        match self.view {
            View::Everything => Condition::all(),
            View::WithoutOwner if kind == Kind::Document => {
                Condition::all().add(kind.column("owner_id").is_null())
            }
            View::WithoutOwner => Condition::all(),
            View::User(_) => self.actor.condition(Access::See, kind),
        }
    }

    /// What a training may learn from now, with the IDs in their order.
    pub async fn look(&self, connection: &mut Connection) -> Result<(Seen, Vec<i64>), Error> {
        let time = now();
        let documents = self.documents(connection, time, i64::MAX).await?;
        let seen = Seen {
            time,
            last: documents.last().map_or(0, |(id, _)| *id),
            checksum: checksum(&documents),
        };
        Ok((seen, documents.into_iter().map(|(id, _)| id).collect()))
    }

    /// The documents up to this one that were not in the trash at this time.
    async fn documents(
        &self,
        connection: &mut Connection,
        time: i64,
        last: i64,
    ) -> Result<Vec<Mark>, Error> {
        let document = |name| Kind::Document.column(name);
        let deleted = || document("deleted_at");
        let documents = Query::select()
            .exprs(["id", "added_at"].map(document))
            .from(Alias::new(Kind::Document.place().table))
            .cond_where(self.condition(Kind::Document))
            .and_where(document("id").lte(last))
            .and_where(deleted().is_null().or(deleted().gt(time)))
            .order_by_expr(document("id"), Order::Asc)
            .take();
        Ok(connection.fetch_all(&documents).await?)
    }

    /// Whether the view still sees everything that a model has learned from. If not, somebody
    /// has another right now, or a document is gone for good.
    pub async fn may_use(&self, connection: &mut Connection, about: &About) -> Result<bool, Error> {
        let seen = about.seen;
        let documents = self.documents(connection, seen.time, seen.last).await?;
        if checksum(&documents) != seen.checksum {
            return Ok(false);
        }
        // The others see all labels.
        if !matches!(self.view, View::User(_)) {
            return Ok(true);
        }
        for (group, kind) in super::KINDS {
            let known = about.labels.iter().filter(|label| label.group == group);
            let known: Vec<_> = known.map(|label| label.id).collect();
            if known.is_empty() {
                continue;
            }
            let is_known = connection.system().id_in_set(kind.column("id"), &known);
            let hidden = Condition::all()
                .add(self.condition(kind).not())
                .add(is_known);
            if is_there(connection, kind, hidden).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Whether there is a document or a label that the actor does not see. The ones in the trash
/// count too, because a model can have learned from them.
async fn hides_something(connection: &mut Connection, actor: &Actor) -> Result<bool, Error> {
    for kind in labels::kinds().chain([Kind::Document]) {
        let hidden = actor.condition(Access::See, kind).not();
        if is_there(connection, kind, hidden).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether somebody may view documents who is no superuser.
async fn has_limited_reader(connection: &mut Connection) -> Result<bool, Error> {
    let code = Right::To(Action::View, Kind::Document).code();
    let of = |table: &'static str, holder: &'static str| {
        Query::select()
            .column(Alias::new(holder))
            .from(Alias::new(table))
            .and_where(column(table, "code").eq(&*code))
            .take()
    };
    let members = Query::select()
        .column(Alias::new("user_id"))
        .from(Alias::new("depaper_user_groups"))
        .and_where(
            Expr::col(Alias::new("group_id"))
                .in_subquery(of("depaper_group_permissions", "group_id")),
        )
        .take();
    let id = || Kind::User.column("id");
    let has_permission = Condition::any()
        .add(id().in_subquery(of("depaper_user_permissions", "user_id")))
        .add(id().in_subquery(members));
    let readers = Condition::all()
        .add(Kind::User.column("is_active").eq(true))
        .add(Kind::User.column("is_superuser").eq(false))
        .add(Kind::User.column("is_internal").eq(false))
        .add(has_permission);
    is_there(connection, Kind::User, readers).await
}

/// Whether there is an object with this condition, in the trash or not.
pub(super) async fn is_there(
    connection: &mut Connection,
    kind: Kind,
    condition: Condition,
) -> Result<bool, Error> {
    let first = Query::select()
        .expr(kind.column("id"))
        .from(Alias::new(kind.place().table))
        .cond_where(condition)
        .limit(1)
        .take();
    Ok(connection.fetch_optional::<(i64,)>(&first).await?.is_some())
}
