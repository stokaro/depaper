//! A mail server that only catches mail. It delivers nothing, and it keeps
//! what clients say.

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use depaper_mail::{Encryption, MailSettings, Mailer, Password};
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use rustls::ServerConfig;
use rustls::pki_types::PrivateKeyDer;
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

/// What the server does.
#[derive(Clone)]
pub struct Behavior {
    /// Whether it encrypts from the first byte.
    pub speaks_tls: bool,
    pub offers_starttls: bool,
    /// The name in its certificate.
    pub certificate_for: &'static str,
    /// Its certificate is its own authority, as `openssl req -x509` makes it.
    pub signs_itself: bool,
    pub offers_login: bool,
    pub knows_8bit: bool,
    /// It takes the connection and says nothing after this many answers.
    pub silent_after: Option<usize>,
    /// The start of a command, and the answer to it. `{}` in the answer stands
    /// for the rest of the command.
    pub refuses: Option<(&'static str, &'static str)>,
}

impl Default for Behavior {
    fn default() -> Self {
        Self {
            speaks_tls: false,
            offers_starttls: false,
            certificate_for: "localhost",
            signs_itself: false,
            offers_login: false,
            knows_8bit: true,
            silent_after: None,
            refuses: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Heard {
    /// The commands, with whether the connection was encrypted.
    pub commands: Vec<(String, bool)>,
    /// The user names and passwords, decoded.
    pub logins: Vec<String>,
    pub mails: Vec<Vec<u8>>,
}

impl Heard {
    pub fn has(&self, start: &str) -> bool {
        let mut commands = self.commands.iter();
        commands.any(|(command, _)| command.starts_with(start))
    }
}

pub struct Server {
    pub port: u16,
    /// The certificate of the authority that signed the one of the server.
    pub authority: PathBuf,
    heard: Arc<Mutex<Heard>>,
    _folder: TempDir,
}

impl Server {
    pub async fn start(behavior: Behavior) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let (authority, tls) = certificates(behavior.certificate_for, behavior.signs_itself);
        let file = folder.path().join("authority.pem");
        std::fs::write(&file, authority).unwrap();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let heard = Arc::new(Mutex::new(Heard::default()));
        let keeper = Arc::clone(&heard);
        tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let talk = Talk {
                    behavior: behavior.clone(),
                    heard: Arc::clone(&keeper),
                    answers: 0,
                    is_encrypted: false,
                };
                tokio::spawn(talk.run(stream, tls.clone()));
            }
        });
        Self {
            port,
            authority: file,
            heard,
            _folder: folder,
        }
    }

    pub fn heard(&self) -> Heard {
        self.heard.lock().unwrap().clone()
    }

    /// The only mail that arrived.
    pub fn mail(&self) -> Vec<u8> {
        let mails = self.heard().mails;
        let [mail] = <[_; 1]>::try_from(mails).expect("one mail");
        mail
    }

    /// Settings for this server, without a login.
    pub fn settings(&self) -> MailSettings {
        MailSettings {
            host: "localhost".into(),
            port: self.port,
            user: String::new(),
            password: Password::default(),
            sender: Some("Archive <archive@example.org>".into()),
            encryption: Encryption::Off,
            certificates: Some(self.authority.clone()),
        }
    }

    pub fn mailer(&self, change: impl FnOnce(&mut MailSettings)) -> Mailer {
        let mut settings = self.settings();
        change(&mut settings);
        Mailer::new(settings)
    }
}

/// An authority, and a server with a certificate for the name.
fn certificates(name: &str, signs_itself: bool) -> (String, TlsAcceptor) {
    let mut params = CertificateParams::new([name.to_owned()]).unwrap();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
    let common_name = "The authority of a test";
    params
        .distinguished_name
        .push(DnType::CommonName, common_name);
    let key = KeyPair::generate().unwrap();
    let authority = params.self_signed(&key).unwrap();
    let pem = authority.pem();
    let (certificate, key) = if signs_itself {
        (authority, key)
    } else {
        let issuer = Issuer::new(params, key);
        let key = KeyPair::generate().unwrap();
        let params = CertificateParams::new([name.to_owned()]).unwrap();
        (params.signed_by(&key, &issuer).unwrap(), key)
    };
    let key = PrivateKeyDer::try_from(key.serialize_der()).unwrap();
    #[expect(deprecated, reason = "the client uses it too")]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate.der().clone()], key)
        .unwrap();
    (pem, TlsAcceptor::from(Arc::new(config)))
}

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

struct Talk {
    behavior: Behavior,
    heard: Arc<Mutex<Heard>>,
    answers: usize,
    is_encrypted: bool,
}

impl Talk {
    /// Ends when the client goes away.
    async fn run(mut self, stream: tokio::net::TcpStream, tls: TlsAcceptor) -> Option<()> {
        let mut stream: BufReader<Box<dyn Stream>> = if self.behavior.speaks_tls {
            self.is_encrypted = true;
            BufReader::new(Box::new(tls.accept(stream).await.ok()?))
        } else {
            BufReader::new(Box::new(stream))
        };
        self.say(&mut stream, "220 catcher").await?;
        loop {
            let command = read_line(&mut stream).await?;
            self.keep(&command);
            if let Some((start, answer)) = self.behavior.refuses
                && command.starts_with(start)
            {
                let rest = command[start.len()..].trim();
                self.say(&mut stream, &answer.replace("{}", rest)).await?;
                continue;
            }
            let word = command.split([' ', ':']).next().unwrap_or_default();
            match word {
                "EHLO" => {
                    let mut lines = vec!["catcher"];
                    let offers = [
                        (
                            "STARTTLS",
                            self.behavior.offers_starttls && !self.is_encrypted,
                        ),
                        ("AUTH PLAIN LOGIN", self.behavior.offers_login),
                        ("8BITMIME", self.behavior.knows_8bit),
                    ];
                    lines.extend(
                        offers
                            .iter()
                            .filter(|(_, is_on)| *is_on)
                            .map(|(line, _)| *line),
                    );
                    let last = lines.pop().unwrap();
                    let mut answer: String =
                        lines.iter().map(|line| format!("250-{line}\r\n")).collect();
                    answer += &format!("250 {last}");
                    self.say(&mut stream, &answer).await?;
                }
                "STARTTLS" => {
                    self.say(&mut stream, "220 go on").await?;
                    let encrypted = tls.accept(stream.into_inner()).await.ok()?;
                    self.is_encrypted = true;
                    stream = BufReader::new(Box::new(encrypted));
                }
                "AUTH" => {
                    let text = command.rsplit(' ').next().unwrap();
                    let text = BASE64_STANDARD.decode(text).unwrap();
                    let text = String::from_utf8(text).unwrap();
                    self.heard.lock().unwrap().logins.push(text);
                    self.say(&mut stream, "235 welcome").await?;
                }
                "DATA" => {
                    self.say(&mut stream, "354 go on").await?;
                    let mut mail = Vec::new();
                    loop {
                        let mut line = Vec::new();
                        if stream.read_until(b'\n', &mut line).await.ok()? == 0 {
                            return None;
                        }
                        if line == b".\r\n" {
                            break;
                        }
                        // A line with a dot at its start has another dot.
                        mail.extend(line.strip_prefix(b".").unwrap_or(&line));
                    }
                    self.heard.lock().unwrap().mails.push(mail);
                    self.say(&mut stream, "250 kept").await?;
                }
                "QUIT" => {
                    self.say(&mut stream, "221 bye").await?;
                    return None;
                }
                _ => self.say(&mut stream, "250 fine").await?,
            }
        }
    }

    fn keep(&self, command: &str) {
        let command = (command.to_owned(), self.is_encrypted);
        self.heard.lock().unwrap().commands.push(command);
    }

    async fn say(&mut self, stream: &mut (impl AsyncWrite + Unpin), text: &str) -> Option<()> {
        if self.behavior.silent_after == Some(self.answers) {
            std::future::pending::<()>().await;
        }
        self.answers += 1;
        stream
            .write_all(format!("{text}\r\n").as_bytes())
            .await
            .ok()?;
        stream.flush().await.ok()
    }
}

async fn read_line(stream: &mut (impl AsyncBufReadExt + Unpin)) -> Option<String> {
    let mut line = String::new();
    let length = stream.read_line(&mut line).await.ok()?;
    (length > 0).then(|| line.trim_end().to_owned())
}
