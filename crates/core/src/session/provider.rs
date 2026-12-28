//! A browser visiting a provider must be able to come back to another
//! server of the archive. There may be no user yet. The cookie by itself
//! opens no session, and only one callback may take the saved request.

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use serde_json::json;

use super::{Purpose, SECOND_STEP};
use crate::random::random_text;
use crate::secret::{Place, SEALED};
use crate::{Archive, Error, Secret, now};

const TABLE: &str = "depaper_provider_sign_ins";

fn place(hash: &str, expires: i64) -> Place {
    Place::new(TABLE, 0, "details", &[json!(hash), json!(expires)])
}

pub(super) async fn discard_expired(connection: &mut Connection) -> Result<(), Error> {
    let old = Query::delete()
        .from_table(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("expires_at")).lte(now()))
        .take();
    connection.execute(&old).await?;
    Ok(())
}

impl Archive {
    /// Remember the private details for a provider visit and return the random
    /// value for the browser. The challenge identifies the provider and request.
    pub async fn start_provider_step(
        &self,
        challenge: &str,
        details: &Secret,
    ) -> Result<String, Error> {
        let cookie = random_text()?;
        let hash = self.key_hash(&cookie, Purpose::Provider { challenge });
        let mut connection = self.database().writer().await?;
        // The schedule that cleans up sessions can be off.
        discard_expired(&mut connection).await?;
        self.save_provider_step(&mut connection, hash, details)
            .await?;
        Ok(cookie)
    }

    pub(super) async fn save_provider_step(
        &self,
        connection: &mut Connection,
        hash: String,
        details: &Secret,
    ) -> Result<(), Error> {
        let expires = now() + i64::try_from(SECOND_STEP.as_micros()).expect("ten minutes fit");
        let sealed = self.seal()?.close(details, &place(&hash, expires))?;
        let insert = Query::insert()
            .into_table(Alias::new(TABLE))
            .columns(["key_hash", "details", "expires_at"].map(Alias::new))
            .values_panic([hash.into(), sealed.into(), expires.into()])
            .take();
        connection.execute(&insert).await?;
        Ok(())
    }

    /// Take and forget a request. Another server may read the same row
    /// before the delete. Only the server that deleted it can proceed.
    pub async fn take_provider_step(
        &self,
        cookie: &str,
        challenge: &str,
    ) -> Result<Option<Secret>, Error> {
        let hash = self.key_hash(cookie, Purpose::Provider { challenge });
        let mut connection = self.database().writer().await?;
        self.consume_provider_step(&mut connection, hash).await
    }

    pub(super) async fn consume_provider_step(
        &self,
        connection: &mut Connection,
        hash: String,
    ) -> Result<Option<Secret>, Error> {
        let select = Query::select()
            .columns(["details", "expires_at"].map(Alias::new))
            .from(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("key_hash")).eq(&hash))
            .and_where(Expr::col(Alias::new("expires_at")).gt(now()))
            .take();
        let Some((details, expires)) = connection.fetch_optional::<(String, i64)>(&select).await?
        else {
            return Ok(None);
        };
        let remove = Query::delete()
            .from_table(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("key_hash")).eq(&hash))
            .and_where(Expr::col(Alias::new("expires_at")).gt(now()))
            .take();
        // These rows never come from a takeover. Only sealed data is valid.
        if connection.execute(&remove).await? != 1 || !details.starts_with(SEALED) {
            return Ok(None);
        }
        Ok(self.seal()?.open(&details, &place(&hash, expires)).ok())
    }
}
