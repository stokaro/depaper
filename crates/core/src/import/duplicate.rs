use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_database::{Connection, FromRow};

use crate::Error;
use crate::access::column;

const FILES: &str = "depaper_document_files";
const DOCUMENTS: &str = "depaper_documents";

/// A document that has a file already. It can be hidden from the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub(super) struct Match {
    pub id: i64,
    pub is_in_trash: bool,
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
