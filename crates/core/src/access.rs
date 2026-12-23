//! The rule for single objects: who may see, change and delete an object, by
//! its owner and by grants. Every query about objects takes the rule from
//! here.

use std::collections::BTreeSet;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Query, SelectStatement};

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
    fn action(self) -> Action {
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

/// Where the objects of a kind are.
pub(crate) struct Place {
    pub table: &'static str,
    /// The name of the kind in the tables of grants. Without it, the objects
    /// have no owner, and only the global permissions count.
    pub grants: Option<&'static str>,
    /// Whether the names of the objects of one owner are different.
    pub unique_names: bool,
}

impl Kind {
    /// Every kind whose objects have an owner.
    pub(crate) const WITH_OWNER: [Self; 11] = [
        Self::Correspondent,
        Self::Document,
        Self::DocumentType,
        Self::MailAccount,
        Self::MailRule,
        Self::OcrTemplate,
        Self::SavedView,
        Self::ShareLink,
        Self::ShareLinkBundle,
        Self::StoragePath,
        Self::Tag,
    ];

    pub(crate) fn place(self) -> Place {
        let (table, grants, unique_names) = match self {
            Self::Correspondent => ("depaper_correspondents", Some("correspondent"), true),
            Self::Document => ("depaper_documents", Some("document"), false),
            Self::DocumentType => ("depaper_document_types", Some("document_type"), true),
            Self::MailAccount => ("depaper_mail_accounts", Some("mail_account"), false),
            Self::MailRule => ("depaper_mail_rules", Some("mail_rule"), true),
            Self::OcrTemplate => ("depaper_ocr_templates", Some("ocr_template"), true),
            Self::SavedView => ("depaper_saved_views", Some("saved_view"), true),
            Self::ShareLink => ("depaper_share_links", Some("share_link"), false),
            Self::ShareLinkBundle => {
                let kind = Some("share_link_bundle");
                ("depaper_share_link_bundles", kind, false)
            }
            Self::StoragePath => ("depaper_storage_paths", Some("storage_path"), true),
            Self::Tag => ("depaper_tags", Some("tag"), true),
            Self::Configuration => ("depaper_configuration", None, false),
            Self::CustomField => ("depaper_custom_fields", None, false),
            Self::Group => ("depaper_groups", None, false),
            Self::HistoryEntry => ("depaper_history_entries", None, false),
            Self::Note => ("depaper_notes", None, false),
            Self::ProcessedMail => ("depaper_processed_mails", None, false),
            Self::Task => ("depaper_tasks", None, false),
            Self::UiSettings => ("depaper_user_preferences", None, false),
            Self::User => ("depaper_users", None, false),
            Self::Workflow => ("depaper_workflows", None, false),
            Self::WorkflowAction => ("depaper_workflow_actions", None, false),
            Self::WorkflowTrigger => ("depaper_workflow_triggers", None, false),
        };
        Place {
            table,
            grants,
            unique_names,
        }
    }

    /// The kind in a message, for example `document type`.
    pub(crate) fn in_words(self) -> String {
        match self.place().grants {
            Some(name) => name.replace('_', " "),
            None => self.code().into(),
        }
    }

    /// Whether the objects of this kind have an owner and can be shared.
    pub fn has_owner(self) -> bool {
        self.place().grants.is_some()
    }

    /// Rows without this condition do not exist for anybody.
    pub(crate) fn exists(self) -> Condition {
        let exists = Condition::all();
        match self {
            // The others are in the trash.
            Self::Document => exists.add(self.column("deleted_at").is_null()),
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

/// The rows for which a normal user has this right. A kind must have an owner.
fn of_user(user: i64, access: Access, kind: Kind) -> Condition {
    let groups = Query::select()
        .column(Alias::new("group_id"))
        .from(Alias::new("depaper_user_groups"))
        .and_where(column("depaper_user_groups", "user_id").eq(user))
        .take();
    let is_user = column(USER_GRANTS, "user_id").eq(user);
    let is_member = column(GROUP_GRANTS, "group_id").in_subquery(groups);
    let owner = kind.column("owner_id");
    Condition::any()
        .add(owner.clone().is_null())
        .add(owner.eq(user))
        .add_option(granted(access, kind, USER_GRANTS, is_user))
        .add_option(granted(access, kind, GROUP_GRANTS, is_member))
}

/// Whether a row has a grant of this right for one of the holders. It is
/// nothing for a right that nobody can grant.
fn granted(access: Access, kind: Kind, table: &'static str, holder: Expr) -> Option<Expr> {
    let grants = Query::select()
        .expr(Expr::val(1))
        .from(Alias::new(table))
        .and_where(column(table, "object_kind").eq(kind.place().grants?))
        .and_where(
            column(table, "object_id").equals((Alias::new(kind.place().table), Alias::new("id"))),
        )
        // Whoever may change an object or delete it, but not see it, gets the
        // same answer as for a missing one.
        .and_where(column(table, "can_view"))
        .and_where(column(table, access.column()?))
        .and_where(holder)
        .take();
    Some(Expr::exists(grants))
}

impl Actor {
    /// The condition for the rows of the table of a kind that the actor may
    /// use in this way. It does not ask for the global permission, because an
    /// actor without it gets an error and not an empty list.
    pub(crate) fn condition(&self, access: Access, kind: Kind) -> Condition {
        match self.limited_user() {
            Some(user) if kind.has_owner() => of_user(user, access, kind),
            _ => Condition::all(),
        }
    }

    /// Whether an account has a right for a single object that the actor
    /// lacks.
    pub(crate) async fn has_less_than_user(
        &self,
        connection: &mut Connection,
        user: i64,
    ) -> Result<bool, Error> {
        self.lacks(connection, |access, kind| of_user(user, access, kind))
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
            Condition::any().add_option(granted(access, kind, GROUP_GRANTS, is_member))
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
        for kind in Kind::WITH_OWNER {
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

    /// The objects of a kind that the actor can see. It is empty without the
    /// global permission. Use it for objects inside of other ones, in counts
    /// and in filters.
    pub(crate) fn visible(&self, kind: Kind) -> SelectStatement {
        let mut visible = Query::select()
            .from(Alias::new(kind.place().table))
            .cond_where(kind.exists())
            .cond_where(self.condition(Access::See, kind))
            .take();
        if !self.may(Right::To(Action::View, kind)) {
            visible.and_where(Expr::val(1).eq(0));
        }
        visible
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
        let mut added = new.to_vec();
        added.retain(|id| !old.contains(id));
        added.sort_unstable();
        added.dedup();
        let of_these = connection.system().id_in_set(kind.column("id"), &added);
        let found = self
            .visible(kind)
            .expr(kind.column("id"))
            .and_where(of_these)
            .take();
        let found: Vec<(i64,)> = connection.fetch_all(&found).await?;
        let found: BTreeSet<_> = found.into_iter().map(|(id,)| id).collect();
        let mut problems = Problems::default();
        for id in added.iter().filter(|id| !found.contains(id)) {
            let message = format!("There is no {} with the ID {id}.", kind.in_words());
            problems.add(field, message);
        }
        Ok(problems)
    }
}

pub(crate) fn not_allowed() -> Error {
    Error::Forbidden("Your rights for this object do not allow this.".into())
}
