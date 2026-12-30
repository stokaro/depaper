//! Mail accounts: the login data of the mailboxes that Depaper reads.
//!
//! The object that a reader gets has no password. A user can write one, and only
//! the code that signs in to the mail server reads it.

pub(crate) mod provider;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Order as Direction, Query};
use depaper_database::{Connection, FromRow, counted, escaped};
use depaper_texts::Text;

use crate::mails;
use crate::object::{Change, repeated};
use crate::secret::{Place, Seal, is_sealed, some_of};
use crate::{
    Action, Actor, Archive, Column, Editable, Error, Kind, Object, Opened, Order, Problems, Right,
    Secret, reasons, sharing, workflow,
};

/// The login data of a mailbox, without the secrets.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct MailAccount {
    pub id: i64,
    pub name: String,
    pub imap_server: String,
    /// An old installation can have an account without a port.
    pub imap_port: Option<i32>,
    /// A number of [`MailAccount::SECURITY`].
    pub imap_security: i32,
    pub username: String,
    /// Whether the password is an access token.
    pub is_token: bool,
    pub character_set: String,
    /// A number of [`MailAccount::TYPES`].
    pub account_type: i32,
    pub token_expires_at: Option<i64>,
    /// Only in a change with another password.
    #[sqlx(skip)]
    new_password: Option<Secret>,
    #[sqlx(skip)]
    new_refresh: Option<Secret>,
}

/// A change of an account. A field with `None` keeps its value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MailAccountInput {
    pub name: Option<String>,
    pub imap_server: Option<String>,
    pub imap_port: Option<i32>,
    pub imap_security: Option<i32>,
    pub username: Option<String>,
    /// With nothing but asterisks, the stored one stays.
    pub password: Option<Secret>,
    /// Supplied only by the provider callback, never by the account API.
    pub refresh_token: Option<Secret>,
    pub is_token: Option<bool>,
    pub character_set: Option<String>,
    pub account_type: Option<i32>,
    pub token_expires_at: Option<Option<i64>>,
}

impl MailAccount {
    pub const BY_ID: Order<Self> = Order::by("id");

    /// The longest text of each field except for the password.
    pub const LONGEST: usize = 256;

    /// How the connection is protected, with the numbers of the API.
    pub const SECURITY: [(i32, &'static str); 3] = [(1, "None"), (2, "TLS"), (3, "STARTTLS")];
    const TLS: i32 = 2;

    pub const TYPES: [(i32, &'static str); 3] = [(1, "IMAP"), (2, "Gmail"), (3, "Outlook")];
    const IMAP: i32 = 1;

    const CHARACTER_SET: &'static str = "UTF-8";

    /// What the stored password belongs to. With another value of these, a change
    /// needs the real password.
    fn server(&self) -> (&str, Option<i32>, i32) {
        (&self.imap_server, self.imap_port, self.imap_security)
    }
}

impl Object for MailAccount {
    const KIND: Kind = Kind::MailAccount;
    type Details = ();

    fn columns(_: &Actor) -> Vec<Column> {
        [
            "id",
            "name",
            "imap_server",
            "imap_port",
            "imap_security",
            "username",
            "is_token",
            "character_set",
            "account_type",
            "token_expires_at",
        ]
        .map(|name| Column::stored(Self::KIND, name))
        .into()
    }

    fn id(&self) -> i64 {
        self.id
    }
}

impl Editable for MailAccount {
    /// No two accounts have the same name, also with different owners.
    const TAKEN: (&'static str, Text) = ("name", Text::MailAccountNameTaken);
    type Input = MailAccountInput;

    fn changed(old: Option<&Self>, input: MailAccountInput) -> Result<Self, Problems> {
        let mut problems = Problems::default();
        let keeps_password = match (&input.password, old) {
            (None, None) => {
                problems.add("password", Text::FieldRequired);
                false
            }
            (Some(password), Some(_)) => password.is_mask(),
            (Some(_), None) => false,
            (None, Some(_)) => true,
        };
        let mut text = |field, new: Option<String>, old: Option<&String>| {
            new.or_else(|| old.cloned()).unwrap_or_else(|| {
                problems.add(field, Text::FieldRequired);
                String::new()
            })
        };
        // A manually supplied token cannot be renewed with the previous grant.
        let previous_expiry = old
            .filter(|old| keeps_password || provider::MailProvider::for_server(old).is_none())
            .and_then(|old| old.token_expires_at);
        let account = Self {
            id: old.map_or(0, |old| old.id),
            name: text("name", input.name, old.map(|old| &old.name)),
            imap_server: text(
                "imap_server",
                input.imap_server,
                old.map(|old| &old.imap_server),
            ),
            username: text("username", input.username, old.map(|old| &old.username)),
            imap_port: input.imap_port.or(old.and_then(|old| old.imap_port)),
            imap_security: input
                .imap_security
                .or(old.map(|old| old.imap_security))
                .unwrap_or(Self::TLS),
            is_token: input
                .is_token
                .unwrap_or_else(|| old.is_some_and(|old| old.is_token)),
            character_set: input
                .character_set
                .or(old.map(|old| old.character_set.clone()))
                .unwrap_or_else(|| Self::CHARACTER_SET.into()),
            account_type: input
                .account_type
                .or(old.map(|old| old.account_type))
                .unwrap_or(Self::IMAP),
            token_expires_at: input.token_expires_at.unwrap_or(previous_expiry),
            new_password: input.password.filter(|_| !keeps_password),
            new_refresh: input.refresh_token,
        };
        if old.is_none() && account.imap_port.is_none() {
            problems.add("imap_port", Text::FieldRequired);
        }
        if keeps_password && old.is_some_and(|old| old.server() != account.server()) {
            problems.add("password", Text::PasswordOfOtherServer);
        }
        problems.into_result(account)
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        let mut values = vec![
            ("name", self.name.as_str().into()),
            ("imap_server", self.imap_server.as_str().into()),
            ("imap_port", self.imap_port.into()),
            ("imap_security", self.imap_security.into()),
            ("username", self.username.as_str().into()),
            ("is_token", self.is_token.into()),
            ("character_set", self.character_set.as_str().into()),
            ("account_type", self.account_type.into()),
            ("token_expires_at", self.token_expires_at.into()),
        ];
        // The sealed password depends on the ID, so `save_parts` writes it.
        if self.id == 0 {
            values.push(("password", "".into()));
        }
        values
    }

    async fn save_parts(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        let mailbox = |account: &Self| (account.imap_server.clone(), account.username.clone());
        if old.is_some_and(|old| mailbox(old) != mailbox(self)) {
            let rules = Query::select()
                .column(Alias::new("id"))
                .from(Alias::new(Kind::MailRule.place().table))
                .and_where(Expr::col(Alias::new("account_id")).eq(id))
                .take();
            mails::forget_validity(change.connection, rules).await?;
        }
        let Some(password) = &self.new_password else {
            return Ok(());
        };
        let seal = change.seal()?;
        let sealed = seal.close(password, &place(id, "password", self.server()))?;
        let mut update = Query::update()
            .table(Alias::new(Self::KIND.place().table))
            .value(Alias::new("password"), sealed)
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .take();
        if let Some(old) = old {
            let stored = Stored::read(change.connection, Some(id), false).await?;
            let is_lost = |stored: &Stored| !stored.can_open("refresh_token", seal);
            // A new server or a manual replacement of a provider token ends
            // the old grant. Also drop an unreadable token on password reset.
            if old.server() != self.server()
                || provider::MailProvider::for_server(old).is_some()
                || stored.iter().any(is_lost)
            {
                update.value(Alias::new("refresh_token"), Option::<String>::None);
            }
        } else if let Some(refresh) = &self.new_refresh {
            let token = seal.close(refresh, &place(id, "refresh_token", self.server()))?;
            update.value(Alias::new("refresh_token"), token);
        }
        change.connection.execute(&update).await?;
        Ok(())
    }

    /// The database deletes the rules of the account, and what is left of them has
    /// to go too.
    async fn before_deletion(&self, change: &mut Change<'_>) -> Result<(), Error> {
        let rules = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(Kind::MailRule.place().table))
            .and_where(Expr::col(Alias::new("account_id")).eq(self.id))
            .order_by(Alias::new("id"), Direction::Asc)
            .take();
        let rules: Vec<(i64,)> = change.connection.fetch_all(&rules).await?;
        let rules: Vec<_> = rules.into_iter().map(|(id,)| id).collect();
        if !rules.is_empty() {
            if let Some(kind) = Kind::MailRule.place().grants() {
                sharing::remove_all(change.connection, kind, &rules).await?;
            }
            workflow::before_deletion(change, Kind::MailRule, rules).await?;
        }
        workflow::before_deletion(change, Self::KIND, vec![self.id]).await
    }
}

/// Where a secret of an account belongs. After a move to another account or
/// another server, nobody can open it.
pub(crate) fn place(
    id: i64,
    column: &str,
    (server, port, security): (&str, Option<i32>, i32),
) -> Place {
    let use_for = &[server.into(), port.into(), security.into()];
    Place::new(Kind::MailAccount.place().table, id, column, use_for)
}

/// The secrets of an account, as the database has them, with what they are for.
#[derive(FromRow)]
struct Stored {
    id: i64,
    name: String,
    imap_server: String,
    imap_port: Option<i32>,
    imap_security: i32,
    username: String,
    account_type: i32,
    is_token: bool,
    token_expires_at: Option<i64>,
    password: String,
    refresh_token: Option<String>,
}

impl Stored {
    /// All accounts, or one of them.
    async fn read(
        connection: &mut Connection,
        id: Option<i64>,
        lock: bool,
    ) -> Result<Vec<Self>, Error> {
        let columns = [
            "id",
            "name",
            "imap_server",
            "imap_port",
            "imap_security",
            "username",
            "account_type",
            "is_token",
            "token_expires_at",
            "password",
            "refresh_token",
        ];
        let mut rows = Query::select()
            .columns(columns.map(Alias::new))
            .from(Alias::new(Kind::MailAccount.place().table))
            .order_by(Alias::new("id"), Direction::Asc)
            .take();
        if let Some(id) = id {
            rows.and_where(Expr::col(Alias::new("id")).eq(id));
        }
        if lock {
            rows.lock(LockType::Update);
        }
        Ok(connection.fetch_all(&rows).await?)
    }

    fn secrets(&self) -> impl Iterator<Item = (&'static str, &str)> {
        let token = self.refresh_token.as_deref();
        let token = token.map(|token| ("refresh_token", token));
        [("password", &*self.password)].into_iter().chain(token)
    }

    /// See [`MailAccount::server`].
    fn server(&self) -> (&str, Option<i32>, i32) {
        (&self.imap_server, self.imap_port, self.imap_security)
    }

    fn place(&self, column: &str) -> Place {
        place(self.id, column, self.server())
    }

    fn is_readable(&self, seal: &Seal) -> bool {
        self.secrets()
            .all(|(column, _)| self.can_open(column, seal))
    }

    /// Also if there is no such secret.
    fn can_open(&self, column: &str, seal: &Seal) -> bool {
        let mut secrets = self.secrets().filter(|(name, _)| *name == column);
        secrets.all(|(_, stored)| seal.open(stored, &self.place(column)).is_ok())
    }

    /// The columns with a secret that nobody has sealed yet, in their new form.
    fn to_seal(&self, seal: &Seal) -> Result<Vec<(&'static str, String)>, Error> {
        let open = self.secrets().filter(|(_, stored)| !is_sealed(stored));
        let sealed = open.filter_map(|(column, stored)| {
            let place = self.place(column);
            let secret = seal.open(stored, &place).ok()?;
            Some(seal.close(&secret, &place).map(|sealed| (column, sealed)))
        });
        sealed.collect()
    }
}

/// What somebody needs to sign in to a mailbox.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailLogin {
    pub server: String,
    pub port: i32,
    /// A number of [`MailAccount::SECURITY`].
    pub security: i32,
    pub username: String,
    pub password: Secret,
    pub is_token: bool,
}

impl Archive {
    /// The login data of a new account, or of an existing one with these changes.
    /// Test edits stay in memory. An expired provider token is renewed and
    /// stored before the test or fetch. The connection needs no account name.
    ///
    /// The stored password counts only for the server of the account, as for a
    /// change.
    pub async fn mail_login(
        &self,
        actor: &Actor,
        id: Option<i64>,
        mut input: MailAccountInput,
    ) -> Result<MailLogin, Error> {
        input.name.get_or_insert_default();
        let (account, stored) = match id {
            None => {
                actor.require(Right::To(Action::Add, Kind::MailAccount))?;
                (MailAccount::changed(None, input)?, None)
            }
            Some(id) => {
                let _place = self.mail_renewals.enter(id).await;
                let opened = self.open::<MailAccount>(actor, id).await?;
                let current = &opened.current().object;
                let account = MailAccount::changed(Some(current), input)?;
                let stored = match account.new_password {
                    Some(_) => None,
                    None if provider::MailProvider::for_account(current).is_some_and(
                        |provider| {
                            self.mail_tokens
                                .as_ref()
                                .is_some_and(|issuer| issuer.configured(provider))
                        },
                    ) =>
                    {
                        if account.username.trim().is_empty() || !account.is_token {
                            None
                        } else if current
                            .token_expires_at
                            .is_some_and(|end| end <= crate::now())
                        {
                            self.renew_mail(current).await?
                        } else {
                            opened.password().await?
                        }
                    }
                    None => opened.password().await?,
                };
                (account, stored)
            }
        };
        let Some(password) = account.new_password.or(stored) else {
            return Err(Problems::one("password", Text::PasswordUnreadable).into());
        };
        let Some(port) = account.imap_port else {
            return Err(Problems::one("imap_port", Text::FieldRequired).into());
        };
        Ok(MailLogin {
            server: account.imap_server,
            port,
            security: account.imap_security,
            username: account.username,
            password,
            is_token: account.is_token,
        })
    }
}

impl Opened<'_, MailAccount> {
    /// The password for the server of this account. There is none if nobody can
    /// read it anymore, and somebody has to enter it again.
    pub async fn password(&self) -> Result<Option<Secret>, Error> {
        let seal = self.archive.seal()?;
        let mut connection = self.archive.database().connection().await?;
        let account = &self.current().object;
        let stored = Stored::read(&mut connection, Some(account.id), false).await?;
        let stored = stored.into_iter().next().ok_or(Error::NotFound)?;
        // Otherwise the caller could send a new password to the old server.
        if stored.server() != account.server() {
            return Err(Error::ChangedMeanwhile);
        }
        Ok(seal.open(&stored.password, &stored.place("password")).ok())
    }
}

impl Archive {
    /// Seals the passwords of mail accounts that a takeover has left in clear
    /// text, because it has no key. A server calls this at its start. A problem is
    /// only in the log, and the next start tries it again.
    pub async fn seal_mail_accounts(&self) {
        match self.try_to_seal_mail_accounts().await {
            Ok(0) => {}
            Ok(count) => tracing::info!(
                "the passwords of {} are encrypted now",
                counted(count, "mail account")
            ),
            Err(error) => tracing::error!(
                "cannot encrypt the passwords of mail accounts, and the next start tries it \
                 again: {}",
                reasons(&error)
            ),
        }
    }

    async fn try_to_seal_mail_accounts(&self) -> Result<usize, Error> {
        let seal = self.seal()?;
        let mut connection = self.database().connection().await?;
        let accounts = Stored::read(&mut connection, None, false).await?;
        drop(connection);
        let unreadable = accounts.iter().filter(|account| !account.is_readable(seal));
        let unreadable: Vec<_> = unreadable
            .map(|account| format!("{} ({})", escaped(&account.name), account.id))
            .collect();
        if !unreadable.is_empty() {
            tracing::warn!(
                "nobody can read the stored passwords of {}, most likely because \
                 PAPERLESS_SECRET_KEY has changed; enter them again: {}",
                counted(unreadable.len(), "mail account"),
                some_of(&unreadable)
            );
        }
        let mut count = 0;
        for account in accounts {
            if account.secrets().all(|(_, stored)| is_sealed(stored)) {
                continue;
            }
            count += usize::from(repeated(|| self.seal_mail_account(seal, account.id)).await?);
        }
        Ok(count)
    }

    async fn seal_mail_account(&self, seal: &Seal, id: i64) -> Result<bool, Error> {
        let mut transaction = self.database().begin().await?;
        // Somebody can have changed or deleted it in the meantime.
        let account = Stored::read(&mut transaction, Some(id), true).await?;
        let Some(account) = account.into_iter().next() else {
            return Ok(false);
        };
        let changed = Self::protect_account(&mut transaction, seal, account).await?;
        transaction.commit().await?;
        Ok(changed)
    }

    pub(crate) async fn seal_restored_accounts(
        &self,
        transaction: &mut Connection,
    ) -> Result<(), Error> {
        for account in Stored::read(transaction, None, true).await? {
            if account.secrets().any(|(_, stored)| !is_sealed(stored)) {
                Self::protect_account(transaction, self.seal()?, account).await?;
            }
        }
        Ok(())
    }

    async fn protect_account(
        transaction: &mut Connection,
        seal: &Seal,
        account: Stored,
    ) -> Result<bool, Error> {
        let id = account.id;
        let sealed = account.to_seal(seal)?;
        if sealed.is_empty() {
            return Ok(false);
        }
        let update = Query::update()
            .table(Alias::new(Kind::MailAccount.place().table))
            .values(
                sealed
                    .into_iter()
                    .map(|(column, sealed)| (Alias::new(column), sealed.into())),
            )
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .take();
        transaction.execute(&update).await?;
        Ok(true)
    }
}
