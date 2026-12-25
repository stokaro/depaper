use std::fs;
use std::path::Path;

use tempfile::TempDir;

use crate::{Database, DatabaseSettings, Error, Ptah, System};

type Files = &'static [(&'static str, &'static str)];

include!(concat!(env!("OUT_DIR"), "/migrations.rs"));

/// Connects to the database and brings its schema to the state that this
/// version of Depaper needs. The caller holds the setup lock: even the first
/// connection needs it, because SQLite does not wait when two processes create
/// the same file.
pub async fn migrate(settings: &DatabaseSettings, ptah: &Ptah) -> Result<Database, Error> {
    let database = Database::connect(settings).await?;
    let directory = unpack(settings.system()).map_err(Error::UnpackMigrations)?;
    let outcome = ptah.migrate(settings, directory.path()).await?;
    tracing::info!(system = %settings.system(), ?outcome, "the database schema is ready");
    database.fill_path_keys().await?;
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
