//! The versions of a document: another file for the same document, which counts
//! from then on. The older files stay as they are.
//!
//! Everybody who adds, removes or restores a version locks the row of the
//! document first. So two of them never choose a number or the newest version
//! at the same time.

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_texts::Text;
use serde_json::{Value, json};

use super::change::{these, touch};
use super::creation::{NewFile, insert_file};
use super::parts::{FILES, Version, one_version};
use crate::access::{column, not_allowed};
use crate::history::{self, UPDATE};
use crate::label::lock_these;
use crate::object::{Change, repeated};
use crate::workflow::run::start_later;
use crate::{Access, Action, Actor, Archive, Error, Kind, Problems, Right, now, search};

const DOCUMENTS: &str = "depaper_documents";

/// A file that becomes the newest version of a document. The caller has stored
/// the files already.
#[derive(Clone, Debug)]
pub(crate) struct NewVersion {
    /// From `last_document_id`, and no document or version had it before.
    pub id: i64,
    /// The main document.
    pub document_id: i64,
    pub label: Option<String>,
    /// The number that the names of the files have. The document can have
    /// another version with it since then.
    pub number: i32,
    pub file: NewFile,
}

impl Version {
    /// In characters.
    pub const LONGEST_LABEL: usize = 64;
}

/// The label as Depaper stores it: without spaces around it, and nothing in
/// place of an empty one.
pub(crate) fn checked_label(given: Option<&str>) -> Result<Option<String>, Problems> {
    let label = given.map(str::trim).filter(|label| !label.is_empty());
    let characters = Version::LONGEST_LABEL;
    if label.is_some_and(|label| label.chars().count() > characters) {
        let problem = Text::TextTooLong { characters };
        return Err(Problems::one("version_label", problem));
    }
    Ok(label.map(Into::into))
}

/// The document that has this file, if neither of them is in the trash.
pub(crate) async fn main_document(connection: &mut Connection, file: i64) -> Result<i64, Error> {
    // A merge can move the file and remove its old document in one commit.
    // Read the two rows in the same statement.
    let parent = Query::select()
        .expr(Kind::Document.column("id"))
        .from(Alias::new(DOCUMENTS))
        .inner_join(
            Alias::new(FILES),
            Kind::Document.column("id").eq(column(FILES, "document_id")),
        )
        .and_where(column(FILES, "id").eq(file))
        .and_where(column(FILES, "deleted_at").is_null())
        .cond_where(Kind::Document.exists())
        .take();
    let parent: Option<(i64,)> = connection.fetch_optional(&parent).await?;
    parent.map(|(id,)| id).ok_or(Error::NotFound)
}

/// Whether the actor has this right for the document.
pub(super) async fn require(
    connection: &mut Connection,
    actor: &Actor,
    access: Access,
    document: i64,
) -> Result<(), Error> {
    actor.require(Right::To(access.action(), Kind::Document))?;
    require_for_this(connection, actor, access, document).await
}

/// The same without the permission for all documents. The number of a hidden
/// document is no secret: the answer is the same as for its files.
pub(crate) async fn require_for_this(
    connection: &mut Connection,
    actor: &Actor,
    access: Access,
    document: i64,
) -> Result<(), Error> {
    for (access, error) in [
        (Access::See, Error::Forbidden(Text::DocumentHidden)),
        (access, not_allowed()),
    ] {
        let allowed = Query::select()
            .expr(Kind::Document.column("id"))
            .from(Alias::new(DOCUMENTS))
            .and_where(Kind::Document.column("id").eq(document))
            .cond_where(actor.condition(access, Kind::Document))
            .take();
        let allowed: Option<(i64,)> = connection.fetch_optional(&allowed).await?;
        allowed.ok_or(error)?;
    }
    Ok(())
}

/// The document of this file. Nobody else can change it until the end of the
/// transaction, and the actor has the right for it.
pub(crate) async fn hold(
    connection: &mut Connection,
    actor: &Actor,
    access: Access,
    file: i64,
) -> Result<i64, Error> {
    let mut document = main_document(connection, file).await?;
    loop {
        lock_these(connection, &[document]).await?;
        let current = main_document(connection, file).await?;
        if current == document {
            require(connection, actor, access, document).await?;
            return Ok(document);
        }
        // A merge removed the row we waited for. Lock the surviving document
        // before checking its permissions or writing anything under it.
        document = current;
    }
}

/// The version that counts now, for an import made from existing pages.
pub(crate) async fn is_current(
    connection: &mut Connection,
    document: i64,
    expected: i64,
) -> Result<bool, Error> {
    let query = Query::select()
        .column(Alias::new("current_file_id"))
        .from(Alias::new(DOCUMENTS))
        .and_where(Expr::col(Alias::new("id")).eq(document))
        .take();
    let current: Option<(i64,)> = connection.fetch_optional(&query).await?;
    Ok(current == Some((expected,)))
}

/// A version of this document that is not in the trash.
async fn version_of(
    connection: &mut Connection,
    document: i64,
    version: i64,
) -> Result<Version, Error> {
    let found = one_version(connection, version).await?;
    let found = found.filter(|found| found.document_id == document);
    found.ok_or(Error::NotFound)
}

/// Makes the version with the highest number the one that everybody gets, and
/// returns its ID. The caller has locked the document.
pub(crate) async fn choose_newest(
    connection: &mut Connection,
    document: i64,
) -> Result<i64, Error> {
    let newest = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(FILES))
        .and_where(Expr::col(Alias::new("document_id")).eq(document))
        .and_where(Expr::col(Alias::new("deleted_at")).is_null())
        .order_by(Alias::new("version_number"), Order::Desc)
        .limit(1)
        .take();
    let (newest,): (i64,) = connection.fetch_one(&newest).await?;
    let update = Query::update()
        .table(Alias::new(DOCUMENTS))
        .value(Alias::new("current_file_id"), newest)
        .and_where(Expr::col(Alias::new("id")).eq(document))
        .take();
    connection.execute(&update).await?;
    Ok(newest)
}

/// Adds a version in the transaction of the caller, and makes it the newest one.
/// Everything else of the document stays, also its tags.
///
/// The document can be in the trash or gone since the upload, and the actor can
/// have lost the right to change it. Then nothing happens, and the error is the
/// one for a request.
///
/// The result is `false` if another version has the number already. Then nothing
/// happens either, and the files need other names.
pub(crate) async fn add_version(change: &mut Change<'_>, new: &NewVersion) -> Result<bool, Error> {
    let document = new.document_id;
    let connection = &mut *change.connection;
    if hold(connection, change.actor, Access::Change, document).await? != document {
        return Err(Error::NotFound);
    }
    let last = || Alias::new("last_version_number");
    let number = Query::select()
        .column(last())
        .from(Alias::new(DOCUMENTS))
        .and_where(Expr::col(Alias::new("id")).eq(document))
        .take();
    let (number,): (i32,) = connection.fetch_one(&number).await?;
    let number = number + 1;
    if number != new.number {
        return Ok(false);
    }
    // The number stays here also when the version is gone for good.
    let update = Query::update()
        .table(Alias::new(DOCUMENTS))
        .value(last(), number)
        .and_where(Expr::col(Alias::new("id")).eq(document))
        .take();
    connection.execute(&update).await?;
    let place = (new.id, document, number);
    insert_file(connection, place, new.label.as_deref(), &new.file, now()).await?;
    choose_newest(connection, document).await?;
    let changes = json!({ "Version Added": [history::NOTHING, new.id] });
    finish(change, (document, document), &changes).await?;
    start_for(change, document).await?;
    Ok(true)
}

/// A new, a renamed and a deleted version start the workflows for changed documents. A note
/// does not.
pub(crate) async fn start_for(change: &mut Change<'_>, document: i64) -> Result<(), Error> {
    let this = these(change.connection.system(), &[document]);
    start_later(change.connection, this).await
}

/// What every change of a version or a note needs: the entry of the history, the
/// time of the change, the message to the open browsers and the search. The
/// entry belongs to the second number, which is the document or a version.
pub(crate) async fn finish(
    change: &mut Change<'_>,
    (document, file): (i64, i64),
    changes: &Value,
) -> Result<(), Error> {
    history::record(change, UPDATE, document, file, changes).await?;
    let this = these(change.connection.system(), &[document]);
    touch(change.connection, this.clone()).await?;
    search::update_later(change.connection, this).await
}

/// Looks whether [`add_version`] would work now. This saves the work.
pub(crate) async fn check_target(
    connection: &mut Connection,
    actor: &Actor,
    document: i64,
) -> Result<(), Error> {
    if main_document(connection, document).await? != document {
        return Err(Error::NotFound);
    }
    require(connection, actor, Access::Change, document).await
}

impl Archive {
    /// The document that gets a new version, if the actor may add one now.
    /// `file` is the document or one of its versions.
    pub async fn document_for_version(&self, actor: &Actor, file: i64) -> Result<i64, Error> {
        actor.require(Right::To(Action::Add, Kind::Document))?;
        let mut connection = self.database().connection().await?;
        let document = main_document(&mut connection, file).await?;
        require(&mut connection, actor, Access::Change, document).await?;
        Ok(document)
    }

    /// Whether the actor may change this version. A request asks before it reads
    /// what the client sent.
    pub async fn check_version(&self, actor: &Actor, file: i64, version: i64) -> Result<(), Error> {
        let mut connection = self.database().connection().await?;
        actor.require(Right::To(Action::Change, Kind::Document))?;
        let document = main_document(&mut connection, file).await?;
        require(&mut connection, actor, Access::Change, document).await?;
        version_of(&mut connection, document, version)
            .await
            .map(drop)
    }

    /// Gives a version another label, or none. It can also be the first file.
    /// `file` is the document or one of its versions.
    pub async fn label_version(
        &self,
        actor: &Actor,
        file: i64,
        version: i64,
        new_label: Option<&str>,
    ) -> Result<Version, Error> {
        actor.require(Right::To(Action::Change, Kind::Document))?;
        let new_label = checked_label(new_label)?;
        let changed = repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let document = hold(&mut transaction, actor, Access::Change, file).await?;
            let mut found = version_of(&mut transaction, document, version).await?;
            if found.version_label != new_label {
                let update = Query::update()
                    .table(Alias::new(FILES))
                    .value(Alias::new("version_label"), new_label.clone())
                    .and_where(Expr::col(Alias::new("id")).eq(version))
                    .take();
                transaction.execute(&update).await?;
                let changes = json!({ "Version Label": [found.version_label, new_label] });
                let mut change = self.change(&mut transaction, actor);
                finish(&mut change, (document, document), &changes).await?;
                start_for(&mut change, document).await?;
                transaction.commit().await?;
                found.version_label.clone_from(&new_label);
            }
            Ok(found)
        });
        let changed = changed.await?;
        self.ring();
        Ok(changed)
    }

    /// Moves one version to the trash, and returns the ID of the newest one that
    /// remains. The first file goes only with its document. `file` is the
    /// document or one of its versions.
    pub async fn move_version_to_trash(
        &self,
        actor: &Actor,
        file: i64,
        version: i64,
    ) -> Result<i64, Error> {
        actor.require(Right::To(Action::Delete, Kind::Document))?;
        let newest = repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let document = hold(&mut transaction, actor, Access::Delete, file).await?;
            version_of(&mut transaction, document, version).await?;
            if version == document {
                let problem = Text::FirstFileStays;
                return Err(Problems::one(Problems::WHOLE, problem).into());
            }
            let update = Query::update()
                .table(Alias::new(FILES))
                .value(Alias::new("deleted_at"), now())
                .and_where(Expr::col(Alias::new("id")).eq(version))
                .take();
            transaction.execute(&update).await?;
            let newest = choose_newest(&mut transaction, document).await?;
            let changes = json!({ "Version Deleted": [history::NOTHING, version] });
            let mut change = self.change(&mut transaction, actor);
            finish(&mut change, (document, document), &changes).await?;
            start_for(&mut change, document).await?;
            transaction.commit().await?;
            Ok(newest)
        });
        let newest = newest.await?;
        self.ring();
        Ok(newest)
    }
}
