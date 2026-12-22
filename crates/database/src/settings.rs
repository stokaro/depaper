use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_encode, utf8_percent_encode};

use crate::System;

/// The characters that need no encoding in any part of a URL.
const ENCODE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// The same for a whole path.
const PATH: &AsciiSet = &ENCODE.remove(b'/');

/// Where the database is and how to sign in to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DatabaseSettings {
    Sqlite {
        file: PathBuf,
        /// How long a connection waits for another writer.
        timeout: Duration,
    },
    Postgres(ServerSettings),
    MariaDb(ServerSettings),
}

/// Every connection follows these settings: the pool, the lock for the
/// preparation, and Ptah. The exception is `connections`, which is about the
/// pool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerSettings {
    pub host: String,
    pub port: u16,
    pub name: String,
    pub user: String,
    pub password: Password,
    pub encryption: Encryption,
    pub client_certificate: Option<ClientCertificate>,
    /// How long the server may take to accept a connection.
    pub connect_timeout: Duration,
    pub connections: Connections,
}

/// How much a connection to a server is protected. A socket in the file system
/// needs no encryption and gets none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Encryption {
    Off,
    /// Encrypted when the server and Depaper can, otherwise not, with a warning
    /// in the log. The first connection decides for all later ones. Nobody
    /// checks who the server is.
    Preferred,
    /// Always encrypted. Nobody checks who the server is.
    Required,
    /// The certificate must come from this authority. PostgreSQL has the same
    /// under the name `verify-ca`. Two things are different from it:
    ///
    /// - The driver always accepts the authorities of the operating system
    ///   too.
    /// - With MariaDB, this is the same as `Verified`, because Ptah always
    ///   compares the host name there.
    KnownAuthority(PathBuf),
    /// The certificate must also be for the host name. Without a file, the
    /// authorities of the operating system count.
    Verified(Option<PathBuf>),
}

/// Files that show the server who the client is. Ptah 0.44.0 cannot send a
/// certificate to MariaDB and refuses such an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientCertificate {
    pub certificate: PathBuf,
    pub key: PathBuf,
}

/// How many connections one process keeps open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connections {
    pub min: u32,
    pub max: u32,
}

impl Default for Connections {
    fn default() -> Self {
        Self { min: 0, max: 10 }
    }
}

/// A password that does not appear in debug output, so that a log of the
/// settings is safe.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

impl Password {
    pub fn new(password: impl Into<String>) -> Self {
        Self(password.into())
    }

    /// The password itself. It must not get into a log or a message.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[hidden]")
    }
}

/// The description for messages. It has no password.
impl fmt::Display for DatabaseSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite { file, .. } => write!(formatter, "the SQLite file {}", file.display()),
            Self::Postgres(server) => write!(formatter, "the PostgreSQL database {server}"),
            Self::MariaDb(server) => write!(formatter, "the MariaDB database {server}"),
        }
    }
}

impl fmt::Display for ServerSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            host,
            port,
            name,
            user,
            ..
        } = self;
        write!(formatter, "{name} on {host}:{port} as user {user}")
    }
}

impl DatabaseSettings {
    pub const SQLITE_TIMEOUT: Duration = Duration::from_secs(30);

    pub fn sqlite(file: impl Into<PathBuf>) -> Self {
        Self::Sqlite {
            file: file.into(),
            timeout: Self::SQLITE_TIMEOUT,
        }
    }

    pub fn system(&self) -> System {
        match self {
            Self::Sqlite { .. } => System::Sqlite,
            Self::Postgres(_) => System::Postgres,
            Self::MariaDb(_) => System::MariaDb,
        }
    }

    /// The address in the form that Ptah reads. It contains the password.
    pub(crate) fn ptah_url(&self) -> String {
        match self {
            Self::Sqlite { file, timeout } => {
                // Ptah runs in another directory.
                let file = std::path::absolute(file).unwrap_or_else(|_| file.clone());
                // The form without "file:" selects another file when the path
                // contains a question mark.
                let path = percent_encode(file.as_os_str().as_encoded_bytes(), PATH);
                let timeout = timeout.as_millis();
                format!("sqlite:file:{path}?_pragma=busy_timeout({timeout})")
            }
            Self::Postgres(server) => server.url("postgres", server.postgres_parameters()),
            Self::MariaDb(server) => server.url("mariadb", server.mariadb_parameters()),
        }
    }
}

impl ServerSettings {
    pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

    /// The settings without the ones that have a default.
    pub fn new(host: &str, port: u16, name: &str, user: &str, password: Password) -> Self {
        Self {
            host: host.into(),
            port,
            name: name.into(),
            user: user.into(),
            password,
            encryption: Encryption::Preferred,
            client_certificate: None,
            connect_timeout: Self::CONNECT_TIMEOUT,
            connections: Connections::default(),
        }
    }

    /// PostgreSQL also accepts the directory of a socket as the host.
    pub(crate) fn is_socket(&self) -> bool {
        self.host.starts_with('/')
    }

    fn url(&self, scheme: &str, mut parameters: Vec<(&str, String)>) -> String {
        let encode = |part| utf8_percent_encode(part, ENCODE);
        let user = encode(&self.user);
        let password = encode(self.password.expose());
        let name = encode(&self.name);
        let address = if self.is_socket() {
            parameters.push(("host", encode(&self.host).to_string()));
            parameters.push(("port", self.port.to_string()));
            String::new()
        } else if self.host.contains(':') {
            // An IPv6 address contains colons and needs brackets in a URL.
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        };
        let parameters: Vec<_> = parameters
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let parameters = parameters.join("&");
        format!("{scheme}://{user}:{password}@{address}/{name}?{parameters}")
    }

    fn postgres_parameters(&self) -> Vec<(&'static str, String)> {
        let (mode, authority) = match &self.encryption {
            Encryption::Off => ("disable", None),
            // `settle_encryption` allows less, and says so in the log.
            Encryption::Preferred | Encryption::Required => ("require", None),
            Encryption::KnownAuthority(file) => ("verify-ca", Some(file)),
            Encryption::Verified(file) => ("verify-full", file.as_ref()),
        };
        let mut parameters = vec![("sslmode", mode.into())];
        parameters.extend(authority.map(|file| ("sslrootcert", encode_file(file))));
        if let Some(ClientCertificate { certificate, key }) = &self.client_certificate {
            parameters.push(("sslcert", encode_file(certificate)));
            parameters.push(("sslkey", encode_file(key)));
        }
        parameters.push(("connect_timeout", whole_seconds(self.connect_timeout)));
        parameters
    }

    fn mariadb_parameters(&self) -> Vec<(&'static str, String)> {
        let mut parameters = vec![match &self.encryption {
            Encryption::Off => ("tls", "false".into()),
            Encryption::Preferred | Encryption::Required => ("tls", "skip-verify".into()),
            Encryption::Verified(None) => ("tls", "true".into()),
            Encryption::Verified(Some(file)) | Encryption::KnownAuthority(file) => {
                ("ssl-ca", encode_file(file))
            }
        }];
        if let Some(ClientCertificate { certificate, key }) = &self.client_certificate {
            parameters.push(("ssl-cert", encode_file(certificate)));
            parameters.push(("ssl-key", encode_file(key)));
        }
        let timeout = whole_seconds(self.connect_timeout) + "s";
        parameters.push(("timeout", timeout));
        parameters
    }
}

fn encode_file(path: &Path) -> String {
    percent_encode(path.as_os_str().as_encoded_bytes(), ENCODE).to_string()
}

/// The drivers of Ptah take 0 as "no limit".
fn whole_seconds(time: Duration) -> String {
    time.as_secs_f64().ceil().max(1.0).to_string()
}

#[cfg(test)]
#[path = "../tests/common/password.rs"]
mod password;

#[cfg(test)]
mod tests {
    // The assertions do not print an address, because it contains the password.
    use percent_encoding::percent_decode_str;

    use super::password::{random_password, reveals};
    use super::*;

    fn server(host: &str) -> ServerSettings {
        let password = Password::new(random_password());
        ServerSettings::new(host, 5432, "my archive", "paper", password)
    }

    #[test]
    fn a_password_stays_out_of_messages_and_debug_output() {
        let server = server("db");
        let settings = DatabaseSettings::Postgres(server.clone());
        let text = format!("{settings:?} {settings}");
        assert!(!reveals(&text, server.password.expose()));
    }

    #[test]
    fn special_characters_are_encoded_for_ptah() {
        let server = server("db");
        let url = DatabaseSettings::Postgres(server.clone()).ptah_url();
        let encoded = url
            .strip_prefix("postgres://paper:")
            .and_then(|rest| rest.split_once("@db:5432/my%20archive?"))
            .unwrap()
            .0;
        let special = |c: char| !c.is_ascii_alphanumeric() && !"%-._~".contains(c);
        assert!(!encoded.contains(special));
        let decoded = percent_decode_str(encoded).decode_utf8().unwrap();
        assert!(decoded == server.password.expose());
    }

    #[test]
    fn special_characters_in_a_file_name_are_encoded_for_ptah() {
        let settings = DatabaseSettings::sqlite("/data/my docs?/a%b.sqlite3");
        assert_eq!(
            settings.ptah_url(),
            "sqlite:file:/data/my%20docs%3F/a%25b.sqlite3?_pragma=busy_timeout(30000)"
        );
    }

    #[test]
    fn a_socket_directory_is_a_parameter_for_ptah() {
        let url = DatabaseSettings::Postgres(server("/run/my postgres")).ptah_url();
        assert!(url.contains("@/my%20archive?"));
        assert!(url.ends_with("&host=%2Frun%2Fmy%20postgres&port=5432"));
    }

    #[test]
    fn an_ipv6_address_gets_brackets_for_ptah() {
        let url = DatabaseSettings::MariaDb(server("::1")).ptah_url();
        assert!(url.contains("@[::1]:5432/"));
    }
}
