use sea_query::{Alias, Expr, ExprTrait, Iden, Query, SimpleExpr};
use sqlx::FromRow;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{Connection, Database, Error};

#[derive(Clone, Copy, Iden)]
enum DepaperInstallation {
    Table,
    Id,
    Uuid,
    CreatedAt,
    CreatedByVersion,
    Takeover,
    TakeoverAttempt,
    TakeoverStartedAt,
    TakeoverFinishedAt,
    TakeoverLastDocumentId,
    IgnoredOldAddedAt,
    OldInstallationSeen,
}

/// What Depaper knows about this installation since its first start.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Installation {
    pub uuid: String,
    /// Microseconds since 1970-01-01 UTC.
    pub created_at: i64,
    pub created_by_version: String,
    /// The mark about the takeover of an old database. Without a mark, Depaper
    /// began without an old database.
    #[sqlx(try_from = "Option<String>")]
    pub takeover: Takeover,
}

/// The mark about the takeover of an old database, see
/// docs/decisions/takeover.md.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takeover {
    /// Depaper began without an old database.
    None,
    /// The tables of Depaper are incomplete.
    Started,
    Finished,
    /// The user keeps the data of Depaper and does not want the old database.
    Declined,
}

impl Takeover {
    fn name(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Started => Some("started"),
            Self::Finished => Some("finished"),
            Self::Declined => Some("declined"),
        }
    }
}

impl TryFrom<Option<String>> for Takeover {
    type Error = String;

    fn try_from(name: Option<String>) -> Result<Self, String> {
        [Self::None, Self::Started, Self::Finished, Self::Declined]
            .into_iter()
            .find(|mark| mark.name() == name.as_deref())
            .ok_or_else(|| format!("unknown mark {name:?}"))
    }
}

/// One attempt to take an old database over. Another process can begin its own
/// attempt after this one lost the setup lock. Then this one must not write
/// anymore.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempt(String);

impl Attempt {
    /// Writes the mark "takeover started" with a new number. From now on, no
    /// other attempt can write.
    pub async fn begin(connection: &mut Connection) -> Result<Self, Error> {
        let number = Uuid::new_v4().to_string();
        mark(connection, Takeover::Started, Some(&number), Some(now())).await?;
        Ok(Self(number))
    }

    /// Every transaction of the takeover begins with this call. It fails when
    /// another attempt has begun. Otherwise a new attempt waits for the end of
    /// the transaction.
    pub async fn hold(&self, connection: &mut Connection) -> Result<(), Error> {
        let same = [(DepaperInstallation::TakeoverAttempt, self.0.as_str().into())];
        self.change(connection, same).await
    }

    /// Writes the mark "takeover finished".
    pub async fn finish(self, connection: &mut Connection) -> Result<(), Error> {
        let finished = Takeover::Finished.name();
        // Now there are only the documents of the old database. The last number
        // that Depaper gave can be higher, because it never goes back.
        let last_document = Query::select()
            .expr(Expr::col(Alias::new("id")).max())
            .from(Alias::new("depaper_document_files"))
            .take();
        let last_document = Expr::from(last_document).if_null(0);
        self.change(
            connection,
            [
                (DepaperInstallation::Takeover, finished.into()),
                (DepaperInstallation::TakeoverFinishedAt, now().into()),
                (DepaperInstallation::TakeoverLastDocumentId, last_document),
            ],
        )
        .await
    }

    async fn change(
        &self,
        connection: &mut Connection,
        values: impl IntoIterator<Item = (DepaperInstallation, SimpleExpr)>,
    ) -> Result<(), Error> {
        let statement = Query::update()
            .table(DepaperInstallation::Table)
            .values(values)
            .and_where(Expr::col(DepaperInstallation::TakeoverAttempt).eq(self.0.as_str()))
            .and_where(Expr::col(DepaperInstallation::Takeover).eq(Takeover::Started.name()))
            .take();
        match connection.execute(&statement).await? {
            0 => Err(Error::AttemptLost),
            _ => Ok(()),
        }
    }
}

impl Takeover {
    /// Writes that the user does not want the old database.
    pub async fn decline(connection: &mut Connection) -> Result<(), Error> {
        mark(connection, Self::Declined, None, None).await
    }
}

async fn mark(
    connection: &mut Connection,
    takeover: Takeover,
    attempt: Option<&str>,
    started_at: Option<i64>,
) -> Result<(), Error> {
    let statement = Query::update()
        .table(DepaperInstallation::Table)
        .values([
            (DepaperInstallation::Takeover, takeover.name().into()),
            (DepaperInstallation::TakeoverAttempt, attempt.into()),
            (DepaperInstallation::TakeoverStartedAt, started_at.into()),
            (DepaperInstallation::TakeoverFinishedAt, None::<i64>.into()),
            (
                DepaperInstallation::TakeoverLastDocumentId,
                None::<i64>.into(),
            ),
            (DepaperInstallation::IgnoredOldAddedAt, None::<i64>.into()),
            (
                DepaperInstallation::OldInstallationSeen,
                None::<String>.into(),
            ),
        ])
        .take();
    connection.execute(&statement).await?;
    Ok(())
}

/// Reads the row that the first start wrote.
pub async fn installation(database: &Database) -> Result<Option<Installation>, Error> {
    let statement = Query::select()
        .columns([
            DepaperInstallation::Uuid,
            DepaperInstallation::CreatedAt,
            DepaperInstallation::CreatedByVersion,
            DepaperInstallation::Takeover,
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
pub async fn register(connection: &mut Connection, version: &str) -> Result<(), Error> {
    let exists = Query::select()
        .column(DepaperInstallation::Id)
        .from(DepaperInstallation::Table)
        .take();
    if connection
        .fetch_optional::<(i64,)>(&exists)
        .await?
        .is_some()
    {
        return Ok(());
    }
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
            now().into(),
            version.into(),
        ])
        .take();
    connection.execute(&statement).await?;
    Ok(())
}

fn now() -> i64 {
    i64::try_from(OffsetDateTime::now_utc().unix_timestamp_nanos() / 1000)
        .expect("the clock shows a year before 292000")
}
