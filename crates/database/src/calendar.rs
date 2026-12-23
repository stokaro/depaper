//! Parts of dates. Each system has functions of its own for them.

use sea_query::Expr;

use crate::System;

/// A part of a date that comes back again and again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatePart {
    /// 1 to 12
    Month,
    /// The day of the month, from 1
    Day,
}

impl System {
    pub fn date_part(self, part: DatePart, date: Expr) -> Expr {
        let part = match (self, part) {
            (Self::Sqlite, DatePart::Month) => "CAST(strftime('%m', ?) AS INTEGER)",
            (Self::Sqlite, DatePart::Day) => "CAST(strftime('%d', ?) AS INTEGER)",
            (Self::Postgres, DatePart::Month) => "CAST(EXTRACT(MONTH FROM $1) AS BIGINT)",
            (Self::Postgres, DatePart::Day) => "CAST(EXTRACT(DAY FROM $1) AS BIGINT)",
            (Self::MariaDb, DatePart::Month) => "MONTH(?)",
            (Self::MariaDb, DatePart::Day) => "DAYOFMONTH(?)",
        };
        Expr::cust_with_exprs(part, [date])
    }

    /// The date in UTC of a point in time, given in microseconds since 1970.
    pub fn date_of(self, time: Expr) -> Expr {
        // The time can be a sum, so the division needs the parentheses.
        let date = match self {
            // SQLite rounds the parts of a second to milliseconds, and the end
            // of a day would be the next one. So only whole seconds count. The
            // division rounds towards 0, which is wrong before 1970.
            Self::Sqlite => {
                let date = "date(((?) - 999999 * ((?) < 0)) / 1000000, 'unixepoch')";
                return Expr::cust_with_exprs(date, [time.clone(), time]);
            }
            Self::Postgres => "CAST(to_timestamp(($1) / 1000000.0) AT TIME ZONE 'UTC' AS DATE)",
            Self::MariaDb => "DATE(TIMESTAMPADD(MICROSECOND, ?, '1970-01-01'))",
        };
        Expr::cust_with_exprs(date, [time])
    }

    /// The text of a date, for example `2026-12-31`.
    pub fn date_as_text(self, date: Expr) -> Expr {
        let text = match self {
            Self::Sqlite => "strftime('%Y-%m-%d', ?)",
            Self::Postgres => "to_char($1, 'YYYY-MM-DD')",
            Self::MariaDb => "DATE_FORMAT(?, '%Y-%m-%d')",
        };
        Expr::cust_with_exprs(text, [date])
    }

    /// The shortest text of a decimal number. A whole one has no point.
    pub fn number_as_text(self, number: Expr) -> Expr {
        match self {
            // SQLite writes 3 as 3.0.
            Self::Sqlite => Expr::cust_with_exprs(
                "CASE WHEN ? = CAST(? AS INTEGER) THEN CAST(CAST(? AS INTEGER) AS TEXT) \
                 ELSE CAST(? AS TEXT) END",
                [number.clone(), number.clone(), number.clone(), number],
            ),
            Self::Postgres => Expr::cust_with_exprs("CAST($1 AS TEXT)", [number]),
            Self::MariaDb => Expr::cust_with_exprs("CAST(? AS CHAR)", [number]),
        }
    }
}
