//! The files of a document in the media folder, for everybody who sends them to
//! a client.

use depaper_database::FromRow;
use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Query};
use depaper_texts::Text;

use super::filter::Related;
use super::parts::FILES;
use crate::access::column;
use crate::{Access, Action, Actor, Archive, Date, Error, Kind, Right};

/// In bytes, because file systems count them.
const LONGEST_FILE_NAME: usize = 255;

/// The first file of a document or a newer version, with its place in the media
/// folder.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct StoredVersion {
    /// The number in all names without a stored one.
    pub id: i64,
    pub document_id: i64,
    pub mime_type: String,
    /// SHA-256 of the original.
    pub checksum: String,
    /// The name below the folder for originals, if it is not the default one.
    pub original_path: Option<String>,
    /// The name below the folder for archive files, if there is one.
    pub archive_path: Option<String>,
    pub archive_checksum: Option<String>,
    /// The last change of the document in microseconds since 1970.
    pub modified_at: i64,
    created: Date,
    title: String,
    /// Only for a reader who may see the correspondent.
    correspondent_name: Option<String>,
    has_hidden_name: bool,
}

impl StoredVersion {
    /// Whether the document has a label or an owner whose name the reader
    /// cannot see. The names in the media folder can contain it.
    pub fn has_hidden_name(&self) -> bool {
        self.has_hidden_name
    }

    /// The name for a client who saves the file. The extension can be empty.
    pub fn file_name(&self, extension: &str) -> String {
        let correspondent = self.correspondent_name.as_deref();
        file_name(self.created, correspondent, &self.title, extension)
    }
}

/// The date, the correspondent and the title, without the characters that a
/// file system does not allow.
pub(super) fn file_name(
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

/// The condition for a document with something whose name the reader cannot see.
fn hidden_names(reader: &Actor) -> Condition {
    let related = [
        Related::Correspondent,
        Related::DocumentType,
        Related::StoragePath,
        Related::Tag,
        Related::Owner,
    ];
    let hidden = related.map(|related| {
        let visible = reader
            .visible(related.kind())
            .expr(related.kind().column("id"))
            .take();
        let mut is_hidden = related.id().not_in_subquery(visible);
        if let (Related::Owner, Some(reader)) = (related, reader.user_id()) {
            is_hidden = is_hidden.and(related.id().ne(reader));
        }
        related.any(related.id().is_not_null().and(is_hidden))
    });
    hidden.into_iter().fold(Condition::any(), Condition::add)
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

        let mut found = files;
        match version {
            Some(version) => found
                .and_where(column(FILES, "id").eq(version))
                .and_where(column(FILES, "deleted_at").is_null()),
            None if id != document => found.and_where(column(FILES, "id").eq(id)),
            None => found.and_where(column(FILES, "id").eq(newest)),
        };
        found
            .and_where(Kind::Document.column("id").eq(document))
            .exprs(
                [
                    "id",
                    "document_id",
                    "mime_type",
                    "checksum",
                    "original_path",
                    "archive_path",
                    "archive_checksum",
                ]
                .map(|name| column(FILES, name)),
            )
            .exprs(["modified_at", "created", "title"].map(|name| Kind::Document.column(name)));
        let correspondent = actor
            .visible(Kind::Correspondent)
            .expr(Kind::Correspondent.column("name"))
            .and_where(
                Kind::Correspondent
                    .column("id")
                    .eq(Kind::Document.column("correspondent_id")),
            )
            .take();
        let has_hidden_name = Expr::case(hidden_names(actor), true).finally(false);
        found
            .expr_as(correspondent, Alias::new("correspondent_name"))
            .expr_as(has_hidden_name, Alias::new("has_hidden_name"));
        let found = connection.fetch_optional(&found).await?;
        found.ok_or(Error::NotFound)
    }
}
