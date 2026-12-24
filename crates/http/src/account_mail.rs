//! The mails about accounts, and the addresses in them.
//!
//! A mail leaves after the answer to the visitor. So a slow mail server stops
//! nobody, and the time of the answer does not tell who has an account.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::http::HeaderMap;
use depaper_config::{Confirmation as Setting, Proxy, Rate};
use depaper_core::{Confirmation, NewPasswordLink, reasons};
use depaper_mail::{Mail, Mailer};
use tokio::sync::Semaphore;

use crate::address::{Client, Visit};
use crate::limit::{Limit, network};
use crate::new_password::link_address;
use crate::sign_up::confirmation_address;
use crate::texts::{self, Language, Text};
use crate::{Settings, State};

/// Requests that wait for the mail server. More would only fill the memory.
const MOST_WAITING: usize = 100;

/// How often one address can get a mail for a new password. Somebody else can
/// ask for it too.
const FOR_ONE_ADDRESS: Rate = Rate {
    count: 3,
    period: Duration::from_secs(15 * 60),
};

/// How many of these forms one client can send. Without the addresses of the
/// proxies in the settings, all visitors are one client.
const FROM_ONE_CLIENT: Rate = Rate {
    count: 20,
    period: Duration::from_secs(10 * 60),
};

pub(crate) struct AccountMail {
    mailer: Mailer,
    waiting: Arc<Semaphore>,
    addresses: Limit<String>,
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
            waiting: Arc::new(Semaphore::new(MOST_WAITING)),
            addresses: Limit::new(FOR_ONE_ADDRESS),
            clients: Limit::new(FROM_ONE_CLIENT),
            confirmation,
            answers_unknown_addresses: settings.accounts.answers_unknown_addresses,
        }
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

    /// Counts a request for a new password, whether there is an account or not.
    pub fn count_address(&self, address: &str) -> Result<(), Text> {
        self.addresses
            .count(address.to_lowercase())
            .map_err(too_many)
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
async fn afterward(state: &Arc<State>, work: impl Future<Output = ()> + Send + 'static) {
    let Ok(place) = Arc::clone(&state.account_mail.waiting).try_acquire_owned() else {
        tracing::error!("a mail was not sent, because {MOST_WAITING} others wait already");
        return;
    };
    let running = state.requests.place().await;
    tokio::spawn(async move {
        work.await;
        drop((place, running));
    });
}

/// Sends the link for a new password to each account with this address. The
/// caller cannot tell whether there is one, and must not.
pub(crate) async fn send_new_password(
    state: &Arc<State>,
    visit: &Visit,
    headers: &HeaderMap,
    address: String,
) {
    let Some(letter) = Letter::begin(state, visit, headers).await else {
        return;
    };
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
        for NewPasswordLink {
            username,
            email,
            key,
        } in links
        {
            let text = Text::MailNewPassword {
                name: username,
                title: letter.title.clone(),
                link: format!("{}{}", letter.server, link_address(&key)),
            };
            letter
                .send(&state, email, &Text::MailNewPasswordSubject, &text)
                .await;
        }
    };
    afterward(state, work).await;
}

/// Sends the link that confirms the address of a new account.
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
    // The name is a text of a visitor, and the address can belong to somebody
    // else. So the name is not in the mail.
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
    afterward(state, work).await;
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
