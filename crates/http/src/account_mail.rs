//! The mails about accounts, and the addresses in them.
//!
//! A mail leaves after the answer to the visitor. So a slow mail server stops
//! nobody, and the time of the answer does not tell who has an account.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::http::HeaderMap;
use depaper_config::{Confirmation as Setting, Proxy, Rate};
use depaper_core::{Changes, Confirmation, NewPasswordLink, reasons};
use depaper_mail::{Mail, Mailer};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::address::{Client, Visit};
use crate::limit::{Attempt, Limit, network};
use crate::new_password::link_address;
use crate::sign_up::confirmation_address;
use crate::texts::{self, Language, Text};
use crate::{Settings, State};

/// Requests of one kind that wait for the mail server. More would only fill the
/// memory.
const MOST_WAITING: usize = 100;

/// How often one address can get a mail of one kind. Somebody else can ask for
/// it too. All addresses with a plus sign that lead to one mailbox get as many
/// together.
const FOR_ONE_ADDRESS: Rate = Rate {
    count: 3,
    period: Duration::from_secs(15 * 60),
};

/// How often one client can cause such a mail with a form. Without the addresses
/// of the proxies in the settings, all visitors are one client.
const FROM_ONE_CLIENT: Rate = Rate {
    count: 20,
    period: Duration::from_secs(10 * 60),
};

/// The mails of one kind. A flood of one kind does not stop the others.
struct Kind {
    waiting: Arc<Semaphore>,
    addresses: Limit<String>,
    mailboxes: Limit<String>,
}

impl Kind {
    fn new() -> Self {
        Self {
            waiting: Arc::new(Semaphore::new(MOST_WAITING)),
            addresses: Limit::new(FOR_ONE_ADDRESS),
            mailboxes: Limit::new(FOR_ONE_ADDRESS),
        }
    }

    /// Counts a mail to this address, whether it belongs to an account or not.
    /// Other addresses take nothing from it, so nobody can use the limit up
    /// without a mail to this address.
    fn count(&self, address: &str) -> Result<(), Text> {
        let count = self.addresses.count(address.to_lowercase());
        count.map_err(too_many)
    }

    /// Counts a mail for the mailbox behind an address with a plus sign, and
    /// says whether it can leave. The visitor does not learn the answer, because
    /// somebody else can have used the limit up with other such addresses.
    fn spares_mailbox(&self, address: &str) -> bool {
        let Some(mailbox) = mailbox(address) else {
            return true;
        };
        let has_place = self.mailboxes.count(mailbox).is_ok();
        if !has_place {
            tracing::warn!(
                "a mail to an address with a plus sign was not sent, because there were too many \
                 to such addresses of the same mailbox"
            );
        }
        has_place
    }
}

/// The address without the part after a plus sign, or nothing if there is no
/// such part. Many servers put the mail for `anna+shop@example.org` into the
/// mailbox of `anna@example.org`.
fn mailbox(address: &str) -> Option<String> {
    let (name, host) = address.rsplit_once('@')?;
    let (name, _) = name.split_once('+')?;
    (!name.is_empty()).then(|| format!("{name}@{host}").to_lowercase())
}

/// So many mails with documents leave at the same time. The mailer has one place more, so
/// a link for a new password does not wait behind large files.
const WITH_DOCUMENTS: usize = 2;

/// To so many recipients can one user send documents. No person needs more, and somebody
/// with a stolen account cannot send masses of mails in the name of the installation.
const FROM_ONE_USER: Rate = Rate {
    count: 200,
    period: Duration::from_secs(60 * 60),
};

pub(crate) struct AccountMail {
    mailer: Mailer,
    with_documents: Arc<Semaphore>,
    senders: Limit<Option<i64>>,
    new_passwords: Kind,
    confirmations: Kind,
    clients: Limit<Option<IpAddr>>,
    confirmation: Setting,
    answers_unknown_addresses: bool,
}

impl AccountMail {
    pub fn new(settings: &Settings) -> Self {
        let mailer = Mailer::new(settings.mail.clone());
        let proxy = &settings.proxy;
        let has_name = proxy
            .allowed_hosts
            .iter()
            .flatten()
            .any(|name| is_exact(name));
        if mailer.is_configured() && proxy.url.is_none() && !has_name {
            tracing::warn!(
                "the server can send mail, but no mail with a link, because it does not know its \
                 own address; set PAPERLESS_URL to the public address"
            );
        }
        let confirmation = match mailer.is_configured() {
            true => settings.accounts.confirmation,
            false => Setting::Off,
        };
        Self {
            mailer,
            with_documents: Arc::new(Semaphore::new(WITH_DOCUMENTS)),
            senders: Limit::new(FROM_ONE_USER),
            new_passwords: Kind::new(),
            confirmations: Kind::new(),
            clients: Limit::new(FROM_ONE_CLIENT),
            confirmation,
            answers_unknown_addresses: settings.accounts.answers_unknown_addresses,
        }
    }

    pub fn mailer(&self) -> &Mailer {
        &self.mailer
    }

    /// Counts the recipients of a mail with documents. They leave the count if the mail does
    /// not come to the mail server. The error says how long to wait.
    pub fn count_recipients(
        &self,
        user: Option<i64>,
        recipients: usize,
    ) -> Result<Attempt<'_, Option<i64>>, Duration> {
        self.senders.start_with(user, recipients)
    }

    /// Waits until another mail with documents can leave.
    pub async fn turn_for_documents(&self) -> OwnedSemaphorePermit {
        let turn = Arc::clone(&self.with_documents).acquire_owned();
        turn.await.expect("it stays open")
    }

    pub fn is_configured(&self) -> bool {
        self.mailer.is_configured()
    }

    /// Whether nobody signs in before the confirmation of the mail address.
    pub fn needs_confirmation(&self) -> bool {
        self.confirmation == Setting::Required
    }

    /// Counts a form that costs something. The error says how long to wait.
    pub fn count_client(&self, client: Client) -> Result<(), Text> {
        let result = self.clients.count(client.to_count.map(network));
        result.map_err(too_many)
    }
}

fn too_many(wait: Duration) -> Text {
    Text::TooManyForms {
        minutes: wait.as_secs().div_ceil(60).max(1),
    }
}

/// Whether an entry of PAPERLESS_ALLOWED_HOSTS names one server.
fn is_exact(name: &str) -> bool {
    name != "*" && !name.is_empty() && !name.starts_with('.')
}

/// The address of this server for somebody who reads a mail, without a slash at
/// its end.
///
/// A visitor writes the headers of a request, and a stranger could lead the
/// link to another server with them. So without `PAPERLESS_URL`, only a name
/// counts that an administrator has written, and only without a port.
fn public_address(proxy: &Proxy, https_links: bool, visit: &Visit) -> Option<String> {
    let origin = match &proxy.url {
        Some(url) => url.origin().ascii_serialization(),
        None => {
            let origin = visit.origin.as_ref()?;
            let host = visit.host()?;
            let mut names = proxy.allowed_hosts.iter().flatten();
            let is_named = names.any(|name| {
                let name = name.strip_suffix('.').unwrap_or(name);
                is_exact(name) && name.eq_ignore_ascii_case(host)
            });
            if !is_named || origin.port().is_some() {
                return None;
            }
            let protocol = if https_links { "https" } else { "http" };
            format!("{protocol}://{host}")
        }
    };
    Some(format!("{origin}{}", proxy.base_path.as_str()))
}

/// What a mail needs from the request that asks for it.
struct Letter {
    language: &'static Language,
    /// The start of all links.
    server: String,
    /// The name of the installation.
    title: String,
}

impl Letter {
    /// Returns nothing if a link could lead to another server. The log says why.
    async fn begin(state: &State, visit: &Visit, headers: &HeaderMap) -> Option<Self> {
        let settings = &state.settings;
        let https_links = settings.accounts.https_links;
        let Some(server) = public_address(&settings.proxy, https_links, visit) else {
            tracing::error!(
                "a mail with a link was not sent, because the address in the request is not \
                 trustworthy; set PAPERLESS_URL to the public address of this server, or \
                 PAPERLESS_ALLOWED_HOSTS to its name if it uses the usual port"
            );
            return None;
        };
        Some(Self {
            language: texts::language(&state.cookies, headers),
            server,
            title: state.title().await,
        })
    }

    async fn send(&self, state: &State, to: String, subject: &Text, text: &Text) {
        let subject = self.language.plain_text(subject);
        let subject = format!("[{}] {subject}", self.title);
        let mail = Mail::new(to, subject, self.language.plain_text(text));
        // The mailer writes the reason of a failure into the log.
        let _ = state.account_mail.mailer.send(&mail).await;
    }
}

/// Does the work after the answer. The end of the server waits for it, but only
/// for a moment.
async fn afterward(
    state: &Arc<State>,
    kind: &Kind,
    work: impl Future<Output = ()> + Send + 'static,
) {
    let Ok(place) = Arc::clone(&kind.waiting).try_acquire_owned() else {
        tracing::error!("a mail was not sent, because {MOST_WAITING} others wait already");
        return;
    };
    let running = state.requests.place().await;
    // A stranger can ask for this, so it waits for the database like a request.
    let work = Changes::default().watch(work);
    tokio::spawn(async move {
        work.await;
        drop((place, running));
    });
}

/// Sends the link for a new password to each account with this address. The
/// caller cannot tell whether there is one, and must not. The error says that
/// the address had enough mails.
pub(crate) async fn send_new_password(
    state: &Arc<State>,
    visit: &Visit,
    headers: &HeaderMap,
    address: String,
) -> Result<(), Text> {
    let Some(letter) = Letter::begin(state, visit, headers).await else {
        return Ok(());
    };
    let kind = &state.account_mail.new_passwords;
    // A request that sends nothing does not count. A stranger could stop the
    // mail for somebody else with it, and nobody would notice.
    kind.count(&address)?;
    if !kind.spares_mailbox(&address) {
        return Ok(());
    }
    let archive = Arc::clone(state);
    let work = async move {
        let state = archive;
        let links = match state.archive.new_password_links(&address).await {
            Ok(links) => links,
            Err(error) => {
                let reason = reasons(&error);
                tracing::error!("cannot make a link for a new password: {reason}");
                return;
            }
        };
        if links.is_empty() && state.account_mail.answers_unknown_addresses {
            let title = letter.title.clone();
            let text = Text::MailNoAccount { title };
            letter
                .send(&state, address, &Text::MailNoAccountSubject, &text)
                .await;
        }
        // An account can have a name that a visitor has chosen, and the address
        // of somebody else. So the name is not in the mail, but only on the page
        // behind the link.
        for NewPasswordLink { email, key } in links {
            let text = Text::MailNewPassword {
                title: letter.title.clone(),
                link: format!("{}{}", letter.server, link_address(&key)),
            };
            letter
                .send(&state, email, &Text::MailNewPasswordSubject, &text)
                .await;
        }
    };
    afterward(state, kind, work).await;
    Ok(())
}

/// Sends the link that confirms the address of a new account. The page is the
/// same if no mail leaves, because the address had enough of them, or its mailbox
/// had enough for addresses with a plus sign.
pub(crate) async fn send_confirmation(
    state: &Arc<State>,
    visit: &Visit,
    headers: &HeaderMap,
    waiting: Confirmation,
) {
    if state.account_mail.confirmation == Setting::Off {
        return;
    }
    let Some(letter) = Letter::begin(state, visit, headers).await else {
        return;
    };
    let kind = &state.account_mail.confirmations;
    if kind.count(&waiting.email).is_err() {
        tracing::warn!(
            "a mail to confirm an address was not sent, because the address had {} in the last {} \
             minutes",
            FOR_ONE_ADDRESS.count,
            FOR_ONE_ADDRESS.period.as_secs() / 60
        );
        return;
    }
    if !kind.spares_mailbox(&waiting.email) {
        return;
    }
    // Without the name of the user, for the same reason as in the other mail.
    let text = Text::MailConfirm {
        title: letter.title.clone(),
        link: format!("{}{}", letter.server, confirmation_address(&waiting.key)),
    };
    let of_work = Arc::clone(state);
    let work = async move {
        let state = of_work;
        letter
            .send(&state, waiting.email, &Text::MailConfirmSubject, &text)
            .await;
    };
    afterward(state, kind, work).await;
}

#[cfg(test)]
mod tests {
    use depaper_config::Url;

    use super::*;

    fn proxy(variables: &[(&str, &str)]) -> Proxy {
        let variables = variables.iter();
        let variables = variables.map(|(name, value)| ((*name).into(), (*value).into()));
        depaper_config::load(variables).settings.unwrap().proxy
    }

    fn at(origin: &str) -> Visit {
        Visit {
            client: Client {
                address: None,
                to_count: None,
            },
            origin: Some(Url::parse(origin).unwrap()),
        }
    }

    #[test]
    fn an_address_with_a_plus_has_the_mailbox_of_the_one_without() {
        for (address, expected) in [
            ("Anna+1@Example.org", Some("anna@example.org")),
            ("anna+1+2@example.org", Some("anna@example.org")),
            ("anna+@example.org", Some("anna@example.org")),
            ("anna@example.org", None),
            // There is no name before it.
            ("+1@example.org", None),
        ] {
            assert_eq!(mailbox(address).as_deref(), expected, "{address}");
        }
    }

    #[test]
    fn no_visitor_decides_where_a_link_leads() {
        let hosts = |names| proxy(&[("PAPERLESS_ALLOWED_HOSTS", names)]);
        let own = proxy(&[
            ("PAPERLESS_URL", "https://docs.example.com:444"),
            ("PAPERLESS_ALLOWED_HOSTS", "other.example.com"),
        ]);
        let below = proxy(&[
            ("PAPERLESS_ALLOWED_HOSTS", "docs.example.com"),
            ("PAPERLESS_FORCE_SCRIPT_NAME", "/paperless"),
        ]);
        for (proxy, origin, expected) in [
            (
                &own,
                "http://evil.test",
                Some("https://docs.example.com:444"),
            ),
            (
                &own,
                "http://other.example.com",
                Some("https://docs.example.com:444"),
            ),
            (&proxy(&[]), "http://docs.example.com", None),
            (&hosts("*"), "http://evil.test", None),
            (&hosts("*,docs.example.com"), "http://evil.test", None),
            (&hosts(".example.com"), "http://evil.example.com", None),
            (&hosts(".example.com"), "http://example.com", None),
            // Nobody has written this name, although the server answers to it.
            (&hosts("docs.example.com"), "http://localhost", None),
            (
                &hosts("docs.example.com"),
                "http://docs.example.com:8000",
                None,
            ),
            (&hosts("docs.example.com"), "http://evil.test", None),
            (
                &hosts("evil.org,Docs.Example.com"),
                "http://docs.example.com",
                Some("https://docs.example.com"),
            ),
            (
                &below,
                "http://docs.example.com",
                Some("https://docs.example.com/paperless"),
            ),
        ] {
            let found = public_address(proxy, true, &at(origin));
            assert_eq!(found.as_deref(), expected, "{origin}");
        }
        let http = public_address(&hosts("nas"), false, &at("http://nas"));
        assert_eq!(http.as_deref(), Some("http://nas"));
        let nowhere = Visit {
            origin: None,
            ..at("http://nas")
        };
        assert_eq!(public_address(&hosts("nas"), false, &nowhere), None);
    }
}
