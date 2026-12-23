//! The pool, the lock for the preparation, the reader of old tables and Ptah
//! protect their connections in the same way, and none of them falls back to
//! less than the settings demand.

#[allow(dead_code)]
mod common;

use std::error::Error as _;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::{Demand, TestDatabase, layout, ptah};
use depaper_database::{
    Database, DatabaseSettings, Encryption, Error, Password, ServerSettings, SetupLock, Snapshot,
    System,
};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection};
use tokio::io::copy_bidirectional;

const USERS: [&str; 4] = ["pool", "lock", "reader", "Ptah"];

async fn connect(user: &str, settings: &DatabaseSettings) -> Result<(), Error> {
    match user {
        "pool" => {
            let database = Database::connect(settings).await?;
            database.ping().await?;
            database.close().await;
        }
        "lock" => drop(SetupLock::acquire(settings).await?),
        "reader" => drop(Snapshot::open(settings).await?),
        _ => {
            let layout = layout("tests/model", settings.system());
            ptah().await.migrate(settings, &layout).await?;
        }
    }
    Ok(())
}

/// The message of an error and of its causes.
fn text(error: &Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        text = format!("{text}: {error}");
        cause = error.source();
    }
    text
}

/// The certificate of the server is for the name and not for the address.
const NAME: &str = "localhost";
const ADDRESS: &str = "127.0.0.1";

async fn every_connection_checks_what_the_settings_demand(system: System) {
    let test = TestDatabase::create(system).await;
    test.demand(Demand::Encryption).await;
    let files = test.certificates().await;
    let (known, other) = (files.authority, files.other_authority);
    // PostgreSQL has a check without the host name. Ptah has none for MariaDB.
    let address_is_enough = system == System::Postgres;
    for (encryption, host, works) in [
        (Encryption::Off, NAME, false),
        (Encryption::Preferred, ADDRESS, true),
        (Encryption::Required, ADDRESS, true),
        (Encryption::KnownAuthority(known.clone()), NAME, true),
        (
            Encryption::KnownAuthority(known.clone()),
            ADDRESS,
            address_is_enough,
        ),
        (Encryption::KnownAuthority(other.clone()), NAME, false),
        (Encryption::Verified(Some(known.clone())), NAME, true),
        (Encryption::Verified(Some(known)), ADDRESS, false),
        (Encryption::Verified(Some(other)), NAME, false),
        (Encryption::Verified(None), NAME, false),
    ] {
        let settings = test.with_server(|server| {
            server.host = host.into();
            server.encryption = encryption.clone();
        });
        for user in USERS {
            let result = connect(user, &settings).await;
            let case = format!("{user} with {encryption:?} to {host}: {result:?}");
            assert_eq!(result.is_ok(), works, "{case}");
            if let (Err(error), true) = (result, encryption != Encryption::Off) {
                assert!(text(&error).contains("certificate"), "{case}");
            }
        }
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn every_connection_to_postgresql_checks_what_the_settings_demand() {
    every_connection_checks_what_the_settings_demand(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn every_connection_to_mariadb_checks_what_the_settings_demand() {
    every_connection_checks_what_the_settings_demand(System::MariaDb).await;
}

/// Tries all users with a client certificate, on a server that demands one.
async fn with_client_certificate(system: System) -> [Result<(), Error>; 4] {
    let test = TestDatabase::create(system).await;
    test.demand(Demand::ClientCertificate).await;
    let files = test.certificates().await;
    let without = test.with_server(|server| {
        server.host = NAME.into();
        server.encryption = Encryption::Verified(Some(files.authority));
    });
    for user in USERS {
        let result = connect(user, &without).await;
        assert!(result.is_err(), "{user} works without a certificate");
    }
    let mut with = without;
    if let DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server) = &mut with {
        server.client_certificate = Some(files.client);
    }
    let [pool, lock, reader, ptah] = USERS;
    [
        connect(pool, &with).await,
        connect(lock, &with).await,
        connect(reader, &with).await,
        connect(ptah, &with).await,
    ]
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn every_connection_to_postgresql_shows_the_client_certificate() {
    for result in with_client_certificate(System::Postgres).await {
        result.unwrap();
    }
}

/// This test fails when Ptah learns to send a client certificate to MariaDB.
/// Then `depaper-config` can stop refusing one.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn only_ptah_cannot_show_a_client_certificate_to_mariadb() {
    let [pool, lock, reader, ptah] = with_client_certificate(System::MariaDb).await;
    for result in [pool, lock, reader] {
        result.unwrap();
    }
    let error = text(&ptah.unwrap_err());
    assert!(
        error.contains("Ptah sends no client certificate"),
        "{error}"
    );
}

/// The first connection ends before the server answers, for example because the
/// server is not ready yet. The next ones work. The user can only sign in with
/// encryption.
async fn a_dropped_connection_does_not_turn_the_encryption_off(system: System) {
    let test = TestDatabase::create(system).await;
    test.demand(Demand::Encryption).await;
    for user in USERS {
        let listener = tokio::net::TcpListener::bind((ADDRESS, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = test.server();
        let target = format!("{}:{}", server.host, server.port);
        let relay = tokio::spawn(async move {
            drop(listener.accept().await.unwrap());
            loop {
                let (mut client, _) = listener.accept().await.unwrap();
                let mut server = tokio::net::TcpStream::connect(&target).await.unwrap();
                tokio::spawn(async move { copy_bidirectional(&mut client, &mut server).await });
            }
        });
        let settings = test.with_server(|server| {
            server.host = ADDRESS.into();
            server.port = port;
            server.encryption = Encryption::Preferred;
        });
        let result = connect(user, &settings).await;
        assert!(result.is_ok(), "{user}: {result:?}");
        relay.abort();
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_dropped_connection_to_postgresql_does_not_turn_the_encryption_off() {
    a_dropped_connection_does_not_turn_the_encryption_off(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_dropped_connection_to_mariadb_does_not_turn_the_encryption_off() {
    a_dropped_connection_does_not_turn_the_encryption_off(System::MariaDb).await;
}

/// How a server that is not a real one answers to a wish for encryption.
#[derive(Clone, Debug)]
enum Answer {
    NotOffered,
    Broken,
    Dropped,
    Encrypted(Arc<ServerConfig>),
}

/// Accepts connections until the end of the process, and remembers whether a
/// client wanted to sign in. It refuses each sign-in.
struct FakeServer {
    settings: ServerSettings,
    sign_in: Arc<AtomicBool>,
}

impl FakeServer {
    fn start(system: System, answer: Answer) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let sign_in = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&sign_in);
        std::thread::spawn(move || {
            for client in listener.incoming() {
                // The client may close the connection at any moment.
                let _ = match system {
                    System::Postgres => fake_postgres(client.unwrap(), &answer, &seen),
                    _ => fake_mariadb(client.unwrap(), &answer, &seen),
                };
            }
        });
        let password = Password::new(common::random_password());
        Self {
            settings: ServerSettings::new(ADDRESS, port, "depaper", "depaper", password),
            sign_in,
        }
    }

    fn database_settings(&self, system: System) -> DatabaseSettings {
        match system {
            System::Postgres => DatabaseSettings::Postgres(self.settings.clone()),
            _ => DatabaseSettings::MariaDb(self.settings.clone()),
        }
    }
}

/// Reads the first encrypted bytes. The client sends none if it does not like
/// the certificate.
fn encrypted_sign_in(
    mut client: TcpStream,
    config: &Arc<ServerConfig>,
    sign_in: &AtomicBool,
) -> std::io::Result<()> {
    let mut connection = ServerConnection::new(Arc::clone(config)).unwrap();
    rustls::Stream::new(&mut connection, &mut client).read_exact(&mut [0])?;
    sign_in.store(true, Ordering::SeqCst);
    Ok(())
}

fn fake_postgres(
    mut client: TcpStream,
    answer: &Answer,
    sign_in: &AtomicBool,
) -> std::io::Result<()> {
    const WISH_FOR_ENCRYPTION: [u8; 8] = [0, 0, 0, 8, 4, 210, 22, 47];
    let mut start = [0; 8];
    client.read_exact(&mut start)?;
    if start == WISH_FOR_ENCRYPTION {
        match answer {
            Answer::NotOffered => client.write_all(b"N")?,
            Answer::Broken => {
                client.write_all(b"Sno encryption")?;
                client.read_exact(&mut start)?;
                return Ok(());
            }
            Answer::Dropped => return Ok(()),
            Answer::Encrypted(config) => {
                client.write_all(b"S")?;
                return encrypted_sign_in(client, config, sign_in);
            }
        }
        client.read_exact(&mut start)?;
    }
    let mut rest = vec![0; usize::from(start[3]) - 8];
    client.read_exact(&mut rest)?;
    sign_in.store(true, Ordering::SeqCst);
    client.write_all(b"E\0\0\0\x1cSFATAL\0C28P01\0Mrefused\0\0")
}

fn fake_mariadb(
    mut client: TcpStream,
    answer: &Answer,
    sign_in: &AtomicBool,
) -> std::io::Result<()> {
    let ssl = match answer {
        Answer::NotOffered => 0,
        Answer::Broken | Answer::Dropped | Answer::Encrypted(_) => 0x08,
    };
    let mut greeting = b"\x0a10.11.0-MariaDB\0\x01\0\0\x0012345678\0".to_vec();
    // The abilities of the server, the character set and the state.
    greeting.extend([0xff, 0xf7 | ssl, 45, 2, 0, 0xff, 0x81, 21]);
    greeting.extend([0; 10]);
    greeting.extend(b"123456789012\0mysql_native_password\0");
    let length = u8::try_from(greeting.len()).unwrap();
    client.write_all(&[&[length, 0, 0, 0], greeting.as_slice()].concat())?;
    let mut header = [0; 4];
    client.read_exact(&mut header)?;
    // A wish for encryption is a sign-in that ends before the name.
    if header[0] == 32 {
        client.read_exact(&mut [0; 32])?;
        return match answer {
            Answer::Encrypted(config) => encrypted_sign_in(client, config, sign_in),
            Answer::Dropped => Ok(()),
            _ => client.write_all(b"no encryption"),
        };
    }
    let mut rest = vec![0; usize::from(header[0])];
    client.read_exact(&mut rest)?;
    sign_in.store(true, Ordering::SeqCst);
    client.write_all(b"\x10\0\0\x02\xff\x15\x04#28000refused")
}

/// A server, or somebody between it and Depaper, says that it has no
/// encryption. The user name and the password must not leave the process then.
#[tokio::test]
async fn nobody_signs_in_without_the_encryption_that_the_settings_demand() {
    let authority = PathBuf::from("/nonexistent/authority.crt");
    for system in [System::Postgres, System::MariaDb] {
        for answer in [&Answer::NotOffered, &Answer::Broken, &Answer::Dropped] {
            for (encryption, expected) in [
                (Encryption::Preferred, true),
                (Encryption::Required, false),
                (Encryption::KnownAuthority(authority.clone()), false),
                (Encryption::Verified(None), false),
            ] {
                for user in USERS {
                    let mut fake = FakeServer::start(system, answer.clone());
                    fake.settings.encryption = encryption.clone();
                    let settings = fake.database_settings(system);
                    let error = connect(user, &settings).await.unwrap_err();
                    let case = format!("{user} with {encryption:?} to {system}, {answer:?}");
                    assert_eq!(
                        fake.sign_in.load(Ordering::SeqCst),
                        expected,
                        "{case}: {}",
                        text(&error)
                    );
                    if expected && user != "Ptah" {
                        assert!(matches!(error, Error::SignIn { .. }), "{case}: {error:?}");
                    }
                }
            }
        }
    }
}

/// Only the time of the certificate is wrong. The authority is the right one,
/// and the name is too.
async fn a_certificate_whose_time_is_over_is_refused(system: System) {
    let test = TestDatabase::create(system).await;
    let files = test.certificates().await;
    let certificate = CertificateDer::from_pem_file(&files.expired.certificate).unwrap();
    let key = PrivateKeyDer::from_pem_file(&files.expired.key).unwrap();
    #[expect(deprecated, reason = "the driver of the database uses it too")]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .unwrap();
    let mut fake = FakeServer::start(system, Answer::Encrypted(Arc::new(config)));
    fake.settings.host = NAME.into();
    let mut modes = vec![Encryption::Verified(Some(files.authority.clone()))];
    // For MariaDB, this is the same mode.
    if system == System::Postgres {
        modes.push(Encryption::KnownAuthority(files.authority));
    }
    for encryption in modes {
        fake.settings.encryption = encryption.clone();
        for user in USERS {
            let result = connect(user, &fake.database_settings(system)).await;
            let error = text(&result.unwrap_err());
            let case = format!("{user} with {encryption:?}: {error}");
            assert!(error.contains("expired"), "{case}");
            assert!(!fake.sign_in.load(Ordering::SeqCst), "{case}");
        }
    }
    // The fake server works: without a check, the client signs in.
    fake.settings.encryption = Encryption::Required;
    let _ = connect("pool", &fake.database_settings(system)).await;
    assert!(fake.sign_in.load(Ordering::SeqCst));
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_postgresql_server_whose_certificate_expired_is_refused() {
    a_certificate_whose_time_is_over_is_refused(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_mariadb_server_whose_certificate_expired_is_refused() {
    a_certificate_whose_time_is_over_is_refused(System::MariaDb).await;
}
