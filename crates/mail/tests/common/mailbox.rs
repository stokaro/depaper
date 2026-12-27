//! An IMAP server that only knows how to sign in. It keeps what clients say.

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use depaper_mail::Security;
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;

use crate::certificates::certificates;

/// What the server does.
#[derive(Clone)]
pub struct Behavior {
    pub security: Security,
    /// The name in its certificate.
    pub certificate_for: &'static str,
    /// Its certificate is its own authority, as `openssl req -x509` makes it.
    pub signs_itself: bool,
    /// The login that is right, as `user password`.
    pub login: String,
    /// It takes the connection and says nothing after this many answers.
    pub silent_after: Option<usize>,
    pub greeting: &'static str,
    /// What it answers to `STARTTLS`, without the tag.
    pub starttls: &'static str,
    /// What somebody else puts behind that answer, before the encryption.
    pub injected: &'static str,
    /// Without one, it does not know the question.
    pub capabilities: &'static str,
    /// What it answers to a wrong login. Some servers repeat it, so this one does
    /// too: `{tag}`, `{login}` and `{sent}` stand for the parts of the command,
    /// and `{start}` for the beginning of the last one.
    pub refusal: &'static str,
}

impl Behavior {
    pub fn new(security: Security, login: String) -> Self {
        Self {
            security,
            certificate_for: "localhost",
            signs_itself: false,
            login,
            silent_after: None,
            greeting: "* OK catcher",
            starttls: "OK go on",
            injected: "",
            capabilities: "IMAP4rev1 AUTH=PLAIN AUTH=XOAUTH2",
            refusal: "{tag} NO [AUTHENTICATIONFAILED] wrong: {login} {sent}",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Heard {
    pub connections: usize,
    /// The words of the commands, with whether the connection was encrypted.
    pub commands: Vec<(String, bool)>,
    /// The method and the content of each login, decoded.
    pub logins: Vec<(String, String)>,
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
                keeper.lock().unwrap().connections += 1;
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
}

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

type Lines = BufReader<Box<dyn Stream>>;

struct Talk {
    behavior: Behavior,
    heard: Arc<Mutex<Heard>>,
    answers: usize,
    is_encrypted: bool,
}

impl Talk {
    /// Ends when the client goes away.
    async fn run(mut self, stream: TcpStream, tls: TlsAcceptor) -> Option<()> {
        let mut stream: Lines = match self.behavior.security {
            Security::Tls => {
                self.is_encrypted = true;
                BufReader::new(Box::new(tls.accept(stream).await.ok()?))
            }
            Security::Off | Security::StartTls => BufReader::new(Box::new(stream)),
        };
        self.say(&mut stream, self.behavior.greeting).await?;
        loop {
            let line = read_line(&mut stream).await?;
            let (tag, command) = line.split_once(' ')?;
            let (word, rest) = command.split_once(' ').unwrap_or((command, ""));
            let heard = (word.to_owned(), self.is_encrypted);
            self.heard.lock().unwrap().commands.push(heard);
            match word {
                "STARTTLS" => {
                    let (answer, injected) = (self.behavior.starttls, self.behavior.injected);
                    let answer = format!("{tag} {answer}{injected}");
                    self.say(&mut stream, &answer).await?;
                    if self.behavior.starttls.starts_with("OK") {
                        let encrypted = tls.accept(stream.into_inner()).await.ok()?;
                        self.is_encrypted = true;
                        stream = BufReader::new(Box::new(encrypted));
                    }
                }
                "LOGIN" => {
                    let login = without_quotes(rest);
                    self.end_login(&mut stream, tag, ["LOGIN", &login], rest)
                        .await?;
                }
                "CAPABILITY" => {
                    let answer = match self.behavior.capabilities {
                        "" => format!("{tag} BAD what"),
                        capabilities => format!("* CAPABILITY {capabilities}\r\n{tag} OK done"),
                    };
                    self.say(&mut stream, &answer).await?;
                }
                "AUTHENTICATE" => {
                    let (rest, sent) = match rest.split_once(' ') {
                        Some((method, sent)) => {
                            assert!(self.behavior.capabilities.contains("SASL-IR"));
                            (method, sent.to_owned())
                        }
                        None => {
                            self.say(&mut stream, "+ ").await?;
                            (rest, read_line(&mut stream).await?)
                        }
                    };
                    let login = String::from_utf8(BASE64_STANDARD.decode(&sent).ok()?).ok()?;
                    let login = match rest {
                        "PLAIN" => login.trim_start_matches('\0').replace('\0', " "),
                        _ => login
                            .replace("user=", "")
                            .replace("\u{1}auth=Bearer ", " ")
                            .replace('\u{1}', ""),
                    };
                    if login != self.behavior.login && rest == "XOAUTH2" {
                        // The reason, which the client has to confirm.
                        let reason = BASE64_STANDARD.encode(r#"{"status":"400"}"#);
                        self.say(&mut stream, &format!("+ {reason}")).await?;
                        assert_eq!(read_line(&mut stream).await?, "");
                    }
                    self.end_login(&mut stream, tag, [rest, &login], &sent)
                        .await?;
                }
                "LOGOUT" => {
                    let answer = format!("* BYE\r\n{tag} OK bye");
                    self.say(&mut stream, &answer).await?;
                    return None;
                }
                _ => self.say(&mut stream, &format!("{tag} OK fine")).await?,
            }
        }
    }

    async fn end_login(
        &mut self,
        stream: &mut Lines,
        tag: &str,
        [method, login]: [&str; 2],
        sent: &str,
    ) -> Option<()> {
        let heard = (method.to_owned(), login.to_owned());
        self.heard.lock().unwrap().logins.push(heard);
        let answer = match login == self.behavior.login {
            true => format!("{tag} OK welcome"),
            false => {
                let refusal = self.behavior.refusal.replace("{tag}", tag);
                // Some servers cut the line in the middle of the password.
                let start = &sent[..sent.len().min(26)];
                let refusal = refusal.replace("{start}", start);
                refusal.replace("{login}", login).replace("{sent}", sent)
            }
        };
        self.say(stream, &answer).await?;
        // After a goodbye, a server ends the connection.
        (!answer.starts_with("* BYE")).then_some(())
    }

    async fn say(&mut self, stream: &mut Lines, text: &str) -> Option<()> {
        if self.behavior.silent_after == Some(self.answers) {
            std::future::pending::<()>().await;
        }
        self.answers += 1;
        let text = format!("{text}\r\n");
        stream.write_all(text.as_bytes()).await.ok()?;
        stream.flush().await.ok()
    }
}

/// The words of a command that can be in quotes.
fn without_quotes(text: &str) -> String {
    let mut letters = text.chars();
    let mut result = String::new();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => {}
            '\\' => result.extend(letters.next()),
            letter => result.push(letter),
        }
    }
    result
}

async fn read_line(stream: &mut Lines) -> Option<String> {
    let mut line = String::new();
    let length = stream.read_line(&mut line).await.ok()?;
    (length > 0).then(|| line.trim_end_matches(['\r', '\n']).to_owned())
}
