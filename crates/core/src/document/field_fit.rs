//! Asks a query for custom fields about a document that is not in the database yet, or
//! that has other values there.
//!
//! The condition of a query reads two tables. Here the statement brings its own rows under
//! the names of these tables, and each database takes them in place of the tables. So there
//! is only one way to answer a query, and a list and a workflow cannot disagree.

use depaper_database::sea_query::{
    Alias, CommonTableExpression, Expr, ExprTrait, Query, SelectStatement, UnionType, WithClause,
};
use depaper_database::{Connection, System};

use super::custom_field::{Definition, LINKS, columns, read_fields};
use super::field_query::FieldQuery;
use super::parts::VALUES;
use crate::{Actor, CustomValue, Date, Error, Kind};

/// The number of the document in the statement. No row of the tables counts here, so it
/// can be any number except for the one below.
const DOCUMENT: i64 = 1;

/// The number in a row that nothing asks for. It gives the columns their types, also if the
/// document has no values.
const NOTHING: i64 = 0;

impl FieldQuery {
    /// Whether the query finds a document with these values, by the ID of the field. `None`
    /// stands for a field without a value. `today` is for dates such as `-1 week`.
    ///
    /// # Errors
    ///
    /// A field of the query is gone, or its type does not fit anymore.
    pub async fn fits(
        &self,
        reader: &Actor,
        connection: &mut Connection,
        today: Date,
        values: &[(i64, Option<CustomValue>)],
    ) -> Result<bool, Error> {
        let condition = self.condition(reader, connection, today).await?;
        let ids: Vec<_> = values.iter().map(|(id, _)| *id).collect();
        let fields = read_fields(connection, &ids).await?;
        let mut rows = vec![value_row(NOTHING, None, None)];
        let mut links = vec![link_row(NOTHING, 0, 0)];
        for (id, value) in values {
            // A field that is gone has no rows either.
            let Some(field) = fields.get(id) else {
                continue;
            };
            rows.push(value_row(DOCUMENT, Some(field), value.as_ref()));
            if let Some(CustomValue::Documents(documents)) = value {
                links.extend(documents.iter().map(|to| link_row(DOCUMENT, *id, *to)));
            }
        }
        let system = connection.system();
        let tables = WithClause::new()
            .cte(table(system, VALUES, &VALUE_COLUMNS, rows))
            .cte(table(system, LINKS, &LINK_COLUMNS, links))
            .to_owned();
        let document = Query::select()
            .expr_as(Expr::val(DOCUMENT), Alias::new("id"))
            .take();
        let found = Query::select()
            .expr(Kind::Document.column("id"))
            .from_subquery(document, Alias::new(Kind::Document.place().table))
            .cond_where(condition)
            .take()
            .with(tables);
        let found: Option<(i64,)> = connection.fetch_optional(&found).await?;
        Ok(found.is_some())
    }
}

/// The columns that a condition can ask for.
const VALUE_COLUMNS: [&str; 9] = [
    "document_id",
    "field_id",
    "is_empty",
    "text_value",
    "text_fold",
    "text_sort",
    "number_value",
    "date_value",
    "boolean_value",
];
const LINK_COLUMNS: [&str; 3] = ["document_id", "field_id", "linked_document_id"];

fn value_row(
    document: i64,
    field: Option<&Definition>,
    value: Option<&CustomValue>,
) -> SelectStatement {
    let id = field.map_or(NOTHING, |field| field.id);
    let values = columns(field, value).map(|(_, value)| value);
    Query::select()
        .exprs([Expr::val(document), Expr::val(id)])
        .exprs(values)
        .take()
}

fn link_row(document: i64, field: i64, linked: i64) -> SelectStatement {
    let values = [document, field, linked].map(Expr::val);
    Query::select().exprs(values).take()
}

/// The rows under the name of a table.
fn table(
    system: System,
    name: &'static str,
    columns: &[&'static str],
    rows: Vec<SelectStatement>,
) -> CommonTableExpression {
    // MariaDB compares texts by the rules of their column. An empty part of the real table
    // brings these rules along. SQLite would take its name for the table that is defined
    // here, and has only one rule for texts.
    let first = Query::select()
        .columns(columns.iter().copied().map(Alias::new))
        .from(Alias::new(name))
        .and_where(Expr::val(1).eq(0))
        .take();
    let first = (system != System::Sqlite).then_some(first);
    let mut rows = first.into_iter().chain(rows);
    let mut all = rows.next().unwrap_or_default();
    for row in rows {
        all.union(UnionType::All, row);
    }
    CommonTableExpression::new()
        .table_name(Alias::new(name))
        .columns(columns.iter().copied().map(Alias::new))
        .query(all)
        .to_owned()
}
