//! Administrators that no other administrator creates.

use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Query};

use crate::{Actor, Archive, Error, NewPassword, SharingInput, User, UserInput};

/// An account with all rights. Somebody with access to the server asks for it.
pub struct NewAdministrator {
    pub username: String,
    pub email: String,
    /// It does not have to follow the rules for passwords. Without one, nobody
    /// can sign in with a password.
    pub password: Option<String>,
}

/// What happened to the administrator from the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstAdministrator {
    Created,
    /// An account with this name exists. It stays as it is.
    NameExists,
    SuperuserExists,
}

impl Archive {
    pub async fn create_administrator(&self, new: NewAdministrator) -> Result<(), Error> {
        self.insert_administrator(new, false).await
    }

    async fn insert_administrator(
        &self,
        new: NewAdministrator,
        has_any_name: bool,
    ) -> Result<(), Error> {
        let input = UserInput {
            username: Some(new.username),
            has_any_name,
            email: Some(new.email),
            is_staff: Some(true),
            is_superuser: Some(true),
            password: new.password.map(NewPassword::without_rules),
            ..Default::default()
        };
        self.create::<User>(&Actor::system(), input, SharingInput::default())
            .await?;
        Ok(())
    }

    /// Creates the administrator only in an archive that has none, and never
    /// changes an existing account. The name can break the rule for new users,
    /// because the settings of an existing installation must not stop the start.
    pub async fn create_first_administrator(
        &self,
        new: NewAdministrator,
    ) -> Result<FirstAdministrator, Error> {
        let username = new.username.clone();
        if let Some(reason) = self.reason_against(&username).await? {
            return Ok(reason);
        }
        match self.insert_administrator(new, true).await {
            Ok(()) => Ok(FirstAdministrator::Created),
            // Another process can have done the same at this moment.
            Err(error) => self.reason_against(&username).await?.ok_or(error),
        }
    }

    /// Whether nobody has an account and there is no document.
    pub async fn is_new(&self) -> Result<bool, Error> {
        let mut connection = self.database().connection().await?;
        for table in ["depaper_users", "depaper_documents"] {
            let first = Query::select()
                .column(Alias::new("id"))
                .from(Alias::new(table))
                .limit(1)
                .take();
            if connection.fetch_optional::<(i64,)>(&first).await?.is_some() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn reason_against(&self, username: &str) -> Result<Option<FirstAdministrator>, Error> {
        let mut connection = self.database().connection().await?;
        let accounts = Query::select()
            .column(Alias::new("username"))
            .from(Alias::new("depaper_users"))
            .cond_where(
                Condition::any()
                    .add(Expr::col(Alias::new("username")).eq(username))
                    .add(Expr::col(Alias::new("is_superuser")).eq(true)),
            )
            .take();
        let accounts: Vec<(String,)> = connection.fetch_all(&accounts).await?;
        Ok(if accounts.iter().any(|(name,)| name == username) {
            Some(FirstAdministrator::NameExists)
        } else if accounts.is_empty() {
            None
        } else {
            Some(FirstAdministrator::SuperuserExists)
        })
    }
}
