//! A server with its own folders, and a client that uses it as an app does.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use depaper_database::{DatabaseSettings, System};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::common::random_password;
use crate::program::{Server, exchange, program};

pub const UPLOAD: &str = "POST /api/documents/post_document/";
pub const OLD: (&str, &str) = ("Accept", "application/json; version=9");

/// A server with its folders, which can die and start again.
pub struct Installation {
    pub folder: TempDir,
    pub command: Command,
    pub password: String,
}

/// A client of a running server.
pub struct Client {
    pub address: String,
    pub token: String,
}

/// The search for secrets reads the log files of a server with PostgreSQL or MariaDB too.
impl Drop for Installation {
    fn drop(&mut self) {
        depaper_test_records::keep_log_files(self.folder.path());
    }
}

impl Installation {
    pub fn new(settings: &DatabaseSettings) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let password = random_password();
        let mut command = program("serve", settings);
        for (name, path) in [
            ("PAPERLESS_DATA_DIR", "data"),
            ("PAPERLESS_MEDIA_ROOT", "media"),
            ("PAPERLESS_SCRATCH_DIR", "scratch"),
        ] {
            let path = folder.path().join(path);
            fs::create_dir(&path).unwrap();
            // The database of SQLite is already in its own folder.
            if name != "PAPERLESS_DATA_DIR" || settings.system() != System::Sqlite {
                command.env(name, path);
            }
        }
        command
            .env("PAPERLESS_ADMIN_USER", "ada")
            .env("PAPERLESS_ADMIN_PASSWORD", &password);
        Self {
            folder,
            command,
            password,
        }
    }

    pub fn start(&mut self) -> Server {
        Server::run(&mut self.command)
    }

    pub fn client(&self, server: &Server) -> Client {
        let address = server.wait_for("listening on ");
        Client::sign_in(&address, "ada", &self.password)
    }

    pub fn uploads_folder(&self) -> PathBuf {
        let mut variables = self.command.get_envs();
        let data = variables.find(|(name, _)| *name == "PAPERLESS_DATA_DIR");
        Path::new(data.unwrap().1.unwrap()).join("depaper-imports")
    }

    /// How many uploads have a file in the data folder.
    pub fn uploads(&self) -> usize {
        fs::read_dir(self.uploads_folder()).unwrap().count()
    }

    /// The files of the media folder, without the ones for locks.
    pub fn media(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        collect(&self.folder.path().join("media"), &mut found);
        found
    }
}

fn collect(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, found);
        } else if !["media.lock", ".depaper-archive"]
            .iter()
            .any(|name| path.ends_with(name))
        {
            found.push(path);
        }
    }
}

impl Client {
    pub fn sign_in(address: &str, name: &str, password: &str) -> Self {
        let sign_in = json!({ "username": name, "password": password }).to_string();
        let headers = [("Content-Type", "application/json")];
        let answer = exchange(address, "POST /api/token/", &headers, sign_in.as_bytes());
        let (status, answer) = answer.unwrap();
        assert_eq!(status, 200);
        let answer: Value = serde_json::from_slice(&answer).unwrap();
        let token = answer["token"].as_str().unwrap();
        depaper_test_records::secret(token);
        Self {
            address: address.into(),
            token: format!("Token {token}"),
        }
    }

    pub fn change(&self, path: &str, change: &Value) -> Value {
        let headers = [
            ("Authorization", &*self.token),
            ("Content-Type", "application/json"),
        ];
        let line = format!("PATCH {path}");
        let change = change.to_string();
        let answer = exchange(&self.address, &line, &headers, change.as_bytes());
        let (status, answer) = answer.unwrap();
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&answer));
        serde_json::from_slice(&answer).unwrap()
    }

    pub fn create(&self, path: &str, object: &Value) {
        let headers = [
            ("Authorization", &*self.token),
            ("Content-Type", "application/json"),
        ];
        let object = object.to_string();
        let answer = exchange(
            &self.address,
            &format!("POST {path}"),
            &headers,
            object.as_bytes(),
        );
        let (status, answer) = answer.unwrap();
        assert_eq!(status, 201, "{}", String::from_utf8_lossy(&answer));
    }

    pub fn get(&self, path: &str, headers: &[(&str, &str)]) -> (u16, Vec<u8>) {
        let mut headers = headers.to_vec();
        headers.push(("Authorization", &self.token));
        exchange(&self.address, &format!("GET {path}"), &headers, b"").unwrap()
    }

    pub fn json(&self, path: &str, headers: &[(&str, &str)]) -> Value {
        let (status, content) = self.get(path, headers);
        let text = String::from_utf8(content).unwrap();
        assert_eq!(status, 200, "{path}: {text}");
        serde_json::from_str(&text).unwrap()
    }

    /// The number of the task, if the answer arrives.
    pub fn upload(&self, name: &str, content: &[u8]) -> std::io::Result<String> {
        self.upload_with_key(None, name, content)
    }

    pub fn upload_with_key(
        &self,
        key: Option<&str>,
        name: &str,
        content: &[u8],
    ) -> std::io::Result<String> {
        let (status, answer) = self.send(key, name, content)?;
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&answer));
        Ok(serde_json::from_slice(&answer).unwrap())
    }

    pub fn send(
        &self,
        key: Option<&str>,
        name: &str,
        content: &[u8],
    ) -> std::io::Result<(u16, Vec<u8>)> {
        self.send_to(UPLOAD, key, name, content)
    }

    pub fn send_to(
        &self,
        line: &str,
        key: Option<&str>,
        name: &str,
        content: &[u8],
    ) -> std::io::Result<(u16, Vec<u8>)> {
        let mut form = format!(
            "--part\r\nContent-Disposition: form-data; name=\"document\"; filename=\"{name}\"\r\n\r\n"
        )
        .into_bytes();
        form.extend_from_slice(content);
        form.extend_from_slice(b"\r\n--part--\r\n");
        let mut headers = vec![
            ("Authorization", &*self.token),
            ("Content-Type", "multipart/form-data; boundary=part"),
        ];
        headers.extend(key.map(|key| ("Idempotency-Key", key)));
        exchange(&self.address, line, &headers, &form)
    }

    /// Asks for the record of a task as an app does it, until the task ends.
    pub fn end_of(&self, task: &str, limit: Duration) -> Value {
        let start = Instant::now();
        loop {
            let mut list = self.json(&format!("/api/tasks/?task_id={task}"), &[OLD]);
            let status = list[0]["status"].as_str().unwrap();
            if !matches!(status, "PENDING" | "STARTED") {
                return list[0].take();
            }
            assert!(start.elapsed() < limit, "the task {task} has no end");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// All imports, with the oldest first. Regular jobs can run at the same time.
    pub fn tasks(&self) -> Vec<Value> {
        let imports = "/api/tasks/?task_type=consume_file&page_size=100000&ordering=date_created";
        let tasks = self.json(imports, &[]);
        tasks["results"].as_array().unwrap().clone()
    }
}

/// The limit of a test that waits for an event. An import can need more than 30
/// seconds when the disk is busy.
pub const SOON: Duration = Duration::from_secs(120);
