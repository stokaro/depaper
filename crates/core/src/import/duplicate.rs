use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_database::{Connection, FromRow};
use depaper_storage::{Folder, MediaStore, default_name, extension};

use crate::access::column;
use crate::label::lock_these;
use crate::{Access, Action, Actor, Error, ImportStep, Kind, Right};

const FILES: &str = "depaper_document_files";
const DOCUMENTS: &str = "depaper_documents";

/// A document that should have a file with this content. It can be hidden from
/// the user.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub(super) struct Match {
    /// The ID of the document.
    pub id: i64,
    pub is_in_trash: bool,
    /// The first file or a newer version.
    pub file_id: i64,
    mime_type: String,
    /// Otherwise, its archive file has the content.
    is_original: bool,
    original_path: Option<String>,
    archive_path: Option<String>,
}

impl Match {
    /// The last message of an import that this document stops. That the document
    /// is in the trash is only for a reader who can see it.
    pub async fn step(
        &self,
        connection: &mut Connection,
        reader: &Actor,
    ) -> Result<ImportStep, Error> {
        if !self.is_in_trash || !reader.may(Right::To(Action::View, Kind::Document)) {
            return Ok(ImportStep::DocumentAlreadyExists);
        }
        let known = Query::select()
            .expr(column(DOCUMENTS, "id"))
            .from(Alias::new(DOCUMENTS))
            .and_where(column(DOCUMENTS, "id").eq(self.id))
            .cond_where(reader.condition(Access::See, Kind::Document))
            .take();
        Ok(match connection.fetch_optional::<(i64,)>(&known).await? {
            Some(_) => ImportStep::DocumentAlreadyExistsInTrash,
            None => ImportStep::DocumentAlreadyExists,
        })
    }
}

/// Looks for files with this content among the originals and the archive files
/// of all versions, also in the trash. The document with the latest date is the
/// first one.
///
/// The files can be lost, and then an upload brings the content back. So the
/// caller has to look at them.
pub(super) async fn find(connection: &mut Connection, checksum: &str) -> Result<Vec<Match>, Error> {
    let has_file = |name: &'static str| column(FILES, name).eq(checksum);
    let is_in_trash = column(DOCUMENTS, "deleted_at")
        .is_not_null()
        .or(column(FILES, "deleted_at").is_not_null());
    let columns = ["mime_type", "original_path", "archive_path"];
    let as_bool = |condition| Expr::case(condition, true).finally(false);
    let found = Query::select()
        .expr(column(DOCUMENTS, "id"))
        .expr_as(as_bool(is_in_trash), Alias::new("is_in_trash"))
        .expr_as(as_bool(has_file("checksum")), Alias::new("is_original"))
        .expr_as(column(FILES, "id"), Alias::new("file_id"))
        .exprs(columns.map(|name| column(FILES, name)))
        .from(Alias::new(FILES))
        .inner_join(
            Alias::new(DOCUMENTS),
            column(DOCUMENTS, "id").equals((Alias::new(FILES), Alias::new("document_id"))),
        )
        .and_where(has_file("checksum").or(has_file("archive_checksum")))
        .order_by_expr(column(DOCUMENTS, "created"), Order::Desc)
        .order_by_expr(column(DOCUMENTS, "id"), Order::Desc)
        .order_by_expr(column(FILES, "id"), Order::Desc)
        .take();
    Ok(connection.fetch_all(&found).await?)
}

impl Match {
    /// Whether nobody has removed the version for good. Nobody can do it then
    /// until the end of the transaction.
    pub async fn is_still_there(&self, connection: &mut Connection) -> Result<bool, Error> {
        lock_these(connection, &[self.id]).await?;
        let version = Query::select()
            .expr(column(FILES, "id"))
            .from(Alias::new(FILES))
            .and_where(column(FILES, "id").eq(self.file_id))
            .take();
        let version: Option<(i64,)> = connection.fetch_optional(&version).await?;
        Ok(version.is_some())
    }

    /// Where the file with the content should be.
    pub fn place(&self) -> Option<(Folder, String)> {
        if !self.is_original {
            return Some((Folder::ArchiveFiles, self.archive_path.clone()?));
        }
        let default = || default_name(self.file_id, &extension(&self.mime_type, false));
        let path = self.original_path.clone().unwrap_or_else(default);
        Some((Folder::Originals, path))
    }

    /// Whether the file is there with the right content. This reads all of it.
    pub fn has_content(&self, media: &MediaStore, checksum: &str) -> bool {
        self.place().is_some_and(|(folder, path)| {
            let content = media.verify(folder, &path, checksum);
            if let Err(error) = &content {
                tracing::warn!("a document does not count as a duplicate: {error}");
            }
            content.is_ok()
        })
    }

    /// Whether there is a file. This does not read it.
    pub fn has_file(&self, media: &MediaStore) -> bool {
        let place = self.place();
        place.is_some_and(|(folder, path)| media.identity(folder, &path).is_some())
    }
}
