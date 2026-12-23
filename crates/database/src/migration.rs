use std::fs;
use std::path::Path;

use tempfile::TempDir;

use crate::connection::settle_encryption;
use crate::{Database, DatabaseSettings, Error, Ptah, SetupLock, System, installation};

type Files = &'static [(&'static str, &'static str)];

include!(concat!(env!("OUT_DIR"), "/migrations.rs"));

/// Connects to the database and brings its schema to the state that this
/// version of Depaper needs. Processes that start at the same time wait for
/// each other. `version` is the version of Depaper.
pub async fn prepare(
    settings: &DatabaseSettings,
    ptah: &Ptah,
    version: &str,
) -> Result<Database, Error> {
    let settings = &*settle_encryption(settings).await?;
    // Even the first connection needs the lock: SQLite does not wait when two
    // processes create the same file.
    let mut lock = SetupLock::acquire(settings).await?;
    let database = Database::connect(settings).await?;
    let directory = unpack(settings.system()).map_err(Error::UnpackMigrations)?;
    let outcome = ptah.migrate(settings, directory.path()).await?;
    tracing::info!(system = %settings.system(), ?outcome, "the database schema is ready");
    lock.check().await?;
    installation::register(&database, version).await?;
    Ok(database)
}

fn unpack(system: System) -> std::io::Result<TempDir> {
    let files = match system {
        System::Sqlite => SQLITE,
        System::Postgres => POSTGRES,
        System::MariaDb => MARIADB,
    };
    let directory = tempfile::Builder::new()
        .prefix("depaper-migrations-")
        .tempdir()?;
    for (name, content) in files {
        fs::write(Path::new(directory.path()).join(name), content)?;
    }
    Ok(directory)
}
