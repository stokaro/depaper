//! The rule for single objects: who may see, change and delete an object, by
//! its owner and by grants. Every query about objects takes the rule from
//! here.

use std::collections::BTreeSet;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Query, SelectStatement};
use depaper_texts::Text;

use crate::{Action, Actor, Error, Kind, Problems, Right};

/// What an actor wants to do with an object that exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    See,
    Change,
    Delete,
    /// Give the object another owner, or share it.
    Share,
}

impl Access {
    pub(crate) fn action(self) -> Action {
        match self {
            Self::See => Action::View,
            Self::Change | Self::Share => Action::Change,
            Self::Delete => Action::Delete,
        }
    }

    /// The column of a grant that allows it. Nobody can grant the right to
    /// share. The right to delete comes only from an old installation.
    fn column(self) -> Option<&'static str> {
        match self {
            Self::See => Some("can_view"),
            Self::Change => Some("can_change"),
            Self::Delete => Some("can_delete"),
            Self::Share => None,
        }
    }
}

/// Which actors with the global permission may use a single object. Each kind
/// names one.
#[derive(Clone, Copy)]
pub(crate) enum Rule {
    /// The owner, everybody who has a grant, and all actors if the object has
    /// no owner. The text is the name of the kind in the tables of grants.
    Owner(&'static str),
    /// Only the user who made the object, and superusers. Whoever knows the
    /// address in it can read a document without an account, so nobody can share
    /// it, and one without an owner is not there for everybody.
    Creator,
    /// Whoever may see the document of the object can see the object. Whoever
    /// may change the document can change and delete the object.
    Document,
    /// The owner and staff, and all actors if the object has no owner. Nobody
    /// can share it.
    OwnerAndStaff,
    /// The owner, and all actors if the object has no owner. Nobody can share it.
    OnlyOwner,
    /// All actors.
    Everybody,
    /// Nobody, because the kind has a rule of its own that no code knows yet.
    /// Write it in this file before you use the kind. An `Object` of this kind
    /// does not compile.
    Unwritten,
}

/// Where the objects of a kind are, and who may use them.
pub(crate) struct Place {
    pub table: &'static str,
    pub rule: Rule,
}

impl Place {
    /// The name of the kind in the tables of grants, if its objects can be
    /// shared.
    pub fn grants(&self) -> Option<&'static str> {
        match self.rule {
            Rule::Owner(name) => Some(name),
            _ => None,
        }
    }
}

impl Kind {
    pub(crate) const fn place(self) -> Place {
        use Rule::{Creator, Document, Everybody, OnlyOwner, Owner, OwnerAndStaff, Unwritten};
        let (table, rule) = match self {
            Self::Correspondent => ("depaper_correspondents", Owner("correspondent")),
            Self::Document => ("depaper_documents", Owner("document")),
            Self::DocumentType => ("depaper_document_types", Owner("document_type")),
            Self::MailAccount => ("depaper_mail_accounts", Owner("mail_account")),
            Self::MailRule => ("depaper_mail_rules", Owner("mail_rule")),
            Self::OcrTemplate => ("depaper_ocr_templates", Owner("ocr_template")),
            Self::SavedView => ("depaper_saved_views", Owner("saved_view")),
            Self::ShareLink => ("depaper_share_links", Creator),
            Self::ShareLinkBundle => ("depaper_share_link_bundles", Creator),
            Self::StoragePath => ("depaper_storage_paths", Owner("storage_path")),
            Self::Tag => ("depaper_tags", Owner("tag")),
            Self::Note => ("depaper_notes", Document),
            Self::Configuration => ("depaper_configuration", Everybody),
            Self::CustomField => ("depaper_custom_fields", Everybody),
            Self::Group => ("depaper_groups", Everybody),
            Self::User => ("depaper_users", Everybody),
            Self::Workflow => ("depaper_workflows", Everybody),
            Self::WorkflowAction => ("depaper_workflow_actions", Everybody),
            Self::WorkflowTrigger => ("depaper_workflow_triggers", Everybody),
            // Only the owner of the document and superusers. `Archive::history`
            // asks for the document.
            Self::HistoryEntry => ("depaper_history_entries", Unwritten),
            // The owner is the one of the mail rule.
            Self::ProcessedMail => ("depaper_processed_mails", OnlyOwner),
            Self::Task => ("depaper_tasks", OwnerAndStaff),
            // Each user has one row, see #29.
            Self::UiSettings => ("depaper_user_preferences", Unwritten),
        };
        Place { table, rule }
    }

    /// Whether somebody has written the rule for single objects of this kind.
    pub(crate) const fn has_rule(self) -> bool {
        !matches!(self.place().rule, Rule::Unwritten)
    }

    /// The kind in a message, for example `document type`.
    pub(crate) fn in_words(self) -> String {
        let table = self.place().table.trim_start_matches("depaper_");
        table.trim_end_matches('s').replace('_', " ")
    }

    /// Every kind whose objects have an owner.
    pub(crate) fn with_owner() -> impl Iterator<Item = Self> {
        let has_owner = |rule| matches!(rule, Rule::Owner(_) | Rule::Creator);
        let kinds = Self::ALL.iter().copied();
        kinds.filter(move |kind| has_owner(kind.place().rule))
    }

    /// Whether an object is of no use without the user who made it.
    pub(crate) fn needs_creator(self) -> bool {
        matches!(self.place().rule, Rule::Creator)
    }

    /// Whether the objects of this kind have an owner and can be shared.
    pub fn has_owner(self) -> bool {
        self.place().grants().is_some()
    }

    /// Rows without this condition do not exist for anybody.
    pub(crate) fn exists(self) -> Condition {
        let exists = Condition::all();
        match self {
            // The others are in the trash.
            Self::Document => exists.add(self.column("deleted_at").is_null()),
            // The document of the others is in the trash, or the version that they
            // send. They come back with it.
            Self::ShareLink => {
                let is_kept = |table, named| {
                    let kept = Query::select()
                        .expr(Expr::val(1))
                        .from(Alias::new(table))
                        .and_where(column(table, "id").eq(self.column(named)))
                        .and_where(column(table, "deleted_at").is_null())
                        .take();
                    Expr::exists(kept)
                };
                let version = is_kept("depaper_document_files", "file_id");
                exists
                    .add(is_kept("depaper_documents", "document_id"))
                    .add(self.column("file_id").is_null().or(version))
            }
            // The others are accounts that an old installation made for itself.
            Self::User => exists.add(self.column("is_internal").eq(false)),
            _ => exists,
        }
    }

    /// A column of the table of this kind.
    pub(crate) fn column(self, name: &'static str) -> Expr {
        column(self.place().table, name)
    }
}

pub(crate) fn column(table: &'static str, name: &'static str) -> Expr {
    Expr::col((Alias::new(table), Alias::new(name)))
}

const USER_GRANTS: &str = "depaper_object_user_grants";
const GROUP_GRANTS: &str = "depaper_object_group_grants";

/// A point lookup can use the grant's primary key. A whole list can
/// instead start from the index on the user or group.
#[derive(Clone, Copy)]
enum GrantLookup {
    ByObject,
    ByHolder,
}

/// The rows for which a normal user has this right. A kind must have an owner.
fn of_user(user: i64, access: Access, kind: Kind, lookup: GrantLookup) -> Condition {
    let owner = kind.column("owner_id");
    if kind.needs_creator() {
        return Condition::any().add(owner.eq(user));
    }
    let groups = Query::select()
        .column(Alias::new("group_id"))
        .from(Alias::new("depaper_user_groups"))
        .and_where(column("depaper_user_groups", "user_id").eq(user))
        .take();
    let is_user = column(USER_GRANTS, "user_id").eq(user);
    let is_member = column(GROUP_GRANTS, "group_id").in_subquery(groups);
    Condition::any()
        .add(owner.clone().is_null())
        .add(owner.eq(user))
        .add_option(granted(access, kind, USER_GRANTS, is_user, lookup))
        .add_option(granted(access, kind, GROUP_GRANTS, is_member, lookup))
}

/// Whether a row has a grant of this right for one of the holders. It is
/// nothing for a right that nobody can grant.
fn granted(
    access: Access,
    kind: Kind,
    table: &'static str,
    holder: Expr,
    lookup: GrantLookup,
) -> Option<Expr> {
    let mut grants = Query::select()
        .from(Alias::new(table))
        .and_where(column(table, "object_kind").eq(kind.place().grants()?))
        // Whoever may change an object or delete it, but not see it, gets the
        // same answer as for a missing one.
        .and_where(column(table, "can_view"))
        .and_where(column(table, access.column()?))
        .and_where(holder)
        .take();
    let object = column(table, "object_id");
    Some(match lookup {
        GrantLookup::ByObject => {
            grants
                .expr(Expr::val(1))
                .and_where(object.equals((Alias::new(kind.place().table), Alias::new("id"))));
            Expr::exists(grants)
        }
        GrantLookup::ByHolder => kind.column("id").in_subquery(grants.expr(object).take()),
    })
}

impl Actor {
    /// The condition for the rows of the table of a kind that the actor may
    /// use in this way. It does not ask for the global permission, because an
    /// actor without it gets an error and not an empty list.
    pub(crate) fn condition(&self, access: Access, kind: Kind) -> Condition {
        self.with_grants(access, kind, GrantLookup::ByObject)
    }

    pub(crate) fn document_list_condition(&self) -> Condition {
        self.with_grants(Access::See, Kind::Document, GrantLookup::ByHolder)
    }

    fn with_grants(&self, access: Access, kind: Kind, lookup: GrantLookup) -> Condition {
        let nobody = || Condition::all().add(Expr::val(1).eq(0));
        match (kind.place().rule, self.limited_user()) {
            (Rule::Owner(_) | Rule::Creator, Some(user)) => of_user(user, access, kind, lookup),
            (Rule::Owner(_) | Rule::Creator | Rule::OwnerAndStaff | Rule::OnlyOwner, None)
            | (Rule::Everybody, _) => Condition::all(),
            (Rule::OwnerAndStaff, Some(_)) if self.is_staff() => Condition::all(),
            (Rule::OwnerAndStaff | Rule::OnlyOwner, Some(user)) => {
                let owner = kind.column("owner_id");
                Condition::any()
                    .add(owner.clone().is_null())
                    .add(owner.eq(user))
            }
            (Rule::Document, _) => {
                let access = match access {
                    Access::See => Access::See,
                    Access::Change | Access::Delete | Access::Share => Access::Change,
                };
                let documents = self
                    .usable(access, Kind::Document)
                    .expr(Kind::Document.column("id"))
                    .take();
                Condition::all().add(kind.column("document_id").in_subquery(documents))
            }
            (Rule::Unwritten, _) => nobody(),
        }
    }

    /// Whether an account has a right for a single object that the actor
    /// lacks.
    pub(crate) async fn has_less_than_user(
        &self,
        connection: &mut Connection,
        user: i64,
    ) -> Result<bool, Error> {
        self.lacks(connection, |access, kind| {
            of_user(user, access, kind, GrantLookup::ByObject)
        })
        .await
    }

    /// Whether the members of these groups have a right for a single object
    /// that the actor lacks.
    pub(crate) async fn has_less_than_groups(
        &self,
        connection: &mut Connection,
        groups: &[i64],
    ) -> Result<bool, Error> {
        let system = connection.system();
        self.lacks(connection, |access, kind| {
            let is_member = system.id_in_set(column(GROUP_GRANTS, "group_id"), groups);
            Condition::any().add_option(granted(
                access,
                kind,
                GROUP_GRANTS,
                is_member,
                GrantLookup::ByObject,
            ))
        })
        .await
    }

    /// Compares the rights for all objects, also for documents in the trash,
    /// because their owner can restore them.
    async fn lacks(
        &self,
        connection: &mut Connection,
        others: impl Fn(Access, Kind) -> Condition,
    ) -> Result<bool, Error> {
        if self.limited_user().is_none() {
            return Ok(false);
        }
        for kind in Kind::with_owner() {
            let mut more = Condition::any();
            for access in [Access::See, Access::Change, Access::Delete, Access::Share] {
                let others = others(access, kind);
                if others.is_empty() {
                    continue;
                }
                let own = self.condition(access, kind);
                more = more.add(Condition::all().add(others).add(own.not()));
            }
            let found = Query::select()
                .expr(Expr::val(1))
                .from(Alias::new(kind.place().table))
                .cond_where(more)
                .limit(1)
                .take();
            if connection.fetch_optional::<(i32,)>(&found).await?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the actor has the global permission for this, so that
    /// `condition` decides.
    pub(crate) fn may_ever(&self, access: Access, kind: Kind) -> bool {
        self.may(Right::To(access.action(), kind))
    }

    /// The objects of a kind that the actor can see. It is empty without the
    /// global permission. Use it for objects inside of other ones, in counts
    /// and in filters.
    pub(crate) fn visible(&self, kind: Kind) -> SelectStatement {
        self.usable(Access::See, kind)
    }

    /// The same for the objects that the actor may use in this way.
    pub(crate) fn usable(&self, access: Access, kind: Kind) -> SelectStatement {
        let mut usable = Query::select()
            .from(Alias::new(kind.place().table))
            .cond_where(kind.exists())
            .cond_where(self.condition(access, kind))
            .take();
        let actions = [Action::View, access.action()];
        if !actions
            .iter()
            .all(|action| self.may(Right::To(*action, kind)))
        {
            usable.and_where(Expr::val(1).eq(0));
        }
        usable
    }

    /// Checks a set of objects before a change of all of them. One object that
    /// the actor cannot see is an error like a missing one.
    pub async fn require_all(
        &self,
        connection: &mut Connection,
        access: Access,
        kind: Kind,
        ids: &[i64],
    ) -> Result<(), Error> {
        self.require(Right::To(access.action(), kind))?;
        let mut different = ids.to_vec();
        different.sort_unstable();
        different.dedup();
        let system = connection.system();
        let mut counts = Vec::new();
        for access in [Access::See, access] {
            let count = Query::select()
                .expr_as(kind.column("id").count(), Alias::new("count"))
                .from(Alias::new(kind.place().table))
                .cond_where(system.id_in_set(kind.column("id"), &different))
                .cond_where(kind.exists())
                .cond_where(self.condition(access, kind))
                .take();
            let (count,): (i64,) = connection.fetch_one(&count).await?;
            counts.push(count);
        }
        if counts[0] != different.len().cast_signed() as i64 {
            return Err(Error::NotFound);
        }
        if counts[1] != counts[0] {
            return Err(not_allowed());
        }
        Ok(())
    }

    /// Checks references to other objects in the input, for example the tags of
    /// a document. The problem is the same for a missing object and for one
    /// that the actor cannot see. A reference that the object has already stays
    /// allowed, because clients send back what they received.
    pub(crate) async fn check_references(
        &self,
        connection: &mut Connection,
        field: &'static str,
        kind: Kind,
        old: &[i64],
        new: &[i64],
    ) -> Result<Problems, Error> {
        let old: BTreeSet<_> = old.iter().collect();
        let added = new.iter().filter(|id| !old.contains(id)).copied().collect();
        let mut problems = Problems::default();
        for id in self.unknown(connection, kind, added).await? {
            problems.add(field, unknown(kind, id));
        }
        Ok(problems)
    }

    /// The IDs without an object that the actor can see.
    pub(crate) async fn unknown(
        &self,
        connection: &mut Connection,
        kind: Kind,
        ids: BTreeSet<i64>,
    ) -> Result<BTreeSet<i64>, Error> {
        self.without(connection, Access::See, kind, ids).await
    }

    /// The IDs without an object that the actor may use in this way.
    pub(crate) async fn without(
        &self,
        connection: &mut Connection,
        access: Access,
        kind: Kind,
        mut ids: BTreeSet<i64>,
    ) -> Result<BTreeSet<i64>, Error> {
        if ids.is_empty() {
            return Ok(ids);
        }
        let list: Vec<_> = ids.iter().copied().collect();
        let of_these = connection.system().id_in_set(kind.column("id"), &list);
        let found = self
            .visible(kind)
            .expr(kind.column("id"))
            .cond_where(self.condition(access, kind))
            .and_where(of_these)
            .take();
        let found: Vec<(i64,)> = connection.fetch_all(&found).await?;
        for (id,) in found {
            ids.remove(&id);
        }
        Ok(ids)
    }
}

/// The problem is the same for a missing object and for a hidden one.
pub(crate) fn unknown(kind: Kind, id: i64) -> Text {
    let kind = kind.code();
    Text::MissingObject { kind, id }
}

pub(crate) fn not_allowed() -> Error {
    Error::Forbidden(Text::ObjectNotAllowed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The catalog of the texts chooses the words for a kind by its code, and has
    /// other words for a code that it does not know.
    #[test]
    fn the_texts_know_the_kinds() {
        for kind in Kind::with_owner().chain([Kind::Task]) {
            let (code, count) = (kind.code(), 2);
            let text = Text::OwnedObjects { kind: code, count };
            assert_eq!(text.to_string(), format!("{} (2)", kind.in_words()));
        }
        // `check_references` gets these. Add a new one here and to the catalogs.
        for kind in [
            Kind::Correspondent,
            Kind::CustomField,
            Kind::Document,
            Kind::DocumentType,
            Kind::Group,
            Kind::StoragePath,
            Kind::Tag,
            Kind::User,
        ] {
            let (code, words) = (kind.code(), kind.in_words());
            let text = Text::MissingObject { kind: code, id: 3 };
            assert_eq!(
                text.to_string(),
                format!("There is no {words} with the ID 3.")
            );
        }
        for kind in [Kind::Group, Kind::User] {
            let (code, words) = (kind.code(), kind.in_words());
            let text = Text::RepeatedId { kind: code }.to_string();
            assert!(text.contains(&format!("of a {words} occurs")), "{text}");
        }
    }
}
