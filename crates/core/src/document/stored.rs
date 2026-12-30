//! The files of a document in the media folder, for everybody who sends them to
//! a client.

use std::fs::Metadata;
use std::path::Path;

use depaper_database::sea_query::{
    Alias, Condition, Expr, ExprTrait, LockType, OnConflict, Order, Query, SelectStatement,
};
use depaper_database::{Connection, FromRow};
use depaper_storage::{
    Error as StorageError, Folder, Identity, LoadedFile, MediaStore, default_name, extension,
    thumbnail_name,
};
use depaper_texts::Text;

use super::Document;
use super::filter::Related;
use super::holders::old_data;
use super::parts::FILES;
use crate::access::column;
use crate::object::visible;
use crate::trash::coming_thumbnail;
use crate::{Access, Action, Actor, Archive, Date, Error, Kind, Right, moves};

pub(crate) const IDENTITIES: &str = "depaper_file_identities";

/// In bytes, because file systems count them.
const LONGEST_FILE_NAME: usize = 255;

/// The place of a file in the media folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    /// The name below its folder.
    At(Folder, String),
    /// Depaper has looked for the file and has not found it. Another file can
    /// be at the place, and nobody opens, moves or deletes it for this document.
    Lost,
}

/// Whether an open file is the right one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileCheck {
    Known,
    /// It has the right content, but somebody has copied it or put it back. With
    /// a note about it, nobody has to read it again.
    Copied(Identity),
    /// It is another one, and must not be sent.
    Other,
}

/// The first file of a document or a newer version, with its place in the media
/// folder.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct StoredVersion {
    /// The number in all names without a stored one.
    pub id: i64,
    pub document_id: i64,
    pub mime_type: String,
    /// For a mail: which pages its rule wants.
    pub mail_layout: Option<i32>,
    /// SHA-256 of the original.
    pub checksum: String,
    original_path: Option<String>,
    archive_path: Option<String>,
    pub archive_checksum: Option<String>,
    has_own_thumbnail: bool,
    has_followed_path: bool,
    lost_files: Option<String>,
    /// Only in an installation that has taken an old database over, or that
    /// began beside one.
    has_notes: bool,
    /// What the file system said about the files when Depaper saw them.
    original_identity: Option<String>,
    archive_identity: Option<String>,
    thumbnail_identity: Option<String>,
    thumbnail_checksum: Option<String>,
    /// The last change of the document in microseconds since 1970.
    pub modified_at: i64,
    /// The last time when files of the document got other names.
    moved_at: Option<i64>,
    created: Date,
    title: String,
    /// Only for a reader who may see the correspondent.
    correspondent_name: Option<String>,
    has_hidden_name: bool,
}

/// What must still match when an archive is ready to leave the server.
/// The name can reveal a hidden label or correspondent even if the actor
/// can still see the document itself.
#[derive(Debug, PartialEq, Eq, FromRow)]
pub struct DownloadVersion {
    document_id: i64,
    current_file_id: i64,
    modified_at: i64,
    moved_at: Option<i64>,
    has_followed_path: bool,
    has_hidden_name: bool,
    correspondent_name: Option<String>,
}

impl StoredVersion {
    pub fn for_download(&self) -> DownloadVersion {
        DownloadVersion {
            document_id: self.document_id,
            current_file_id: self.id,
            modified_at: self.modified_at,
            moved_at: self.moved_at,
            has_followed_path: self.has_followed_path,
            has_hidden_name: self.has_hidden_name,
            correspondent_name: self.correspondent_name.clone(),
        }
    }

    pub fn original(&self) -> Location {
        self.location(Folder::Originals, self.original_name())
    }

    /// The archive file, if the document has one.
    pub fn archive(&self) -> Option<Location> {
        let name = self.archive_path.clone()?;
        Some(self.location(Folder::ArchiveFiles, name))
    }

    pub(crate) fn original_name(&self) -> String {
        let default = || default_name(self.id, &extension(&self.mime_type, false));
        self.original_path.clone().unwrap_or_else(default)
    }

    /// The same for the archive file, if the document has one.
    pub(crate) fn archive_name(&self) -> Option<String> {
        self.archive_path.clone()
    }

    /// The place of the original below its folder, also of a lost one. It is
    /// empty for a reader with [`Self::has_hidden_name`].
    pub fn shown_original(&self) -> String {
        self.shown(self.original_name())
    }

    /// The same for the archive file, if the document has one.
    pub fn shown_archive(&self) -> Option<String> {
        self.archive_path.clone().map(|name| self.shown(name))
    }

    fn shown(&self, name: String) -> String {
        match self.has_hidden_name() {
            true => String::new(),
            false => name,
        }
    }

    /// The thumbnail. If Depaper has not made it, it can only be where
    /// paperless-ngx writes its own.
    pub fn thumbnail(&self) -> Location {
        let folder = match self.has_own_thumbnail {
            true => Folder::Thumbnails,
            false => Folder::OldThumbnails,
        };
        self.location(folder, thumbnail_name(self.id))
    }

    pub(crate) fn thumbnail_checksum(&self) -> Option<&str> {
        self.thumbnail_checksum.as_deref()
    }

    fn location(&self, folder: Folder, name: String) -> Location {
        let lost = self.lost_files.as_deref().unwrap_or_default();
        match is_lost(lost, folder) {
            true => Location::Lost,
            false => Location::At(folder, name),
        }
    }

    /// The names in the database, and since when the files have them. After a new
    /// reading, another archive file has the same name.
    pub(super) fn names(&self) -> [&Option<String>; 3] {
        [
            &self.original_path,
            &self.archive_path,
            &self.archive_checksum,
        ]
    }

    pub(super) fn moved_at(&self) -> Option<i64> {
        self.moved_at
    }

    /// Whether Depaper has seen this open file before. Then it is the right one,
    /// whatever name it has now.
    pub(super) fn knows(&self, folder: Folder, file: &Metadata) -> bool {
        let known = match folder {
            Folder::Originals => &self.original_identity,
            Folder::ArchiveFiles => &self.archive_identity,
            _ => &self.thumbnail_identity,
        };
        known.as_deref() == Some(Identity::of(file).as_str())
    }

    /// Whether this installation has seen an old one, see
    /// [`StoredVersion::check`].
    pub(super) fn has_notes(&self) -> bool {
        self.has_notes
    }

    /// Whether an open file is the right one. An old installation can work with
    /// the same media folder at any time, and give the place of a file to another
    /// document, whose readers are other people. So only the file that Depaper
    /// has seen before counts, or one with the same content.
    ///
    /// Without an old installation, nobody else writes there. Then a user can
    /// change a file by hand, as in the reference.
    ///
    /// A program that writes over the file later changes what a reader gets. A
    /// small file can be loaded first, see [`StoredVersion::check_loaded`].
    pub fn check(
        &self,
        media: &MediaStore,
        folder: Folder,
        path: &str,
        file: &Metadata,
    ) -> Result<FileCheck, StorageError> {
        self.judge(folder, file, |found| {
            let (read, content) = media.read_identity(folder, path)?;
            // Perhaps somebody puts the right one back at this moment.
            match read == *found && media.identity(folder, path).as_ref() == Some(found) {
                true => Ok(content),
                false => Err(media.changed(folder, path)),
            }
        })
    }

    /// The same for a file in the memory, which nobody can change anymore.
    pub fn check_loaded(&self, folder: Folder, file: &LoadedFile) -> FileCheck {
        let check = self.judge(folder, &file.metadata, |_| Ok(file.sha256.clone()));
        check.unwrap_or(FileCheck::Other)
    }

    fn judge(
        &self,
        folder: Folder,
        file: &Metadata,
        checksum_of: impl FnOnce(&Identity) -> Result<String, StorageError>,
    ) -> Result<FileCheck, StorageError> {
        let (known, checksum) = match folder {
            Folder::Originals => (&self.original_identity, Some(&self.checksum)),
            Folder::ArchiveFiles => (&self.archive_identity, self.archive_checksum.as_ref()),
            _ if file.len() == 0 => return Ok(FileCheck::Other),
            _ => (&self.thumbnail_identity, self.thumbnail_checksum.as_ref()),
        };
        let found = Identity::of(file);
        if !self.has_notes || known.as_deref() == Some(found.as_str()) {
            return Ok(FileCheck::Known);
        }
        let Some(checksum) = checksum else {
            return Ok(FileCheck::Other);
        };
        Ok(match checksum_of(&found)? == *checksum {
            true => FileCheck::Copied(found),
            false => FileCheck::Other,
        })
    }

    /// Whether the name in the media folder can contain something that the
    /// reader cannot see. A storage path or a custom field can put the name of
    /// anything into it, so this is false only for the owner of the document and
    /// superusers. It is true for the owner too if the document has a label with
    /// a hidden name, or if the files do not have the names of the present state
    /// yet. It is true for everybody if the name does not follow the document:
    /// the files could not move, or paperless-ngx has written the name after the
    /// takeover.
    pub fn has_hidden_name(&self) -> bool {
        self.has_hidden_name || self.has_followed_path
    }

    /// The name for a client who saves the original or the archive file.
    pub fn name_of(&self, folder: Folder) -> String {
        let path = match folder {
            Folder::ArchiveFiles => self.archive_name().unwrap_or_default(),
            _ => self.original_name(),
        };
        let extension = Path::new(&path).extension().unwrap_or_default();
        self.file_name(&extension.to_string_lossy())
    }

    /// The name for a client who saves the file. The extension can be empty.
    pub fn file_name(&self, extension: &str) -> String {
        let correspondent = self.correspondent_name.as_deref();
        file_name(self.created, correspondent, &self.title, extension)
    }
}

/// The name of a file in the notes about it.
fn part_in(folder: Folder) -> &'static str {
    match folder {
        Folder::Originals => "original",
        Folder::ArchiveFiles => "archive",
        _ => "thumbnail",
    }
}

/// Whether the notes about lost files name the one in this folder.
pub(crate) fn is_lost(lost_files: &str, folder: Folder) -> bool {
    lost_files.split(',').any(|part| part == part_in(folder))
}

/// The notes about lost files without the one in this folder.
pub(crate) fn without_lost(lost_files: Option<&str>, folder: Folder) -> Option<String> {
    let lost = lost_files.unwrap_or_default().split(',');
    let left: Vec<_> = lost
        .filter(|part| !part.is_empty() && *part != part_in(folder))
        .collect();
    (!left.is_empty()).then(|| left.join(","))
}

/// The date, the correspondent and the title, without the characters that a
/// file system does not allow.
pub(crate) fn file_name(
    created: Date,
    correspondent: Option<&str>,
    title: &str,
    extension: &str,
) -> String {
    let created = created.to_string();
    let parts = [&*created, correspondent.unwrap_or_default(), title];
    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    let is_bad = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
    let mut name = parts.join(" ").replace(is_bad, "-");
    let extension = match extension {
        "" => String::new(),
        extension => format!(".{extension}"),
    };
    let longest = LONGEST_FILE_NAME.saturating_sub(extension.len());
    name.truncate(name.floor_char_boundary(longest));
    name + &extension
}

/// The condition for [`StoredVersion::has_hidden_name`].
fn hidden_names(reader: &Actor) -> Condition {
    let mut others = Condition::any();
    if let (false, Some(user)) = (reader.is_superuser(), reader.user_id()) {
        let owner = || Kind::Document.column("owner_id");
        others = others.add(owner().is_null()).add(owner().ne(user));
        // The old names can have labels that the document does not have anymore.
        others = others.add(moves::is_open(Kind::Document.column("id")));
    }
    let related = [
        Related::Correspondent,
        Related::DocumentType,
        Related::StoragePath,
        Related::Tag,
    ];
    let hidden = related.map(|related| {
        let visible = reader
            .visible(related.kind())
            .expr(related.kind().column("id"))
            .take();
        let is_hidden = related.id().not_in_subquery(visible);
        related.any_here(related.id().is_not_null().and(is_hidden))
    });
    hidden.into_iter().fold(others, Condition::add)
}

#[tokio::test]
async fn a_file_lookup_checks_tag_pairs_by_document_id() {
    use depaper_database::sea_query::SqliteQueryBuilder;
    use sqlx::{AssertSqlSafe, Connection as _, SqliteConnection};

    let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
    // An absent tag stands in for one outside the visible set. The file
    // tests also exercise real owners and grants on each database.
    sqlx::raw_sql(
        "CREATE TABLE depaper_documents (id BIGINT PRIMARY KEY, correspondent_id BIGINT,
             document_type_id BIGINT, storage_path_id BIGINT);
         CREATE TABLE depaper_correspondents (id BIGINT PRIMARY KEY);
         CREATE TABLE depaper_document_types (id BIGINT PRIMARY KEY);
         CREATE TABLE depaper_storage_paths (id BIGINT PRIMARY KEY);
         CREATE TABLE depaper_tags (id BIGINT PRIMARY KEY);
         CREATE TABLE depaper_document_tags (document_id BIGINT NOT NULL, tag_id BIGINT NOT NULL,
             PRIMARY KEY (document_id, tag_id));
         CREATE INDEX depaper_document_tags_tag ON depaper_document_tags (tag_id, document_id);
         INSERT INTO depaper_documents (id) VALUES (1), (2), (3);
         INSERT INTO depaper_tags VALUES (10);
         INSERT INTO depaper_document_tags VALUES (1, 10), (2, 10), (2, 11);",
    )
    .execute(&mut db)
    .await
    .unwrap();
    for (id, expected) in [(1, false), (2, true), (3, false)] {
        let sql = Query::select()
            .expr(Expr::case(hidden_names(&Actor::system()), true).finally(false))
            .from(Alias::new("depaper_documents"))
            .and_where(Kind::Document.column("id").eq(id))
            .to_string(SqliteQueryBuilder);
        let hidden: bool = sqlx::query_scalar(AssertSqlSafe(sql.clone()))
            .fetch_one(&mut db)
            .await
            .unwrap();
        assert_eq!(hidden, expected, "document {id}");
        let plan: Vec<(i64, i64, i64, String)> =
            sqlx::query_as(AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
                .fetch_all(&mut db)
                .await
                .unwrap();
        assert!(
            plan.iter().any(|(_, _, _, line)| {
                line.starts_with("SEARCH depaper_document_tags ") && line.contains("document_id=?")
            }),
            "{plan:?}"
        );
    }
}

impl Archive {
    /// The files that a client gets for a document. `id` can also be the ID of
    /// a version, which counts then. `version` selects another one. Without
    /// both, it is the newest one.
    ///
    /// It also works for an entry in the trash, but only for a reader who sees
    /// this entry there. A document that the reader cannot see is `Forbidden`.
    pub async fn stored_version(
        &self,
        actor: &Actor,
        id: i64,
        version: Option<i64>,
    ) -> Result<StoredVersion, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        let mut connection = self.database().connection().await?;
        let documents = || Alias::new(Kind::Document.place().table);
        let files = Query::select()
            .from(Alias::new(FILES))
            .inner_join(
                documents(),
                column(FILES, "document_id").equals((documents(), Alias::new("id"))),
            )
            .take();

        let deleted = [
            column(FILES, "deleted_at"),
            Kind::Document.column("deleted_at"),
        ];
        let named = files
            .clone()
            .expr(column(FILES, "document_id"))
            .expr(Kind::Document.column("current_file_id"))
            .exprs(deleted)
            .and_where(column(FILES, "id").eq(id))
            .take();
        let named: Option<(i64, i64, Option<i64>, Option<i64>)> =
            connection.fetch_optional(&named).await?;
        let (document, newest, file_deleted_at, document_deleted_at) =
            named.ok_or(Error::NotFound)?;

        // The trash shows documents to their owner, and not to somebody with a
        // grant. That is also who may share a document.
        let access = match file_deleted_at.or(document_deleted_at) {
            Some(_) => Access::Share,
            None => Access::See,
        };
        let seen = Query::select()
            .expr(Kind::Document.column("id"))
            .from(documents())
            .and_where(Kind::Document.column("id").eq(document))
            .cond_where(actor.condition(access, Kind::Document))
            .take();
        let seen: Option<(i64,)> = connection.fetch_optional(&seen).await?;
        seen.ok_or(Error::Forbidden(Text::DocumentHidden))?;

        let this = match version {
            Some(version) => column(FILES, "id")
                .eq(version)
                .and(column(FILES, "deleted_at").is_null()),
            None if id != document => column(FILES, "id").eq(id),
            None => column(FILES, "id").eq(newest),
        };
        let this = this.and(Kind::Document.column("id").eq(document));
        one_stored(&mut connection, actor, this).await
    }

    /// The newest version of a document. It is nothing if the document is gone, or if
    /// the actor cannot see it.
    pub async fn newest_version(
        &self,
        actor: &Actor,
        document: i64,
    ) -> Result<Option<StoredVersion>, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        let newest = visible::<Document>(actor)
            .expr(Kind::Document.column("current_file_id"))
            .and_where(Kind::Document.column("id").eq(document))
            .take();
        let newest = stored(actor, column(FILES, "id").in_subquery(newest));
        let mut connection = self.database().connection().await?;
        Ok(connection.fetch_optional(&newest).await?)
    }

    /// Recheck the packed versions in one query, in document order.
    pub async fn check_download(
        &self,
        actor: &Actor,
        packed: &[DownloadVersion],
    ) -> Result<(), Error> {
        let actor = self.renewed(actor).await?;
        let kind = Kind::Document;
        actor.require(Right::To(Action::View, kind))?;
        let mut connection = self.database().connection().await?;
        let ids: Vec<_> = packed.iter().map(|one| one.document_id).collect();
        let wanted = connection.system().id_in_set(kind.column("id"), &ids);
        let hidden = Expr::case(hidden_names(&actor), true).finally(false);
        let current = visible::<Document>(&actor)
            .inner_join(
                Alias::new(FILES),
                kind.column("current_file_id").eq(column(FILES, "id")),
            )
            .expr_as(kind.column("id"), Alias::new("document_id"))
            .exprs(["current_file_id", "modified_at", "moved_at"].map(|name| kind.column(name)))
            .expr(column(FILES, "has_followed_path"))
            .expr_as(hidden, Alias::new("has_hidden_name"))
            .expr_as(correspondent(&actor), Alias::new("correspondent_name"))
            .and_where(column(FILES, "deleted_at").is_null())
            .and_where(wanted)
            .order_by_expr(kind.column("id"), Order::Asc)
            .take();
        let now: Vec<DownloadVersion> = connection.fetch_all(&current).await?;
        if now.len() != packed.len() {
            return Err(Error::Forbidden(Text::DocumentHidden));
        }
        if now != packed {
            return Err(Error::ChangedMeanwhile);
        }
        Ok(())
    }

    /// The same version as it is now, for whoever could see it a moment before.
    pub(crate) async fn stored_again(
        &self,
        actor: &Actor,
        version: &StoredVersion,
    ) -> Result<StoredVersion, Error> {
        let mut connection = self.database().connection().await?;
        let this = column(FILES, "id").eq(version.id);
        one_stored(&mut connection, actor, this).await
    }

    /// Whether this is the thumbnail that the version gets at this moment, see
    /// `trash/renewed.rs`. The database knows it a moment after it is at its place.
    pub async fn is_coming_thumbnail(
        &self,
        version: &StoredVersion,
        file: &LoadedFile,
    ) -> Result<bool, Error> {
        let mut connection = self.database().connection().await?;
        if let Some(coming) = coming_thumbnail(&mut connection, version.id).await? {
            return Ok(coming.checksum == file.sha256);
        }
        // Or it was written since somebody asked for the version.
        let known = Query::select()
            .column(Alias::new("thumbnail_checksum"))
            .from(Alias::new(IDENTITIES))
            .and_where(Expr::col(Alias::new("file_id")).eq(version.id))
            .take();
        let known: Option<(Option<String>,)> = connection.fetch_optional(&known).await?;
        Ok(known.is_some_and(|(known,)| known.as_ref() == Some(&file.sha256)))
    }

    /// Notes what a look at an open file has found. So nobody has to read all
    /// of it again for each request, and the next start names another file as
    /// lost.
    pub async fn note_check(
        &self,
        version: &StoredVersion,
        folder: Folder,
        check: &FileCheck,
    ) -> Result<(), Error> {
        let part = part_in(folder);
        match check {
            FileCheck::Copied(identity) => {
                let mut connection = self.database().writer().await?;
                let update = OnConflict::column(Alias::new("file_id"))
                    .update_column(Alias::new(part))
                    .to_owned();
                let note = Query::insert()
                    .into_table(Alias::new(IDENTITIES))
                    .columns(["file_id", part].map(Alias::new))
                    .values_panic([version.id.into(), identity.as_str().into()])
                    .on_conflict(update)
                    .take();
                connection.execute(&note).await?;
            }
            FileCheck::Other if version.has_notes => {
                // Two checks of the same version can start together. Keep the
                // losses the other check recorded while this one read the file.
                let mut transaction = self.database().begin().await?;
                let row = Query::select()
                    .from(Alias::new(FILES))
                    .column(Alias::new("lost_files"))
                    .and_where(Expr::col(Alias::new("id")).eq(version.id))
                    .lock(LockType::Update)
                    .take();
                let (lost,): (Option<String>,) = transaction.fetch_one(&row).await?;
                // Always in this order, as the start writes them.
                let lost = lost.as_deref().unwrap_or_default();
                let lost: Vec<_> = ["original", "archive", "thumbnail"]
                    .into_iter()
                    .filter(|name| *name == part || lost.split(',').any(|lost| lost == *name))
                    .collect();
                let note = Query::update()
                    .table(Alias::new(FILES))
                    .value(Alias::new("lost_files"), lost.join(","))
                    .value(Alias::new("loss_is_known"), false)
                    .and_where(Expr::col(Alias::new("id")).eq(version.id))
                    .take();
                transaction.execute(&note).await?;
                transaction.commit().await?;
            }
            FileCheck::Known | FileCheck::Other => {}
        }
        Ok(())
    }
}

pub(crate) async fn one_stored(
    connection: &mut Connection,
    actor: &Actor,
    this: Expr,
) -> Result<StoredVersion, Error> {
    let found = connection.fetch_optional(&stored(actor, this)).await?;
    found.ok_or(Error::NotFound)
}

/// The versions for which `this` is true.
fn stored(actor: &Actor, this: Expr) -> SelectStatement {
    let documents = Alias::new(Kind::Document.place().table);
    let mut found = Query::select()
        .from(Alias::new(FILES))
        .inner_join(
            documents.clone(),
            column(FILES, "document_id").equals((documents, Alias::new("id"))),
        )
        .and_where(this)
        .take();
    found.left_join(
        Alias::new(IDENTITIES),
        column(IDENTITIES, "file_id").equals((Alias::new(FILES), Alias::new("id"))),
    );
    for (name, alias) in [
        ("original", "original_identity"),
        ("archive", "archive_identity"),
        ("thumbnail", "thumbnail_identity"),
        ("thumbnail_checksum", "thumbnail_checksum"),
    ] {
        found.expr_as(column(IDENTITIES, name), Alias::new(alias));
    }
    found
        .exprs(
            [
                "id",
                "document_id",
                "mime_type",
                "mail_layout",
                "checksum",
                "original_path",
                "archive_path",
                "archive_checksum",
                "has_own_thumbnail",
                "has_followed_path",
                "lost_files",
            ]
            .map(|name| column(FILES, name)),
        )
        .exprs(
            ["modified_at", "moved_at", "created", "title"].map(|name| Kind::Document.column(name)),
        );
    let correspondent = correspondent(actor);
    let has_hidden_name = Expr::case(hidden_names(actor), true).finally(false);
    let has_notes = Expr::case(Expr::exists(old_data()), true).finally(false);
    found
        .expr_as(has_notes, Alias::new("has_notes"))
        .expr_as(correspondent, Alias::new("correspondent_name"))
        .expr_as(has_hidden_name, Alias::new("has_hidden_name"));
    found
}

fn correspondent(actor: &Actor) -> SelectStatement {
    actor
        .visible(Kind::Correspondent)
        .expr(Kind::Correspondent.column("name"))
        .and_where(
            Kind::Correspondent
                .column("id")
                .eq(Kind::Document.column("correspondent_id")),
        )
        .take()
}
