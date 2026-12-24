use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_database::{Connection, FromRow};

use crate::access::column;
use crate::{Access, Action, Actor, Error, ImportStep, Kind, Right};

const FILES: &str = "depaper_document_files";
const DOCUMENTS: &str = "depaper_documents";

/// A document that has a file already. It can be hidden from the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub(super) struct Match {
    pub id: i64,
    pub is_in_trash: bool,
}

impl Match {
    /// The last message of an import that this document stops. That the document
    /// is in the trash is only for a reader who can see it.
    pub async fn step(
        self,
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

/// Looks for a file with this content among the originals and the archive files
/// of all versions, also in the trash. If several documents have it, the one
/// with the latest date is the result.
pub(super) async fn find(
    connection: &mut Connection,
    checksum: &str,
) -> Result<Option<Match>, Error> {
    let has_file = |name: &'static str| column(FILES, name).eq(checksum);
    let is_in_trash = column(DOCUMENTS, "deleted_at")
        .is_not_null()
        .or(column(FILES, "deleted_at").is_not_null());
    let found = Query::select()
        .expr(column(DOCUMENTS, "id"))
        .expr_as(
            Expr::case(is_in_trash, true).finally(false),
            Alias::new("is_in_trash"),
        )
        .from(Alias::new(FILES))
        .inner_join(
            Alias::new(DOCUMENTS),
            column(DOCUMENTS, "id").equals((Alias::new(FILES), Alias::new("document_id"))),
        )
        .and_where(has_file("checksum").or(has_file("archive_checksum")))
        .order_by_expr(column(DOCUMENTS, "created"), Order::Desc)
        .order_by_expr(column(DOCUMENTS, "id"), Order::Desc)
        .limit(1)
        .take();
    Ok(connection.fetch_optional(&found).await?)
}
