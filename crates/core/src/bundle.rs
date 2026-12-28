//! Bundles: share links to a ZIP file with several documents.
//!
//! The queue makes the ZIP file, see [`packing`], and it stays the same until
//! somebody orders a new one. An order has a number, so a task that others have
//! overtaken throws its file away.
//!
//! A ready file is a snapshot. The creator needs access when packing it.
//! Permanent deletion invalidates the snapshot in the same transaction.
//!
//! A ZIP file that no bundle has anymore has a note in the database, and
//! `trash/bundles.rs` removes it. Its name has the public address in it, so no line
//! of the log has the name.

pub(crate) mod packing;

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{
    Alias, Condition, Expr, ExprTrait, Func, JoinType, OnConflict, Order as Direction, Query,
    SelectStatement,
};
use depaper_database::{Connection, DatePart, FromRow};
use depaper_tasks::{NewTask, Trigger, add_all};
use depaper_texts::Text;
use serde_json::Value;

use crate::access::column;
use crate::document::parts::FILES;
use crate::label::lock_these;
use crate::object::{lock_rows, one, plain, repeated, visible};
use crate::random::random_word;
use crate::share_link::{SLUG_LENGTH, names_of};
use crate::{
    Access, Action, Actor, Archive, Column, Error, Filter, Found, Kind, LinkDetails, LinkState,
    LinkTime, LinkedFile, Object, Offsets, Order, Problems, Reading, Right, Visited, now,
};

const BUNDLES: &str = "depaper_share_link_bundles";

pub(crate) const MEMBERS: &str = "depaper_share_link_bundle_documents";

/// The notes about ZIP files that have to go.
pub(crate) const UNFINISHED: &str = "depaper_unfinished_bundle_files";

const MICROSECONDS_OF_DAY: i64 = 24 * 60 * 60 * 1_000_000;

/// How many rows one statement writes.
const ROWS_AT_ONCE: usize = 500;

/// How much of the address the name of the download has.
const SHOWN_OF_SLUG: usize = 12;

/// What the queue has done for a bundle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundleStatus {
    Pending,
    Processing,
    Ready,
    Failed,
}

impl BundleStatus {
    pub const ALL: [Self; 4] = [Self::Pending, Self::Processing, Self::Ready, Self::Failed];

    pub fn name(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Processing => "processing",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }
}

/// A word that nobody knows can only come from an old installation. A new order
/// helps then.
impl From<String> for BundleStatus {
    fn from(name: String) -> Self {
        let mut all = Self::ALL.into_iter();
        all.find(|status| status.name() == name)
            .unwrap_or(Self::Failed)
    }
}

/// A new bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleInput {
    /// The IDs of documents, or of versions. A document gives its newest version,
    /// at the time of the packing.
    pub files: Vec<i64>,
    pub linked: LinkedFile,
    /// The link ends after these days.
    pub days: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct ShareLinkBundle {
    id: i64,
    pub slug: String,
    file_version: String,
    #[sqlx(try_from = "String")]
    pub status: BundleStatus,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub size_bytes: Option<i64>,
    pub built_at: Option<i64>,
    last_error: Option<String>,
    packing: i64,
    owner_id: Option<i64>,
    /// The documents, or the versions if a bundle always has the same one, without
    /// those in the trash.
    #[sqlx(skip)]
    pub documents: Vec<i64>,
    /// All members, including those currently in the trash.
    #[sqlx(skip)]
    pub document_count: usize,
    /// Only for a reader who asks for it.
    #[sqlx(skip)]
    pub details: Option<LinkDetails>,
}

impl ShareLinkBundle {
    pub const BY_CREATION: Order<Self> = Order::by("created_at");
    pub const BY_END: Order<Self> = Order::by_optional("expires_at");
    pub const BY_STATUS: Order<Self> = Order::by("status");

    /// `archive` or `original`.
    pub fn file_version(&self) -> &str {
        &self.file_version
    }

    /// Why the last packing failed: an object with `exception_type` and `message`.
    pub fn last_error(&self) -> Option<Value> {
        let error = self.last_error.as_deref()?;
        // A message copied from another installation may name private paths.
        if self.packing == 0 {
            if error == r#"{"exception_type":"QuarantinedBundle"}"# {
                return Some(serde_json::json!({
                    "bundle_id": self.id,
                    "exception_type": "QuarantinedBundle",
                    "message": "Depaper could not verify the old ZIP against the remaining documents. Review the documents and rebuild the ZIP to reopen this link.",
                }));
            }
            return Some(serde_json::json!({
                "bundle_id": self.id,
                "exception_type": "PackingError",
                "message": "The previous installation could not pack these documents. Try packing them again.",
            }));
        }
        serde_json::from_str(error).ok()
    }

    /// By a point in time in microseconds since 1970.
    pub fn at(time: LinkTime, range: impl std::ops::RangeBounds<i64>) -> Filter<Self> {
        Filter::time(time.column(), range)
    }

    /// By the month or the day of a point in time, in every year.
    pub fn at_part(time: LinkTime, part: DatePart, value: i64, offsets: Offsets) -> Filter<Self> {
        Filter::part_of_time(time.column(), part, value, offsets)
    }

    /// With one of these.
    pub fn with_status(status: Vec<BundleStatus>) -> Filter<Self> {
        let names: Vec<_> = status.into_iter().map(BundleStatus::name).collect();
        Filter::new(move |_, _| {
            let status = column(BUNDLES, "status");
            Condition::all().add(status.is_in(names.iter().copied()))
        })
    }

    /// With at least one of these documents or versions.
    pub fn with_documents(ids: Vec<i64>) -> Filter<Self> {
        Filter::new(move |_, system| {
            let mut members = shown_members();
            members
                .expr(column(MEMBERS, "bundle_id"))
                .and_where(system.id_in_set(shown_id(), &ids));
            Condition::all().add(column(BUNDLES, "id").in_subquery(members))
        })
    }
}

/// The ID that a client has given for a member.
fn shown_id() -> Expr {
    Func::coalesce([column(MEMBERS, "file_id"), column(MEMBERS, "document_id")]).into()
}

/// The members, including those in the trash.
fn all_members() -> SelectStatement {
    Query::select()
        .from(Alias::new(MEMBERS))
        .join(
            JoinType::InnerJoin,
            Alias::new(Kind::Document.place().table),
            Kind::Document
                .column("id")
                .eq(column(MEMBERS, "document_id")),
        )
        .join(
            JoinType::LeftJoin,
            Alias::new(FILES),
            column(FILES, "id").eq(column(MEMBERS, "file_id")),
        )
        .take()
}

fn shown_members() -> SelectStatement {
    all_members()
        .cond_where(Kind::Document.exists())
        .and_where(column(FILES, "deleted_at").is_null())
        .take()
}

impl Object for ShareLinkBundle {
    const KIND: Kind = Kind::ShareLinkBundle;
    /// Whether the reader wants [`LinkDetails`].
    type Details = bool;

    fn columns(_: &Actor) -> Vec<Column> {
        let stored = [
            "id",
            "slug",
            "file_version",
            "status",
            "created_at",
            "expires_at",
            "size_bytes",
            "built_at",
            "last_error",
            "packing",
            "owner_id",
        ];
        stored
            .map(|name| Column::stored(Self::KIND, name))
            .into_iter()
            .collect()
    }

    fn id(&self) -> i64 {
        self.id
    }

    async fn complete(
        connection: &mut Connection,
        reading: &Reading<'_, Self>,
        bundles: &mut [Self],
    ) -> Result<(), Error> {
        if bundles.is_empty() {
            return Ok(());
        }
        let ids: Vec<_> = bundles.iter().map(|bundle| bundle.id).collect();
        let system = connection.system();
        let members = all_members()
            .expr(column(MEMBERS, "bundle_id"))
            .expr_as(shown_id(), Alias::new("shown_id"))
            .expr(Func::coalesce([
                Kind::Document.column("deleted_at"),
                column(FILES, "deleted_at"),
            ]))
            .and_where(system.id_in_set(column(MEMBERS, "bundle_id"), &ids))
            .order_by(
                (Alias::new(MEMBERS), Alias::new("bundle_id")),
                Direction::Asc,
            )
            .order_by(
                (Alias::new(MEMBERS), Alias::new("position")),
                Direction::Asc,
            )
            .take();
        let members: Vec<(i64, i64, Option<i64>)> = connection.fetch_all(&members).await?;
        let mut documents: BTreeMap<i64, (usize, Vec<i64>)> = BTreeMap::new();
        for (bundle, document, deleted) in members {
            let (count, shown) = documents.entry(bundle).or_default();
            *count += 1;
            if deleted.is_none() {
                shown.push(document);
            }
        }
        for bundle in &mut *bundles {
            (bundle.document_count, bundle.documents) =
                documents.remove(&bundle.id).unwrap_or_default();
        }
        if !reading.details {
            return Ok(());
        }
        let reader = reading.actor;
        let creators = bundles.iter().filter_map(|bundle| bundle.owner_id);
        let names = names_of(connection, reader, creators).await?;
        for bundle in bundles {
            let state = match bundle.status {
                _ if bundle.has_ended() => LinkState::Expired,
                BundleStatus::Pending | BundleStatus::Processing => LinkState::Waiting,
                BundleStatus::Ready => LinkState::Works,
                BundleStatus::Failed => LinkState::Failed,
            };
            let creator = bundle.owner_id;
            bundle.details = Some(LinkDetails {
                state,
                creator: creator.and_then(|id| Some((id, names.get(&id)?.clone()))),
                // Nobody else sees a bundle.
                can_be_deleted: reader.may(Right::To(Action::Delete, Self::KIND)),
            });
        }
        Ok(())
    }
}

impl ShareLinkBundle {
    fn has_ended(&self) -> bool {
        has_ended(self.expires_at)
    }
}

fn has_ended(end: Option<i64>) -> bool {
    end.is_some_and(|end| end <= now())
}

/// The ZIP file of a bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedFile {
    /// For the log, because the path has the address in it.
    pub bundle: i64,
    /// Below [`Folder::ShareLinkBundles`](depaper_storage::Folder::ShareLinkBundles).
    pub path: String,
    /// A file with another size is not this one.
    pub size: Option<u64>,
    /// A snapshot must be verified before clients may download it.
    pub checksum: String,
    /// Identifies this packing even when a later file reuses its name.
    pub packing: i64,
    /// For the visitor.
    pub name: String,
}

impl PackedFile {
    /// After opening the file, check that the address still authorizes this exact packing.
    pub fn is_current(&self, visit: &Visited) -> bool {
        matches!(visit, Visited::Packed(current) if current == self)
    }
}

/// An order for the queue: the bundle, and the number of the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Job {
    bundle: i64,
    packing: i64,
}

/// The rows of a bundle that a change needs.
#[derive(Clone, Debug, FromRow)]
struct Held {
    id: i64,
    slug: String,
    file_version: String,
    #[sqlx(try_from = "String")]
    status: BundleStatus,
    packing: i64,
    file_path: Option<String>,
    file_checksum: Option<String>,
    packed_files: Option<String>,
    owner_id: Option<i64>,
}

impl Held {
    // The old installation still owns packing zero, even after verification.
    fn own_file(&self) -> Option<(String, String)> {
        if self.packing == 0 {
            return None;
        }
        self.file_path.clone().zip(self.file_checksum.clone())
    }

    /// The order that the bundle has now.
    fn job(&self) -> Job {
        Job {
            bundle: self.id,
            packing: self.packing,
        }
    }
}

/// A replacement starts again at packing zero. An older worker must
/// finish before an import can reuse one of its numbers.
pub(crate) async fn packing_any(connection: &mut Connection, ids: &[i64]) -> Result<bool, Error> {
    if ids.is_empty() {
        return Ok(false);
    }
    let active = packing::open_jobs(connection).await?;
    let active: std::collections::HashSet<_> = active.iter().map(|job| job.bundle).collect();
    Ok(ids.iter().any(|id| active.contains(id)))
}

/// Nobody else changes these bundles until the end of the transaction.
async fn hold(connection: &mut Connection, ids: &[i64]) -> Result<Vec<Held>, Error> {
    let columns = [
        "id",
        "slug",
        "file_version",
        "status",
        "packing",
        "file_path",
        "file_checksum",
        "packed_files",
        "owner_id",
    ];
    let rows = Query::select()
        .columns(columns.map(Alias::new))
        .from(Alias::new(BUNDLES))
        .take();
    lock_rows(connection, &rows, ids).await
}

/// Writes down that these files of the media folder have to go.
async fn note_files(
    connection: &mut Connection,
    paths: impl IntoIterator<Item = (String, String)>,
) -> Result<(), Error> {
    let paths: Vec<_> = paths.into_iter().collect();
    for paths in paths.chunks(ROWS_AT_ONCE) {
        let mut note = Query::insert();
        note.into_table(Alias::new(UNFINISHED))
            .columns([Alias::new("path"), Alias::new("file_checksum")])
            .on_conflict(
                OnConflict::column(Alias::new("path"))
                    .do_nothing_on([Alias::new("path")])
                    .to_owned(),
            );
        for (path, checksum) in paths {
            note.values_panic([path.as_str().into(), checksum.as_str().into()]);
        }
        connection.execute(&note).await?;
    }
    Ok(())
}

/// Orders a new ZIP file for each of these bundles. From the commit on, nobody gets
/// the old one. The caller rings the bell of the queue after it.
pub(crate) async fn order(
    connection: &mut Connection,
    bundles: &[i64],
    trigger: Trigger,
) -> Result<(), Error> {
    let held = hold(connection, bundles).await?;
    if held.is_empty() {
        return Ok(());
    }
    let old_files = held.iter().filter_map(Held::own_file);
    note_files(connection, old_files).await?;
    let ids: Vec<_> = held.iter().map(|bundle| bundle.id).collect();
    let packing = || Alias::new("packing");
    let update = Query::update()
        .table(Alias::new(BUNDLES))
        .value(Alias::new("status"), BundleStatus::Pending.name())
        .value(packing(), Expr::col(packing()).add(1))
        .value(Alias::new("size_bytes"), Option::<i64>::None)
        .value(Alias::new("built_at"), Option::<i64>::None)
        .value(Alias::new("last_error"), Option::<String>::None)
        .value(Alias::new("file_path"), Option::<String>::None)
        .value(Alias::new("file_checksum"), Option::<String>::None)
        .value(Alias::new("packed_files"), Option::<String>::None)
        .and_where(
            connection
                .system()
                .id_in_set(Expr::col(Alias::new("id")), &ids),
        )
        .take();
    connection.execute(&update).await?;
    let tasks: Vec<_> = held
        .iter()
        .map(|bundle| {
            let job = Job {
                bundle: bundle.id,
                packing: bundle.packing + 1,
            };
            NewTask {
                kind: depaper_tasks::Kind::BuildShareLink,
                trigger,
                // The task has no owner. Only the bundle shows private details.
                owner: None,
                input: serde_json::Map::new(),
                private_input: Some(job.to_json()),
            }
        })
        .collect();
    Ok(add_all(connection, &tasks).await?)
}

/// Invalidate snapshots only on permanent removal. A join can pin a newer
/// version, so find all bundles of the document. Failed bundles, including
/// quarantined ones, require an explicit rebuild.
pub(crate) async fn order_with(
    connection: &mut Connection,
    documents: &[i64],
    versions: &[i64],
) -> Result<(), Error> {
    let ids = containing(connection, documents).await?;
    let held = hold(connection, &ids).await?;
    if held.is_empty() {
        return Ok(());
    }
    // A join can pin a later version of the same document. Deleting
    // that pin drops the membership row. Without the row, no later
    // purge of the packed version could find this snapshot.
    let removing = connection
        .system()
        .id_in_set(column(MEMBERS, "file_id"), versions);
    let pins = Query::select()
        .distinct()
        .column(Alias::new("bundle_id"))
        .from(Alias::new(MEMBERS))
        .and_where(removing)
        .take();
    let pins: Vec<(i64,)> = connection.fetch_all(&pins).await?;
    let pins: BTreeSet<_> = pins.into_iter().map(|(id,)| id).collect();
    let removed: BTreeSet<_> = versions.iter().copied().collect();
    let active = held.into_iter().filter(|bundle| {
        // A data-only restore can leave the old file unverified. Only the
        // creator can request a new snapshot while the old one is blocked.
        if bundle.status == BundleStatus::Failed
            || (bundle.packing == 0 && bundle.file_checksum.is_none())
        {
            return false;
        }
        if pins.contains(&bundle.id) {
            return true;
        }
        // A newer, unshared version can be removed without replacing a
        // snapshot that never contained it. In doubt invalidate the ZIP.
        let packed = bundle
            .packed_files
            .as_deref()
            .and_then(|value| serde_json::from_str::<Vec<i64>>(value).ok());
        packed.is_none_or(|files| files.is_empty() || files.iter().any(|id| removed.contains(id)))
    });
    let ids: Vec<_> = active.map(|bundle| bundle.id).collect();
    order(connection, &ids, Trigger::System).await
}

/// A worker may already have the old document IDs but still need to read their
/// files. A join pins the versions before the current file changes. Invalidate
/// that worker in the same transaction. A completed ZIP keeps its snapshot.
pub(crate) async fn before_join(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<(), Error> {
    let ids = containing(connection, documents).await?;
    let held = hold(connection, &ids).await?;
    let running = held
        .into_iter()
        .filter(|bundle| bundle.status == BundleStatus::Processing && bundle.packing > 0);
    let ids: Vec<_> = running.map(|bundle| bundle.id).collect();
    order(connection, &ids, Trigger::System).await
}

async fn containing(connection: &mut Connection, documents: &[i64]) -> Result<Vec<i64>, Error> {
    let system = connection.system();
    let bundles = Query::select()
        .distinct()
        .column(Alias::new("bundle_id"))
        .from(Alias::new(MEMBERS))
        .and_where(system.id_in_set(column(MEMBERS, "document_id"), documents))
        .take();
    let bundles: Vec<(i64,)> = connection.fetch_all(&bundles).await?;
    Ok(bundles.into_iter().map(|(id,)| id).collect())
}

/// The documents of these files that the actor can see. A document or version in
/// the trash is missing.
async fn documents_of(
    connection: &mut Connection,
    actor: &Actor,
    files: &[i64],
) -> Result<BTreeMap<i64, i64>, Error> {
    let documents = Query::select()
        .exprs(["id", "document_id"].map(|name| column(FILES, name)))
        .from(Alias::new(FILES))
        .inner_join(
            Alias::new(Kind::Document.place().table),
            Kind::Document.column("id").eq(column(FILES, "document_id")),
        )
        .and_where(connection.system().id_in_set(column(FILES, "id"), files))
        .and_where(column(FILES, "deleted_at").is_null())
        .cond_where(Kind::Document.exists())
        .cond_where(actor.condition(Access::See, Kind::Document))
        .take();
    let documents: Vec<(i64, i64)> = connection.fetch_all(&documents).await?;
    Ok(documents.into_iter().collect())
}

impl Archive {
    /// Makes a bundle of documents that the actor can see, and orders its ZIP file.
    pub async fn create_share_link_bundle(
        &self,
        actor: &Actor,
        input: &BundleInput,
    ) -> Result<Found<ShareLinkBundle>, Error> {
        actor.require(Right::To(Action::Add, Kind::ShareLinkBundle))?;
        actor.require(Right::To(Action::View, Kind::Document))?;
        if input.files.is_empty() {
            return Err(Problems::one("document_ids", Text::NoDocuments).into());
        }
        let mut different = BTreeSet::new();
        if let Some(id) = input.files.iter().find(|id| !different.insert(**id)) {
            return Err(Problems::one("document_ids", Text::DocumentTwice { id: *id }).into());
        }
        let created = repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let connection = &mut *transaction;
            let documents = documents_of(connection, actor, &input.files).await?;
            // Nobody removes one of them for good from here on.
            let held: Vec<_> = documents.into_values().collect();
            lock_these(connection, &held).await?;
            let documents = documents_of(connection, actor, &input.files).await?;
            let is_missing = |id: &&i64| !documents.contains_key(id);
            if let Some(id) = input.files.iter().find(is_missing) {
                let kind = Kind::Document.code();
                let problem = Text::MissingObject { kind, id: *id };
                return Err(Problems::one("document_ids", problem).into());
            }
            let created_at = now();
            let end = input.days.map(|days| {
                let length = days.saturating_mul(MICROSECONDS_OF_DAY);
                created_at.saturating_add(length)
            });
            let values = [
                ("slug", random_word(SLUG_LENGTH)?.into()),
                ("file_version", input.linked.name().into()),
                ("created_at", created_at.into()),
                ("expires_at", end.into()),
                ("status", BundleStatus::Pending.name().into()),
                ("owner_id", actor.user_id().into()),
            ];
            let (columns, values): (Vec<_>, Vec<Expr>) = values.into_iter().unzip();
            let insert = Query::insert()
                .into_table(Alias::new(BUNDLES))
                .columns(columns.into_iter().map(Alias::new))
                .values_panic(values)
                .take();
            let id = connection.insert(&insert).await?;
            let members: Vec<_> = (0_i64..).zip(&input.files).collect();
            for members in members.chunks(ROWS_AT_ONCE) {
                let mut insert = Query::insert();
                insert
                    .into_table(Alias::new(MEMBERS))
                    .columns(["bundle_id", "position", "document_id", "file_id"].map(Alias::new));
                for (position, file) in members {
                    let document = documents[file];
                    let version = (**file != document).then_some(**file);
                    insert.values_panic([
                        id.into(),
                        (*position).into(),
                        document.into(),
                        version.into(),
                    ]);
                }
                connection.execute(&insert).await?;
            }
            order(connection, &[id], Trigger::Manual).await?;
            // Also for a user who may not view bundles. Without the address, it
            // would be of no use.
            let bundle = visible::<ShareLinkBundle>(actor);
            let bundle = one(connection, &plain(actor), id, bundle).await?;
            transaction.commit().await?;
            Ok(bundle)
        });
        let created = created.await?;
        self.task_bell().ring();
        Ok(created)
    }

    /// Orders a new ZIP file, with the present versions and names. The old one goes.
    pub async fn pack_share_link_bundle(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<Found<ShareLinkBundle>, Error> {
        actor.require(Right::To(Action::Add, Kind::ShareLinkBundle))?;
        let ordered = repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let connection = &mut *transaction;
            let held = hold(connection, &[id]).await?;
            let own = visible::<ShareLinkBundle>(actor);
            one::<ShareLinkBundle>(connection, &plain(actor), id, own.clone()).await?;
            if held
                .iter()
                .any(|held| held.status == BundleStatus::Processing)
            {
                return Err(Problems::one("status", Text::BundleInWork).into());
            }
            // An order that waits already packs the documents as they are then.
            let jobs = packing::open_jobs(connection).await?;
            let waits = held
                .iter()
                .any(|held| held.status == BundleStatus::Pending && jobs.contains(&held.job()));
            if !waits {
                order(connection, &[id], Trigger::Manual).await?;
            }
            let bundle = one(connection, &plain(actor), id, own).await?;
            transaction.commit().await?;
            Ok(bundle)
        });
        let ordered = ordered.await?;
        self.task_bell().ring();
        Ok(ordered)
    }

    /// Ends the link. The ZIP file goes with [`Trash::remove_bundle_files`].
    ///
    /// [`Trash::remove_bundle_files`]: crate::Trash::remove_bundle_files
    pub async fn delete_share_link_bundle(&self, actor: &Actor, id: i64) -> Result<(), Error> {
        actor.require(Right::To(Action::Delete, Kind::ShareLinkBundle))?;
        repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let connection = &mut *transaction;
            let held = hold(connection, &[id]).await?;
            let own = visible::<ShareLinkBundle>(actor);
            one::<ShareLinkBundle>(connection, &plain(actor), id, own).await?;
            remove(connection, held).await?;
            transaction.commit().await?;
            Ok(())
        })
        .await
    }

    /// Removes the bundles whose links have ended, and returns their number. The ZIP
    /// files go as after a deletion.
    pub async fn remove_expired_bundles(&self) -> Result<usize, Error> {
        let expired = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(BUNDLES))
            .and_where(Expr::col(Alias::new("expires_at")).lte(now()))
            .take();
        let mut connection = self.database().connection().await?;
        let expired: Vec<(i64,)> = connection.fetch_all(&expired).await?;
        drop(connection);
        let expired: Vec<_> = expired.into_iter().map(|(id,)| id).collect();
        let mut count = 0;
        for ids in expired.chunks(ROWS_AT_ONCE) {
            count += repeated(|| async {
                let mut transaction = self.database().begin().await?;
                let held = hold(&mut transaction, ids).await?;
                let count = held.len();
                remove(&mut transaction, held).await?;
                transaction.commit().await?;
                Ok::<_, Error>(count)
            })
            .await?;
        }
        Ok(count)
    }

    /// Orders a ZIP file for each bundle that waits for one without a task. After
    /// the takeover of an old installation, nobody else goes on with its bundles.
    pub async fn order_waiting_bundles(&self) -> Result<(), Error> {
        let count = repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let waits = [BundleStatus::Pending, BundleStatus::Processing];
            let waiting = Query::select()
                .column(Alias::new("id"))
                .from(Alias::new(BUNDLES))
                .and_where(Expr::col(Alias::new("packing")).gt(0))
                .and_where(Expr::col(Alias::new("status")).is_in(waits.map(BundleStatus::name)))
                .take();
            let waiting: Vec<(i64,)> = transaction.fetch_all(&waiting).await?;
            let waiting: Vec<_> = waiting.into_iter().map(|(id,)| id).collect();
            if waiting.is_empty() {
                return Ok::<_, Error>(0);
            }
            // A task can end between the two looks. Then its bundle is ready, or has
            // a new task.
            let held = hold(&mut transaction, &waiting).await?;
            let jobs = packing::open_jobs(&mut transaction).await?;
            let forgotten = held.iter().filter(|bundle| {
                bundle.packing > 0
                    && waits.contains(&bundle.status)
                    && !jobs.contains(&bundle.job())
            });
            let forgotten: Vec<_> = forgotten.map(|bundle| bundle.id).collect();
            order(&mut transaction, &forgotten, Trigger::System).await?;
            transaction.commit().await?;
            Ok(forgotten.len())
        });
        let count = count.await?;
        if count > 0 {
            let bundles = depaper_database::counted(count, "bundle");
            tracing::info!("{bundles} of share links had no file yet, and the queue packs it now");
            self.task_bell().ring();
        }
        Ok(())
    }

    /// What somebody without an account gets with the address of a bundle.
    pub(crate) async fn visit_bundle(
        &self,
        connection: &mut Connection,
        slug: &str,
    ) -> Result<Visited, Error> {
        #[derive(FromRow)]
        struct Visit {
            id: i64,
            packing: i64,
            #[sqlx(try_from = "String")]
            status: BundleStatus,
            expires_at: Option<i64>,
            size_bytes: Option<i64>,
            file_path: Option<String>,
            file_checksum: Option<String>,
        }
        let columns = [
            "id",
            "status",
            "expires_at",
            "packing",
            "size_bytes",
            "file_path",
            "file_checksum",
        ];
        let lookup = Query::select()
            .columns(columns.map(Alias::new))
            .from(Alias::new(BUNDLES))
            .and_where(Expr::col(Alias::new("slug")).eq(slug))
            .take();
        let Some(bundle) = connection.fetch_optional::<Visit>(&lookup).await? else {
            return Ok(Visited::Nothing);
        };
        if has_ended(bundle.expires_at) {
            return Ok(Visited::Expired);
        }
        Ok(
            match (bundle.status, bundle.file_path.zip(bundle.file_checksum)) {
                (BundleStatus::Pending | BundleStatus::Processing, _) => Visited::NotReady,
                (BundleStatus::Ready, Some((path, checksum))) => Visited::Packed(PackedFile {
                    bundle: bundle.id,
                    path,
                    checksum,
                    packing: bundle.packing,
                    size: bundle.size_bytes.and_then(|size| size.try_into().ok()),
                    name: format!(
                        "paperless-share-{}.zip",
                        slug.chars().take(SHOWN_OF_SLUG).collect::<String>()
                    ),
                }),
                (BundleStatus::Ready | BundleStatus::Failed, _) => Visited::Failed,
            },
        )
    }
}

/// Removes these bundles, and writes notes about their files.
async fn remove(connection: &mut Connection, bundles: Vec<Held>) -> Result<(), Error> {
    if bundles.is_empty() {
        return Ok(());
    }
    let ids: Vec<_> = bundles.iter().map(|bundle| bundle.id).collect();
    let files = bundles.iter().filter_map(Held::own_file);
    note_files(connection, files).await?;
    // The members go with them.
    let delete = Query::delete()
        .from_table(Alias::new(BUNDLES))
        .and_where(
            connection
                .system()
                .id_in_set(Expr::col(Alias::new("id")), &ids),
        )
        .take();
    connection.execute(&delete).await?;
    Ok(())
}
