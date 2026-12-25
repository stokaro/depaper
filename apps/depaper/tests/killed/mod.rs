//! A server in a process of its own, which a test can kill. It is a copy of the
//! test program that runs only the test `server_process`.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use depaper_database::{DatabaseSettings, Password, ServerSettings, System};
use serde_json::{Value, json};

/// Tells the copy to be the server, and has its settings.
const SERVER: &str = "DEPAPER_TEST_SERVER";

pub struct Server(Child);

impl Server {
    pub fn start(settings: &Value) -> Self {
        Self::start_as("server_process", settings)
    }

    /// `test` is the name of the test that is the server.
    pub fn start_as(test: &str, settings: &Value) -> Self {
        let child = Command::new(std::env::current_exe().unwrap())
            .args([test, "--exact", "--nocapture"])
            .env(SERVER, settings.to_string())
            .stdout(Stdio::null())
            .spawn();
        Self(child.unwrap())
    }

    pub fn kill(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }

    /// Whether the process has ended by itself, and without a failure.
    #[allow(dead_code, reason = "not every server ends")]
    pub fn is_done(&mut self) -> bool {
        let status = self.0.try_wait().unwrap();
        status.is_some_and(|status| {
            assert!(status.success(), "{status}");
            true
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The settings, if this process is the server.
pub fn server_settings() -> Option<Value> {
    let settings = std::env::var(SERVER).ok()?;
    Some(serde_json::from_str(&settings).unwrap())
}

pub fn write_database(settings: &DatabaseSettings) -> Value {
    match settings {
        DatabaseSettings::Sqlite { file, .. } => json!({ "file": file }),
        DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server) => json!({
            "is_postgres": settings.system() == System::Postgres,
            "host": server.host,
            "port": server.port,
            "name": server.name,
            "user": server.user,
            "password": server.password.expose(),
        }),
    }
}

pub fn read_database(value: &Value) -> DatabaseSettings {
    let text = |name: &str| value[name].as_str().unwrap();
    if value["file"].is_string() {
        return DatabaseSettings::sqlite(PathBuf::from(text("file")));
    }
    let port = value["port"].as_u64().unwrap().try_into().unwrap();
    let password = Password::new(text("password"));
    let server = ServerSettings::new(text("host"), port, text("name"), text("user"), password);
    match value["is_postgres"].as_bool().unwrap() {
        true => DatabaseSettings::Postgres(server),
        false => DatabaseSettings::MariaDb(server),
    }
}
