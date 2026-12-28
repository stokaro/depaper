//! Makes one document of several ones: each of the others becomes a version of
//! the first. No file changes, so this is one transaction, and there is no way
//! back. The files get the names of versions later.

use std::collections::BTreeMap;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_tasks::{Running, Trigger};
use depaper_texts::Text;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::end::End;
use super::source::{self, Chosen, Rights};
use super::work::Assignment;
use super::{SourceMode, follow};
use crate::document::bulk_task::message;
use crate::document::custom_field;
use crate::document::parts::{FILES, NOTES};
use crate::document::version::{choose_newest, finish, start_for};
use crate::history;
use crate::live::Event;
use crate::object::Change;
use crate::{
    Actor, Archive, Audience, BulkEnd, Error, Kind, Problems, access, moves, search, sharing,
};

const SHARE_LINKS: &str = "depaper_share_links";
const BUNDLED: &str = "depaper_share_link_bundle_documents";

/// Several documents that become one.
#[derive(Clone, Debug)]
pub struct VersionMerge {
    /// The numbers of the documents. They become versions in this order.
    pub documents: Vec<i64>,
    /// The one of them that keeps its values.
    pub root: i64,
    /// Only for a single new version.
    pub label: Option<String>,
    pub trigger: Trigger,
}

/// The same in the record of a task, after the check.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Joining {
    pub root: i64,
    /// Without the root.
    pub others: Vec<i64>,
    pub label: Option<String>,
}

impl Joining {
    pub fn documents(&self) -> Vec<i64> {
        let others = self.others.iter().copied();
        others.chain([self.root]).collect()
    }
}

/// Whether these documents can become one. It is for a request, and once more
/// for the work, which has locked them.
pub(super) async fn check(
    connection: &mut Connection,
    actor: &Actor,
    rights: Rights,
    joining: &Joining,
) -> Result<(), Error> {
    let documents = joining.documents();
    let mode = SourceMode::ExplicitSelection;
    let chosen = source::choose(connection, actor, &documents, mode).await?;
    let is_main = |chosen: &Chosen| chosen.number == chosen.document;
    if !chosen.iter().all(is_main) {
        return Err(Problems::one(Problems::WHOLE, Text::NotAMainDocument).into());
    }
    source::require(connection, actor, rights, &documents).await?;
    // Also the ones in the trash. Nobody could find them there anymore.
    let document = || Expr::col(Alias::new("document_id"));
    let of_others = connection.system().id_in_set(document(), &joining.others);
    let versions = Query::select()
        .expr(Expr::val(1))
        .from(Alias::new(FILES))
        .and_where(of_others)
        .and_where(Expr::col(Alias::new("id")).ne(document()))
        .limit(1)
        .take();
    match connection.fetch_optional::<(i32,)>(&versions).await? {
        Some(_) => Err(Problems::one(Problems::WHOLE, Text::HasVersions).into()),
        None => Ok(()),
    }
}

/// Does the work, and writes the end of the task in the same transaction. The
/// caller holds the lock of the media folder, see [`moves::hand_over`].
pub(super) async fn attempt(
    archive: &Archive,
    task: &Running,
    assignment: &Assignment,
    joining: &Joining,
) -> Result<(), End> {
    let mut transaction = archive.database().begin().await?;
    if !task.is_ours(&mut transaction).await? {
        return Err(End::Lost);
    }
    let actor = Actor::of_user(&mut transaction, assignment.user).await?;
    let actor = actor.ok_or(End::NoAccount)?.at(assignment.address);
    let documents = joining.documents();
    let fields = custom_field::hold_all_ends(&mut transaction, &documents).await?;
    check(&mut transaction, &actor, assignment.rights, joining).await?;
    let mut change = archive.change(&mut transaction, &actor);
    join(&mut change, joining, &fields).await?;
    let end = BulkEnd::Success;
    message(task, assignment.user, &assignment.operation, end)
        .write(&mut transaction)
        .await?;
    match task.succeed(&mut transaction, &assignment.outcome()).await {
        Ok(()) => Ok(transaction.commit().await?),
        Err(depaper_tasks::Error::Lost) => Err(End::Lost),
        Err(depaper_tasks::Error::Database(error)) => Err(error.into()),
    }
}

/// The caller has locked the documents and checked everything.
async fn join(
    change: &mut Change<'_>,
    joining: &Joining,
    fields: &BTreeMap<i64, custom_field::Definition>,
) -> Result<(), Error> {
    let Joining {
        root,
        others,
        label,
    } = joining;
    let root = *root;
    let audiences = audiences(change.connection, others).await?;
    let numbers = follow::numbers(change.connection, &joining.documents()).await?;
    let system = change.connection.system();

    // The links of the others, and the ones to them. The documents at the other
    // ends keep no link to something that is not there.
    custom_field::remove_links_to(change, others, fields).await?;
    let connection = &mut *change.connection;
    let table = || Alias::new(Kind::Document.place().table);
    let column = |name| Expr::col(Alias::new(name));
    let last = Query::select()
        .column(Alias::new("last_version_number"))
        .from(table())
        .and_where(column("id").eq(root))
        .take();
    let (mut number,): (i32,) = connection.fetch_one(&last).await?;
    for file in others {
        number += 1;
        let update = Query::update()
            .table(Alias::new(FILES))
            .value(Alias::new("document_id"), root)
            .value(Alias::new("version_number"), number)
            .value(Alias::new("version_label"), label.clone())
            .and_where(column("id").eq(*file))
            .take();
        connection.execute(&update).await?;
    }
    // A note has no file, unless it is for one version.
    let notes = Query::update()
        .table(Alias::new(NOTES))
        .value(Alias::new("document_id"), root)
        .and_where(system.id_in_set(column("document_id"), others))
        .take();
    connection.execute(&notes).await?;
    crate::bundle::before_join(connection, &joining.documents()).await?;
    keep_shared_files(connection, &joining.documents()).await?;
    for links in [SHARE_LINKS, BUNDLED] {
        let update = Query::update()
            .table(Alias::new(links))
            .value(Alias::new("document_id"), root)
            .and_where(system.id_in_set(column("document_id"), others))
            .take();
        connection.execute(&update).await?;
    }
    sharing::remove_all(connection, "document", others).await?;
    let these = Query::select()
        .column(Alias::new("id"))
        .from(table())
        .and_where(system.id_in_set(column("id"), others))
        .take();
    search::update_later(connection, these).await?;
    history::give_to_versions(connection, others, root).await?;
    let delete = Query::delete()
        .from_table(table())
        .and_where(system.id_in_set(column("id"), others))
        .take();
    connection.execute(&delete).await?;
    moves::hand_over(connection, others, root).await?;

    let mut update = Query::update();
    update
        .table(table())
        .value(Alias::new("last_version_number"), number)
        .and_where(column("id").eq(root));
    let mut changes = json!({ "Merged As Versions": [history::NOTHING, others] });
    let has_number = numbers.iter().any(|(document, _)| *document == root);
    let taken = numbers.first().filter(|_| !has_number);
    if let Some((_, taken)) = taken {
        update.value(Alias::new("archive_serial_number"), *taken);
        changes["archive_serial_number"] = json!([history::NOTHING, taken.to_string()]);
    }
    connection.execute(&update).await?;
    let dropped = numbers
        .iter()
        .filter(|(document, dropped)| *document != root && Some(dropped) != taken.map(|(_, t)| t));
    for (document, dropped) in dropped {
        tracing::info!(
            document,
            root,
            "the archive serial number {dropped} is free now, because its document is a version \
             of another one"
        );
    }
    choose_newest(connection, root).await?;
    let gone = Event::DocumentsGone {
        documents: audiences,
    };
    gone.write(connection).await?;
    finish(change, (root, root), &changes).await?;
    start_for(change, root).await
}

/// Ties the links to these documents to the files that they show now. Whoever has
/// one must not get the file of another document, which nobody has shared. The
/// caller changes the current files after this.
async fn keep_shared_files(connection: &mut Connection, documents: &[i64]) -> Result<(), Error> {
    let system = connection.system();
    let same = Alias::new("same");
    let table = Kind::Document.place().table;
    let of_these = |links: &'static str| {
        let of_document = system.id_in_set(access::column(links, "document_id"), documents);
        of_document.and(access::column(links, "file_id").is_null())
    };
    let shown = |links: &'static str| {
        Query::select()
            .expr(access::column(table, "current_file_id"))
            .from(Alias::new(table))
            .and_where(access::column(table, "id").eq(access::column(links, "document_id")))
            .take()
    };
    // A bundle can have this file already, and it has each file once.
    let of_bundle = |name| Expr::col((same.clone(), Alias::new(name)));
    let twice = Query::select()
        .expr(Expr::val(1))
        .from_as(Alias::new(BUNDLED), same.clone())
        .and_where(of_bundle("bundle_id").eq(access::column(BUNDLED, "bundle_id")))
        .and_where(of_bundle("document_id").eq(access::column(BUNDLED, "document_id")))
        .and_where(of_bundle("file_id").eq(shown(BUNDLED)))
        .take();
    let delete = Query::delete()
        .from_table(Alias::new(BUNDLED))
        .and_where(of_these(BUNDLED))
        .and_where(Expr::exists(twice))
        .take();
    connection.execute(&delete).await?;
    for links in [SHARE_LINKS, BUNDLED] {
        let update = Query::update()
            .table(Alias::new(links))
            .value(Alias::new("file_id"), shown(links))
            .and_where(of_these(links))
            .take();
        connection.execute(&update).await?;
    }
    Ok(())
}

/// Who could see these documents. Nobody can find that out when they are gone.
async fn audiences(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<Vec<(i64, Audience)>, Error> {
    let kind = Kind::Document;
    let owners = Query::select()
        .exprs(["id", "owner_id"].map(|name| kind.column(name)))
        .from(Alias::new(kind.place().table))
        .and_where(connection.system().id_in_set(kind.column("id"), documents))
        .take();
    let owners: Vec<(i64, Option<i64>)> = connection.fetch_all(&owners).await?;
    let mut grants = sharing::read(connection, "document", documents).await?;
    let owners = owners.into_iter().map(|(id, owner)| {
        let view = grants.remove(&id).unwrap_or_default().view;
        (id, Audience::new(owner, view))
    });
    Ok(owners.collect())
}
