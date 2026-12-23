//! Users who are signed in with a browser.

use std::time::Duration;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use ring::hmac;

use crate::random::{hexadecimal, random_text};
use crate::{Actor, Archive, Error, now};

impl Archive {
    /// Starts a session and returns the value for the cookie. Nobody can read
    /// it from the database later. Call it after the sign-in is complete, with
    /// the code of the second factor.
    ///
    /// The result is nothing if the account has got another password since the
    /// check of this one. The change has ended all sessions, so none may follow.
    pub async fn start_session(
        &self,
        actor: &Actor,
        age: Duration,
    ) -> Result<Option<String>, Error> {
        let Some((user, checked)) = actor.account() else {
            return Ok(None);
        };
        let mut transaction = self.database().begin().await?;
        let current = Query::select()
            .column(Alias::new("password_hash"))
            .from(Alias::new("depaper_users"))
            .and_where(Expr::col(Alias::new("id")).eq(user))
            .and_where(Expr::col(Alias::new("is_active")).eq(true))
            // A change of the account at the same time waits, or we wait for it.
            .lock(LockType::Update)
            .take();
        let current: Option<(String,)> = transaction.fetch_optional(&current).await?;
        if current.is_none_or(|(current,)| current != checked) {
            return Ok(None);
        }
        // The cleanup by a schedule can be off.
        let old = Query::delete()
            .from_table(Alias::new("depaper_sessions"))
            .and_where(Expr::col(Alias::new("user_id")).eq(user))
            .and_where(Expr::col(Alias::new("expires_at")).lte(now()))
            .take();
        transaction.execute(&old).await?;
        let key = random_text()?;
        let age = i64::try_from(age.as_micros()).unwrap_or(i64::MAX);
        let insert = Query::insert()
            .into_table(Alias::new("depaper_sessions"))
            .columns(["key_hash", "user_id", "created_at", "expires_at"].map(Alias::new))
            .values_panic([
                self.key_hash(&key).into(),
                user.into(),
                now().into(),
                now().saturating_add(age).into(),
            ])
            .take();
        transaction.execute(&insert).await?;
        transaction.commit().await?;
        Ok(Some(key))
    }

    /// The user of a session, or nothing if the session has ended or the user
    /// may not sign in anymore.
    pub async fn by_session(&self, key: &str) -> Result<Option<Actor>, Error> {
        let mut connection = self.database().connection().await?;
        let user = Query::select()
            .column(Alias::new("user_id"))
            .from(Alias::new("depaper_sessions"))
            .and_where(Expr::col(Alias::new("key_hash")).eq(self.key_hash(key)))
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
            .and_where(Expr::col(Alias::new("key_hash")).eq(self.key_hash(key)))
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

    fn key_hash(&self, key: &str) -> String {
        let text = format!("session {key}");
        hexadecimal(hmac::sign(self.secret_key(), text.as_bytes()).as_ref())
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
