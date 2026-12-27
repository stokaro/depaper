//! Signs in to the IMAP server of a mail account.
//!
//! A connection never gets less protection than the account asks for, and no
//! login leaves this computer before the encryption is there.

use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, RootCertStore};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpStream, lookup_host};
use tokio::task::spawn_blocking;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;

use crate::address::is_public;
use crate::imap::{Connection, ImapError, fits_in_quotes, quoted};
use crate::settings::{bearer, explained};
use crate::{MailboxError, Password};

/// How long the server may say nothing.
const PATIENCE: Duration = Duration::from_secs(30);

/// How long the whole sign-in may take, as a multiple of that time. A server can
/// say something just before the end of each time.
const WHOLE: u32 = 4;

/// How long the server may take for its goodbye.
const GOODBYE: Duration = Duration::from_secs(5);

/// How long one of several addresses of the server may take, so that the next
/// one gets its turn.
const PATIENCE_FOR_ADDRESS: Duration = Duration::from_secs(10);

/// The port of IMAP with TLS from the start.
const TLS_PORT: u16 = 993;

/// The login data of a mail account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailLogin {
    pub server: String,
    pub port: u16,
    pub security: Security,
    pub user: String,
    pub password: Password,
    /// Whether the password is an access token of a provider.
    pub is_token: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    Off,
    /// From the first byte.
    Tls,
    /// The connection starts without encryption, and the login waits for it.
    StartTls,
}

/// Reaches the mailboxes of the users, by the settings of the installation.
#[derive(Clone, Debug)]
pub struct Mailboxes {
    /// Certificates of authorities that count in addition to those of the
    /// system.
    certificates: Option<PathBuf>,
    allows_internal_servers: bool,
    patience: Duration,
}

pub(crate) trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

type AnyConnection = Connection<Box<dyn Stream>>;

/// An open mailbox.
pub struct Mailbox {
    pub(crate) connection: AnyConnection,
    pub(crate) patience: Duration,
    /// The next three are for messages.
    pub(crate) server: String,
    pub(crate) user: String,
    pub(crate) password: Password,
    pub(crate) is_open: bool,
}

impl Mailboxes {
    pub fn new(certificates: Option<PathBuf>, allows_internal_servers: bool) -> Self {
        Self {
            certificates,
            allows_internal_servers,
            patience: PATIENCE,
        }
    }

    /// Another time than 30 seconds until a silent server is an error.
    #[must_use]
    pub fn with_patience(self, patience: Duration) -> Self {
        Self { patience, ..self }
    }

    /// Connects to the server and signs in.
    pub async fn open(&self, login: &MailLogin) -> Result<Mailbox, MailboxError> {
        let attempt = Attempt {
            mailboxes: self,
            login,
        };
        let whole = self.patience * WHOLE;
        let connection = timeout(whole, attempt.open()).await;
        Ok(Mailbox {
            connection: connection.unwrap_or_else(|_| Err(attempt.silent("the sign-in", whole)))?,
            patience: self.patience,
            server: attempt.server(),
            user: login.user.clone(),
            password: login.password.clone(),
            is_open: true,
        })
    }
}

impl Mailbox {
    /// Says goodbye. The server ends the session also without this.
    pub async fn close(mut self) {
        let patience = GOODBYE.min(self.patience);
        let _ = timeout(patience, self.connection.run("LOGOUT")).await;
    }
}

/// One connection, with its parts for messages.
struct Attempt<'a> {
    mailboxes: &'a Mailboxes,
    login: &'a MailLogin,
}

impl Attempt<'_> {
    async fn open(&self) -> Result<AnyConnection, MailboxError> {
        let login = self.login;
        if login.security == Security::StartTls && login.port == TLS_PORT {
            return Err(MailboxError::StartTlsOnTlsPort);
        }
        // A mistake in the certificates must not wait for the network.
        let tls = match login.security {
            Security::Off => None,
            Security::Tls | Security::StartTls => Some(self.tls().await?),
        };
        let mut stream = self.connect().await?;
        if login.security == Security::StartTls {
            let mut connection = Connection::new(stream);
            self.greeting(&mut connection).await?;
            self.step("STARTTLS", connection.run("STARTTLS")).await?;
            // What the server has sent behind its answer goes away here. It was not
            // encrypted, so it can be of somebody else.
            stream = connection.into_stream();
        }
        let stream: Box<dyn Stream> = match tls {
            None => Box::new(stream),
            Some((tls, name)) => {
                let encrypted = timeout(self.mailboxes.patience, tls.connect(name, stream));
                match encrypted.await {
                    Ok(Ok(stream)) => Box::new(stream),
                    Ok(Err(error)) => return Err(self.not_encrypted(&error)),
                    Err(_) => {
                        return Err(self.silent("the encryption", self.mailboxes.patience));
                    }
                }
            }
        };
        let mut connection = Connection::new(stream);
        if login.security != Security::StartTls {
            self.greeting(&mut connection).await?;
        }
        self.sign_in(&mut connection).await?;
        Ok(connection)
    }

    /// Opens the connection to an address that was checked. A second question for
    /// the name could have another answer.
    async fn connect(&self) -> Result<TcpStream, MailboxError> {
        let (server, port) = (self.login.server.as_str(), self.login.port);
        // An IPv6 address can have brackets.
        let host = server
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .unwrap_or(server);
        let step = "the search for its address";
        let addresses = async { Ok(lookup_host((host, port)).await?) };
        let addresses = self.step(step, addresses).await?;
        let addresses: Vec<SocketAddr> = addresses.collect();
        let is_internal = |address: &SocketAddr| !is_public(address.ip());
        if !self.mailboxes.allows_internal_servers && addresses.iter().any(is_internal) {
            return Err(MailboxError::Internal {
                server: self.server(),
            });
        }
        let mut last = self.failed(step, "it has none");
        let patience = PATIENCE_FOR_ADDRESS.min(self.mailboxes.patience);
        for address in addresses {
            last = match timeout(patience, TcpStream::connect(address)).await {
                Ok(Ok(stream)) => return Ok(stream),
                Ok(Err(error)) => self.failed("the connection", &error.to_string()),
                Err(_) => self.silent("the connection", patience),
            };
        }
        Err(last)
    }

    /// Checks the certificate of the server and its name.
    async fn tls(&self) -> Result<(TlsConnector, ServerName<'static>), MailboxError> {
        let server = self.login.server.trim_matches(['[', ']']);
        let name = ServerName::try_from(server.to_owned());
        let name =
            name.map_err(|error| self.failed("the name for the certificate", &error.to_string()))?;
        let file = self.mailboxes.certificates.clone();
        // This reads all certificates of the system.
        let config = spawn_blocking(move || tls_config(file.as_deref())).await??;
        Ok((TlsConnector::from(Arc::new(config)), name))
    }

    async fn greeting<T: Stream>(
        &self,
        connection: &mut Connection<T>,
    ) -> Result<(), MailboxError> {
        self.step("the greeting", connection.greeting()).await
    }

    async fn sign_in(&self, connection: &mut AnyConnection) -> Result<(), MailboxError> {
        let abilities = async {
            match connection.abilities().await {
                // It does not know the question. Then the login shows the rest.
                Err(ImapError::Refused(_) | ImapError::Bad(_)) => Ok(None),
                abilities => abilities.map(Some),
            }
        };
        let step = "the question for its abilities";
        let known = self.step(step, abilities).await?;
        let is_known = known.is_some();
        let abilities = known.unwrap_or_default();
        let is_open = self.login.security == Security::Off;
        // The server would refuse the password only after it went over the network.
        if is_open && abilities.has("LOGINDISABLED") {
            return Err(MailboxError::NeedsEncryption {
                server: self.server(),
            });
        }
        let (user, password) = (&*self.login.user, self.login.password.expose());
        let has_plain_login =
            !abilities.has("LOGINDISABLED") && fits_in_quotes(user) && fits_in_quotes(password);
        let (method, answer) = match self.login.is_token {
            true => ("XOAUTH2", bearer(user, password)),
            false => ("PLAIN", format!("\0{user}\0{password}")),
        };
        let uses_login = has_plain_login && !self.login.is_token;
        if !uses_login && is_known && !abilities.has(&format!("AUTH={method}")) {
            return Err(self.unwilling(&format!("it does not offer {method}")));
        }
        let answer = async {
            match uses_login {
                true => {
                    let login = format!("LOGIN {} {}", quoted(user), quoted(password));
                    connection.run(&login).await
                }
                false => connection.authenticate(method, &answer, &abilities).await,
            }
        };
        let step = "the login";
        match timeout(self.mailboxes.patience, answer).await {
            Ok(Err(ImapError::Refused(words))) => Err(self.refusal(&words)),
            Ok(Err(ImapError::Bad(words) | ImapError::Bye(words))) => Err(self.unwilling(&words)),
            Ok(end) => end.map_err(|error| self.failed(step, &error.to_string())),
            Err(_) => Err(self.silent(step, self.mailboxes.patience)),
        }
    }

    /// A refusal of the login. The server can also mean something else than a wrong
    /// password, and says it with a code (RFC 5530).
    fn refusal(&self, words: &str) -> MailboxError {
        let server = self.server();
        let code = words
            .strip_prefix('[')
            .and_then(|rest| rest.split_once(']'));
        let code = code.map(|(code, _)| code.to_uppercase());
        match code.as_deref() {
            None | Some("AUTHENTICATIONFAILED" | "AUTHORIZATIONFAILED" | "EXPIRED") => {
                MailboxError::Refused {
                    server,
                    reason: self.for_log(words),
                }
            }
            Some("PRIVACYREQUIRED") => MailboxError::NeedsEncryption { server },
            Some(_) => self.unwilling(words),
        }
    }

    fn unwilling(&self, words: &str) -> MailboxError {
        MailboxError::Unwilling {
            server: self.server(),
            reason: self.for_log(words),
        }
    }

    /// Waits for one part of the connection.
    async fn step<T>(
        &self,
        name: &str,
        part: impl Future<Output = Result<T, ImapError>>,
    ) -> Result<T, MailboxError> {
        match timeout(self.mailboxes.patience, part).await {
            Ok(result) => result.map_err(|error| self.failed(name, &error.to_string())),
            Err(_) => Err(self.silent(name, self.mailboxes.patience)),
        }
    }

    /// For the log. A user writes this name, so it must not begin a new line.
    fn server(&self) -> String {
        format!("{}:{}", self.login.server.escape_debug(), self.login.port)
    }

    fn not_encrypted(&self, error: &io::Error) -> MailboxError {
        let reason = error.to_string();
        let tls = error.get_ref().and_then(|error| error.downcast_ref());
        match tls {
            Some(rustls::Error::InvalidCertificate(_)) => MailboxError::Certificate {
                server: self.server(),
                reason: self.for_log(explained(&reason)),
            },
            _ => self.failed("the encryption", &reason),
        }
    }

    fn silent(&self, step: &str, patience: Duration) -> MailboxError {
        MailboxError::Silent {
            server: self.server(),
            step: step.into(),
            patience,
        }
    }

    fn failed(&self, step: &str, reason: &str) -> MailboxError {
        MailboxError::Failed {
            server: self.server(),
            step: step.into(),
            reason: self.for_log(explained(reason)),
        }
    }

    /// The text of a server without the password, see [`Password::hidden_in`].
    fn for_log(&self, text: &str) -> String {
        self.login.password.hidden_in(text, &self.login.user)
    }
}

fn tls_config(authorities: Option<&Path>) -> Result<ClientConfig, MailboxError> {
    let mut roots = RootCertStore::empty();
    // A certificate of the system that nobody can read must not stop the others.
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    if let Some(file) = authorities {
        let failed = |reason: String| MailboxError::Certificates {
            file: file.into(),
            reason,
        };
        let certificates = CertificateDer::pem_file_iter(file);
        for certificate in certificates.map_err(|error| failed(error.to_string()))? {
            let certificate = certificate.map_err(|error| failed(error.to_string()))?;
            let added = roots.add(certificate);
            added.map_err(|error| failed(error.to_string()))?;
        }
    }
    #[expect(deprecated, reason = "the library for outgoing mail uses it too")]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| MailboxError::Encryption(error.to_string()))?;
    Ok(config.with_root_certificates(roots).with_no_client_auth())
}
