use std::fmt;
use std::path::PathBuf;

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
    Sqlite { file: PathBuf },
    Postgres(ServerSettings),
    MariaDb(ServerSettings),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerSettings {
    pub host: String,
    pub port: u16,
    pub name: String,
    pub user: String,
    pub password: Password,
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
            Self::Sqlite { file } => write!(formatter, "the SQLite file {}", file.display()),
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
            Self::Sqlite { file } => {
                // Ptah runs in another directory.
                let file = std::path::absolute(file).unwrap_or_else(|_| file.clone());
                // The form without "file:" selects another file when the path
                // contains a question mark.
                let path = percent_encode(file.as_os_str().as_encoded_bytes(), PATH);
                format!("sqlite:file:{path}")
            }
            Self::Postgres(server) => server.url("postgres"),
            Self::MariaDb(server) => server.url("mariadb"),
        }
    }
}

impl ServerSettings {
    fn url(&self, scheme: &str) -> String {
        let encode = |part| utf8_percent_encode(part, ENCODE);
        let user = encode(&self.user);
        let password = encode(self.password.expose());
        let port = self.port;
        let name = encode(&self.name);
        // PostgreSQL also accepts the directory of a socket as the host.
        if self.host.starts_with('/') {
            let directory = encode(&self.host);
            return format!("{scheme}://{user}:{password}@/{name}?host={directory}&port={port}");
        }
        // An IPv6 address contains colons and needs brackets in a URL.
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        format!("{scheme}://{user}:{password}@{host}:{port}/{name}")
    }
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
        ServerSettings {
            host: host.into(),
            port: 5432,
            name: "my archive".into(),
            user: "paper".into(),
            password: Password::new(random_password()),
        }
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
            .and_then(|rest| rest.strip_suffix("@db:5432/my%20archive"))
            .unwrap();
        let special = |c: char| !c.is_ascii_alphanumeric() && !"%-._~".contains(c);
        assert!(!encoded.contains(special));
        let decoded = percent_decode_str(encoded).decode_utf8().unwrap();
        assert!(decoded == server.password.expose());
    }

    #[test]
    fn special_characters_in_a_file_name_are_encoded_for_ptah() {
        let settings = DatabaseSettings::Sqlite {
            file: "/data/my docs?/a%b.sqlite3".into(),
        };
        assert_eq!(
            settings.ptah_url(),
            "sqlite:file:/data/my%20docs%3F/a%25b.sqlite3"
        );
    }

    #[test]
    fn a_socket_directory_is_a_parameter_for_ptah() {
        let url = DatabaseSettings::Postgres(server("/run/my postgres")).ptah_url();
        let end = "@/my%20archive?host=%2Frun%2Fmy%20postgres&port=5432";
        assert!(url.ends_with(end));
    }

    #[test]
    fn an_ipv6_address_gets_brackets_for_ptah() {
        let url = DatabaseSettings::MariaDb(server("::1")).ptah_url();
        assert!(url.contains("@[::1]:5432/"));
    }
}
