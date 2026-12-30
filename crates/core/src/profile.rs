//! What a user sees and changes of the own account. This needs no permission.

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_database::{Connection, FromRow};
use depaper_texts::Text;
use serde_json::Value;

use crate::account_log::{Did, tell};
use crate::object::{Editable, Opened, repeated};
use crate::session::lock_own_account;
use crate::{
    Actor, Archive, Confirmation, Error, NewPassword, Problems, SharingDetails, SharingInput, User,
    UserInput, password, sign_in,
};

const LINKS: &str = "depaper_social_accounts";
const TOKENS: &str = "depaper_api_tokens";

/// The own account.
#[derive(Clone, Debug)]
pub struct Profile {
    pub user: User,
    /// An account that an identity provider has created has none.
    pub has_password: bool,
    pub links: Vec<LinkedAccount>,
}

/// An account at an identity provider with which the user can sign in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedAccount {
    pub id: i64,
    /// The name of the provider in the settings.
    pub provider: String,
    /// What the person is called there.
    pub name: String,
}

/// What users can change themselves. Everything else needs somebody who manages accounts.
#[derive(Clone, Default)]
pub struct ProfileInput {
    pub email: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    /// All sessions of the user end with a new one.
    pub password: Option<NewPassword>,
}

#[derive(FromRow)]
struct Link {
    id: i64,
    provider: String,
    provider_uid: String,
    details: String,
}

impl Link {
    /// The provider has told these things about the person, in this form or in one of two parts.
    fn name(&self) -> Option<String> {
        const NAMES: [&str; 5] = ["preferred_username", "username", "login", "email", "name"];
        let details: Value = serde_json::from_str(&self.details).ok()?;
        let parts = [&details, &details["userinfo"], &details["id_token"]];
        let mut names = parts
            .into_iter()
            .flat_map(|part| NAMES.map(|name| part[name].as_str().unwrap_or_default().trim()));
        names.find(|name| !name.is_empty()).map(str::to_owned)
    }
}

impl Archive {
    pub async fn profile(&self, actor: &Actor) -> Result<Profile, Error> {
        let user = self.own_account(actor).await?;
        let mut connection = self.database().connection().await?;
        let hash = Query::select()
            .column(Alias::new("password_hash"))
            .from(Alias::new("depaper_users"))
            .and_where(Expr::col(Alias::new("id")).eq(user.id))
            .take();
        let hash: Option<(String,)> = connection.fetch_optional(&hash).await?;
        let (hash,) = hash.ok_or(Error::NotFound)?;
        let links = links(&mut connection, user.id).await?.into_iter();
        let links = links.map(|link| LinkedAccount {
            id: link.id,
            name: link.name().unwrap_or(link.provider_uid),
            provider: link.provider,
        });
        Ok(Profile {
            user,
            has_password: password::is_usable(&hash),
            links: links.collect(),
        })
    }

    /// The API token of the user, if there is one already.
    pub async fn existing_token(&self, actor: &Actor) -> Result<Option<String>, Error> {
        let user = actor.user_id().ok_or(Error::NotFound)?;
        let token = Query::select()
            .column(Alias::new("token"))
            .from(Alias::new(TOKENS))
            .and_where(Expr::col(Alias::new("user_id")).eq(user))
            .take();
        let mut connection = self.database().connection().await?;
        let token: Option<(String,)> = connection.fetch_optional(&token).await?;
        Ok(token.map(|(token,)| token))
    }

    /// A new mail address waits for its confirmation. The result is what the link in a mail needs.
    pub async fn change_profile(
        &self,
        actor: &Actor,
        input: ProfileInput,
    ) -> Result<Option<Confirmation>, Error> {
        let user = actor.user_id().ok_or(Error::NotFound)?;
        let has_new_password = input.password.is_some();
        let mut input = UserInput {
            email: input.email,
            first_name: input.first_name,
            last_name: input.last_name,
            password: input.password,
            ..Default::default()
        };
        // Nobody needs a right for the own account, and the input has nothing else.
        let system = Actor::system();
        let opened = self.open::<User>(&system, user).await?;
        User::prepare(self, &system, Some(&opened.current().object), &mut input).await?;
        let change = || self.try_to_change_profile(actor, &opened, input.clone());
        let (change, waiting) = repeated(change).await?;
        opened.announce(&change);
        let (old, new) = change;
        if has_new_password {
            tell(actor, &new.username, Did::SetPassword);
        }
        if new.email != old.email {
            tell(actor, &new.username, Did::ChangeAddress);
        }
        Ok(waiting)
    }

    async fn try_to_change_profile(
        &self,
        actor: &Actor,
        opened: &Opened<'_, User>,
        input: UserInput,
    ) -> Result<((User, User), Option<Confirmation>), Error> {
        let mut transaction = self.database().begin().await?;
        let (user, _) = lock_own_account(&mut transaction, actor).await?;
        let before = self.unconfirmed(&mut transaction, user).await?;
        let (sharing, shown) = (SharingInput::default(), SharingDetails::default());
        let write = opened.write(&mut transaction, input, &sharing, shown, false, &|_| Ok(()));
        let (change, _) = write.await?;
        let waiting = match change.0.email == change.1.email {
            true => None,
            false => {
                let note = self.note_new_address(&mut transaction, &change.1, before);
                note.await?
            }
        };
        transaction.commit().await?;
        Ok((change, waiting))
    }

    /// Makes a new API token. Every app with the old one has to sign in again.
    pub async fn renew_token(&self, actor: &Actor) -> Result<String, Error> {
        let token = repeated(|| self.try_to_renew_token(actor)).await?;
        tell(actor, actor.name().unwrap_or_default(), Did::CreateToken);
        Ok(token)
    }

    async fn try_to_renew_token(&self, actor: &Actor) -> Result<String, Error> {
        let mut transaction = self.database().begin().await?;
        let (user, _) = lock_own_account(&mut transaction, actor).await?;
        let delete = Query::delete()
            .from_table(Alias::new(TOKENS))
            .and_where(Expr::col(Alias::new("user_id")).eq(user))
            .take();
        transaction.execute(&delete).await?;
        let (token, email) = sign_in::token(&mut transaction, user).await?;
        transaction.commit().await?;
        if let Some(email) = email {
            crate::AccountChange::Token.record(user, &email);
        }
        Ok(token)
    }

    /// Removes a link to an identity provider. The account stays, so the last way to sign in to it
    /// has to stay too. A password counts only if it can open a browser session.
    pub async fn unlink(
        &self,
        actor: &Actor,
        link: i64,
        password_sign_in: bool,
        providers: &[&str],
    ) -> Result<(), Error> {
        repeated(|| self.try_to_unlink(actor, link, password_sign_in, providers)).await?;
        tell(actor, actor.name().unwrap_or_default(), Did::RemoveLink);
        Ok(())
    }

    async fn try_to_unlink(
        &self,
        actor: &Actor,
        link: i64,
        password_sign_in: bool,
        providers: &[&str],
    ) -> Result<(), Error> {
        let mut transaction = self.database().begin().await?;
        // Two requests at the same moment could remove the last two.
        let (user, hash) = lock_own_account(&mut transaction, actor).await?;
        let links = links(&mut transaction, user).await?;
        let Some(chosen) = links.iter().find(|known| known.id == link) else {
            return Err(Problems::one("id", Text::LinkUnknown).into());
        };
        // A takeover can leave links to services no longer configured.
        let active = |known: &Link| providers.contains(&known.provider.as_str());
        let last_active =
            active(chosen) && !links.iter().any(|other| other.id != link && active(other));
        if links.len() == 1 || last_active {
            if !password_sign_in {
                return Err(Problems::one("id", Text::LastProvider).into());
            }
            if !password::is_usable(&hash) {
                return Err(Problems::one("id", Text::LastWayToSignIn).into());
            }
        }
        let delete = Query::delete()
            .from_table(Alias::new(LINKS))
            .and_where(Expr::col(Alias::new("id")).eq(link))
            .take();
        transaction.execute(&delete).await?;
        transaction.commit().await?;
        Ok(())
    }
}

async fn links(connection: &mut Connection, user: i64) -> Result<Vec<Link>, Error> {
    let links = Query::select()
        .columns(["id", "provider", "provider_uid", "details"].map(Alias::new))
        .from(Alias::new(LINKS))
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    Ok(connection.fetch_all(&links).await?)
}
