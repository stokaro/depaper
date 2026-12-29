//! What somebody can do about an account before the sign-in: make one, confirm
//! its mail address, and choose a new password with a link from a mail.
//!
//! Nothing here sends a mail. The caller gets the secret part of the link and
//! must give it only to the address that comes with it.

use std::time::Duration;

use depaper_database::sea_query::{
    Alias, Condition, Expr, ExprTrait, Func, InsertStatement, LockType, Order, Query,
    UpdateStatement,
};
use depaper_database::{Connection, FromRow, folded};
use depaper_texts::Text;
use ring::hmac;

use crate::administrator::is_new;
use crate::object::{Editable, repeated};
use crate::random::hexadecimal;
use crate::session::{self, Purpose, lock_account};
use crate::{
    Actor, Archive, Error, NewPassword, Problems, User, UserInput, now, password, second_factor,
};

/// How long a link for a new password works.
pub const NEW_PASSWORD_LINK: Duration = Duration::from_secs(60 * 60);

/// How long a link that confirms an address works.
pub const CONFIRMATION_LINK: Duration = Duration::from_secs(3 * 24 * 60 * 60);

/// Several accounts can have one address, for example in a family. More mails
/// than this would only fill the mailbox.
const MOST_ACCOUNTS: u64 = 5;

/// Somebody who wants an account.
pub struct SignUp {
    pub username: String,
    /// Empty without a mail address.
    pub email: String,
    pub password: String,
}

/// What the settings say about signing up.
#[derive(Clone, Copy)]
pub struct SignUpRules<'a> {
    /// Without it, only the first account of an empty archive is possible.
    pub is_open: bool,
    /// The names of the groups that a new account joins.
    pub groups: &'a [String],
}

pub struct NewAccount {
    pub actor: Actor,
    /// The first account can do everything.
    pub is_first: bool,
    /// The groups from the settings that do not exist.
    pub missing_groups: Vec<String>,
    /// How the user confirms the mail address, if there is one.
    pub confirmation: Option<Confirmation>,
}

/// A mail address that waits for its confirmation.
#[derive(Clone)]
pub struct Confirmation {
    pub username: String,
    pub email: String,
    /// The secret part of the link.
    pub key: String,
    /// Nobody signs in before the confirmation, if the settings want one. This is not so for an
    /// address that a user has chosen later: a typing mistake must not shut anybody out.
    pub(crate) stops_sign_in: bool,
}

/// An account that can get a new password with a link.
pub struct NewPasswordLink {
    /// The address of the account. Send the link there, and not to the address
    /// that a visitor has typed.
    pub email: String,
    /// The secret part of the link. It has the number of the account, a hyphen
    /// and a key.
    pub key: String,
}

/// An account that has got its new password.
pub struct Renewed {
    pub username: String,
    /// The user still needs a code of the authenticator app for the sign-in.
    pub needs_code: bool,
}

#[derive(FromRow)]
struct Address {
    username: String,
    email: String,
    is_primary: bool,
}

impl Archive {
    /// Whether nobody has an account and there is no document. The accounts
    /// that an old installation had for itself do not count.
    pub async fn is_new(&self) -> Result<bool, Error> {
        is_new(&mut self.database().connection().await?).await
    }

    /// Creates an account for a visitor. There is none if nobody can sign up,
    /// or not anymore. The caller has checked that the mail address can be one.
    pub async fn sign_up(
        &self,
        new: SignUp,
        rules: SignUpRules<'_>,
    ) -> Result<Option<NewAccount>, Error> {
        // The hash of a password is slow, so a closed form makes none.
        if !rules.is_open && !self.is_new().await? {
            return Ok(None);
        }
        let mut input = UserInput {
            username: Some(new.username),
            email: Some(new.email),
            password: Some(NewPassword::new(new.password)),
            ..Default::default()
        };
        User::prepare(self, &Actor::system(), None, &mut input).await?;
        repeated(|| self.try_to_sign_up(input.clone(), rules, None, None)).await
    }

    /// Create an account without a password. If another account already
    /// owns this identity, roll the whole sign-up back.
    pub async fn sign_up_with_provider(
        &self,
        username: &str,
        email: &str,
        rules: SignUpRules<'_>,
        identity: crate::ProviderIdentity<'_>,
        provider: crate::ProviderRules<'_>,
        pending: Option<&crate::PendingProviderStep>,
    ) -> Result<Option<NewAccount>, Error> {
        if !rules.is_open {
            return Ok(None);
        }
        let input = UserInput {
            username: Some(username.to_owned()),
            email: Some(email.to_owned()),
            ..Default::default()
        };
        repeated(|| self.try_to_sign_up(input.clone(), rules, Some((identity, provider)), pending))
            .await
    }

    async fn try_to_sign_up(
        &self,
        mut input: UserInput,
        rules: SignUpRules<'_>,
        provider: Option<(crate::ProviderIdentity<'_>, crate::ProviderRules<'_>)>,
        pending: Option<&crate::PendingProviderStep>,
    ) -> Result<Option<NewAccount>, Error> {
        let mut transaction = self.database().begin().await?;
        lock_sign_ups(&mut transaction).await?;
        // A cancellation or a concurrent submission can win while the form is open.
        // Any validation failure rolls back the deletion, so the user can correct it.
        if let Some(step) = pending
            && !step.finish(&mut transaction).await?
        {
            return Ok(None);
        }
        let is_first = is_new(&mut transaction).await?;
        if !is_first && !rules.is_open {
            return Ok(None);
        }
        let (groups, missing_groups) = groups(&mut transaction, rules.groups).await?;
        input.groups = Some(groups);
        input.is_staff = Some(is_first);
        input.is_superuser = Some(is_first);
        let user = User::changed(None, input)?;
        check_free(&mut transaction, &user).await?;
        let id = self.insert_account(&mut transaction, &user).await?;
        if !user.email.is_empty() {
            transaction
                .execute(&new_address(id, &user.email, true))
                .await?;
        }
        let confirmation = self.unconfirmed(&mut transaction, id).await?;
        let actor = Actor::of_user(&mut transaction, id).await?;
        let mut actor = actor.ok_or(Error::NotFound)?;
        if let Some((identity, mut policy)) = provider {
            if !identity.attach(&mut transaction, id).await? {
                return Ok(None);
            }
            // The first account sets up the archive. Later sign-ins use
            // the same administrator rule as every other account.
            if is_first {
                policy.superuser_group = None;
                policy.staff_group = None;
            }
            identity
                .synchronize(&mut transaction, &actor, policy)
                .await?;
            actor = Actor::of_user(&mut transaction, id)
                .await?
                .ok_or(Error::NotFound)?;
        }
        transaction.commit().await?;
        Ok(Some(NewAccount {
            actor,
            is_first,
            missing_groups,
            confirmation,
        }))
    }

    async fn insert_account(&self, connection: &mut Connection, user: &User) -> Result<i64, Error> {
        let system = Actor::system();
        User::check(connection, &system, None, Some(user)).await?;
        let (columns, values): (Vec<_>, Vec<_>) = user.values().into_iter().unzip();
        let insert = Query::insert()
            .into_table(Alias::new("depaper_users"))
            .columns(columns.into_iter().map(Alias::new))
            .values_panic(values)
            .take();
        let id = connection.insert(&insert).await?;
        let mut change = self.change(connection, &system);
        user.save_parts(&mut change, id, None).await?;
        Ok(id)
    }

    /// Only for an identity verified by the configured proxy. A new account
    /// has no password, roles or groups, even in an empty installation.
    pub async fn proxy_session(&self, name: &str, age: Duration) -> Result<Option<String>, Error> {
        self.trusted_session(name, age, true).await
    }

    /// Automatic sign-in never creates an account.
    pub async fn automatic_session(
        &self,
        name: &str,
        age: Duration,
    ) -> Result<Option<String>, Error> {
        self.trusted_session(name, age, false).await
    }

    async fn trusted_session(
        &self,
        name: &str,
        age: Duration,
        create: bool,
    ) -> Result<Option<String>, Error> {
        if !crate::user::is_possible_username(name) {
            return Ok(None);
        }
        repeated(|| self.try_trusted_session(name, age, create)).await
    }

    async fn try_trusted_session(
        &self,
        name: &str,
        age: Duration,
        create: bool,
    ) -> Result<Option<String>, Error> {
        let mut transaction = self.database().begin().await?;
        // A proxy can distinguish two names that a password login treats as
        // equivalent. Never substitute one for the other. Hold the name
        // through session creation so a concurrent rename cannot change it.
        let lookup = Query::select()
            .columns(["id", "username"].map(Alias::new))
            .from(Alias::new("depaper_users"))
            .and_where(Expr::col(Alias::new("username_fold")).eq(folded(name)))
            .lock(LockType::Share)
            .take();
        let mut known: Vec<(i64, String)> = transaction.fetch_all(&lookup).await?;
        if known.is_empty() && create {
            lock_sign_ups(&mut transaction).await?;
            known = transaction.fetch_all(&lookup).await?;
        }
        let id = if known.is_empty() && create {
            let user = User::changed(
                None,
                UserInput {
                    username: Some(name.to_owned()),
                    has_any_name: true,
                    ..UserInput::default()
                },
            )?;
            self.insert_account(&mut transaction, &user).await?
        } else {
            let Some((id, _)) = known.into_iter().find(|(_, stored)| stored == name) else {
                return Ok(None);
            };
            if Actor::of_user(&mut transaction, id).await?.is_none()
                || self.needs_confirmation()
                    && self
                        .unconfirmed(&mut transaction, id)
                        .await?
                        .is_some_and(|waiting| waiting.stops_sign_in)
            {
                return Ok(None);
            }
            id
        };
        let purpose = Purpose::Session(crate::LoginClient::Browser, None);
        let key = self
            .insert_session(&mut transaction, id, age, purpose)
            .await?;
        transaction.commit().await?;
        Ok(Some(key))
    }

    /// The address of an account if the user has chosen it and has not
    /// confirmed it. An address that an administrator has set does not wait for
    /// anything.
    pub(crate) async fn unconfirmed(
        &self,
        connection: &mut Connection,
        user: i64,
    ) -> Result<Option<Confirmation>, Error> {
        let users = "depaper_users";
        let addresses = "depaper_user_email_addresses";
        let of = |table: &str, name: &str| Expr::col((Alias::new(table), Alias::new(name)));
        let address = Query::select()
            .expr(of(users, "username"))
            .expr(of(addresses, "email"))
            .expr(of(addresses, "is_primary"))
            .from(Alias::new(users))
            .inner_join(
                Alias::new(addresses),
                of(addresses, "user_id").eq(of(users, "id")),
            )
            .and_where(of(users, "id").eq(user))
            .and_where(
                Expr::expr(Func::lower(of(addresses, "email"))).eq(Func::lower(of(users, "email"))),
            )
            .and_where(of(addresses, "is_confirmed").eq(false))
            .limit(1)
            .take();
        let address = connection.fetch_optional::<Address>(&address).await?;
        Ok(address.map(|address| {
            let Address {
                username,
                email,
                is_primary,
            } = address;
            let age = i64::try_from(CONFIRMATION_LINK.as_secs()).unwrap_or(i64::MAX);
            let end = seconds().saturating_add(age);
            let signature = hmac::sign(self.secret_key(), &signed(user, end, &email));
            Confirmation {
                key: format!("{user}-{end}-{}", hexadecimal(signature.as_ref())),
                username,
                email,
                stops_sign_in: is_primary,
            }
        }))
    }

    /// Notes that a user has chosen another address, and nobody knows whose it is. `before` was
    /// the unconfirmed address until now, if there was one.
    pub(crate) async fn note_new_address(
        &self,
        connection: &mut Connection,
        user: &User,
        before: Option<Confirmation>,
    ) -> Result<Option<Confirmation>, Error> {
        let table = "depaper_user_email_addresses";
        let email = Func::lower(Expr::col(Alias::new("email")));
        // The user can go back to an address from before, also to a confirmed one.
        let is_known = Condition::all()
            .add(Expr::col(Alias::new("user_id")).eq(user.id))
            .add(Expr::expr(email).eq(Func::lower(Expr::val(user.email.as_str()))));
        if !user.email.is_empty() && !exists(connection, table, is_known).await? {
            // An account that has never confirmed anything still has to.
            let stops_sign_in = before.is_some_and(|before| before.stops_sign_in);
            let entry = new_address(user.id, &user.email, stops_sign_in);
            connection.execute(&entry).await?;
        }
        self.unconfirmed(connection, user.id).await
    }

    /// The account and the address that a link would confirm, or nothing if the
    /// link is wrong, too old or not necessary anymore.
    pub async fn confirmation(&self, key: &str) -> Result<Option<Confirmation>, Error> {
        let mut connection = self.database().connection().await?;
        self.checked_confirmation(&mut connection, key).await
    }

    async fn checked_confirmation(
        &self,
        connection: &mut Connection,
        key: &str,
    ) -> Result<Option<Confirmation>, Error> {
        let Some((user, end, signature)) = read_confirmation(key, seconds()) else {
            return Ok(None);
        };
        let Some(waiting) = self.unconfirmed(connection, user).await? else {
            return Ok(None);
        };
        let text = signed(user, end, &waiting.email);
        let is_right = hmac::verify(self.secret_key(), &text, &signature).is_ok();
        Ok(is_right.then_some(waiting))
    }

    /// Notes that the user can read the mail of the address. The result is
    /// `false` if the link does not work, see [`Archive::confirmation`].
    pub async fn confirm_address(&self, key: &str) -> Result<bool, Error> {
        let mut connection = self.database().writer().await?;
        let waiting = self.checked_confirmation(&mut connection, key).await?;
        let (Some(waiting), Some((user, ..))) = (waiting, read_confirmation(key, seconds())) else {
            return Ok(false);
        };
        match connection.execute(&confirmed(user, &waiting.email)).await {
            Ok(rows) => Ok(rows == 1),
            // Another account has confirmed the same address.
            Err(error) if error.is_unique_violation() => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    /// Makes a link for each account with this mail address. An account that
    /// nobody can sign in to gets none.
    ///
    /// This takes longer if there is an account. So a visitor must have the
    /// answer before it begins.
    pub async fn new_password_links(&self, address: &str) -> Result<Vec<NewPasswordLink>, Error> {
        let address = address.trim();
        if address.is_empty() || address.contains('\0') {
            return Ok(Vec::new());
        }
        let accounts = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new("depaper_users"))
            .and_where(Expr::col(Alias::new("is_active")).eq(true))
            .and_where(Expr::col(Alias::new("is_internal")).eq(false))
            .cond_where(is_address(address))
            .order_by(Alias::new("id"), Order::Asc)
            .limit(MOST_ACCOUNTS)
            .take();
        let mut connection = self.database().connection().await?;
        let accounts: Vec<(i64,)> = connection.fetch_all(&accounts).await?;
        drop(connection);
        let mut links = Vec::new();
        for (id,) in accounts {
            links.extend(repeated(|| self.new_password_link(id)).await?);
        }
        Ok(links)
    }

    async fn new_password_link(&self, user: i64) -> Result<Option<NewPasswordLink>, Error> {
        let mut transaction = self.database().begin().await?;
        let lock = LockType::Share;
        if lock_account(&mut transaction, user, lock).await?.is_none() {
            return Ok(None);
        }
        let address = Query::select()
            .column(Alias::new("email"))
            .from(Alias::new("depaper_users"))
            .and_where(Expr::col(Alias::new("id")).eq(user))
            .take();
        let (email,): (String,) = transaction.fetch_one(&address).await?;
        let purpose = Purpose::NewPassword { address: &email };
        let key = self
            .insert_session(&mut transaction, user, NEW_PASSWORD_LINK, purpose)
            .await?;
        transaction.commit().await?;
        Ok(Some(NewPasswordLink {
            key: format!("{user}-{key}"),
            email,
        }))
    }

    /// The name of the account that a link is for, or nothing if the link is
    /// wrong, too old or used.
    pub async fn account_of_link(&self, link: &str) -> Result<Option<String>, Error> {
        let user = self.user_of_link(link).await?;
        Ok(user.map(|(user, _)| user.username))
    }

    async fn user_of_link<'a>(&self, link: &'a str) -> Result<Option<(User, &'a str)>, Error> {
        let Some((id, key)) = link.split_once('-') else {
            return Ok(None);
        };
        let Ok(id) = id.parse::<i64>() else {
            return Ok(None);
        };
        let user = match self.get::<User>(&Actor::system(), id, false).await {
            Ok(user) => user.object,
            Err(Error::NotFound) => return Ok(None),
            Err(error) => return Err(error),
        };
        // With another address, the old one leads to nothing.
        let address = &user.email;
        let mut connection = self.database().connection().await?;
        let holder = self
            .holder(&mut connection, key, Purpose::NewPassword { address })
            .await?;
        Ok((user.is_active && holder == Some(id)).then_some((user, key)))
    }

    /// Gives the account of a link its new password, and ends all sessions of
    /// the user. The link works once. The second factor stays, and so does the
    /// API token if the address was confirmed or an administrator has set it.
    pub async fn renew_password(
        &self,
        link: &str,
        password: String,
    ) -> Result<Option<Renewed>, Error> {
        let Some((user, key)) = self.user_of_link(link).await? else {
            return Ok(None);
        };
        let id = user.id;
        let mut input = UserInput {
            password: Some(NewPassword::new(password)),
            ..Default::default()
        };
        User::prepare(self, &Actor::system(), Some(&user), &mut input).await?;
        let user = User::changed(Some(&user), input)?;
        let mut transaction = self.database().begin().await?;
        let lock = LockType::Update;
        if lock_account(&mut transaction, id, lock).await?.is_none() {
            return Ok(None);
        }
        let purpose = Purpose::NewPassword {
            address: &user.email,
        };
        if !self.use_up(&mut transaction, key, purpose).await? {
            return Ok(None);
        }
        let hash = user.new_password.as_ref().map(password::Hash::as_str);
        let update = Query::update()
            .table(Alias::new("depaper_users"))
            .value(Alias::new("password_hash"), hash)
            .and_where(Expr::col(Alias::new("id")).eq(id))
            // Somebody can change the address during the slow hash.
            .and_where(Expr::col(Alias::new("email")).eq(user.email.as_str()))
            .take();
        if transaction.execute(&update).await? != 1 {
            return Ok(None);
        }
        session::end_all(&mut transaction, id).await?;
        if let Some(waiting) = self.unconfirmed(&mut transaction, id).await? {
            take_over(&mut transaction, id, &waiting.email).await?;
        }
        let needs_code = second_factor::is_required(&mut transaction, id).await?;
        transaction.commit().await?;
        crate::AccountChange::Password.record(id, &user.email);
        Ok(Some(Renewed {
            username: user.username,
            needs_code,
        }))
    }
}

/// Gives an account to the owner of its mail address. Until now, nobody knew
/// whether this person has signed up or a stranger has. So the token goes, and
/// the link from the mail counts as the confirmation.
async fn take_over(connection: &mut Connection, user: i64, address: &str) -> Result<(), Error> {
    let tokens = Query::delete()
        .from_table(Alias::new("depaper_api_tokens"))
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .take();
    connection.execute(&tokens).await?;
    // Only one account can have the confirmed address, and an error of the
    // database would end the transaction. If another account confirms it in this
    // moment, the new password fails, and the same link works again.
    let of_another = Expr::col(Alias::new("confirmed_email")).eq(address);
    let of_another = Condition::all().add(of_another);
    if !exists(connection, "depaper_user_email_addresses", of_another).await? {
        connection.execute(&confirmed(user, address)).await?;
    }
    Ok(())
}

/// An address that waits for its confirmation.
fn new_address(user: i64, email: &str, stops_sign_in: bool) -> InsertStatement {
    Query::insert()
        .into_table(Alias::new("depaper_user_email_addresses"))
        .columns(["user_id", "email", "is_primary", "is_confirmed"].map(Alias::new))
        .values_panic([
            user.into(),
            email.into(),
            stops_sign_in.into(),
            false.into(),
        ])
        .take()
}

/// Marks an address of a user as confirmed.
fn confirmed(user: i64, address: &str) -> UpdateStatement {
    Query::update()
        .table(Alias::new("depaper_user_email_addresses"))
        .value(Alias::new("is_confirmed"), true)
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .and_where(Expr::col(Alias::new("email")).eq(address))
        .take()
}

/// Makes two sign-ups wait for each other, so that only one of them is the
/// first one. SQLite has one writer at a time already.
async fn lock_sign_ups(connection: &mut Connection) -> Result<(), Error> {
    let lock = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_installation"))
        .lock(LockType::Update)
        .take();
    connection.fetch_one::<(i64,)>(&lock).await?;
    Ok(())
}

/// The IDs of the groups with these names, and the names without a group.
pub(crate) async fn groups(
    connection: &mut Connection,
    names: &[String],
) -> Result<(Vec<i64>, Vec<String>), Error> {
    if names.is_empty() {
        return Ok(Default::default());
    }
    let read = Query::select()
        .columns(["id", "name"].map(Alias::new))
        .from(Alias::new("depaper_groups"))
        .and_where(Expr::col(Alias::new("name")).is_in(names))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    let known: Vec<(i64, String)> = connection.fetch_all(&read).await?;
    let is_missing = |name: &&String| !known.iter().any(|(_, known)| known == *name);
    let missing = names.iter().filter(is_missing).cloned().collect();
    Ok((known.into_iter().map(|(id, _)| id).collect(), missing))
}

/// The sign-in takes a name in another case, and a link for a new password goes
/// to every account with the address. So a visitor gets neither a name nor an
/// address that differs only in the case from one in use.
async fn check_free(connection: &mut Connection, user: &User) -> Result<(), Error> {
    let mut problems = Problems::default();
    let name = Expr::col(Alias::new("username_fold")).eq(folded(&user.username));
    if exists(connection, "depaper_users", Condition::all().add(name)).await? {
        problems.add("username", Text::UserNameTaken);
    }
    if !user.email.is_empty() {
        // A corrected typo must not reserve the address. Keep the records from a
        // takeover, but only current or confirmed addresses count for sign-up.
        let current = is_address(&user.email);
        let confirmed = Condition::all()
            .add(is_address(&user.email))
            .add(Expr::col(Alias::new("is_confirmed")).eq(true));
        if exists(connection, "depaper_users", current).await?
            || exists(connection, "depaper_user_email_addresses", confirmed).await?
        {
            problems.add("email", Text::MailAddressTaken);
        }
    }
    Ok(problems.into_result(())?)
}

async fn exists(connection: &mut Connection, table: &str, rule: Condition) -> Result<bool, Error> {
    let first = Query::select()
        .expr(Expr::val(1_i64))
        .from(Alias::new(table))
        .cond_where(rule)
        .limit(1)
        .take();
    Ok(connection.fetch_optional::<(i64,)>(&first).await?.is_some())
}

/// Whether the column `email` has this address. SQLite changes the case of
/// ASCII letters only, so an address with others must also be able to match as
/// it is.
fn is_address(address: &str) -> Condition {
    let column = || Expr::col(Alias::new("email"));
    Condition::any()
        .add(column().eq(address))
        .add(Expr::expr(Func::lower(column())).eq(address.to_lowercase()))
}

/// What the link that confirms an address signs. With another address, the link
/// does not work.
fn signed(user: i64, end: i64, address: &str) -> Vec<u8> {
    format!("confirmed address {user} {end} {address}").into_bytes()
}

/// The current time in seconds since 1970.
fn seconds() -> i64 {
    now() / 1_000_000
}

/// The number of the user, the end of the link and the signature, or nothing if
/// the link is over or has another form. Nobody has checked the signature yet.
fn read_confirmation(key: &str, now: i64) -> Option<(i64, i64, Vec<u8>)> {
    let mut parts = key.splitn(3, '-');
    let user = parts.next()?.parse().ok()?;
    let end: i64 = parts.next()?.parse().ok()?;
    let signature = parts.next()?;
    if end <= now || signature.len() != 64 || !signature.is_ascii() {
        return None;
    }
    let bytes = (0..signature.len()).step_by(2);
    let bytes = bytes.map(|place| u8::from_str_radix(&signature[place..place + 2], 16).ok());
    Some((user, end, bytes.collect::<Option<_>>()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_for_an_address_has_an_end() {
        let signature = "0f".repeat(32);
        let key = format!("7-1000-{signature}");
        let expected = Some((7, 1000, vec![15; 32]));
        assert_eq!(read_confirmation(&key, 999), expected);
        assert_eq!(read_confirmation(&key, 1000), None);
        for wrong in [
            String::new(),
            "7".into(),
            "7-1000".into(),
            "7-1000-".into(),
            format!("x-1000-{signature}"),
            format!("7--{signature}"),
            format!("7-1000-{signature}0"),
            format!("7-1000-{}", "xy".repeat(32)),
            // The same number of bytes, but not of characters.
            format!("7-1000-{}", "ä".repeat(32)),
        ] {
            assert_eq!(read_confirmation(&wrong, 0), None, "{wrong}");
        }
    }
}
