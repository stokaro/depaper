//! A provider vouches for a subject, never for a local account with a
//! similar name. Only a link made by the account owner identifies a user.

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use serde_json::json;

use super::{PasswordCheck, PasswordOnly};
use crate::account_log::{Did, tell};
use crate::object::repeated;
use crate::session::{lock_account, lock_own_account};
use crate::{Actor, Archive, Error, User, account, group, now, second_factor};

const LINKS: &str = "depaper_social_accounts";

/// Claims from a verified provider response. Keep tokens out of the profile.
#[derive(Clone, Copy)]
pub struct ProviderIdentity<'a> {
    pub provider: &'a str,
    pub subject: &'a str,
    pub name: Option<&'a str>,
    pub groups: &'a [String],
    /// Only a trusted method in the signed ID token can satisfy this step.
    pub satisfies_mfa: bool,
}

#[derive(Clone, Copy, Default)]
pub struct ProviderRules<'a> {
    pub sync_groups: bool,
    pub superuser_group: Option<&'a str>,
    pub staff_group: Option<&'a str>,
}

impl ProviderIdentity<'_> {
    fn details(&self) -> String {
        json!({"name": self.name}).to_string()
    }

    /// Check exact equality in Rust too. Some databases ignore trailing
    /// spaces when comparing strings.
    async fn linked(
        &self,
        connection: &mut Connection,
        lock: bool,
    ) -> Result<Option<(i64, i64)>, Error> {
        let mut read = Query::select()
            .columns(["id", "user_id", "provider", "provider_uid"].map(Alias::new))
            .from(Alias::new(LINKS))
            .and_where(Expr::col(Alias::new("provider")).eq(self.provider))
            .and_where(Expr::col(Alias::new("provider_uid")).eq(self.subject))
            .take();
        if lock {
            read.lock(LockType::Update);
        }
        let row: Option<(i64, i64, String, String)> = connection.fetch_optional(&read).await?;
        Ok(row.and_then(|(id, user, provider, subject)| {
            (provider == self.provider && subject == self.subject).then_some((id, user))
        }))
    }

    pub(crate) async fn attach(
        &self,
        connection: &mut Connection,
        user: i64,
    ) -> Result<bool, Error> {
        if self.subject.is_empty() || self.subject.chars().nth(191).is_some() {
            return Ok(false);
        }
        let add = Query::insert()
            .into_table(Alias::new(LINKS))
            .columns(
                [
                    "user_id",
                    "provider",
                    "provider_uid",
                    "details",
                    "linked_at",
                ]
                .map(Alias::new),
            )
            .values_panic([
                user.into(),
                self.provider.into(),
                self.subject.into(),
                self.details().into(),
                now().into(),
            ])
            .take();
        match connection.execute(&add).await {
            Ok(_) => Ok(true),
            Err(error) if error.is_unique_violation() => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    /// The provider can withdraw the rights of the last administrator.
    /// Ordinary user edits still have to keep an administrator.
    async fn synchronize(
        &self,
        connection: &mut Connection,
        actor: &Actor,
        rules: ProviderRules<'_>,
    ) -> Result<bool, Error> {
        let user = actor.user_id().ok_or(Error::NotFound)?;
        if rules.sync_groups {
            let (groups, _) = account::groups(connection, self.groups).await?;
            group::replace(
                connection,
                ("depaper_user_groups", "user_id"),
                user,
                "group_id",
                &groups,
            )
            .await?;
        }
        let member = |name: &str| self.groups.iter().any(|group| group == name);
        let admin = rules.superuser_group.map_or(actor.is_superuser(), member);
        let staff = if rules.superuser_group.is_some() && admin {
            true
        } else {
            rules
                .staff_group
                .map_or(actor.is_staff(), |name| admin || member(name))
        };
        if (admin, staff) == (actor.is_superuser(), actor.is_staff()) {
            return Ok(false);
        }
        let roles = Query::update()
            .table(Alias::new("depaper_users"))
            .value(Alias::new("is_superuser"), admin)
            .value(Alias::new("is_staff"), staff)
            .and_where(Expr::col(Alias::new("id")).eq(user))
            .take();
        connection.execute(&roles).await?;
        Ok(actor.is_superuser() && !admin && !User::other_administrator(connection, user).await?)
    }
}

impl Archive {
    /// Called only after confirming the link from the signed-in profile.
    /// The unique index decides concurrent requests from different users.
    pub async fn link_provider(
        &self,
        actor: &Actor,
        identity: ProviderIdentity<'_>,
    ) -> Result<bool, Error> {
        let linked = repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let (user, _) = lock_own_account(&mut transaction, actor).await?;
            if !identity.attach(&mut transaction, user).await? {
                return Ok(false);
            }
            transaction.commit().await?;
            Ok(true)
        })
        .await?;
        if linked {
            tell(actor, actor.name().unwrap_or_default(), Did::AddLink);
        }
        Ok(linked)
    }

    /// An unknown subject can be invited to sign up. Inactive users cannot.
    pub async fn provider_sign_in(
        &self,
        identity: ProviderIdentity<'_>,
        rules: ProviderRules<'_>,
    ) -> Result<PasswordCheck, Error> {
        repeated(|| self.try_provider_sign_in(identity, rules)).await
    }

    async fn try_provider_sign_in(
        &self,
        identity: ProviderIdentity<'_>,
        rules: ProviderRules<'_>,
    ) -> Result<PasswordCheck, Error> {
        let mut transaction = self.database().begin().await?;
        let Some((link, user)) = identity.linked(&mut transaction, false).await? else {
            return Ok(PasswordCheck::Wrong);
        };
        if lock_account(&mut transaction, user, LockType::Update)
            .await?
            .is_none()
        {
            return Ok(PasswordCheck::Inactive);
        }
        // Unlink takes the same account lock. A link removed while waiting
        // or replaced with a new one no longer authorizes this request.
        if identity.linked(&mut transaction, true).await? != Some((link, user)) {
            return Ok(PasswordCheck::Wrong);
        }
        let Some(actor) = Actor::of_user(&mut transaction, user).await? else {
            return Ok(PasswordCheck::Inactive);
        };
        if self.needs_confirmation()
            && let Some(waiting) = self.unconfirmed(&mut transaction, user).await?
            && waiting.stops_sign_in
        {
            return Ok(PasswordCheck::Unconfirmed(waiting));
        }
        let lost_admin = identity
            .synchronize(&mut transaction, &actor, rules)
            .await?;
        let seen = Query::update()
            .table(Alias::new(LINKS))
            .value(Alias::new("last_login_at"), now())
            .and_where(Expr::col(Alias::new("id")).eq(link))
            .take();
        transaction.execute(&seen).await?;
        let actor = Actor::of_user(&mut transaction, user)
            .await?
            .ok_or(Error::NotFound)?;
        let needs_code =
            !identity.satisfies_mfa && second_factor::is_required(&mut transaction, user).await?;
        transaction.commit().await?;
        if lost_admin {
            tracing::warn!(
                "provider sign-in removed the last active administrator. Run createsuperuser on the server to restore access"
            );
        }
        Ok(if needs_code {
            PasswordCheck::NeedsCode(PasswordOnly(actor))
        } else {
            PasswordCheck::Right(actor)
        })
    }
}
