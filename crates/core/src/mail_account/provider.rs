//! Mailbox credentials issued by the two supported providers. The server
//! handles HTTP. Only the archive sees the credentials stored in its database.

use super::{MailAccount, MailAccountInput, Stored};
use crate::Object;
use crate::{Action, Actor, Archive, Error, Kind, Right, Secret, SharingInput, Written, now};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use futures_util::future::BoxFuture;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailProvider {
    Gmail,
    Outlook,
}

impl MailProvider {
    fn settings(self) -> (i32, &'static str, &'static str) {
        match self {
            Self::Gmail => (2, "imap.gmail.com", "Gmail"),
            Self::Outlook => (3, "outlook.office365.com", "Outlook"),
        }
    }

    /// A manual replacement on the same server ends the old grant, even if
    /// someone temporarily switched the account to a different login method.
    pub(super) fn for_server(account: &MailAccount) -> Option<Self> {
        [Self::Gmail, Self::Outlook].into_iter().find(|provider| {
            let (_, host, _) = provider.settings();
            account.server() == (host, Some(993), MailAccount::TLS)
        })
    }

    /// Renew only when the provider, authentication method, TLS and host agree.
    pub(super) fn for_account(account: &MailAccount) -> Option<Self> {
        Self::for_server(account)
            .filter(|provider| account.is_token && account.account_type == provider.settings().0)
    }
}

/// A code from the browser is bound to the callback and its one-time verifier.
pub enum MailGrant {
    Code { code: Secret, verifier: Secret },
    Refresh(Secret),
}

/// Access ends at a UTC time in microseconds. A provider can rotate a refresh
/// token. Omitting it during a renewal leaves the existing one in place.
pub struct MailTokens {
    pub access: Secret,
    pub refresh: Option<Secret>,
    pub expires_at: i64,
}

pub trait MailTokenSource: std::fmt::Debug + Send + Sync {
    /// Installations without a registration can still use manually supplied tokens.
    fn configured(&self, _provider: MailProvider) -> bool {
        true
    }
    fn request(
        &self,
        provider: MailProvider,
        grant: MailGrant,
    ) -> BoxFuture<'_, Option<MailTokens>>;
}

impl Archive {
    /// Store both credentials in the transaction that creates the mailbox.
    /// No account survives a refused or incomplete exchange.
    pub async fn connect_mail(
        &self,
        actor: &Actor,
        provider: MailProvider,
        code: Secret,
        verifier: Secret,
    ) -> Result<Option<i64>, Error> {
        actor.require(Right::To(Action::Add, Kind::MailAccount))?;
        let Some(source) = &self.mail_tokens else {
            return Ok(None);
        };
        let Some(tokens) = source
            .request(provider, MailGrant::Code { code, verifier })
            .await
        else {
            return Ok(None);
        };
        if tokens.refresh.is_none() || tokens.expires_at <= now() {
            return Ok(None);
        }
        let (kind, host, name) = provider.settings();
        let input = MailAccountInput {
            name: Some(format!("{name} {}", jiff::Timestamp::now())),
            imap_server: Some(host.to_owned()),
            imap_port: Some(993),
            imap_security: Some(MailAccount::TLS),
            username: Some(String::new()),
            password: Some(tokens.access),
            refresh_token: tokens.refresh,
            is_token: Some(true),
            account_type: Some(kind),
            token_expires_at: Some(Some(tokens.expires_at)),
            ..Default::default()
        };
        let row = self
            .create::<MailAccount>(actor, input, SharingInput::default())
            .await?;
        Ok(Some(match row {
            Written::Shown(found) => found.object.id,
            Written::Hidden(id) => id,
        }))
    }
}

impl Stored {
    // Renaming the mailbox during renewal must not lose a rotated token.
    fn for_login(&self, account: &MailAccount) -> bool {
        self.server() == account.server()
            && self.account_type == account.account_type
            && self.is_token == account.is_token
            && self.token_expires_at == account.token_expires_at
            && self.username == account.username
    }
}

impl Archive {
    /// The caller holds the place for this mailbox. Never hold a database
    /// connection while waiting for the provider. A later edit must win.
    pub(super) async fn renew_mail(&self, account: &MailAccount) -> Result<Option<Secret>, Error> {
        let missing = || {
            tracing::warn!(
                account = account.id,
                "could not renew access to a mail account"
            );
            Ok(None)
        };
        let Some(provider) = MailProvider::for_account(account) else {
            return missing();
        };
        let Some(source) = &self.mail_tokens else {
            return missing();
        };
        let stored = {
            let mut connection = self.database().connection().await?;
            Stored::read(&mut connection, Some(account.id), false)
                .await?
                .pop()
                .ok_or(Error::NotFound)?
        };
        if !stored.for_login(account) {
            return Err(Error::ChangedMeanwhile);
        }
        let seal = self.seal()?;
        let Some(refresh) = stored.refresh_token.as_deref() else {
            return missing();
        };
        let place = stored.place("refresh_token");
        let Ok(refresh) = seal.open(refresh, &place) else {
            return missing();
        };
        if refresh.expose().is_empty() {
            return missing();
        }
        let grant = MailGrant::Refresh(refresh);
        let Some(tokens) = source.request(provider, grant).await else {
            return missing();
        };
        if tokens.expires_at <= now() {
            return missing();
        }
        let sealed = seal.close(&tokens.access, &stored.place("password"))?;
        let mut update = Query::update()
            .table(Alias::new(MailAccount::KIND.place().table))
            .value(Alias::new("password"), sealed)
            .value(Alias::new("token_expires_at"), tokens.expires_at)
            .and_where(Expr::col(Alias::new("id")).eq(account.id))
            .take();
        if let Some(token) = tokens.refresh {
            update.value(Alias::new("refresh_token"), seal.close(&token, &place)?);
        }
        let mut tx = self.database().begin().await?;
        let current = Stored::read(&mut tx, Some(account.id), true)
            .await?
            .pop()
            .ok_or(Error::NotFound)?;
        if !current.for_login(account)
            || current.password != stored.password
            || current.refresh_token != stored.refresh_token
        {
            return Err(Error::ChangedMeanwhile);
        }
        tx.execute(&update).await?;
        tx.commit().await?;
        Ok(Some(tokens.access))
    }
}
