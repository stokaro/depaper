//! Share links: addresses that show one file to everybody who knows them,
//! without an account.
//!
//! A link acts for the user who made it, with the rights that this user has at
//! the moment of a visit. So it never gives more than its creator could open.
//! [`Creators::reader_for`] has this rule for all places that need it.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeBounds;

use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Func, Query};
use depaper_database::{Connection, DatePart, FromRow};
use depaper_storage::Folder;
use depaper_texts::Text;
use serde_json::json;

use crate::access::column;
use crate::document::StoredVersion;
use crate::document::parts::FILES;
use crate::document::stored::{is_lost, one_stored};
use crate::document::version::{hold, main_document, require_for_this};
use crate::history::{NOTHING, UPDATE, record};
use crate::label::lock_these;
use crate::object::{existing, one, plain, read, repeated, sort, visible};
use crate::random::random_word;
use crate::{
    Access, Action, Actor, Archive, Column, Error, Filter, Found, Kind, Object, Offsets, Order,
    PackedFile, Problems, Reading, Right, now,
};

/// The characters of an address, which nobody can guess.
pub(crate) const SLUG_LENGTH: usize = 50;

const LINKS: &str = "depaper_share_links";

/// Which file of the version a link sends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LinkedFile {
    /// The original takes its place in a version without an archive file.
    #[default]
    Archive,
    Original,
}

impl LinkedFile {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Archive => "archive",
            Self::Original => "original",
        }
    }
}

/// A new link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareLinkInput {
    /// The ID of a document, or of a version.
    pub file: i64,
    /// The document and its first file have the same ID. Only a link to the
    /// document itself follows uploads. Other versions always keep their file.
    pub pin_version: bool,
    pub linked: LinkedFile,
    pub expires_at: Option<i64>,
}

/// What a visit depends on.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
struct Link {
    id: i64,
    document_id: i64,
    file_id: Option<i64>,
    file_version: String,
    expires_at: Option<i64>,
    owner_id: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct ShareLink {
    #[sqlx(flatten)]
    link: Link,
    /// Empty if the reader cannot see the document.
    pub document_title: String,
    pub slug: String,
    pub created_at: i64,
    can_be_deleted: bool,
    /// Only for a reader who asks for it.
    #[sqlx(skip)]
    pub details: Option<LinkDetails>,
}

/// What a user has to know to take care of a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkDetails {
    pub state: LinkState,
    /// The ID and the name. It is nothing if the account is gone, or if the
    /// reader may not see it.
    pub creator: Option<(i64, String)>,
    /// Whether the reader may delete the link.
    pub can_be_deleted: bool,
}

/// Whether a visitor gets the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    Works,
    Expired,
    /// The account of the creator is gone or inactive, or it cannot open the
    /// document anymore. The link works again when this changes.
    CreatorWithoutRight,
    FileMissing,
    /// The ZIP file of a bundle is not ready yet.
    Waiting,
    /// There is no ZIP file for this bundle.
    Failed,
}

/// What is behind an address that a visitor opens.
#[derive(Debug)]
pub enum Visited {
    File(Box<SharedFile>),
    /// The ZIP file of a bundle.
    Packed(PackedFile),
    /// The bundle has no ZIP file yet.
    NotReady,
    /// The creator or an administrator can order a new ZIP file.
    Failed,
    Expired,
    /// There is no such link, or it does not work now. A visitor does not learn
    /// the difference.
    Nothing,
}

#[derive(Debug)]
pub struct SharedFile {
    /// The creator of the link. The answer to the visitor has only what this
    /// user can see.
    pub reader: Actor,
    pub version: StoredVersion,
    pub folder: Folder,
}

impl Link {
    const COLUMNS: [&'static str; 6] = [
        "id",
        "document_id",
        "file_id",
        "file_version",
        "expires_at",
        "owner_id",
    ];

    fn has_ended(&self) -> bool {
        self.expires_at.is_some_and(|end| end <= now())
    }

    fn folder(&self, has_archive_file: bool) -> Folder {
        match has_archive_file && self.file_version != LinkedFile::Original.name() {
            true => Folder::ArchiveFiles,
            false => Folder::Originals,
        }
    }
}

impl ShareLink {
    pub const BY_CREATION: Order<Self> = Order::by("created_at");
    pub const BY_END: Order<Self> = Order::by_optional("expires_at");
    /// A link of a hidden document is one of the last ones.
    pub const BY_TITLE: Order<Self> = Order::by_optional("title_sort");

    /// The document, or the version if the link always sends the same one.
    pub fn file(&self) -> i64 {
        self.link.file_id.unwrap_or(self.link.document_id)
    }

    /// The version a visitor gets, if uploads cannot change that choice.
    pub fn pinned_version(&self) -> Option<i64> {
        self.link.file_id
    }

    /// `archive` or `original`.
    pub fn file_version(&self) -> &str {
        &self.link.file_version
    }

    pub fn expires_at(&self) -> Option<i64> {
        self.link.expires_at
    }
}

/// A point in time of a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkTime {
    Creation,
    End,
}

impl LinkTime {
    pub(crate) fn column(self) -> &'static str {
        match self {
            Self::Creation => "created_at",
            Self::End => "expires_at",
        }
    }
}

impl ShareLink {
    /// By a point in time in microseconds since 1970.
    pub fn at(time: LinkTime, range: impl RangeBounds<i64>) -> Filter<Self> {
        Filter::time(time.column(), range)
    }

    /// By the month or the day of a point in time, in every year.
    pub fn at_part(time: LinkTime, part: DatePart, value: i64, offsets: Offsets) -> Filter<Self> {
        Filter::part_of_time(time.column(), part, value, offsets)
    }
}

/// A value of the document, if the reader can see it.
fn of_document(reader: &Actor, name: &'static str) -> Expr {
    let value = reader
        .visible(Kind::Document)
        .expr(Kind::Document.column(name))
        .and_where(Kind::Document.column("id").eq(column(LINKS, "document_id")))
        .take();
    value.into()
}

/// The links that the actor may delete: the own ones, and those of the documents
/// that the actor may change. So the owner of a document can end what others
/// have shared.
fn deletable(actor: &Actor) -> Condition {
    if !actor.may_ever(Access::Delete, Kind::ShareLink) {
        return Condition::all().add(Expr::val(1).eq(0));
    }
    let own = actor.condition(Access::Delete, Kind::ShareLink);
    if actor.limited_user().is_none() {
        return own;
    }
    let documents = actor
        .usable(Access::Change, Kind::Document)
        .expr(Kind::Document.column("id"))
        .take();
    let document = column(LINKS, "document_id");
    Condition::any()
        .add(own)
        .add(document.in_subquery(documents))
}

impl Object for ShareLink {
    const KIND: Kind = Kind::ShareLink;
    /// Whether the reader wants [`LinkDetails`].
    type Details = bool;

    fn columns(reader: &Actor) -> Vec<Column> {
        let stored = Link::COLUMNS.into_iter().chain(["slug", "created_at"]);
        let mut columns: Vec<_> = stored
            .map(|name| Column::stored(Self::KIND, name))
            .collect();
        let title = Func::coalesce([of_document(reader, "title"), Expr::val("")]);
        columns.push(Column::computed("document_title", title.into()));
        let can_be_deleted = Expr::case(deletable(reader), true).finally(false);
        columns.push(Column::computed("can_be_deleted", can_be_deleted.into()));
        columns
    }

    fn order_values(reader: &Actor) -> Vec<Column> {
        let title = of_document(reader, "title_sort");
        vec![Column::computed("title_sort", title)]
    }

    fn id(&self) -> i64 {
        self.link.id
    }

    async fn complete(
        connection: &mut Connection,
        reading: &Reading<'_, Self>,
        links: &mut [Self],
    ) -> Result<(), Error> {
        if !reading.details || links.is_empty() {
            return Ok(());
        }
        let rows = links.iter().map(|link| &link.link);
        let creators = Creators::read(connection, rows.clone()).await?;
        let missing = without_file(connection, rows).await?;
        let creators_of_links = links.iter().filter_map(|link| link.link.owner_id);
        let names = names_of(connection, reading.actor, creators_of_links).await?;
        for link in links {
            let state = match &link.link {
                row if row.has_ended() => LinkState::Expired,
                row if creators.reader_for(row).is_none() => LinkState::CreatorWithoutRight,
                row if missing.contains(&row.id) => LinkState::FileMissing,
                _ => LinkState::Works,
            };
            let creator = link.link.owner_id;
            link.details = Some(LinkDetails {
                state,
                creator: creator.and_then(|id| Some((id, names.get(&id)?.clone()))),
                can_be_deleted: link.can_be_deleted,
            });
        }
        Ok(())
    }
}

/// The creators of links with the rights that they have now.
struct Creators {
    actors: BTreeMap<i64, Actor>,
    /// A creator and a document that this creator cannot open.
    hidden: BTreeSet<(i64, i64)>,
}

impl Creators {
    async fn read(
        connection: &mut Connection,
        links: impl Iterator<Item = &Link>,
    ) -> Result<Self, Error> {
        let mut documents: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
        for link in links {
            if let Some(creator) = link.owner_id {
                let of_creator = documents.entry(creator).or_default();
                of_creator.insert(link.document_id);
            }
        }
        let (mut actors, mut hidden) = (BTreeMap::new(), BTreeSet::new());
        for (creator, documents) in documents {
            let Some(actor) = Actor::of_user(connection, creator).await? else {
                continue;
            };
            let unknown = actor.unknown(connection, Kind::Document, documents).await?;
            hidden.extend(unknown.into_iter().map(|document| (creator, document)));
            actors.insert(creator, actor);
        }
        Ok(Self { actors, hidden })
    }

    /// The user whose rights a visitor of the link has. Without one, the link
    /// does not work: the account is gone or inactive, or it cannot open the
    /// document now.
    fn reader_for(&self, link: &Link) -> Option<&Actor> {
        let actor = self.actors.get(&link.owner_id?)?;
        let is_hidden = self.hidden.contains(&(link.owner_id?, link.document_id));
        (!is_hidden).then_some(actor)
    }
}

/// The links whose file was not in the media folder when Depaper looked for it.
async fn without_file(
    connection: &mut Connection,
    links: impl Iterator<Item = &Link>,
) -> Result<BTreeSet<i64>, Error> {
    #[derive(FromRow)]
    struct Sent {
        id: i64,
        has_archive_file: bool,
        lost_files: String,
    }
    let links: BTreeMap<_, _> = links.map(|link| (link.id, link)).collect();
    let ids: Vec<_> = links.keys().copied().collect();
    let sent = Func::coalesce([
        column(LINKS, "file_id"),
        Kind::Document.column("current_file_id"),
    ]);
    let has_archive_file = Expr::case(column(FILES, "archive_path").is_not_null(), true);
    let rows = Query::select()
        .expr(column(LINKS, "id"))
        .expr_as(
            has_archive_file.finally(false),
            Alias::new("has_archive_file"),
        )
        .expr(column(FILES, "lost_files"))
        .from(Alias::new(LINKS))
        .inner_join(
            Alias::new(Kind::Document.place().table),
            Kind::Document.column("id").eq(column(LINKS, "document_id")),
        )
        .inner_join(Alias::new(FILES), column(FILES, "id").eq(Expr::from(sent)))
        .and_where(connection.system().id_in_set(column(LINKS, "id"), &ids))
        .and_where(column(FILES, "lost_files").is_not_null())
        .take();
    let rows: Vec<Sent> = connection.fetch_all(&rows).await?;
    let missing = rows.into_iter().filter(|row| {
        let link = links.get(&row.id);
        link.is_some_and(|link| is_lost(&row.lost_files, link.folder(row.has_archive_file)))
    });
    Ok(missing.map(|row| row.id).collect())
}

/// The names of the creators that the reader may see, as for the authors of
/// notes.
pub(crate) async fn names_of(
    connection: &mut Connection,
    reader: &Actor,
    creators: impl Iterator<Item = i64>,
) -> Result<BTreeMap<i64, String>, Error> {
    let sees_users = reader.may(Right::To(Action::View, Kind::User));
    let creators = creators.filter(|id| sees_users || reader.user_id() == Some(*id));
    let creators: Vec<_> = BTreeSet::from_iter(creators).into_iter().collect();
    let names = Query::select()
        .exprs(["id", "username"].map(|name| Kind::User.column(name)))
        .from(Alias::new(Kind::User.place().table))
        .cond_where(Kind::User.exists())
        .and_where(
            connection
                .system()
                .id_in_set(Kind::User.column("id"), &creators),
        )
        .take();
    let names: Vec<(i64, String)> = connection.fetch_all(&names).await?;
    Ok(names.into_iter().collect())
}

/// No address has other characters, also none of an old installation, and a database can
/// refuse some of them.
fn is_slug(slug: &str) -> bool {
    slug.len() <= SLUG_LENGTH && slug.bytes().all(|byte| byte.is_ascii_graphic())
}

impl Archive {
    /// The links of a document that have not ended, the newest first. Everybody
    /// who may change the document sees the links of all users here, to know
    /// who can read it. For the ID of a version, they are the links that always
    /// send this version.
    pub async fn share_links_of(
        &self,
        actor: &Actor,
        file: i64,
        with_details: bool,
    ) -> Result<Vec<Found<ShareLink>>, Error> {
        actor.require(Right::To(Action::View, Kind::ShareLink))?;
        actor.require(Right::To(Action::View, Kind::Document))?;
        let mut connection = self.database().connection().await?;
        let document = main_document(&mut connection, file).await?;
        require_for_this(&mut connection, actor, Access::Change, document).await?;
        let end = || column(LINKS, "expires_at");
        let mut links = existing::<ShareLink>();
        links
            .and_where(match file == document {
                true => column(LINKS, "document_id").eq(document),
                false => column(LINKS, "file_id").eq(file),
            })
            .and_where(end().is_null().or(end().gt(now())));
        let newest = [ShareLink::BY_CREATION.descending()];
        sort(&mut connection, &mut links, actor, &newest).await?;
        let reading = Reading {
            details: with_details,
            ..plain(actor)
        };
        read(&mut connection, &reading, links).await
    }

    /// Makes a link to a document that the actor can see. The history has it
    /// without its address, because whoever reads the history could open the
    /// file with it.
    pub async fn create_share_link(
        &self,
        actor: &Actor,
        input: &ShareLinkInput,
    ) -> Result<Found<ShareLink>, Error> {
        actor.require(Right::To(Action::Add, Kind::ShareLink))?;
        let file = input.file;
        repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let document = hold(&mut transaction, actor, Access::See, file).await;
            let document = document.map_err(|error| match error {
                Error::NotFound => {
                    let kind = Kind::Document.code();
                    Problems::one("document", Text::MissingObject { kind, id: file }).into()
                }
                error => error,
            })?;
            let pinned = input.pin_version || file != document;
            let values = [
                ("document_id", document.into()),
                ("file_id", pinned.then_some(file).into()),
                ("slug", random_word(SLUG_LENGTH)?.into()),
                ("file_version", input.linked.name().into()),
                ("created_at", now().into()),
                ("expires_at", input.expires_at.into()),
                ("owner_id", actor.user_id().into()),
            ];
            let (columns, values): (Vec<_>, Vec<Expr>) = values.into_iter().unzip();
            let insert = Query::insert()
                .into_table(Alias::new(LINKS))
                .columns(columns.into_iter().map(Alias::new))
                .values_panic(values)
                .take();
            let id = transaction.insert(&insert).await?;
            let changes = json!({ "Share Link Added": [NOTHING, id] });
            let mut change = self.change(&mut transaction, actor);
            record(&mut change, UPDATE, document, file, &changes).await?;
            // Also for a user who may not view links. Without the address, the
            // link would be of no use.
            let link = visible::<ShareLink>(actor);
            let link = one(&mut transaction, &plain(actor), id, link).await?;
            transaction.commit().await?;
            Ok(link)
        })
        .await
    }

    /// Deletes a link. For somebody who can neither see it nor change its document,
    /// there is no such link.
    pub async fn delete_share_link(&self, actor: &Actor, id: i64) -> Result<(), Error> {
        actor.require(Right::To(Action::Delete, Kind::ShareLink))?;
        repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let mut link = Query::select()
                .exprs(Link::COLUMNS.map(|name| column(LINKS, name)))
                .from(Alias::new(LINKS))
                .cond_where(Kind::ShareLink.exists())
                .cond_where(deletable(actor))
                .and_where(column(LINKS, "id").eq(id))
                .take();
            let found: Option<Link> = transaction.fetch_optional(&link).await?;
            let document = found.ok_or(Error::NotFound)?.document_id;
            // Documents come before everything about them.
            lock_these(&mut transaction, &[document]).await?;
            link.and_where(column(LINKS, "document_id").eq(document));
            let found: Option<Link> = transaction.fetch_optional(&link).await?;
            let link = found.ok_or(Error::NotFound)?;
            let delete = Query::delete()
                .from_table(Alias::new(LINKS))
                .and_where(Expr::col(Alias::new("id")).eq(id))
                .take();
            if transaction.execute(&delete).await? == 0 {
                return Err(Error::NotFound);
            }
            let file = link.file_id.unwrap_or(document);
            let changes = json!({ "Share Link Deleted": [id, NOTHING] });
            let mut change = self.change(&mut transaction, actor);
            record(&mut change, UPDATE, document, file, &changes).await?;
            transaction.commit().await?;
            Ok(())
        })
        .await
    }

    /// What somebody without an account gets with this address. A look changes
    /// nothing, because programs open the links in messages before a person
    /// does.
    pub async fn visit_share_link(&self, slug: &str) -> Result<Visited, Error> {
        if !is_slug(slug) {
            return Ok(Visited::Nothing);
        }
        let mut connection = self.database().connection().await?;
        let link = Query::select()
            .exprs(Link::COLUMNS.map(|name| column(LINKS, name)))
            .from(Alias::new(LINKS))
            .cond_where(Kind::ShareLink.exists())
            .and_where(column(LINKS, "slug").eq(slug))
            .take();
        let Some(link) = connection.fetch_optional::<Link>(&link).await? else {
            return self.visit_bundle(&mut connection, slug).await;
        };
        if link.has_ended() {
            return Ok(Visited::Expired);
        }
        let creators = Creators::read(&mut connection, [&link].into_iter()).await?;
        let Some(reader) = creators.reader_for(&link) else {
            return Ok(Visited::Nothing);
        };
        let of_document = Kind::Document.column("id").eq(link.document_id);
        let this = column(FILES, "id").eq(match link.file_id {
            Some(file) => Expr::val(file),
            None => Kind::Document.column("current_file_id"),
        });
        let version = one_stored(&mut connection, reader, of_document.and(this)).await;
        let version = match version {
            Err(Error::NotFound) => return Ok(Visited::Nothing),
            version => version?,
        };
        Ok(Visited::File(Box::new(SharedFile {
            reader: reader.clone(),
            folder: link.folder(version.archive().is_some()),
            version,
        })))
    }

    /// Count unexpired single-document links and those blocked by creator permissions.
    /// A ready ZIP stays available independently of its creator's current permissions.
    pub async fn stopped_share_links(&self) -> Result<(usize, usize), Error> {
        let mut connection = self.database().connection().await?;
        let end = || column(LINKS, "expires_at");
        let links = Query::select()
            .exprs(Link::COLUMNS.map(|name| column(LINKS, name)))
            .from(Alias::new(LINKS))
            .cond_where(Kind::ShareLink.exists())
            .and_where(end().is_null().or(end().gt(now())))
            .take();
        let links: Vec<Link> = connection.fetch_all(&links).await?;
        let creators = Creators::read(&mut connection, links.iter()).await?;
        let stopped = links
            .iter()
            .filter(|link| creators.reader_for(link).is_none());
        Ok((stopped.count(), links.len()))
    }
}
