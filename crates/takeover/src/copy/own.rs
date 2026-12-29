//! What an export of Depaper says beside the fields of the old database, see `docs/export.md`.

use std::collections::{HashMap, HashSet};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};

use super::Copy;
use crate::Error;
use crate::exported::EXTRAS;
use crate::old::{Kind, Version, expression};

impl Copy<'_, '_> {
    /// The numbers of the records with a value of this name, each with its value.
    async fn own_numbers(
        &mut self,
        model: &str,
        name: &str,
        kind: Kind,
    ) -> Result<HashMap<i64, i64>, Error> {
        if !self.is_own {
            return Ok(HashMap::new());
        }
        let sql = format!(
            "SELECT CAST(pk AS BIGINT), {} FROM {EXTRAS} \
             WHERE model = '{model}' AND name = '{name}' AND value IS NOT NULL",
            expression(self.old.system(), "value", kind)
        );
        let numbers: Vec<(i64, i64)> = self.old.all(sql).await?;
        Ok(numbers.into_iter().collect())
    }

    /// The accounts that nobody can sign in with. An old database does not say it, so then the
    /// answer is nothing.
    pub(super) async fn internal_users(&mut self) -> Result<Option<HashSet<i64>>, Error> {
        let users = self.own_numbers("auth.user", "is_internal", Kind::Int);
        let users = users.await?.into_iter();
        let users = users.filter(|(_, is_internal)| *is_internal != 0);
        let users = users.map(|(user, _)| user).collect();
        Ok(self.is_own.then_some(users))
    }

    /// The versions that were in the trash before their document.
    pub(super) async fn find_deleted_alone(&mut self, rows: &mut [Version]) -> Result<(), Error> {
        let alone = self.own_numbers("documents.document", "deleted_alone_at", Kind::Time);
        let alone = alone.await?;
        for row in rows {
            if let Some(time) = alone.get(&row.id) {
                (row.deleted_at, row.transaction_id) = (Some(*time), None);
            }
        }
        Ok(())
    }

    /// The highest number that a version of each document ever had.
    pub(super) async fn last_versions(&mut self) -> Result<HashMap<i64, i64>, Error> {
        self.own_numbers("documents.document", "last_version_number", Kind::Int)
            .await
    }

    /// Links to the first file use the same number as links to the document.
    pub(super) async fn links_to_first_file(&mut self) -> Result<HashSet<i64>, Error> {
        let links = self.own_numbers("documents.sharelink", "first_file", Kind::Int);
        let links = links.await?.into_iter();
        Ok(links
            .filter(|(_, first)| *first != 0)
            .map(|(id, _)| id)
            .collect())
    }

    /// The values that have a column of their own, and that no other step needs.
    pub(super) async fn own_values(&mut self) -> Result<(), Error> {
        let layouts = self.own_numbers("documents.document", "mail_layout", Kind::Int);
        let layouts = layouts.await?;
        let steps = self.own_numbers("mfa.authenticator", "last_used_step", Kind::Int);
        let steps = steps.await?;
        let mut factors = Vec::new();
        if !steps.is_empty() {
            let sql = "SELECT CAST(id AS BIGINT), CAST(user_id AS BIGINT), CAST(type AS TEXT) \
                       FROM mfa_authenticator";
            factors = self.old.all::<(i64, i64, String)>(sql.into()).await?;
        }
        if layouts.is_empty() && steps.is_empty() {
            return Ok(());
        }
        self.writer
            .change(async |transaction, _| {
                for (file, layout) in layouts {
                    let update = Query::update()
                        .table(Alias::new("depaper_document_files"))
                        .value(Alias::new("mail_layout"), layout)
                        .and_where(Expr::col(Alias::new("id")).eq(file))
                        .take();
                    transaction.execute(&update).await?;
                }
                for (id, user, kind) in factors {
                    let Some(step) = steps.get(&id) else { continue };
                    let update = Query::update()
                        .table(Alias::new("depaper_second_factors"))
                        .value(Alias::new("last_used_step"), *step)
                        .and_where(Expr::col(Alias::new("user_id")).eq(user))
                        .and_where(Expr::col(Alias::new("kind")).eq(kind))
                        .take();
                    transaction.execute(&update).await?;
                }
                Ok(())
            })
            .await
    }
}
