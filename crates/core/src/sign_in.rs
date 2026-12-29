//! From a password, a provider or a token to an actor.

pub(crate) mod provider;

use std::net::IpAddr;
use std::time::Duration;

use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, LockType, OnConflict, Query};
use depaper_database::{Connection, FromRow, folded};
use tokio::time::{Instant, timeout_at};

use crate::object::repeated;
use crate::password::{self, Check, OLD_FORM, Stored};
use crate::random::random_text;
use crate::session::lock_account;
use crate::user::LONGEST_NAME;
use crate::{Actor, Archive, Confirmation, Error, now, reasons, second_factor};

/// How long a sign-in waits until the new form of its password is stored. The
/// old form is good enough until the next time.
const LONGEST_RENEWAL: Duration = Duration::from_secs(1);

/// The result of a check of a name and a password.
pub enum PasswordCheck {
    /// The password is right, and the user needs nothing else.
    Right(Actor),
    /// The password is right, but the user has an authenticator app too.
    NeedsCode(PasswordOnly),
    /// The password is right, but the user may not sign in. An app gets the same
    /// answer as for a wrong password.
    Inactive,
    /// The password is right, but the user must confirm the mail address first.
    /// An app gets the same answer as for a wrong password.
    Unconfirmed(Confirmation),
    /// There is no such account, or the password is wrong. A client must not
    /// learn which one it is.
    Wrong,
}

/// A user who has completed the first step. For a provider visit, keep
/// the pending group changes private until the user also gives a code.
pub struct PasswordOnly(Actor, pub(crate) Option<crate::Secret>);

impl PasswordOnly {
    pub(crate) fn actor(&self) -> &Actor {
        &self.0
    }
}

#[derive(FromRow)]
pub(crate) struct Account {
    pub id: i64,
    username: String,
    password_hash: String,
    is_active: bool,
}

impl Archive {
    /// `client` is the address that the request comes from. If many wait for a
    /// check, the clients take turns.
    pub async fn check_password(
        &self,
        username: &str,
        password: &str,
        client: Option<IpAddr>,
    ) -> Result<PasswordCheck, Error> {
        let check = async || self.check_stored(username, password, client).await;
        // Another sign-in can store the new form of the same password during
        // the first check. That happens once.
        let result = match check().await? {
            Some(result) => Some(result),
            None => check().await?,
        };
        Ok(result.unwrap_or(PasswordCheck::Wrong))
    }

    /// The result is nothing if the stored password has changed during the
    /// check.
    async fn check_stored(
        &self,
        username: &str,
        password: &str,
        client: Option<IpAddr>,
    ) -> Result<Option<PasswordCheck>, Error> {
        let mut connection = self.database().connection().await?;
        // The old form cannot tell a short password from the same one with this
        // character at its end. The new form can, so it would lock the user out.
        let account = match password.contains('\0') {
            true => None,
            false => account(&mut connection, username).await?,
        };
        let has_old_forms = has_old_forms(&mut connection).await?;
        // Other requests need the connection during the slow check.
        drop(connection);
        let stored = match &account {
            Some(account) => Stored {
                text: Some(account.password_hash.clone()),
                is_active: account.is_active,
                has_old_forms,
            },
            None => Stored {
                has_old_forms,
                ..Stored::default()
            },
        };
        let check = self
            .passwords()
            .check(client, username, password.into(), stored)
            .await?;
        let Some(mut account) = account else {
            return Ok(Some(PasswordCheck::Wrong));
        };
        let new = match check {
            Check::Right => None,
            Check::RightInOldForm(new) => Some(new),
            Check::Wrong => return Ok(Some(PasswordCheck::Wrong)),
            Check::Unreadable => {
                tracing::warn!(
                    "the stored password of user {} has a form that Depaper does not know, or \
                     its check would need too much; an administrator has to set a new one",
                    account.id
                );
                return Ok(Some(PasswordCheck::Wrong));
            }
        };
        if !account.is_active {
            return Ok(Some(PasswordCheck::Inactive));
        }
        if let Some(new) = new {
            match self.renew(&account, &new).await {
                Ok(true) => account.password_hash = new.as_str().into(),
                Ok(false) => {}
                // For example on a full disk. The old form is good enough.
                Err(error) => tracing::warn!(
                    "cannot store the password of user {} in the new form: {}",
                    account.id,
                    reasons(&error)
                ),
            }
        }
        let mut connection = self.database().connection().await?;
        // The account can change during the slow check.
        let Some(actor) = Actor::of_user(&mut connection, account.id).await? else {
            return Ok(Some(PasswordCheck::Wrong));
        };
        let current = actor.account().map(|(_, hash)| hash);
        if current != Some(account.password_hash.as_str()) {
            return Ok(None);
        }
        if self.needs_confirmation()
            && let Some(waiting) = self.unconfirmed(&mut connection, account.id).await?
            && waiting.stops_sign_in
        {
            return Ok(Some(PasswordCheck::Unconfirmed(waiting)));
        }
        let needs_code = second_factor::is_required(&mut connection, account.id).await?;
        Ok(Some(match needs_code {
            true => PasswordCheck::NeedsCode(PasswordOnly(actor, None)),
            false => PasswordCheck::Right(actor),
        }))
    }

    /// Stores the new form of the same password. The sessions stay, because only a
    /// new password ends them. The result is `false` if the account has another
    /// password now, may not sign in anymore, or has to wait for its next time.
    async fn renew(&self, account: &Account, new: &password::Hash) -> Result<bool, Error> {
        let end = Instant::now() + LONGEST_RENEWAL;
        let Ok(_turn) = timeout_at(end, self.renewals().lock()).await else {
            return Ok(false);
        };
        let update = Query::update()
            .table(Alias::new("depaper_users"))
            .value(Alias::new("password_hash"), new.as_str())
            .and_where(Expr::col(Alias::new("id")).eq(account.id))
            .and_where(Expr::col(Alias::new("password_hash")).eq(account.password_hash.as_str()))
            .and_where(Expr::col(Alias::new("is_active")).eq(true))
            .take();
        let left = end.saturating_duration_since(Instant::now());
        Ok(self.database().execute_within(left, &update).await? == 1)
    }

    /// The second step after `NeedsCode` for the API, in the same request as the
    /// password. Each code works once. Recovery codes are only for the page, see
    /// `finish_second_step`.
    pub async fn check_code(&self, user: PasswordOnly, code: &str) -> Result<Option<Actor>, Error> {
        // Only a password can lead directly to an API token here. A provider
        // visit has to finish in the browser that started the second step.
        let PasswordOnly(actor, None) = user else {
            return Ok(None);
        };
        let Some(id) = actor.user_id() else {
            return Ok(None);
        };
        let mut connection = self.database().writer().await?;
        let is_right = second_factor::use_code(&mut connection, id, code).await?;
        Ok(is_right.then_some(actor))
    }

    /// The user with this API token, or nothing if the user may not sign in.
    pub async fn by_token(&self, token: &str) -> Result<Option<Actor>, Error> {
        let mut connection = self.database().connection().await?;
        let user = Query::select()
            .column(Alias::new("user_id"))
            .from(Alias::new("depaper_api_tokens"))
            .and_where(Expr::col(Alias::new("token")).eq(token))
            .take();
        match connection.fetch_optional::<(i64,)>(&user).await? {
            Some((user,)) => Actor::of_user(&mut connection, user).await,
            None => Ok(None),
        }
    }

    /// The API token for somebody who has just signed in. The result is nothing
    /// if the account has got another password since the check of this one. A
    /// new password can remove the token, and the old one must not bring it
    /// back.
    pub async fn token_for(&self, actor: &Actor) -> Result<Option<String>, Error> {
        repeated(|| self.try_token_for(actor, None)).await
    }

    /// An application login requires both the account and its new session.
    pub async fn token_for_app(&self, actor: &Actor, key: &str) -> Result<Option<String>, Error> {
        repeated(|| self.try_token_for(actor, Some(key))).await
    }

    async fn try_token_for(
        &self,
        actor: &Actor,
        app_session: Option<&str>,
    ) -> Result<Option<String>, Error> {
        let Some((user, checked)) = actor.account() else {
            return Ok(None);
        };
        let mut transaction = self.database().begin().await?;
        let current = lock_account(&mut transaction, user, LockType::Share).await?;
        if current.is_none_or(|current| current != checked) {
            return Ok(None);
        }
        if let Some(key) = app_session
            && !self.lock_app_session(&mut transaction, key, user).await?
        {
            return Ok(None);
        }
        let (token, email) = token(&mut transaction, user).await?;
        transaction.commit().await?;
        if let Some(email) = email {
            crate::AccountChange::Token.record(user, &email);
        }
        Ok(Some(token))
    }

    /// The API token of a user. All devices of the user share it. The first call
    /// makes it.
    pub async fn token_of(&self, user: i64) -> Result<String, Error> {
        let (token, _) = token(&mut self.database().writer().await?, user).await?;
        Ok(token)
    }
}

pub(crate) async fn token(
    connection: &mut Connection,
    user: i64,
) -> Result<(String, Option<String>), Error> {
    let candidate = random_text()?;
    let insert = Query::insert()
        .into_table(Alias::new("depaper_api_tokens"))
        .columns(["user_id", "token", "created_at"].map(Alias::new))
        .values_panic([user.into(), candidate.as_str().into(), now().into()])
        // Another request can be faster.
        .on_conflict(
            OnConflict::column(Alias::new("user_id"))
                .do_nothing_on([Alias::new("user_id")])
                .to_owned(),
        )
        .take();
    connection.execute(&insert).await?;
    let token = Query::select()
        .column(Alias::new("token"))
        .from(Alias::new("depaper_api_tokens"))
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .take();
    let (token,): (String,) = connection.fetch_one(&token).await?;
    // The conflict can mean another request inserted its token first.
    // The number of affected rows depends on the database.
    let email = if token == candidate && crate::AccountNotice::enabled() {
        let address = Query::select()
            .column(Alias::new("email"))
            .from(Alias::new("depaper_users"))
            .and_where(Expr::col(Alias::new("id")).eq(user))
            .take();
        let (email,): (String,) = connection.fetch_one(&address).await?;
        Some(email)
    } else {
        None
    };
    Ok((token, email))
}

/// Whether an account still has a password in the form of an old installation.
async fn has_old_forms(connection: &mut Connection) -> Result<bool, Error> {
    let first = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_users"))
        .and_where(Expr::col(Alias::new("password_hash")).like(format!("{OLD_FORM}%")))
        .limit(1)
        .take();
    Ok(connection.fetch_optional::<(i64,)>(&first).await?.is_some())
}

/// Whatever a user can type for the name of one account has the same result. Use
/// it to count something for an account that maybe does not exist. The result is
/// short, also for a long text that somebody sends.
pub fn same_account(username: &str) -> String {
    let name: String = username.trim().chars().take(LONGEST_NAME + 1).collect();
    folded(&name)
}

/// The account with this name. Phones begin a name with a capital letter, so
/// another case is fine if only one account can be meant.
pub(crate) async fn account(
    connection: &mut Connection,
    username: &str,
) -> Result<Option<Account>, Error> {
    if username.contains('\0') {
        return Ok(None);
    }
    let accounts = Query::select()
        .columns(["id", "username", "password_hash", "is_active"].map(Alias::new))
        .from(Alias::new("depaper_users"))
        .and_where(Expr::col(Alias::new("is_internal")).eq(false))
        .cond_where(
            Condition::any()
                .add(Expr::col(Alias::new("username")).eq(username))
                .add(Expr::col(Alias::new("username_fold")).eq(folded(username))),
        )
        .take();
    let mut accounts: Vec<Account> = connection.fetch_all(&accounts).await?;
    if let Some(exact) = accounts
        .iter()
        .position(|account| account.username == username)
    {
        return Ok(Some(accounts.swap_remove(exact)));
    }
    Ok(accounts.pop().filter(|_| accounts.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_does_not_fill_the_memory() {
        assert_eq!(same_account(" Anna "), same_account("anna"));
        let longest = "a".repeat(LONGEST_NAME);
        let longer = format!("{longest}b");
        assert_ne!(same_account(&longest), same_account(&longer));
        assert_eq!(same_account(&longer.repeat(1000)), same_account(&longer));
    }
}
