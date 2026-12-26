//! A command that old installations with MariaDB know.

use clap::Args;

use crate::commands::{Maintenance, Work};

/// Do nothing, because Depaper reads both forms of a UUID in an old MariaDB database
#[derive(Args)]
pub struct ConvertUuids {}

impl Maintenance for ConvertUuids {
    const NAME: &'static str = "convert_mariadb_uuid";

    async fn run(self, _: Work<'_>) -> anyhow::Result<()> {
        tracing::info!(
            "there is nothing to convert: Depaper reads both forms of a UUID in a database of \
             paperless-ngx, and its own tables have no column of this type"
        );
        Ok(())
    }
}
