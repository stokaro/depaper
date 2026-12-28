use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tempfile::TempDir;

use crate::ptah::RECORD_TABLE;
use crate::{Database, DatabaseSettings, Error, Ptah, Snapshot, System};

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

/// Whether the last start has applied all migrations of this version. Before the first
/// start after an update, some are missing. On MariaDB, an interrupted start can have
/// applied some statements of a migration. This changes nothing.
pub async fn is_migrated(snapshot: &mut Snapshot) -> Result<bool, Error> {
    let columns = snapshot.columns().await?;
    if columns.iter().all(|(table, _)| table != RECORD_TABLE) {
        return Ok(false);
    }
    let applied = format!("SELECT version FROM {RECORD_TABLE} WHERE state = 'applied'");
    let applied: Vec<(i64,)> = snapshot.all(applied).await?;
    let files = files(snapshot.system()).iter();
    let mut versions = files.filter_map(|(name, _)| {
        let name = name.strip_suffix(".up.sql")?;
        name.split('_').next()?.parse().ok()
    });
    Ok(versions.all(|version| applied.contains(&(version,))))
}

/// The name of the newest migration of this version. A server applies all of them before it
/// answers anybody.
pub fn latest_migration(system: System) -> &'static str {
    let names = files(system).iter();
    let names = names.filter_map(|(name, _)| name.strip_suffix(".up.sql"));
    names.max().unwrap_or_default()
}

fn files(system: System) -> Files {
    match system {
        System::Sqlite => SQLITE,
        System::Postgres => POSTGRES,
        System::MariaDb => MARIADB,
    }
}

fn unpack(system: System) -> std::io::Result<TempDir> {
    let directory = tempfile::Builder::new()
        .prefix("depaper-migrations-")
        .permissions(Permissions::from_mode(0o700))
        .tempdir()?;
    for (name, content) in files(system) {
        fs::write(Path::new(directory.path()).join(name), content)?;
    }
    Ok(directory)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whoever can write there could change what Ptah does with the database.
    #[test]
    fn nobody_else_can_look_into_the_folder_of_the_migrations() {
        let folder = unpack(System::Sqlite).unwrap();
        let mode = folder.path().metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o7777, 0o700);
    }
}
