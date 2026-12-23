//! Runs the program as a container runtime does.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use depaper_database::DatabaseSettings;

use crate::common::{ptah_program, random_password};

/// A command with everything that it needs to start. The server listens on a
/// free port.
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
        program
            .env("PAPERLESS_DBENGINE", engine)
            .env("PAPERLESS_DBHOST", &server.host)
            .env("PAPERLESS_DBPORT", server.port.to_string())
            .env("PAPERLESS_DBNAME", &server.name)
            .env("PAPERLESS_DBUSER", &server.user)
            .env("PAPERLESS_DBPASS", server.password.expose());
    }
    program
}

/// A running program. It ends with the test.
pub struct Server {
    pub process: Child,
    log: Receiver<String>,
}

impl Server {
    pub fn start(command: &str, settings: &DatabaseSettings) -> Self {
        Self::run(&mut program(command, settings))
    }

    pub fn run(program: &mut Command) -> Self {
        let mut process = program.stderr(Stdio::piped()).spawn().unwrap();
        let lines = BufReader::new(process.stderr.take().unwrap()).lines();
        // Reading a pipe has no time limit, but waiting for a message has one.
        let (sender, log) = channel();
        std::thread::spawn(move || {
            lines
                .map_while(Result::ok)
                .try_for_each(|line| sender.send(line))
        });
        Self { process, log }
    }

    /// Waits for a line of the log that contains the text, and returns the lines
    /// before and the rest of this line.
    pub fn read_until(&self, text: &str) -> (String, String) {
        let mut before = String::new();
        loop {
            let Ok(line) = self.log.recv_timeout(Duration::from_secs(30)) else {
                panic!("no \"{text}\" in:\n{before}");
            };
            if let Some((_, rest)) = line.split_once(text) {
                return (before, rest.trim().to_owned());
            }
            before += &line;
            before.push('\n');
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
    }

    /// Docker kills a container ten seconds after the signal.
    pub fn wait_for_end(&mut self) -> ExitStatus {
        let start = Instant::now();
        loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                return status;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "the program still runs"
            );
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
    assert_eq!(status.code(), Some(1), "{log}");
    log
}

pub fn get(address: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}
