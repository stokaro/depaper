//! What the search index has to learn. A change of the database and its entry
//! here happen together, so a stop of the server between them loses nothing.
//! `docs/documents.md` explains how the index uses the entries.

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Query, SelectStatement};

use crate::Error;

/// Notes that the index has to read these documents again, or to forget them if
/// they are gone. The query has their IDs in its only column.
pub(crate) async fn update_later(
    connection: &mut Connection,
    documents: SelectStatement,
) -> Result<(), Error> {
    let insert = Query::insert()
        .into_table(Alias::new("depaper_search_updates"))
        .columns([Alias::new("document_id")])
        .select_from(documents)
        .expect("the query has one column")
        .take();
    connection.execute(&insert).await?;
    Ok(())
}
