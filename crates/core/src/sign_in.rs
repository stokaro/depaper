//! From a password or a token to an actor.

use std::net::IpAddr;

use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, OnConflict, Query};
use depaper_database::{Connection, FromRow, folded};

use crate::random::random_text;
use crate::{Actor, Archive, Error, now, second_factor};

/// The result of a check of a name and a password.
pub enum PasswordCheck {
    /// The password is right, and the user needs nothing else.
    Right(Actor),
    /// The password is right, but the user has an authenticator app too.
    NeedsCode(PasswordOnly),
    /// There is no such account, the password is wrong, or the user is not
    /// active. A client must not learn which one it is.
    Wrong,
}

/// A user who has given the right password and not yet a code.
pub struct PasswordOnly(Actor);

#[derive(FromRow)]
struct Account {
    id: i64,
    username: String,
    password_hash: String,
    is_active: bool,
}

impl Archive {
    /// `client` is the address that the request comes from. One client cannot
    /// use all the time of the server for checks.
    pub async fn check_password(
        &self,
        username: &str,
        password: &str,
        client: Option<IpAddr>,
    ) -> Result<PasswordCheck, Error> {
        let mut connection = self.database().connection().await?;
        let account = account(&mut connection, username).await?;
        // Other requests need the connection during the slow check.
        drop(connection);
        let stored = account
            .as_ref()
            .map(|account| account.password_hash.clone());
        let is_right = self
            .passwords()
            .matches(password.into(), stored, client)
            .await?;
        let Some(account) = account.filter(|account| is_right && account.is_active) else {
            return Ok(PasswordCheck::Wrong);
        };
        let mut connection = self.database().connection().await?;
        let Some(actor) = Actor::of_user(&mut connection, account.id).await? else {
            return Ok(PasswordCheck::Wrong);
        };
        match second_factor::is_required(&mut connection, account.id).await? {
            true => Ok(PasswordCheck::NeedsCode(PasswordOnly(actor))),
            false => Ok(PasswordCheck::Right(actor)),
        }
    }

    /// The second step after `NeedsCode`. Each code works once.
    pub async fn check_code(&self, user: PasswordOnly, code: &str) -> Result<Option<Actor>, Error> {
        let PasswordOnly(actor) = user;
        let Some(id) = actor.user_id() else {
            return Ok(None);
        };
        let mut connection = self.database().connection().await?;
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

    /// The API token of a user. All devices of the user share it. The first call
    /// makes it.
    pub async fn token_of(&self, user: i64) -> Result<String, Error> {
        let mut connection = self.database().connection().await?;
        let insert = Query::insert()
            .into_table(Alias::new("depaper_api_tokens"))
            .columns(["user_id", "token", "created_at"].map(Alias::new))
            .values_panic([user.into(), random_text()?.into(), now().into()])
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
        let (token,) = connection.fetch_one(&token).await?;
        Ok(token)
    }
}

/// The account with this name. Phones begin a name with a capital letter, so
/// another case is fine if only one account can be meant.
async fn account(connection: &mut Connection, username: &str) -> Result<Option<Account>, Error> {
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
