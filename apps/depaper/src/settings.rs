use std::ffi::OsString;
use std::net::{IpAddr, Ipv6Addr};
use std::path::PathBuf;

use anyhow::{Context, anyhow, bail};
use depaper_database::{DatabaseSettings, Password, ServerSettings};

/// The settings that the server needs to start. The names are the ones of
/// paperless-ngx, so that an existing container configuration works.
#[derive(Debug)]
pub struct Settings {
    pub database: DatabaseSettings,
    pub listen: (IpAddr, u16),
    pub ptah: Option<PathBuf>,
}

impl Settings {
    /// `variable` returns the value of an environment variable.
    pub fn read(variable: impl Fn(&str) -> Option<OsString>) -> anyhow::Result<Self> {
        // The error does not contain the value, because it can be a password.
        let variable = |name: &str| {
            variable(name)
                .map(OsString::into_string)
                .transpose()
                .map_err(|_| anyhow!("{name} contains bytes that are not valid UTF-8"))
        };
        let text = |name: &str, default: &str| {
            anyhow::Ok(variable(name)?.unwrap_or_else(|| default.into()))
        };
        let port = |name: &str, default: u16| match variable(name)? {
            Some(value) => value
                .parse()
                .with_context(|| format!("{name} is not a port number: \"{value}\"")),
            None => Ok(default),
        };
        let server = |default_port| {
            anyhow::Ok(ServerSettings {
                host: variable("PAPERLESS_DBHOST")?.context("PAPERLESS_DBHOST is not set")?,
                port: port("PAPERLESS_DBPORT", default_port)?,
                name: text("PAPERLESS_DBNAME", "paperless")?,
                user: text("PAPERLESS_DBUSER", "paperless")?,
                password: Password::new(text("PAPERLESS_DBPASS", "paperless")?),
            })
        };
        let default_engine = if variable("PAPERLESS_DBHOST")?.is_some() {
            "postgresql"
        } else {
            "sqlite"
        };
        let database = match text("PAPERLESS_DBENGINE", default_engine)?.as_str() {
            "sqlite" => {
                let directory = text("PAPERLESS_DATA_DIR", "/usr/src/paperless/data")?;
                DatabaseSettings::Sqlite {
                    file: PathBuf::from(directory).join("depaper.sqlite3"),
                }
            }
            "postgresql" => DatabaseSettings::Postgres(server(5432)?),
            "mariadb" => DatabaseSettings::MariaDb(server(3306)?),
            other => {
                bail!(
                    "PAPERLESS_DBENGINE is \"{other}\", but it must be sqlite, postgresql or mariadb"
                )
            }
        };
        let address = match variable("PAPERLESS_BIND_ADDR")? {
            Some(value) => value.parse().with_context(|| {
                format!("PAPERLESS_BIND_ADDR is not an IP address: \"{value}\"")
            })?,
            None => Ipv6Addr::UNSPECIFIED.into(),
        };
        Ok(Self {
            database,
            listen: (address, port("PAPERLESS_PORT", 8000)?),
            ptah: variable("DEPAPER_PTAH")?.map(PathBuf::from),
        })
    }
}

#[cfg(test)]
#[path = "../../../crates/database/tests/common/password.rs"]
mod password;

#[cfg(test)]
mod tests {
    use super::*;

    fn read(variables: &[(&str, &str)]) -> anyhow::Result<Settings> {
        Settings::read(|name| {
            variables
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        })
    }

    #[test]
    fn without_variables_the_database_is_a_file_of_its_own() {
        let settings = read(&[]).unwrap();
        let file = "/usr/src/paperless/data/depaper.sqlite3".into();
        assert_eq!(settings.database, DatabaseSettings::Sqlite { file });
        assert_eq!(settings.listen, ("::".parse().unwrap(), 8000));
    }

    #[test]
    fn a_host_without_an_engine_selects_postgresql() {
        let password = password::random_password();
        let settings =
            read(&[("PAPERLESS_DBHOST", "db"), ("PAPERLESS_DBPASS", &password)]).unwrap();
        let expected = ServerSettings {
            host: "db".into(),
            port: 5432,
            name: "paperless".into(),
            user: "paperless".into(),
            password: Password::new(password),
        };
        assert_eq!(settings.database, DatabaseSettings::Postgres(expected));
    }

    #[test]
    fn mariadb_has_its_own_default_port() {
        let settings = read(&[
            ("PAPERLESS_DBENGINE", "mariadb"),
            ("PAPERLESS_DBHOST", "db"),
        ])
        .unwrap();
        assert!(
            matches!(settings.database, DatabaseSettings::MariaDb(server) if server.port == 3306)
        );
    }

    #[test]
    fn a_wrong_value_is_named_in_the_error() {
        for (name, value) in [
            ("PAPERLESS_DBENGINE", "oracle"),
            ("PAPERLESS_PORT", "80000"),
            ("PAPERLESS_BIND_ADDR", "localhost"),
        ] {
            let error = read(&[(name, value)]).unwrap_err().to_string();
            assert!(error.contains(name) && error.contains(value), "{error}");
        }
    }

    #[test]
    fn a_value_that_is_not_utf_8_is_not_ignored() {
        use std::os::unix::ffi::OsStringExt;
        for name in ["PAPERLESS_DATA_DIR", "PAPERLESS_DBHOST", "DEPAPER_PTAH"] {
            let broken = OsString::from_vec(b"d\xff1".into());
            let result = Settings::read(|key| (key == name).then(|| broken.clone()));
            let error = result.unwrap_err().to_string();
            assert!(
                error.contains(name) && !error.contains("d\u{fffd}1"),
                "{error}"
            );
        }
    }
}
