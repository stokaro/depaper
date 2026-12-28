//! An archive with files, for the tests of the export and of the import.

use std::fs;
use std::process::{Command, Output};

use depaper_database::DatabaseSettings;
use depaper_storage::{Folder, MediaStore};
use depaper_takeover::Places;
use serde_json::{Map, Value};
use tempfile::TempDir;

use crate::common::{Installation, ptah_program, random_password};

/// An installation after the takeover, with files that have the right checksums.
pub struct Backup {
    pub old: Installation,
    pub key: String,
    pub target: TempDir,
}

pub type Fields = Map<String, Value>;

impl Backup {
    pub async fn new(old: Installation) -> Self {
        for folder in ["consume", "scratch"] {
            fs::create_dir(old.places.data_directory.join(folder)).unwrap();
        }
        let backup = Self {
            old,
            key: random_password(),
            target: tempfile::tempdir().unwrap(),
        };
        backup.make_files().await;
        backup.old.start().await.unwrap();
        backup
    }

    /// The old installation of the tests has only some files, and their content is their name.
    async fn make_files(&self) {
        let media = MediaStore::open(&self.old.places.media_directory).unwrap();
        let rows = self
            .old
            .old_rows("id, filename, archive_filename", "documents_document");
        for row in rows.await {
            let [id, original, archive] = row.split('|').collect::<Vec<_>>()[..] else {
                panic!("{row}")
            };
            for (folder, path, column) in [
                (Folder::Originals, original, "checksum"),
                (Folder::ArchiveFiles, archive, "archive_checksum"),
            ] {
                if path == "-" {
                    continue;
                }
                let place = media.folder(folder).join(path);
                fs::create_dir_all(place.parent().unwrap()).unwrap();
                fs::write(place, format!("{path} of {id}")).unwrap();
                let sum = media.checksum(folder, path).unwrap().sha256;
                let sql =
                    format!("UPDATE documents_document SET {column} = '{sum}' WHERE id = {id}");
                self.old.run_old(&sql).await;
            }
            let thumbnails = media.folder(Folder::OldThumbnails);
            fs::create_dir_all(&thumbnails).unwrap();
            let id: i64 = id.parse().unwrap();
            fs::write(
                thumbnails.join(format!("{id:07}.webp")),
                format!("picture of {id}"),
            )
            .unwrap();
        }
    }

    pub fn command(&self, arguments: &[&str]) -> Command {
        let mut command = program(&self.old.places, &self.key, "document_exporter");
        command.args(arguments);
        command
    }

    pub fn run(&self, options: &[&str]) -> (Option<i32>, String) {
        let target = self.target.path().display().to_string();
        let arguments: Vec<_> = options.iter().copied().chain([&*target]).collect();
        answer(self.command(&arguments).output().unwrap())
    }

    pub fn run_well(&self, options: &[&str]) -> String {
        let (code, log) = self.run(options);
        assert_eq!(code, Some(0), "{log}");
        log
    }

    pub fn records(&self) -> Vec<Value> {
        let manifest = fs::read(self.target.path().join("manifest.json")).unwrap();
        serde_json::from_slice(&manifest).unwrap()
    }
}

pub fn answer(output: Output) -> (Option<i32>, String) {
    let log = String::from_utf8(output.stderr).unwrap();
    assert!(!log.contains('\u{1b}') && !log.contains('\r'), "{log:?}");
    (output.status.code(), log)
}

/// A maintenance command for an installation of the tests.
pub fn program(places: &Places, key: &str, command: &str) -> Command {
    let mut program = Command::new(env!("CARGO_BIN_EXE_depaper"));
    program
        .arg(command)
        .env_clear()
        .env("DEPAPER_PTAH", ptah_program())
        .env("PAPERLESS_SECRET_KEY", key)
        .env("PAPERLESS_DATA_DIR", &places.data_directory)
        .env("PAPERLESS_MEDIA_ROOT", &places.media_directory)
        .env(
            "PAPERLESS_CONSUMPTION_DIR",
            places.data_directory.join("consume"),
        )
        .env(
            "PAPERLESS_SCRATCH_DIR",
            places.data_directory.join("scratch"),
        );
    let server = match &places.database {
        DatabaseSettings::Sqlite { .. } => None,
        DatabaseSettings::Postgres(server) => Some(("postgresql", server)),
        DatabaseSettings::MariaDb(server) => Some(("mariadb", server)),
    };
    if let Some((engine, server)) = server {
        program
            .env("PAPERLESS_DBENGINE", engine)
            .env("PAPERLESS_DBHOST", &server.host)
            .env("PAPERLESS_DBPORT", server.port.to_string())
            .env("PAPERLESS_DBNAME", &server.name)
            .env("PAPERLESS_DBUSER", &server.user)
            .env("PAPERLESS_DBPASS", server.password.expose());
    }
    program
}
