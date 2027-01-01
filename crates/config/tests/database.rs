//! What `PAPERLESS_DB_OPTIONS` and the older variables mean.

use std::path::{Path, PathBuf};
use std::time::Duration;

use depaper_config::{Loaded, load};
use depaper_database::{
    ClientCertificate, Connections, DatabaseSettings, Encryption, ServerSettings,
};
use tempfile::TempDir;

/// Files that exist, so that a setting can name them.
struct Files {
    directory: TempDir,
}

impl Files {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        for name in ["ca", "cert", "key"] {
            std::fs::write(directory.path().join(name), "").unwrap();
        }
        Self { directory }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.path().canonicalize().unwrap().join(name)
    }

    /// Replaces the names of the files with their paths.
    fn load(&self, engine: &str, variables: &[(&str, &str)]) -> Loaded {
        let directory = self.path("");
        let variables = variables.iter().map(|(name, value)| {
            let value = value.replace("DIR/", directory.to_str().unwrap());
            ((*name).into(), value.into())
        });
        let database = [
            ("PAPERLESS_DBENGINE".into(), engine.into()),
            ("PAPERLESS_DBHOST".into(), "db".into()),
        ];
        load(variables.chain(database))
    }

    fn server(&self, engine: &str, variables: &[(&str, &str)]) -> (ServerSettings, Vec<String>) {
        let loaded = self.load(engine, variables);
        match loaded.settings.unwrap().database {
            DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server) => {
                (server, loaded.warnings)
            }
            DatabaseSettings::Sqlite { .. } => panic!("not a server"),
        }
    }

    fn problem(&self, engine: &str, variables: &[(&str, &str)]) -> String {
        let settings = self.load(engine, variables).settings;
        settings.unwrap_err().to_string()
    }
}

const OPTIONS: &str = "PAPERLESS_DB_OPTIONS";

#[test]
fn the_options_are_pairs_with_commas_between_them() {
    let options = " sslmode = require , connect_timeout=7, nothing ,, pool.max_size = 3,\
                   application_name=a=b, sslmode=verify-full";
    let (server, warnings) = Files::new().server("postgresql", &[(OPTIONS, options)]);
    // The last one counts.
    assert_eq!(server.encryption, Encryption::Verified(None));
    assert_eq!(server.connect_timeout, Duration::from_secs(7));
    assert_eq!(server.connections, Connections { min: 0, max: 3 });
    assert_eq!(
        warnings,
        [
            "part 3 of PAPERLESS_DB_OPTIONS has no effect, because it has no \"=\"; write \
             name=value, and a comma between two options",
            "Depaper does not know these options in PAPERLESS_DB_OPTIONS and does not use them: \
             application_name",
        ]
    );
}

#[test]
fn a_certificate_raises_the_encryption_to_what_it_needs() {
    let files = Files::new();
    let ca = files.path("ca");
    for (engine, options, expected) in [
        ("postgresql", "", Encryption::Preferred),
        ("postgresql", "sslmode=allow", Encryption::Preferred),
        ("postgresql", "sslmode=disable", Encryption::Off),
        ("postgresql", "sslmode=require", Encryption::Required),
        (
            "postgresql",
            "sslcert=DIR/cert,sslkey=DIR/key",
            Encryption::Required,
        ),
        (
            "postgresql",
            "sslrootcert=DIR/ca",
            Encryption::KnownAuthority(ca.clone()),
        ),
        (
            "postgresql",
            "sslmode=require,sslrootcert=DIR/ca",
            Encryption::KnownAuthority(ca.clone()),
        ),
        (
            "postgresql",
            "sslmode=verify-ca,sslrootcert=DIR/ca",
            Encryption::KnownAuthority(ca.clone()),
        ),
        (
            "postgresql",
            "sslrootcert=system",
            Encryption::Verified(None),
        ),
        (
            "postgresql",
            "sslmode=verify-full,sslrootcert=DIR/ca",
            Encryption::Verified(Some(ca.clone())),
        ),
        ("mariadb", "", Encryption::Preferred),
        ("mariadb", "ssl_mode=DISABLED", Encryption::Off),
        ("mariadb", "ssl_mode=REQUIRED", Encryption::Required),
        (
            "mariadb",
            "ssl.ca=DIR/ca",
            Encryption::KnownAuthority(ca.clone()),
        ),
        (
            "mariadb",
            "ssl_mode=VERIFY_CA,ssl.ca=DIR/ca",
            Encryption::KnownAuthority(ca.clone()),
        ),
        (
            "mariadb",
            "ssl.cert=DIR/cert,ssl.key=DIR/key",
            Encryption::Required,
        ),
        ("mariadb", "ssl_mode=VERIFY_CA", Encryption::Verified(None)),
        (
            "mariadb",
            "ssl_mode=VERIFY_IDENTITY,ssl.ca=DIR/ca",
            Encryption::Verified(Some(ca)),
        ),
    ] {
        let (server, _) = files.server(engine, &[(OPTIONS, options)]);
        assert_eq!(server.encryption, expected, "{engine} {options}");
    }
}

#[test]
fn certificates_without_encryption_give_a_warning() {
    let options = [(OPTIONS, "sslmode=disable,sslrootcert=/missing")];
    let (server, warnings) = Files::new().server("postgresql", &options);
    assert_eq!(server.encryption, Encryption::Off);
    assert!(
        warnings[0].contains("its certificates have no effect"),
        "{warnings:?}"
    );
}

#[test]
fn a_wrong_option_is_named() {
    let files = Files::new();
    for (engine, options, expected) in [
        (
            "postgresql",
            "sslmode=always",
            "sslmode in PAPERLESS_DB_OPTIONS is \"always\", but it must be disable, prefer, \
             require, verify-ca or verify-full",
        ),
        (
            "postgresql",
            "sslrootcert=/missing/ca",
            "sslrootcert in PAPERLESS_DB_OPTIONS must be the path of a file that exists",
        ),
        (
            "postgresql",
            "sslmode=verify-ca",
            "the mode verify-ca for the database needs the file of a certificate authority, set \
             sslrootcert in PAPERLESS_DB_OPTIONS",
        ),
        (
            "postgresql",
            "sslcert=DIR/cert",
            "a client certificate for the database needs two files, set both sslcert and sslkey \
             in PAPERLESS_DB_OPTIONS",
        ),
        (
            "postgresql",
            "pool.min_size=5,pool.max_size=4",
            "pool.min_size in PAPERLESS_DB_OPTIONS is 5, but the pool has at most 4 connections",
        ),
        (
            "postgresql",
            "connect_timeout=soon",
            "connect_timeout in PAPERLESS_DB_OPTIONS is \"soon\", but it must be a number of \
             seconds from 0 to 86400",
        ),
        (
            "mariadb",
            "ssl.key=DIR/key",
            "a client certificate for the database needs two files, set both ssl.cert and ssl.key \
             in PAPERLESS_DB_OPTIONS",
        ),
    ] {
        assert_eq!(files.problem(engine, &[(OPTIONS, options)]), expected);
    }
}

#[test]
fn the_older_variables_still_work_and_give_one_warning_each() {
    let files = Files::new();
    let (server, warnings) = files.server(
        "postgresql",
        &[
            ("PAPERLESS_DBSSLMODE", "verify-full"),
            ("PAPERLESS_DBSSLROOTCERT", "DIR/ca"),
            ("PAPERLESS_DBSSLCERT", "DIR/cert"),
            ("PAPERLESS_DBSSLKEY", "DIR/key"),
            ("PAPERLESS_DB_TIMEOUT", "7"),
            ("PAPERLESS_DB_POOLSIZE", "4"),
        ],
    );
    assert_eq!(
        server.encryption,
        Encryption::Verified(Some(files.path("ca")))
    );
    let client = ClientCertificate {
        certificate: files.path("cert"),
        key: files.path("key"),
    };
    assert_eq!(server.client_certificate, Some(client));
    assert_eq!(server.connect_timeout, Duration::from_secs(7));
    assert_eq!(server.connections, Connections { min: 1, max: 4 });
    let mut expected = [
        ("PAPERLESS_DBSSLMODE", "sslmode"),
        ("PAPERLESS_DBSSLROOTCERT", "sslrootcert"),
        ("PAPERLESS_DBSSLCERT", "sslcert"),
        ("PAPERLESS_DBSSLKEY", "sslkey"),
        ("PAPERLESS_DB_TIMEOUT", "connect_timeout"),
        ("PAPERLESS_DB_POOLSIZE", "pool.max_size"),
    ]
    .map(|(old, option)| {
        format!("{old} is deprecated, write {option}=... in PAPERLESS_DB_OPTIONS instead")
    });
    let mut warnings = warnings;
    warnings.sort();
    expected.sort();
    assert_eq!(warnings, expected);
}

/// The reference does not start either. With the default, the connection could be
/// without encryption although somebody wanted to set something.
#[test]
fn an_empty_name_or_mode_stops_the_start_with_a_server() {
    let of_server = |variables: &[(&str, &str)]| {
        let mut all = vec![("PAPERLESS_DBHOST", "db")];
        all.extend(variables);
        load(all.iter().map(|(name, value)| (name.into(), value.into())))
    };
    for name in ["PAPERLESS_DBNAME", "PAPERLESS_DBSSLMODE"] {
        let text = of_server(&[(name, "")]).settings.unwrap_err().to_string();
        assert!(text.starts_with(&format!("{name} is empty; ")), "{text}");
        let alone = load([(name.into(), "".into())]);
        assert!(alone.settings.is_ok(), "SQLite does not need {name}");
    }
    let text = of_server(&[(OPTIONS, "sslmode=")]).settings.unwrap_err();
    let text = text.to_string();
    assert!(
        text.starts_with("sslmode in PAPERLESS_DB_OPTIONS is empty; "),
        "{text}"
    );
    // The options win.
    let both = [("PAPERLESS_DBSSLMODE", ""), (OPTIONS, "sslmode=require")];
    assert!(of_server(&both).settings.is_ok());
}

#[test]
fn an_empty_older_variable_counts_as_not_set() {
    let names = [
        "PAPERLESS_DBSSLROOTCERT",
        "PAPERLESS_DBSSLCERT",
        "PAPERLESS_DBSSLKEY",
        "PAPERLESS_DB_TIMEOUT",
        "PAPERLESS_DB_POOLSIZE",
        OPTIONS,
    ];
    let (server, warnings) = Files::new().server("mariadb", &names.map(|name| (name, "")));
    let expected = ServerSettings {
        port: 3306,
        ..ServerSettings::new("db", 0, "paperless", "paperless", server.password.clone())
    };
    assert_eq!(server, expected);
    assert_eq!(warnings, [""; 0]);
}

#[test]
fn an_option_wins_over_the_older_variable() {
    let variables = [
        ("PAPERLESS_DBSSLMODE", "disable"),
        ("PAPERLESS_DB_TIMEOUT", "wrong"),
        (OPTIONS, "sslmode=require,connect_timeout=0"),
    ];
    let (server, warnings) = Files::new().server("postgresql", &variables);
    assert_eq!(server.encryption, Encryption::Required);
    assert_eq!(server.connect_timeout, ServerSettings::CONNECT_TIMEOUT);
    assert_eq!(
        warnings,
        [
            "PAPERLESS_DBSSLMODE has no effect, because PAPERLESS_DB_OPTIONS contains sslmode",
            "PAPERLESS_DB_TIMEOUT has no effect, because PAPERLESS_DB_OPTIONS contains \
             connect_timeout",
        ]
    );
}

#[test]
fn sqlite_has_its_own_options() {
    let files = Files::new();
    let data = files.path("");
    let load = |variables: &[(&str, &str)]| {
        let data = [("PAPERLESS_DATA_DIR", data.to_str().unwrap())];
        let loaded = files.load("sqlite", &[variables, &data].concat());
        (loaded.settings.unwrap().database, loaded.warnings)
    };
    let with_timeout = |seconds| DatabaseSettings::Sqlite {
        file: Path::new(&data).join("depaper.sqlite3"),
        timeout: Duration::from_secs_f64(seconds),
    };
    let options = "timeout=1.5,transaction_mode=IMMEDIATE,\
                   init_command=PRAGMA journal_mode=WAL;PRAGMA synchronous=NORMAL";
    let (database, warnings) = load(&[(OPTIONS, options)]);
    assert_eq!(database, with_timeout(1.5));
    let text = "in PAPERLESS_DB_OPTIONS has no effect, because Depaper sets up SQLite itself";
    assert_eq!(
        warnings,
        ["init_command", "transaction_mode"].map(|name| format!("{name} {text}"))
    );

    let (database, warnings) = load(&[
        ("PAPERLESS_DB_TIMEOUT", "60"),
        ("PAPERLESS_DBSSLMODE", "require"),
    ]);
    assert_eq!(database, with_timeout(60.0));
    assert_eq!(
        warnings,
        [
            "PAPERLESS_DB_TIMEOUT is deprecated, write timeout=... in PAPERLESS_DB_OPTIONS instead",
            "PAPERLESS_DBSSLMODE is deprecated and has no effect on SQLite, so remove it; \
             PAPERLESS_DB_OPTIONS has its meaning for a database server",
        ]
    );
}

/// SQLite has no password. The name of the server decides which database is
/// meant.
#[test]
fn unreadable_settings_of_a_server_are_harmless_with_sqlite() {
    let load = |variables: &[(&str, &str)]| {
        let variables = variables.iter();
        load(variables.map(|(name, value)| (name.into(), value.into())))
    };
    for name in [
        "DBNAME",
        "DBUSER",
        "DBPASS",
        "DBPORT",
        "DB_OPTIONS",
        "DBSSLMODE",
        "DBSSLKEY",
    ] {
        let variable = &*format!("PAPERLESS_{name}_FILE");
        let unread = (variable, "/nonexistent");
        let loaded = load(&[unread]);
        assert!(loaded.settings.is_ok(), "{variable}");
        assert!(loaded.warnings[0].starts_with(&format!("{variable} has no effect")));
        for host in [
            ("PAPERLESS_DBHOST", "db"),
            ("PAPERLESS_DBHOST_FILE", "/nonexistent"),
            ("PAPERLESS_DBENGINE_FILE", "/nonexistent"),
        ] {
            let error = load(&[unread, host]).settings.unwrap_err().to_string();
            let expected = format!("{variable} names no file ");
            assert!(error.contains(&expected), "{error}");
            assert_eq!(error.contains(host.0), host.1 != "db", "{error}");
        }
    }
}
