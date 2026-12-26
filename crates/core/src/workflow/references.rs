use std::collections::BTreeMap;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, Order, Query};

use crate::Error;

/// The objects in the filters of a trigger, or those that an action assigns or removes.
/// The API has a field for each group of them.
///
/// These are only IDs. The reader can be somebody who does not see such an object. An
/// answer has its ID all the same: a client that sends the trigger back would remove a
/// filter that it does not know, and the workflow would act on more documents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct References(BTreeMap<String, Vec<i64>>);

impl References {
    /// The IDs in a field, in their order.
    pub fn all(&self, field: &str) -> Vec<i64> {
        self.0.get(field).cloned().unwrap_or_default()
    }

    /// The ID in a field that has one at most.
    pub fn one(&self, field: &str) -> Option<i64> {
        self.0.get(field)?.first().copied()
    }

    /// Reads them for several triggers or actions. `owner` is the column with the ID of
    /// the trigger or of the action.
    pub(super) async fn read(
        connection: &mut Connection,
        (table, owner): (&'static str, &'static str),
        ids: &[i64],
    ) -> Result<BTreeMap<i64, Self>, Error> {
        let of_these = connection
            .system()
            .id_in_set(Expr::col(Alias::new(owner)), ids);
        let rows = Query::select()
            .columns([owner, "role", "object_id"].map(Alias::new))
            .from(Alias::new(table))
            .and_where(of_these)
            .order_by(Alias::new("object_id"), Order::Asc)
            .take();
        let rows: Vec<(i64, String, i64)> = connection.fetch_all(&rows).await?;
        let mut references: BTreeMap<i64, Self> = BTreeMap::new();
        for (owner, field, object) in rows {
            let fields = &mut references.entry(owner).or_default().0;
            fields.entry(field).or_default().push(object);
        }
        Ok(references)
    }
}
