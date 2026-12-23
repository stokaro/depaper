//! Users who are signed in with a browser.

use std::time::Duration;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use ring::digest;

use crate::random::{hexadecimal, random_text};
use crate::{Actor, Archive, Error, now};

impl Archive {
    /// Starts a session and returns the value for the cookie. Nobody can read
    /// it from the database later. Call it after the sign-in is complete, with
    /// the code of the second factor.
    pub async fn start_session(&self, user: i64, age: Duration) -> Result<String, Error> {
        let key = random_text()?;
        let age = i64::try_from(age.as_micros()).unwrap_or(i64::MAX);
        let insert = Query::insert()
            .into_table(Alias::new("depaper_sessions"))
            .columns(["key_hash", "user_id", "created_at", "expires_at"].map(Alias::new))
            .values_panic([
                key_hash(&key).into(),
                user.into(),
                now().into(),
                now().saturating_add(age).into(),
            ])
            .take();
        self.database().connection().await?.execute(&insert).await?;
        Ok(key)
    }

    /// The user of a session, or nothing if the session has ended or the user
    /// may not sign in anymore.
    pub async fn by_session(&self, key: &str) -> Result<Option<Actor>, Error> {
        let mut connection = self.database().connection().await?;
        let user = Query::select()
            .column(Alias::new("user_id"))
            .from(Alias::new("depaper_sessions"))
            .and_where(Expr::col(Alias::new("key_hash")).eq(key_hash(key)))
            .and_where(Expr::col(Alias::new("expires_at")).gt(now()))
            .take();
        match connection.fetch_optional::<(i64,)>(&user).await? {
            Some((user,)) => Actor::of_user(&mut connection, user).await,
            None => Ok(None),
        }
    }

    pub async fn end_session(&self, key: &str) -> Result<(), Error> {
        let mut connection = self.database().connection().await?;
        let delete = Query::delete()
            .from_table(Alias::new("depaper_sessions"))
            .and_where(Expr::col(Alias::new("key_hash")).eq(key_hash(key)))
            .take();
        connection.execute(&delete).await?;
        Ok(())
    }

    /// Removes the rows of sessions that are over, and returns their number.
    pub async fn remove_expired_sessions(&self) -> Result<u64, Error> {
        let mut connection = self.database().connection().await?;
        let delete = Query::delete()
            .from_table(Alias::new("depaper_sessions"))
            .and_where(Expr::col(Alias::new("expires_at")).lte(now()))
            .take();
        Ok(connection.execute(&delete).await?)
    }
}

/// Signs the user out everywhere.
pub(crate) async fn end_all(connection: &mut Connection, user: i64) -> Result<(), Error> {
    let delete = Query::delete()
        .from_table(Alias::new("depaper_sessions"))
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .take();
    connection.execute(&delete).await?;
    Ok(())
}

fn key_hash(key: &str) -> String {
    hexadecimal(digest::digest(&digest::SHA256, key.as_bytes()).as_ref())
}
