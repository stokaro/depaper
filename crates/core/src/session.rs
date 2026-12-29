//! Users who are signed in with a browser, and those who still have to give the
//! code of a second factor.
//!
//! Both are rows of one table, so everything that ends a session also ends a
//! sign-in that waits for its code. The links for a new password are there too,
//! see `account.rs`. The purpose is a part of the hash. So the key of one never
//! works as the key of the other.

mod client;
mod provider;

pub use client::{LoginClient, LoginMethods};
pub use provider::PendingProviderStep;

use std::collections::BTreeMap;
use std::time::Duration;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use ring::hmac;

use crate::access::{column, not_allowed};
use crate::object::repeated;
use crate::random::{hexadecimal, random_text};
use crate::sign_in::provider::{finish_deferred, warn_no_admin};
use crate::{Actor, Archive, Error, PasswordOnly, now, second_factor};

// Ordinary keys have only hex digits. The prefix is part of the hashed
// key, so a missing provider record can never mean a password sign-in.
const PROVIDER_CODE: &str = "p-";

/// How long the user has for the code after the password. Somebody has to find
/// the phone, or the paper with the recovery codes.
pub const SECOND_STEP: Duration = Duration::from_secs(10 * 60);

/// What a key in the browser is good for.
#[derive(Clone, Copy)]
pub(crate) enum Purpose<'a> {
    Session(LoginClient, Option<&'a LoginMethods>),
    SecondStep(
        LoginClient,
        Option<&'a LoginMethods>,
        Option<&'a crate::Secret>,
    ),
    Provider {
        challenge: &'a str,
    },
    /// A link that went to this address. With another address, the account does
    /// not follow it anymore.
    NewPassword {
        address: &'a str,
    },
}

/// The result of a code after the right password.
pub enum CodeCheck {
    /// The code is right. This is the key of the new session.
    Right(String),
    /// The user can try another code.
    Wrong,
    /// There is no such sign-in, or not anymore. It begins with the password
    /// again.
    Over,
}

impl Archive {
    /// The same user with the permissions of this moment, for an answer that takes long.
    /// It is `Forbidden` if the account is gone or inactive.
    pub async fn renewed(&self, actor: &Actor) -> Result<Actor, Error> {
        let Some(id) = actor.user_id() else {
            return Ok(actor.clone());
        };
        let mut connection = self.database().connection().await?;
        let now = Actor::of_user(&mut connection, id).await?;
        Ok(now.ok_or_else(not_allowed)?.at(actor.address()))
    }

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
        self.start(actor, age, LoginClient::Browser.session()).await
    }

    /// Remembers a user who has given the right password, and returns the value
    /// for the cookie. It is no session, and opens nothing. The result is
    /// nothing for the same reason as in `start_session`.
    pub async fn start_second_step(&self, user: &PasswordOnly) -> Result<Option<String>, Error> {
        let purpose = Purpose::SecondStep(LoginClient::Browser, None, user.1.as_ref());
        self.start(user.actor(), SECOND_STEP, purpose).await
    }

    /// The name of the user who has to give a code, or nothing if this sign-in
    /// is over.
    pub async fn second_step(&self, key: &str) -> Result<Option<String>, Error> {
        self.client_second_step(LoginClient::Browser, key).await
    }

    pub async fn client_second_step(
        &self,
        client: LoginClient,
        key: &str,
    ) -> Result<Option<String>, Error> {
        let mut connection = self.database().connection().await?;
        let Some(user) = self.waiting(&mut connection, key, client).await? else {
            return Ok(None);
        };
        let actor = Actor::of_user(&mut connection, user).await?;
        Ok(actor.and_then(|actor| actor.name().map(str::to_owned)))
    }

    /// Checks a code of the app or a recovery code, and starts the session. Each
    /// code works once.
    pub async fn finish_second_step(
        &self,
        key: &str,
        code: &str,
        age: Duration,
    ) -> Result<CodeCheck, Error> {
        self.finish_client_code(LoginClient::Browser, key, code, age)
            .await
    }

    pub async fn finish_client_code(
        &self,
        client: LoginClient,
        key: &str,
        code: &str,
        age: Duration,
    ) -> Result<CodeCheck, Error> {
        repeated(|| self.try_to_finish(client, key, code, age)).await
    }

    async fn try_to_finish(
        &self,
        client: LoginClient,
        key: &str,
        code: &str,
        age: Duration,
    ) -> Result<CodeCheck, Error> {
        let mut transaction = self.database().begin().await?;
        let Some(user) = self.waiting(&mut transaction, key, client).await? else {
            return Ok(CodeCheck::Over);
        };
        let provider = key.starts_with(PROVIDER_CODE);
        let lock = if provider {
            LockType::Update
        } else {
            LockType::Share
        };
        if lock_account(&mut transaction, user, lock).await?.is_none() {
            return Ok(CodeCheck::Over);
        }
        let mut methods = self
            .login_methods(&mut transaction, key, client.step())
            .await?;
        // Another request could end this sign-in before the lock. The row can be
        // deleted only once, so there is one session.
        if !self.use_up(&mut transaction, key, client.step()).await? {
            return Ok(CodeCheck::Over);
        }
        let totp = second_factor::use_code(&mut transaction, user, code).await?;
        if !totp && !second_factor::use_recovery_code(&mut transaction, user, code).await? {
            // Without a commit, the row of this sign-in stays.
            return Ok(CodeCheck::Wrong);
        }
        if let Some(methods) = &mut methods {
            methods.second = Some(now());
            methods.recovery = !totp;
        }
        let lost_admin = if provider {
            let hash = self.key_hash(key, client.step());
            let Some(details) = self.consume_provider_step(&mut transaction, hash).await? else {
                return Ok(CodeCheck::Over);
            };
            let Some(lost_admin) = finish_deferred(&mut transaction, user, &details).await? else {
                return Ok(CodeCheck::Over);
            };
            lost_admin
        } else {
            false
        };
        let key = self
            .insert_session(
                &mut transaction,
                user,
                age,
                Purpose::Session(client, methods.as_ref()),
            )
            .await?;
        transaction.commit().await?;
        if lost_admin {
            warn_no_admin();
        }
        Ok(CodeCheck::Right(key))
    }

    /// The user has canceled the sign-in.
    pub async fn end_second_step(&self, key: &str) -> Result<(), Error> {
        self.end_client_code(LoginClient::Browser, key).await
    }

    pub async fn end_client_code(&self, client: LoginClient, key: &str) -> Result<(), Error> {
        self.cancel_provider_signup(client, key).await?;
        self.end(key, client.step()).await?;
        if key.starts_with(PROVIDER_CODE) {
            let mut connection = self.database().writer().await?;
            self.consume_provider_step(&mut connection, self.key_hash(key, client.step()))
                .await?;
        }
        Ok(())
    }

    /// The user of a sign-in that waits for the code. If somebody has turned the
    /// second factor off in the meantime, there is no code to wait for.
    async fn waiting(
        &self,
        connection: &mut Connection,
        key: &str,
        client: LoginClient,
    ) -> Result<Option<i64>, Error> {
        match self.holder(connection, key, client.step()).await? {
            Some(user) if second_factor::is_required(connection, user).await? => Ok(Some(user)),
            _ => Ok(None),
        }
    }

    async fn start(
        &self,
        actor: &Actor,
        age: Duration,
        purpose: Purpose<'_>,
    ) -> Result<Option<String>, Error> {
        repeated(|| self.try_to_start(actor, age, purpose)).await
    }

    async fn try_to_start(
        &self,
        actor: &Actor,
        age: Duration,
        purpose: Purpose<'_>,
    ) -> Result<Option<String>, Error> {
        let Some((user, checked)) = actor.account() else {
            return Ok(None);
        };
        let mut transaction = self.database().begin().await?;
        let current = lock_account(&mut transaction, user, LockType::Share).await?;
        if current.is_none_or(|current| current != checked) {
            return Ok(None);
        }
        let key = self
            .insert_session(&mut transaction, user, age, purpose)
            .await?;
        transaction.commit().await?;
        Ok(Some(key))
    }

    /// Adds the row for a new key, and returns the key.
    pub(crate) async fn insert_session(
        &self,
        connection: &mut Connection,
        user: i64,
        age: Duration,
        purpose: Purpose<'_>,
    ) -> Result<String, Error> {
        // The cleanup by a schedule can be off.
        let old = Query::delete()
            .from_table(Alias::new("depaper_sessions"))
            .and_where(Expr::col(Alias::new("user_id")).eq(user))
            .and_where(Expr::col(Alias::new("expires_at")).lte(now()))
            .take();
        connection.execute(&old).await?;
        let mut key = random_text()?;
        if let Purpose::SecondStep(_, _, Some(details)) = purpose {
            key.insert_str(0, PROVIDER_CODE);
            self.save_provider_step(connection, self.key_hash(&key, purpose), details)
                .await?;
        }
        let age = i64::try_from(age.as_micros()).unwrap_or(i64::MAX);
        let methods = match purpose {
            Purpose::Session(_, methods) | Purpose::SecondStep(_, methods, _) => methods,
            _ => None,
        }
        .map(|methods| {
            serde_json::to_string(methods).expect("login methods contain only simple values")
        });
        let insert = Query::insert()
            .into_table(Alias::new("depaper_sessions"))
            .columns(
                [
                    "key_hash",
                    "user_id",
                    "created_at",
                    "expires_at",
                    "login_methods",
                ]
                .map(Alias::new),
            )
            .values_panic([
                self.key_hash(&key, purpose).into(),
                user.into(),
                now().into(),
                now().saturating_add(age).into(),
                methods.into(),
            ])
            .take();
        connection.execute(&insert).await?;
        Ok(key)
    }

    /// The user of a session, or nothing if the session has ended or the user
    /// may not sign in anymore.
    pub async fn by_session(&self, key: &str) -> Result<Option<Actor>, Error> {
        let mut connection = self.database().connection().await?;
        match self
            .holder(&mut connection, key, LoginClient::Browser.session())
            .await?
        {
            Some(user) => Actor::of_user(&mut connection, user).await,
            None => Ok(None),
        }
    }

    /// The user whose browser has this key.
    pub(crate) async fn holder(
        &self,
        connection: &mut Connection,
        key: &str,
        purpose: Purpose<'_>,
    ) -> Result<Option<i64>, Error> {
        let user = Query::select()
            .column(Alias::new("user_id"))
            .from(Alias::new("depaper_sessions"))
            .and_where(Expr::col(Alias::new("key_hash")).eq(self.key_hash(key, purpose)))
            .and_where(Expr::col(Alias::new("expires_at")).gt(now()))
            .take();
        let user = connection.fetch_optional::<(i64,)>(&user).await?;
        Ok(user.map(|(user,)| user))
    }

    /// Removes the row of a key that works once. The result is `false` if it was
    /// used or is too old.
    pub(crate) async fn use_up(
        &self,
        connection: &mut Connection,
        key: &str,
        purpose: Purpose<'_>,
    ) -> Result<bool, Error> {
        let delete = Query::delete()
            .from_table(Alias::new("depaper_sessions"))
            .and_where(Expr::col(Alias::new("key_hash")).eq(self.key_hash(key, purpose)))
            .and_where(Expr::col(Alias::new("expires_at")).gt(now()))
            .take();
        Ok(connection.execute(&delete).await? == 1)
    }

    pub async fn end_session(&self, key: &str) -> Result<(), Error> {
        self.end_client_session(LoginClient::Browser, key).await
    }

    async fn end(&self, key: &str, purpose: Purpose<'_>) -> Result<(), Error> {
        let mut connection = self.database().writer().await?;
        let delete = Query::delete()
            .from_table(Alias::new("depaper_sessions"))
            .and_where(Expr::col(Alias::new("key_hash")).eq(self.key_hash(key, purpose)))
            .take();
        connection.execute(&delete).await?;
        Ok(())
    }

    /// Removes the rows of sessions that are over, and returns their number.
    pub async fn remove_expired_sessions(&self) -> Result<u64, Error> {
        let mut connection = self.database().writer().await?;
        provider::discard_expired(&mut connection).await?;
        let delete = Query::delete()
            .from_table(Alias::new("depaper_sessions"))
            .and_where(Expr::col(Alias::new("expires_at")).lte(now()))
            .take();
        Ok(connection.execute(&delete).await?)
    }

    /// The name of a session in [`users`].
    pub(crate) fn session_hash(&self, key: &str) -> String {
        self.key_hash(key, LoginClient::Browser.session())
    }

    fn key_hash(&self, key: &str, purpose: Purpose<'_>) -> String {
        let purpose = match purpose {
            Purpose::Session(LoginClient::Browser, _) => "session",
            Purpose::Session(LoginClient::App, _) => "app session",
            Purpose::SecondStep(LoginClient::Browser, ..) => "second step",
            Purpose::SecondStep(LoginClient::App, ..) => "app second step",
            Purpose::Provider { challenge } => &format!("identity provider {challenge}"),
            Purpose::NewPassword { address } => &format!("new password {address}"),
        };
        let text = format!("{purpose} {key}");
        hexadecimal(hmac::sign(self.secret_key(), text.as_bytes()).as_ref())
    }
}

/// The users of these sessions, by the hash of the session. The ones that are
/// over are missing, and the ones of users who may not sign in anymore.
pub(crate) async fn users(
    connection: &mut Connection,
    sessions: &[String],
) -> Result<BTreeMap<String, i64>, Error> {
    let sessions_table = "depaper_sessions";
    let mut users = BTreeMap::new();
    // A statement can have a limited number of values.
    for some in sessions.chunks(1000) {
        let read = Query::select()
            .exprs(["key_hash", "user_id"].map(|name| column(sessions_table, name)))
            .from(Alias::new(sessions_table))
            .inner_join(
                Alias::new("depaper_users"),
                column("depaper_users", "id")
                    .equals((Alias::new(sessions_table), Alias::new("user_id"))),
            )
            .and_where(column(sessions_table, "key_hash").is_in(some))
            .and_where(column(sessions_table, "expires_at").gt(now()))
            .and_where(column("depaper_users", "is_active").eq(true))
            .and_where(column("depaper_users", "is_internal").eq(false))
            .take();
        let rows: Vec<(String, i64)> = connection.fetch_all(&read).await?;
        users.extend(rows);
    }
    Ok(users)
}

/// The hash of the password of an active account. Until the end of the
/// transaction, a change of the account waits, or we wait for it.
///
/// Every new row that refers to the user, for example a document, holds a shared
/// lock on the account. `LockType::Share` goes together with it, so a sign-in
/// does not wait for an import. A transaction that writes the account needs
/// `LockType::Update` from its beginning: two of them with a shared lock would
/// wait for each other.
pub(crate) async fn lock_account(
    connection: &mut Connection,
    user: i64,
    lock: LockType,
) -> Result<Option<String>, Error> {
    let account = Query::select()
        .column(Alias::new("password_hash"))
        .from(Alias::new("depaper_users"))
        .and_where(Expr::col(Alias::new("id")).eq(user))
        .and_where(Expr::col(Alias::new("is_active")).eq(true))
        .lock(lock)
        .take();
    let account = connection.fetch_optional::<(String,)>(&account).await?;
    Ok(account.map(|(hash,)| hash))
}

/// Locks the account of the actor, and returns its ID and the hash of its password. If the account
/// has another password since the sign-in, or was turned off, this is an error: a new password
/// takes the account away from everybody who was signed in, and a request that was already on its
/// way must not take it back.
pub(crate) async fn lock_own_account(
    connection: &mut Connection,
    actor: &Actor,
) -> Result<(i64, String), Error> {
    let (user, checked) = actor.account().ok_or(Error::NotFound)?;
    let current = lock_account(connection, user, LockType::Update).await?;
    let current = current.filter(|current| current == checked);
    Ok((user, current.ok_or(Error::SignInEnded)?))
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
