use sea_query::{Iden, Query};
use sqlx::FromRow;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{Database, Error};

#[derive(Iden)]
enum DepaperInstallation {
    Table,
    Id,
    Uuid,
    CreatedAt,
    CreatedByVersion,
}

/// What Depaper knows about this installation since its first start.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Installation {
    pub uuid: String,
    /// Microseconds since 1970-01-01 UTC.
    pub created_at: i64,
    pub created_by_version: String,
}

/// Reads the row that the first start wrote.
pub async fn installation(database: &Database) -> Result<Option<Installation>, Error> {
    let statement = Query::select()
        .columns([
            DepaperInstallation::Uuid,
            DepaperInstallation::CreatedAt,
            DepaperInstallation::CreatedByVersion,
        ])
        .from(DepaperInstallation::Table)
        .take();
    database
        .connection()
        .await?
        .fetch_optional(&statement)
        .await
}

/// Writes the row if it does not exist. The caller holds the setup lock.
pub(crate) async fn register(database: &Database, version: &str) -> Result<(), Error> {
    if installation(database).await?.is_some() {
        return Ok(());
    }
    let created_at = i64::try_from(OffsetDateTime::now_utc().unix_timestamp_nanos() / 1000)
        .expect("the clock shows a year before 292000");
    let statement = Query::insert()
        .into_table(DepaperInstallation::Table)
        .columns([
            DepaperInstallation::Id,
            DepaperInstallation::Uuid,
            DepaperInstallation::CreatedAt,
            DepaperInstallation::CreatedByVersion,
        ])
        .values_panic([
            1_i64.into(),
            Uuid::new_v4().to_string().into(),
            created_at.into(),
            version.into(),
        ])
        .take();
    database.connection().await?.execute(&statement).await?;
    Ok(())
}
