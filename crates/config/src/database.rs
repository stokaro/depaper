//! Which database Depaper uses, and how it connects to it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use depaper_database::{
    ClientCertificate, Connections, DatabaseSettings, Encryption, Password, ServerSettings,
};

use crate::sources::{Values, is_empty};
use crate::value::{Engine, ExistingFile, Port, Refusal, Value, choice};

const OPTIONS: &str = "PAPERLESS_DB_OPTIONS";

/// The settings that only a server needs. The older ones begin with
/// `PAPERLESS_DB_POOLSIZE`.
const OF_A_SERVER: [&str; 10] = [
    "PAPERLESS_DBNAME",
    "PAPERLESS_DBUSER",
    "PAPERLESS_DBPASS",
    "PAPERLESS_DBPORT",
    // SQLite takes only a time limit from it.
    OPTIONS,
    "PAPERLESS_DB_POOLSIZE",
    "PAPERLESS_DBSSLMODE",
    "PAPERLESS_DBSSLROOTCERT",
    "PAPERLESS_DBSSLCERT",
    "PAPERLESS_DBSSLKEY",
];

pub(crate) fn read(values: &mut Values, data: &Path) -> DatabaseSettings {
    let engine = values.get("PAPERLESS_DBENGINE").unwrap_or_else(|| {
        // The old form without an engine.
        if values.is_set("PAPERLESS_DBHOST") {
            Engine::Postgres
        } else {
            Engine::Sqlite
        }
    });
    let mut options = Options::read(values);
    let settings = match engine {
        Engine::Sqlite => sqlite(&mut options, data),
        Engine::Postgres => DatabaseSettings::Postgres(server(&mut options, 5432, &POSTGRES)),
        Engine::MariaDb => DatabaseSettings::MariaDb(server(&mut options, 3306, &MARIADB)),
    };
    options.warn_about_the_rest();
    settings
}

/// The settings that mean nothing for the chosen database. If the name of the
/// server is in a file that cannot be read, nobody knows which one is meant.
pub(crate) fn without_effect(
    settings: &DatabaseSettings,
    values: &Values,
) -> &'static [&'static str] {
    let is_known = !["PAPERLESS_DBENGINE", "PAPERLESS_DBHOST"]
        .iter()
        .any(|name| values.is_unread(name));
    match settings {
        DatabaseSettings::Sqlite { .. } if is_known => &OF_A_SERVER,
        _ => &[],
    }
}

fn sqlite(options: &mut Options, data: &Path) -> DatabaseSettings {
    let timeout = options.take("timeout", Some("PAPERLESS_DB_TIMEOUT"));
    for name in ["init_command", "transaction_mode"] {
        if options.pairs.remove(name).is_some() {
            options.values.warnings.push(format!(
                "{name} in {OPTIONS} has no effect, because Depaper sets up SQLite itself"
            ));
        }
    }
    for name in &OF_A_SERVER[5..] {
        if options.values.is_filled(name) {
            options.values.warnings.push(format!(
                "{name} is deprecated and has no effect on SQLite, so remove it; {OPTIONS} has \
                 its meaning for a database server"
            ));
        }
    }
    DatabaseSettings::Sqlite {
        file: data.join("depaper.sqlite3"),
        timeout: timeout.map_or(DatabaseSettings::SQLITE_TIMEOUT, |Seconds(time)| time),
    }
}

fn server(options: &mut Options, default_port: u16, names: &Names) -> ServerSettings {
    let values = &mut *options.values;
    let host = values.get_filled("PAPERLESS_DBHOST");
    if host.is_none() {
        // The reference does not start with an empty name either. SQLite would
        // be another archive, and an empty one.
        let problem = match values.is_set("PAPERLESS_DBHOST") {
            true => {
                "PAPERLESS_DBHOST is empty; set it to the name of the database server, or remove \
                 it, and PAPERLESS_DBENGINE too, to use SQLite"
            }
            false => "PAPERLESS_DBHOST is not set, but PAPERLESS_DBENGINE needs a server",
        };
        values.problems.push(problem.into());
    }
    values.refuse_empty("PAPERLESS_DBNAME", "paperless");
    let name = values
        .get_filled("PAPERLESS_DBNAME")
        .unwrap_or_else(|| "paperless".to_owned());
    let user = values
        .get_filled("PAPERLESS_DBUSER")
        .unwrap_or_else(|| "paperless".to_owned());
    let mut text = |name| values.get(name).unwrap_or_else(|| "paperless".to_owned());
    let password = Password::new(text("PAPERLESS_DBPASS"));
    let port = values
        .get("PAPERLESS_DBPORT")
        .map_or(default_port, |Port(port)| port);
    options.refuse_empty_mode(names);
    let (encryption, client_certificate) = encryption(options, names);
    let connect_timeout = options
        .take("connect_timeout", Some("PAPERLESS_DB_TIMEOUT"))
        .map(|Seconds(time)| time)
        // The drivers of the reference take 0 as "no limit".
        .filter(|time| !time.is_zero());
    ServerSettings {
        host: host.unwrap_or_default(),
        port,
        name,
        user,
        password,
        encryption,
        client_certificate,
        connect_timeout: connect_timeout.unwrap_or(ServerSettings::CONNECT_TIMEOUT),
        connections: connections(options),
    }
}

fn connections(options: &mut Options) -> Connections {
    let not_zero = |number: &u32| *number > 0;
    let only_old_name = !options.pairs.contains_key("pool.max_size");
    let max = options
        .take("pool.max_size", Some("PAPERLESS_DB_POOLSIZE"))
        .filter(not_zero);
    let default = Connections::default();
    let default_min = if only_old_name && max.is_some() {
        1
    } else {
        default.min
    };
    let min = options.take("pool.min_size", None).unwrap_or(default_min);
    let max = max.unwrap_or(default.max.max(min));
    if min > max {
        options.values.problems.push(format!(
            "pool.min_size in {OPTIONS} is {min}, but the pool has at most {max} connections"
        ));
    }
    Connections { min, max }
}

/// The names of the options for encryption.
struct Names {
    system: Engine,
    mode: &'static str,
    authority: &'static str,
    certificate: &'static str,
    key: &'static str,
}

const POSTGRES: Names = Names {
    system: Engine::Postgres,
    mode: "sslmode",
    authority: "sslrootcert",
    certificate: "sslcert",
    key: "sslkey",
};

const MARIADB: Names = Names {
    system: Engine::MariaDb,
    mode: "ssl_mode",
    authority: "ssl.ca",
    certificate: "ssl.cert",
    key: "ssl.key",
};

const OLD_MODE: Option<&str> = Some("PAPERLESS_DBSSLMODE");
const OLD_AUTHORITY: Option<&str> = Some("PAPERLESS_DBSSLROOTCERT");
const OLD_CERTIFICATE: Option<&str> = Some("PAPERLESS_DBSSLCERT");
const OLD_KEY: Option<&str> = Some("PAPERLESS_DBSSLKEY");

/// Whoever names a certificate wants encryption, and whoever names an
/// authority wants to know the server. The default mode promises neither, so
/// such a file raises the mode. Without that, a user could believe in a
/// protection that does not exist.
fn encryption(options: &mut Options, names: &Names) -> (Encryption, Option<ClientCertificate>) {
    let mode = if names.system == Engine::MariaDb {
        options.take(names.mode, OLD_MODE).map(MariaDbMode::level)
    } else {
        options.take(names.mode, OLD_MODE)
    };
    let mode = mode.unwrap_or(PostgresMode::Prefer);
    if mode == PostgresMode::Disable {
        let files = [
            options.take::<String>(names.authority, OLD_AUTHORITY),
            options.take(names.certificate, OLD_CERTIFICATE),
            options.take(names.key, OLD_KEY),
        ];
        if files.iter().any(Option::is_some) {
            options.values.warnings.push(
                "the settings turn off the encryption of the database connection, so its \
                 certificates have no effect"
                    .into(),
            );
        }
        return (Encryption::Off, None);
    }
    let needs_authority = mode == PostgresMode::VerifyCa
        && names.system == Engine::Postgres
        && !options.has(names.authority, OLD_AUTHORITY);
    if needs_authority {
        options.values.problems.push(format!(
            "the mode verify-ca for the database needs the file of a certificate authority, set \
             {} in {OPTIONS}",
            names.authority
        ));
    }
    let authority = options.take(names.authority, OLD_AUTHORITY);
    let client = client_certificate(options, names);
    let encryption = match (mode, authority) {
        (PostgresMode::VerifyFull, Some(Authority::File(file))) => Encryption::Verified(Some(file)),
        (PostgresMode::VerifyFull | PostgresMode::VerifyCa, None)
        | (_, Some(Authority::System)) => Encryption::Verified(None),
        (_, Some(Authority::File(file))) => {
            options.values.warnings.push(if names.system == Engine::MariaDb {
                "Depaper also checks that the certificate of the MariaDB server is for the host \
                 name in PAPERLESS_DBHOST"
                    .into()
            } else {
                format!(
                    "Depaper does not check that the certificate of the PostgreSQL server is for \
                     its host name, and it also accepts the certificate authorities of the \
                     operating system; with sslmode=verify-full in {OPTIONS} it checks the host \
                     name"
                )
            });
            Encryption::KnownAuthority(file)
        }
        (PostgresMode::Prefer, None) if client.is_none() => Encryption::Preferred,
        (_, None) => Encryption::Required,
    };
    (encryption, client)
}

fn client_certificate(options: &mut Options, names: &Names) -> Option<ClientCertificate> {
    let has_certificate = options.has(names.certificate, OLD_CERTIFICATE);
    let has_key = options.has(names.key, OLD_KEY);
    if names.system == Engine::MariaDb && (has_certificate || has_key) {
        options.values.problems.push(
            "Depaper cannot use a client certificate for MariaDB yet, because Ptah, the program \
             that applies the migrations, cannot send one; if the server does not demand it, \
             remove the certificate and its key from the settings"
                .into(),
        );
    } else if has_certificate != has_key {
        options.values.problems.push(format!(
            "a client certificate for the database needs two files, set both {} and {} in \
             {OPTIONS}",
            names.certificate, names.key
        ));
    }
    let certificate = options.take(names.certificate, OLD_CERTIFICATE);
    let key = options.take(names.key, OLD_KEY);
    let (ExistingFile(certificate), ExistingFile(key)) = certificate.zip(key)?;
    Some(ClientCertificate { certificate, key })
}

/// Who signed the certificate of the server.
enum Authority {
    /// One that the operating system knows. This is the word of PostgreSQL.
    System,
    File(PathBuf),
}

impl Value for Authority {
    fn beginning_in(folder: &Path, text: &str) -> Option<String> {
        match text {
            "system" => None,
            _ => ExistingFile::beginning_in(folder, text),
        }
    }

    fn shown(text: &str) -> Vec<String> {
        ExistingFile::shown(text)
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        if text == "system" {
            return Ok(Self::System);
        }
        ExistingFile::parse(text).map(|ExistingFile(path)| Self::File(path))
    }
}

choice! {
    /// How much the connection is protected, in the words of PostgreSQL.
    enum PostgresMode {
        Disable = "disable",
        // "allow" starts without encryption and adds it when the server
        // refuses. "prefer" does the same in the other order.
        Prefer = "prefer" | "allow",
        Require = "require",
        VerifyCa = "verify-ca",
        VerifyFull = "verify-full",
    }
}

choice! {
    /// The same in the words of MariaDB.
    enum MariaDbMode {
        Disabled = "DISABLED",
        Preferred = "PREFERRED",
        Required = "REQUIRED",
        VerifyCa = "VERIFY_CA",
        VerifyIdentity = "VERIFY_IDENTITY",
    }
}

#[cfg(test)]
pub(crate) fn connection_choices() -> [(&'static str, crate::value::Choices); 2] {
    [
        (POSTGRES.mode, PostgresMode::CHOICES),
        (MARIADB.mode, MariaDbMode::CHOICES),
    ]
}

impl MariaDbMode {
    fn level(self) -> PostgresMode {
        match self {
            Self::Disabled => PostgresMode::Disable,
            Self::Preferred => PostgresMode::Prefer,
            Self::Required => PostgresMode::Require,
            Self::VerifyCa => PostgresMode::VerifyCa,
            Self::VerifyIdentity => PostgresMode::VerifyFull,
        }
    }
}

/// A time in seconds. A driver keeps it in milliseconds as a small number.
#[derive(Debug)]
struct Seconds(Duration);

impl Value for Seconds {
    fn shown(_: &str) -> Vec<String> {
        vec![]
    }

    fn parse(text: &str) -> Result<Self, Refusal> {
        match text.trim().parse() {
            Ok(seconds) if (0.0..=86_400.0).contains(&seconds) => {
                Ok(Self(Duration::from_secs_f64(seconds)))
            }
            _ => Refusal::expected("a number of seconds from 0 to 86400"),
        }
    }
}

/// The pairs in `PAPERLESS_DB_OPTIONS`, and the older variables that they
/// replace.
struct Options<'v> {
    values: &'v mut Values,
    pairs: BTreeMap<String, String>,
}

impl<'v> Options<'v> {
    fn read(values: &'v mut Values) -> Self {
        let text: String = values.get(OPTIONS).unwrap_or_default();
        let mut pairs = BTreeMap::new();
        for (index, part) in text.split(',').enumerate() {
            if let Some((name, value)) = part.split_once('=') {
                pairs.insert(name.trim().to_owned(), value.trim().to_owned());
            } else if !part.trim().is_empty() {
                // The text can be a piece of a secret, so it is not shown.
                values.warnings.push(format!(
                    "part {} of {OPTIONS} has no effect, because it has no \"=\"; write \
                     name=value, and a comma between two options",
                    index + 1
                ));
            }
        }
        Self { values, pairs }
    }

    /// Whether the user has set the option or the older variable.
    fn has(&self, option: &str, old: Option<&str>) -> bool {
        self.pairs
            .get(option)
            .is_some_and(|value| !value.is_empty())
            || old.is_some_and(|name| self.values.is_filled(name))
    }

    /// With the default mode, the connection could be without encryption,
    /// although somebody wanted to set something.
    fn refuse_empty_mode(&mut self, names: &Names) {
        let default = "encryption only if the server has it";
        match self.pairs.get(names.mode) {
            Some(mode) if mode.is_empty() => {
                let name = format!("{} in {OPTIONS}", names.mode);
                self.values.problems.push(is_empty(&name, default));
            }
            Some(_) => {}
            None => self.values.refuse_empty("PAPERLESS_DBSSLMODE", default),
        }
    }

    /// The value of an option. Without one, the older variable counts. An
    /// empty value is the same as none.
    fn take<T: Value>(&mut self, option: &str, old: Option<&'static str>) -> Option<T> {
        let value = self.pairs.remove(option).filter(|value| !value.is_empty());
        let old = old.filter(|name| self.values.is_filled(name));
        if let Some(old) = old {
            self.values.warnings.push(if value.is_some() {
                format!("{old} has no effect, because {OPTIONS} contains {option}")
            } else {
                format!("{old} is deprecated, write {option}=... in {OPTIONS} instead")
            });
        }
        match value {
            Some(value) => self.values.parse_part(OPTIONS, option, &value),
            None => self.values.get(old?),
        }
    }

    fn warn_about_the_rest(self) {
        if !self.pairs.is_empty() {
            let names: Vec<_> = self.pairs.into_keys().collect();
            for name in &names {
                self.values.hide(OPTIONS, name);
            }
            self.values.warnings.push(format!(
                "Depaper does not know these options in {OPTIONS} and does not use them: {}",
                names.join(", ")
            ));
        }
    }
}
