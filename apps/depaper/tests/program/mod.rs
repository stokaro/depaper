//! Runs the program as a container runtime does.

use std::cell::Cell;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use depaper_database::DatabaseSettings;
use depaper_test_records::{Place, keep};
use serde_json::Value;
use tempfile::TempDir;
use tokio::net::TcpSocket;

use crate::common::{ptah_program, random_password};

pub const MEDIA: &str = "PAPERLESS_MEDIA_ROOT";

/// The folders that each run gets if the test names none.
const FOLDERS: [&str; 2] = [MEDIA, "PAPERLESS_DATA_DIR"];

/// A command with everything that it needs to start. The server listens on a
/// free port. `Server::run` adds the folders that the test does not name.
pub fn program(command: &str, settings: &DatabaseSettings) -> Command {
    // No test leaves a document here, so all of them can use the same folder.
    let media = Path::new(env!("CARGO_TARGET_TMPDIR")).join("media");
    std::fs::create_dir_all(&media).unwrap();
    let mut program = Command::new(env!("CARGO_BIN_EXE_depaper"));
    program
        .arg(command)
        .env_clear()
        .env("DEPAPER_PTAH", ptah_program())
        .env("PAPERLESS_SECRET_KEY", random_password())
        .env("PAPERLESS_MEDIA_ROOT", media)
        // This job runs every ten minutes, and so in the middle of any test.
        .env("PAPERLESS_EMAIL_TASK_CRON", "disable")
        .env("PAPERLESS_BIND_ADDR", "127.0.0.1")
        .env("PAPERLESS_PORT", "0");
    let server = match settings {
        DatabaseSettings::Sqlite { file, .. } => {
            program.env("PAPERLESS_DATA_DIR", file.parent().unwrap());
            None
        }
        DatabaseSettings::Postgres(server) => Some(("postgresql", server)),
        DatabaseSettings::MariaDb(server) => Some(("mariadb", server)),
    };
    if let Some((engine, server)) = server {
        // Each database has its own name.
        let data = Path::new(env!("CARGO_TARGET_TMPDIR")).join(&server.name);
        std::fs::create_dir_all(&data).unwrap();
        program
            .env("PAPERLESS_DATA_DIR", data)
            .env("PAPERLESS_DBENGINE", engine)
            .env("PAPERLESS_DBHOST", &server.host)
            .env("PAPERLESS_DBPORT", server.port.to_string())
            .env("PAPERLESS_DBNAME", &server.name)
            .env("PAPERLESS_DBUSER", &server.user)
            .env("PAPERLESS_DBPASS", server.password.expose());
    }
    program
}

/// A port where a program of the test can listen, stop and listen again. The
/// system gives a free port to any connection, also to one of another test.
pub struct OwnPort {
    pub number: u16,
    /// Keeps the port, and does not listen. So connections are refused while the
    /// program does not listen either.
    _keeper: Option<TcpSocket>,
}

impl OwnPort {
    pub fn new() -> Self {
        let keeper = Self::bind(0).unwrap();
        Self {
            number: keeper.local_addr().unwrap().port(),
            // With macOS, only one of them can have the port.
            _keeper: cfg!(target_os = "linux").then_some(keeper),
        }
    }

    /// A socket that does not listen.
    fn bind(number: u16) -> std::io::Result<TcpSocket> {
        let socket = TcpSocket::new_v4()?;
        // The program has this option too. With it, both can have the port.
        socket.set_reuseaddr(true)?;
        socket.bind(([127, 0, 0, 1], number).into())?;
        Ok(socket)
    }

    /// Waits until nobody listens. This process can have closed the listener, but a
    /// program that another test starts in the same moment has a copy of it for some
    /// milliseconds. During this time, nobody else can listen.
    pub async fn wait_until_free(&self) {
        let start = Instant::now();
        while let Err(error) = Self::bind(self.number) {
            assert!(start.elapsed() < Duration::from_secs(10), "{error}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

/// A running program. It ends with the test.
pub struct Server {
    pub process: Child,
    log: Receiver<String>,
    has_signal: Cell<bool>,
    /// The variables that `run` added. Their folders disappear with the
    /// program.
    added: Vec<&'static str>,
    _folder: TempDir,
}

impl Server {
    pub fn start(command: &str, settings: &DatabaseSettings) -> Self {
        Self::run(&mut program(command, settings))
    }

    pub fn run(program: &mut Command) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let mut added = Vec::new();
        for name in FOLDERS {
            let mut variables = program.get_envs();
            if !variables.any(|(known, value)| known == name && value.is_some()) {
                let path = folder.path().join(name);
                std::fs::create_dir(&path).unwrap();
                program.env(name, path);
                added.push(name);
            }
        }
        let mut process = program.stderr(Stdio::piped()).spawn().unwrap();
        let lines = BufReader::new(process.stderr.take().unwrap()).lines();
        // Reading a pipe has no time limit, but waiting for a message has one.
        let (sender, log) = channel();
        std::thread::spawn(move || {
            lines.map_while(Result::ok).try_for_each(|line| {
                keep(Place::Console, line.as_bytes());
                sender.send(line)
            })
        });
        Self {
            process,
            log,
            has_signal: Cell::new(false),
            added,
            _folder: folder,
        }
    }

    /// Waits for a line of the log that contains the text, and returns the lines
    /// before and the rest of this line. The first start of an archive builds the
    /// search index at the same time, so the lines about it are not among them.
    pub fn read_until(&self, text: &str) -> (String, String) {
        let mut before = String::new();
        loop {
            let Ok(line) = self.log.recv_timeout(Duration::from_secs(30)) else {
                panic!("no \"{text}\" in:\n{before}");
            };
            if let Some((_, rest)) = line.split_once(text) {
                return (before, rest.trim().to_owned());
            }
            if !line.contains(" INFO depaper_core::search") {
                before += &line;
                before.push('\n');
            }
        }
    }

    pub fn wait_for(&self, text: &str) -> String {
        self.read_until(text).1
    }

    pub fn signal(&self, name: &str) {
        let status = Command::new("kill")
            .args([name, &self.process.id().to_string()])
            .status()
            .unwrap();
        assert!(status.success());
        self.has_signal.set(true);
    }

    /// Docker kills a container ten seconds after the signal. A command that ends
    /// without a signal has more time. The first start of the program in a job of
    /// CI, with a new database, has needed between one and ten seconds.
    pub fn wait_for_end(&mut self) -> ExitStatus {
        let limit = match self.has_signal.get() {
            true => Duration::from_secs(10),
            false => Duration::from_secs(60),
        };
        let start = Instant::now();
        loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                return status;
            }
            assert!(start.elapsed() < limit, "the program still runs");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn rest_of_log(&self) -> String {
        self.log.iter().map(|line| line + "\n").collect()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// The log of a program that ends with an error.
pub fn failure(program: &mut Command) -> String {
    let mut server = Server::run(program);
    let status = server.wait_for_end();
    let log = server.rest_of_log();
    // The folders of this run are gone, so the next run needs others.
    for name in &server.added {
        program.env_remove(name);
    }
    assert_eq!(status.code(), Some(1), "{log}");
    log
}

pub fn get(address: &str, path: &str) -> String {
    get_with(address, path, "")
}

/// The credential of a user with a password.
pub fn basic(name: &str, password: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{name}:{password}")))
}

/// Sends a request with a credential for the header `Authorization`.
pub fn get_with(address: &str, path: &str, credential: &str) -> String {
    let credential = match credential {
        "" => String::new(),
        value => format!("Authorization: {value}\r\n"),
    };
    send(address, &format!("GET {path}"), &credential, "")
}

pub fn post(address: &str, path: &str, json: &Value) -> String {
    let json = json.to_string();
    let headers = format!(
        "Content-Type: application/json\r\nContent-Length: {}\r\n",
        json.len()
    );
    send(address, &format!("POST {path}"), &headers, &json)
}

/// Sends exactly these headers and no content.
pub fn send_headers(address: &str, line: &str, headers: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    let end = "Connection: close\r\n\r\n";
    write!(stream, "{line} HTTP/1.1\r\n{headers}{end}").unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

/// Sends a request that can be cut off, because somebody kills the server.
/// Returns the status and the content of a complete answer.
pub fn exchange(
    address: &str,
    line: &str,
    headers: &[(&str, &str)],
    content: &[u8],
) -> std::io::Result<(u16, Vec<u8>)> {
    let mut stream = TcpStream::connect(address)?;
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    let mut head = format!("{line} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n");
    for (name, value) in headers {
        head += &format!("{name}: {value}\r\n");
    }
    head += &format!("Content-Length: {}\r\n\r\n", content.len());
    stream.write_all(head.as_bytes())?;
    stream.write_all(content)?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer)?;
    let cut = || std::io::Error::from(std::io::ErrorKind::UnexpectedEof);
    let end = answer.windows(4).position(|four| four == b"\r\n\r\n");
    let content = answer.split_off(end.ok_or_else(cut)? + 4);
    let head = String::from_utf8(answer).unwrap().to_lowercase();
    let length = head.split_once("content-length: ").map(|(_, rest)| rest);
    let length = length.and_then(|rest| rest.lines().next()?.parse().ok());
    let content = if head
        .lines()
        .any(|line| line == "transfer-encoding: chunked")
    {
        chunks(&content).ok_or_else(cut)?
    } else {
        // An answer without content has no length.
        if length.unwrap_or(0) != content.len() {
            return Err(cut());
        }
        content
    };
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    let is_json = head.contains("\r\ncontent-type: application/json");
    // The answer to a sign-in is a token.
    if is_json && !line.ends_with("/api/token/") {
        keep(Place::Answers, &content);
    }
    Ok((status, content))
}

/// Depaper sends streamed HTTP/1.1 replies without extensions or trailers.
/// A server killed just after a complete data chunk still owes the final zero.
pub fn chunks(mut input: &[u8]) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let line = input.windows(2).position(|pair| pair == b"\r\n")?;
        let size = usize::from_str_radix(std::str::from_utf8(&input[..line]).ok()?, 16).ok()?;
        let (data, rest) = input[line + 2..].split_at_checked(size)?;
        input = rest.strip_prefix(b"\r\n")?;
        if size == 0 {
            return input.is_empty().then_some(body);
        }
        body.extend_from_slice(data);
    }
}

/// Sends a request and closes the connection soon after it, without an answer.
pub fn send_and_leave(
    address: &str,
    line: &str,
    headers: &[(&str, &str)],
    content: &[u8],
    after: Duration,
) {
    let _stream = open(address, line, headers, content, content.len());
    std::thread::sleep(after);
}

/// Sends a request whose content has this length, and gives the connection
/// back. The content can be only a part of it.
pub fn open(
    address: &str,
    line: &str,
    headers: &[(&str, &str)],
    content: &[u8],
    length: usize,
) -> TcpStream {
    let mut stream = TcpStream::connect(address).unwrap();
    let mut head = format!("{line} HTTP/1.1\r\nHost: {address}\r\n");
    for (name, value) in headers {
        head += &format!("{name}: {value}\r\n");
    }
    head += &format!("Content-Length: {length}\r\n\r\n");
    stream
        .write_all(&[head.as_bytes(), content].concat())
        .unwrap();
    stream
}

pub fn send(address: &str, line: &str, headers: &str, content: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    write!(
        stream,
        "{line} HTTP/1.1\r\nHost: {address}\r\n{headers}Connection: close\r\n\r\n{content}"
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}
