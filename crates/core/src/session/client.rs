//! A browser and an app have separate session keys. Only the server records
//! which methods succeeded. A status request never creates credentials.

use std::time::Duration;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use serde::{Deserialize, Serialize};

use super::{Purpose, SECOND_STEP};
use crate::{Actor, Archive, Error, PasswordOnly, now};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LoginClient {
    Browser,
    App,
}

impl LoginClient {
    pub(super) fn session(self) -> Purpose<'static> {
        Purpose::Session(self, None)
    }

    pub(super) fn step(self) -> Purpose<'static> {
        Purpose::SecondStep(self, None, None)
    }
}

/// Times are microseconds since 1970. The provider pair is its name and subject. A missing pair means password.
#[derive(Serialize, Deserialize)]
pub struct LoginMethods {
    pub started: i64,
    pub provider: Option<(String, String)>,
    pub second: Option<i64>,
    pub recovery: bool,
}

impl LoginMethods {
    fn new(provider: Option<(&str, &str)>) -> Self {
        Self {
            started: now(),
            provider: provider.map(|(service, subject)| (service.to_owned(), subject.to_owned())),
            second: None,
            recovery: false,
        }
    }
}

impl Archive {
    /// Called only after the first factor has identified an active user.
    pub async fn wait_for_client_code(
        &self,
        client: LoginClient,
        user: &PasswordOnly,
        provider: Option<(&str, &str)>,
    ) -> Result<Option<String>, Error> {
        let methods = LoginMethods::new(provider);
        let purpose = Purpose::SecondStep(client, Some(&methods), user.1.as_ref());
        self.start(user.actor(), SECOND_STEP, purpose).await
    }

    pub async fn start_client_session(
        &self,
        client: LoginClient,
        actor: &Actor,
        age: Duration,
        provider: Option<(&str, &str)>,
    ) -> Result<Option<String>, Error> {
        let methods = LoginMethods::new(provider);
        self.start(actor, age, Purpose::Session(client, Some(&methods)))
            .await
    }

    /// The caller checks whether a session still exists before returning
    /// any data about the user. Old sessions have no method history.
    pub async fn client_session(
        &self,
        client: LoginClient,
        key: &str,
    ) -> Result<Option<(Actor, Option<LoginMethods>)>, Error> {
        let mut connection = self.database().connection().await?;
        let Some(user) = self.holder(&mut connection, key, client.session()).await? else {
            return Ok(None);
        };
        let Some(actor) = Actor::of_user(&mut connection, user).await? else {
            return Ok(None);
        };
        let methods = self
            .login_methods(&mut connection, key, client.session())
            .await?;
        // A password change can remove this session while we read its account.
        if self.holder(&mut connection, key, client.session()).await? != Some(user) {
            return Ok(None);
        }
        Ok(Some((actor, methods)))
    }

    pub(super) async fn login_methods(
        &self,
        connection: &mut Connection,
        key: &str,
        purpose: Purpose<'_>,
    ) -> Result<Option<LoginMethods>, Error> {
        let query = Query::select()
            .column(Alias::new("login_methods"))
            .from(Alias::new("depaper_sessions"))
            .and_where(Expr::col(Alias::new("key_hash")).eq(self.key_hash(key, purpose)))
            .take();
        let row: Option<(Option<String>,)> = connection.fetch_optional(&query).await?;
        Ok(row
            .and_then(|(text,)| text)
            .and_then(|text| serde_json::from_str(&text).ok()))
    }

    /// Called only under the account lock. Keep sign-out from removing
    /// the row between this check and the API token write.
    pub(crate) async fn lock_app_session(
        &self,
        connection: &mut Connection,
        key: &str,
        user: i64,
    ) -> Result<bool, Error> {
        let query = Query::select()
            .column(Alias::new("user_id"))
            .from(Alias::new("depaper_sessions"))
            .and_where(
                Expr::col(Alias::new("key_hash"))
                    .eq(self.key_hash(key, LoginClient::App.session())),
            )
            .and_where(Expr::col(Alias::new("expires_at")).gt(now()))
            .lock(LockType::Share)
            .take();
        Ok(connection.fetch_optional::<(i64,)>(&query).await? == Some((user,)))
    }

    pub async fn end_client_session(&self, client: LoginClient, key: &str) -> Result<(), Error> {
        self.end(key, client.session()).await
    }
}
