use std::error::Error as _;
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::{Credentials, DEFAULT_MECHANISMS};
use lettre::transport::smtp::client::{AsyncSmtpConnection, Certificate, TlsParameters};
use lettre::transport::smtp::commands::{Data, Mail as MailFrom, Rcpt};
use lettre::transport::smtp::extension::{ClientId, Extension, MailBodyParameter, MailParameter};
use lettre::transport::smtp::response::Response;
use tokio::sync::Semaphore;
use tokio::time::{Instant, sleep_until, timeout};

use crate::settings::explained;
use crate::{Encryption, Error, Mail, MailSettings};

/// How long the server may say nothing.
const PATIENCE: Duration = Duration::from_secs(30);

/// How long one of several addresses of the server may take, so that the next
/// one gets its turn.
const PATIENCE_FOR_ADDRESS: Duration = Duration::from_secs(10);

/// How long one mail may take, also when the server says something now and
/// then. 25 MB need this time at 230 kilobits per second.
const LIMIT: Duration = Duration::from_mins(15);

/// How many mails leave at the same time. Some providers accept only three
/// connections of one user.
const CONNECTIONS: usize = 3;

/// The text of a mail leaves in parts of this size, and each one shows that
/// the server still reads.
const PART: usize = 16 * 1024;

/// Sends mail. Its copies share the limit for connections.
#[derive(Clone, Debug)]
pub struct Mailer {
    settings: Arc<MailSettings>,
    connections: Arc<Semaphore>,
    patience: Duration,
}

/// A permanent refusal is final only after the sender has been accepted.
#[derive(Clone, Copy)]
enum Stage {
    Setup,
    Delivery,
}

/// A connection to the server, and its name for messages.
struct Conversation<'a> {
    settings: &'a MailSettings,
    patience: Duration,
}

impl Mailer {
    pub fn new(settings: MailSettings) -> Self {
        Self {
            settings: Arc::new(settings),
            connections: Arc::new(Semaphore::new(CONNECTIONS)),
            patience: PATIENCE,
        }
    }

    /// Another time than 30 seconds until a silent server is an error.
    pub fn with_patience(mut self, patience: Duration) -> Self {
        self.patience = patience;
        self
    }

    /// Whether an administrator has set mail up.
    pub fn is_configured(&self) -> bool {
        self.settings.is_configured()
    }

    /// Waits until the server has taken the mail. A failure is in the log
    /// already when the caller gets it.
    pub async fn send(&self, mail: &Mail) -> Result<(), Error> {
        let result = self.send_without_logging(mail).await;
        if let Err(error) = &result {
            tracing::error!("a mail was not sent: {error}");
        }
        result
    }

    /// For callers that log only an identifier. A server may echo addresses or text.
    pub async fn send_without_logging(&self, mail: &Mail) -> Result<(), Error> {
        let _connection = self.connections.acquire().await.expect("it stays open");
        let conversation = Conversation {
            settings: &self.settings,
            patience: self.patience,
        };
        match timeout(LIMIT, conversation.deliver(mail)).await {
            Ok(result) => result,
            Err(_) => Err(Error::Slow {
                server: conversation.server(),
                limit: LIMIT,
            }),
        }
    }
}

impl Conversation<'_> {
    async fn deliver(&self, mail: &Mail) -> Result<(), Error> {
        let sender = self.settings.sender()?;
        // Before the connection, because the mail itself can be wrong.
        let mut message = mail.build(&sender, true)?;
        let mut connection = self.connect().await?;
        if !connection
            .server_info()
            .supports_feature(Extension::EightBitMime)
        {
            message = mail.build(&sender, false)?;
        }
        self.hand_over(&mut connection, &sender, &message).await?;
        // The server has the mail, whatever it says now.
        let _ = timeout(self.patience, connection.quit()).await;
        Ok(())
    }

    /// Opens a connection with the encryption and the login of the settings.
    /// It never gives less than the settings demand.
    async fn connect(&self) -> Result<AsyncSmtpConnection, Error> {
        let settings = self.settings;
        let (from_start, later) = match settings.encryption {
            Encryption::Off => (None, None),
            Encryption::StartTls => (None, Some(self.tls().await?)),
            Encryption::Tls => (Some(self.tls().await?), None),
            Encryption::Both => return Err(Error::TwoEncryptions),
        };
        let server = (settings.host.as_str(), settings.port);
        let name = own_name();
        let patience = Some(PATIENCE_FOR_ADDRESS);
        let connecting =
            AsyncSmtpConnection::connect_tokio1(server, patience, &name, from_start, None);
        let mut connection = self
            .step(Stage::Setup, "the connection", connecting)
            .await?;
        if let Some(tls) = later {
            self.step(Stage::Setup, "STARTTLS", connection.starttls(tls, &name))
                .await?;
        }
        if settings.encryption != Encryption::Off && !connection.is_encrypted() {
            return Err(self.failed("the encryption", "the connection has none"));
        }
        if settings.has_login() {
            let password = settings.password.expose().to_owned();
            let login = Credentials::new(settings.user.clone(), password);
            let login = connection.auth(DEFAULT_MECHANISMS, &login);
            self.step(Stage::Setup, "the login", login).await?;
        }
        Ok(connection)
    }

    async fn tls(&self) -> Result<TlsParameters, Error> {
        let host = self.settings.host.clone();
        let file = self.settings.certificates.clone();
        // This reads all certificates of the system.
        tokio::task::spawn_blocking(move || tls(host, file.as_deref())).await?
    }

    async fn hand_over(
        &self,
        connection: &mut AsyncSmtpConnection,
        sender: &Mailbox,
        message: &lettre::Message,
    ) -> Result<(), Error> {
        let text = message.formatted();
        let recipients = message.envelope().to();
        let mut addresses = recipients.iter().chain([&sender.email]);
        let mut parameters = Vec::new();
        if !addresses.all(|address| address.to_string().is_ascii()) {
            if !connection
                .server_info()
                .supports_feature(Extension::SmtpUtfEight)
            {
                let reason = "it takes only addresses with ASCII characters";
                return Err(self.failed("the addresses", reason));
            }
            parameters.push(MailParameter::SmtpUtfEight);
        }
        if !text.is_ascii() {
            parameters.push(MailParameter::Body(MailBodyParameter::EightBitMime));
        }
        let command = MailFrom::new(Some(sender.email.clone()), parameters);
        let step = format!("the sender {}", sender.email);
        self.step(Stage::Setup, &step, connection.command(command))
            .await?;
        for recipient in recipients {
            let command = Rcpt::new(recipient.clone(), Vec::new());
            let step = format!("the recipient {recipient}");
            self.step(Stage::Delivery, &step, connection.command(command))
                .await?;
        }
        let answer = self
            .step(Stage::Delivery, "DATA", connection.command(Data))
            .await?;
        self.expect(&answer, 354, "DATA")?;

        let last = Mutex::new(Instant::now());
        let progress = |_: &&[u8]| {
            *last.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
        };
        let silence = async {
            loop {
                let end = *last.lock().unwrap_or_else(PoisonError::into_inner) + self.patience;
                if end <= Instant::now() {
                    break;
                }
                sleep_until(end).await;
            }
        };
        let step = "the text of the mail";
        let answer = tokio::select! {
            answer = connection.message_iter(text.chunks(PART).inspect(progress)) => answer,
            () = silence => return Err(self.silent(step)),
        };
        let answer = answer.map_err(|error| self.failure(Stage::Delivery, step, &error))?;
        self.expect(&answer, 250, step)
    }

    /// Waits for one answer of the server.
    async fn step<T>(
        &self,
        stage: Stage,
        name: &str,
        answer: impl Future<Output = Result<T, lettre::transport::smtp::Error>>,
    ) -> Result<T, Error> {
        match timeout(self.patience, answer).await {
            Ok(Err(error)) if error.is_timeout() => Err(self.silent(name)),
            Ok(answer) => answer.map_err(|error| self.failure(stage, name, &error)),
            Err(_) => Err(self.silent(name)),
        }
    }

    /// Another positive answer belongs to another command. Then the server
    /// would read the text of the mail as commands.
    fn expect(&self, answer: &Response, code: u16, step: &str) -> Result<(), Error> {
        if answer.has_code(code) {
            return Ok(());
        }
        let reason = format!("the answer was {} in place of {code}", answer.code());
        Err(self.failed(step, &reason))
    }

    fn server(&self) -> String {
        format!("{}:{}", self.settings.host, self.settings.port)
    }

    fn silent(&self, step: &str) -> Error {
        Error::Silent {
            server: self.server(),
            step: step.into(),
            patience: self.patience,
        }
    }

    fn failure(&self, stage: Stage, step: &str, error: &lettre::transport::smtp::Error) -> Error {
        if matches!(stage, Stage::Delivery) && error.is_permanent() {
            return Error::Refused {
                server: self.server(),
                step: step.into(),
                reason: self.for_log(&reason(error)),
            };
        }
        self.failed(step, &reason(error))
    }

    fn failed(&self, step: &str, reason: &str) -> Error {
        Error::Failed {
            server: self.server(),
            step: step.into(),
            reason: self.for_log(reason),
        }
    }

    fn for_log(&self, text: &str) -> String {
        let settings = self.settings;
        settings.password.hidden_in(text, &settings.user)
    }
}

/// Checks the certificate of the server and its name.
fn tls(host: String, authorities: Option<&Path>) -> Result<TlsParameters, Error> {
    let mut parameters = TlsParameters::builder(host);
    if let Some(file) = authorities {
        let failed = |reason: String| Error::Certificates {
            file: file.into(),
            reason,
        };
        let text = std::fs::read(file).map_err(|error| failed(error.to_string()))?;
        let authorities = Certificate::from_pem(&text);
        let authorities = authorities.map_err(|error| failed(reason(&error)))?;
        parameters = parameters.add_root_certificate(authorities);
    }
    let parameters = parameters.build();
    parameters.map_err(|error| Error::Encryption(reason(&error)))
}

/// The name of this computer if it is a complete one. The short name of a
/// container is not, and some servers refuse it.
fn own_name() -> ClientId {
    match ClientId::default() {
        ClientId::Domain(name) if name.contains('.') => ClientId::Domain(name),
        _ => ClientId::Ipv4(Ipv4Addr::LOCALHOST),
    }
}

/// The text of the server or of the system, without the words of the library.
fn reason(error: &lettre::transport::smtp::Error) -> String {
    let source = error.source();
    let source = source.map(|source| explained(&source.to_string()).to_owned());
    match (error.status(), source) {
        (Some(code), Some(text)) => format!("{code} {text}"),
        (Some(code), None) => code.to_string(),
        (None, Some(text)) => text,
        (None, None) => error.to_string(),
    }
}
