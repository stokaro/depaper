use sea_query::{Expr, ExprTrait};

use crate::System;

/// So many IDs are a plain list for MariaDB. From 1,000 on, it would make a
/// table of the list by itself.
const LONGEST_LIST: usize = 500;

impl System {
    /// The condition that a column has one of the given IDs, for a set of any
    /// size. The usual `is_in` binds each ID, and a statement can bind only
    /// 32,766 values on SQLite and 65,535 on the servers. This condition binds
    /// the whole set as one JSON text.
    ///
    /// MariaDB does not know how short this text is. So it reads a small table
    /// from its start to its end, and a statement that writes locks every row on
    /// the way and waits for the locks of others. It uses the index for a list.
    pub fn id_in_set(self, column: Expr, ids: &[i64]) -> Expr {
        if self == Self::MariaDb && ids.len() <= LONGEST_LIST {
            return column.is_in(ids.iter().copied());
        }
        let condition = match self {
            Self::Sqlite => "? IN (SELECT value FROM json_each(?))",
            Self::Postgres => {
                "$1 IN (SELECT value::bigint FROM json_array_elements_text($2::json))"
            }
            // MariaDB 10.11 reads the text again for each row that a statement
            // changes or deletes. DISTINCT makes it store the set once.
            Self::MariaDb => {
                "? IN (SELECT id FROM (SELECT DISTINCT id FROM \
                 JSON_TABLE(?, '$[*]' COLUMNS (id BIGINT PATH '$')) AS id_text) AS id_set)"
            }
        };
        let ids = serde_json::to_string(ids).expect("a list of numbers is valid JSON");
        Expr::cust_with_exprs(condition, [column, ids.into()])
    }
}
