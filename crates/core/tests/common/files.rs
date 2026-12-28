//! Files in a media folder for documents that no import has made.

#![allow(dead_code, reason = "not every test file needs everything")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use depaper_core::{Archive, FilePlace, OldFiles, Trash};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, Database, PathColumn, folded_path};
use depaper_storage::{Folder, MediaStore};
use tempfile::TempDir;

use crate::common::documents::insert;

pub struct Files {
    folder: TempDir,
    pub media: MediaStore,
}

impl Files {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("media")).unwrap();
        fs::create_dir(folder.path().join("trash")).unwrap();
        let media = MediaStore::open(&folder.path().join("media")).unwrap();
        Self { folder, media }
    }

    /// The media folder is at another place, for example on a disk that cannot
    /// do everything.
    pub fn with_media(media: &Path) -> Self {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("trash")).unwrap();
        std::os::unix::fs::symlink(media, folder.path().join("media")).unwrap();
        let media = MediaStore::open(media).unwrap();
        Self { folder, media }
    }

    /// A trash that deletes the originals.
    pub fn trash(&self, archive: &Archive) -> Trash {
        Trash::new(archive.clone(), self.media.clone(), None, None)
    }

    /// A trash that moves the originals to [`Files::folder`].
    pub fn trash_with_folder(&self, archive: &Archive) -> Trash {
        let folder = Some(self.folder());
        Trash::new(archive.clone(), self.media.clone(), folder, None)
    }

    pub fn trash_beside(&self, archive: &Archive, old_files: OldFiles) -> Trash {
        Trash::new(archive.clone(), self.media.clone(), None, Some(old_files))
    }

    /// The folder with the media folder in it.
    pub fn root(&self) -> &Path {
        self.folder.path()
    }

    pub fn folder(&self) -> PathBuf {
        self.folder.path().join("trash")
    }

    /// The folder with the files of all documents.
    pub fn documents(&self) -> PathBuf {
        self.folder.path().join("media/documents")
    }

    pub fn path(&self, folder: Folder, name: &str) -> PathBuf {
        self.media.folder(folder).join(name)
    }

    pub fn write(&self, folder: Folder, name: &str, content: &str) {
        let path = self.path(folder, name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// Gives a version its three files, and the database their paths, checksums
    /// and identities.
    pub async fn give(&self, database: &Database, version: i64, original: &str) {
        let content = format!("{:?} of {version}", Folder::Originals);
        self.give_content(database, version, original, &content)
            .await;
    }

    /// The same with this content of the original.
    pub async fn give_content(
        &self,
        database: &Database,
        version: i64,
        original: &str,
        content: &str,
    ) {
        self.write(Folder::Originals, original, content);
        self.give_known(database, version, original).await;
    }

    /// The same with an original that is there already.
    pub async fn give_known(&self, database: &Database, version: i64, original: &str) {
        let mut connection = database.connection().await.unwrap();
        self.give_known_in(&mut connection, version, original).await;
    }

    /// Like `give_known`, in the transaction of the caller.
    pub async fn give_known_in(&self, connection: &mut Connection, version: i64, original: &str) {
        let archive = format!("{version:07}.pdf");
        let thumbnail = format!("{version:07}.webp");
        for (folder, name) in [
            (Folder::ArchiveFiles, &archive),
            (Folder::Thumbnails, &thumbnail),
        ] {
            self.write(folder, name, &format!("{folder:?} of {version}"));
        }
        let noted = [
            (Folder::Originals, original),
            (Folder::ArchiveFiles, &archive),
            (Folder::Thumbnails, &thumbnail),
        ];
        let noted = noted.map(|(folder, name)| self.media.read_identity(folder, name).unwrap());
        let paths = [
            PathColumn::Original.values(Some(original)),
            PathColumn::Archive.values(Some(&archive)),
        ];
        let paths = paths.into_iter().flatten();
        let update = Query::update()
            .table(Alias::new("depaper_document_files"))
            .values(paths.map(|(column, value)| (Alias::new(column), value.into())))
            .value(Alias::new("checksum"), noted[0].1.as_str())
            .value(Alias::new("archive_checksum"), noted[1].1.as_str())
            .value(Alias::new("has_own_thumbnail"), true)
            .and_where(Expr::col(Alias::new("id")).eq(version))
            .take();
        connection.execute(&update).await.unwrap();
        let identities = [
            ("file_id", version.into()),
            ("original", noted[0].0.as_str().into()),
            ("archive", noted[1].0.as_str().into()),
            ("thumbnail", noted[2].0.as_str().into()),
            ("thumbnail_checksum", noted[2].1.as_str().into()),
        ];
        insert(connection, "depaper_file_identities", identities).await;
    }

    /// Everything in the folders of the documents, as `folder/name`.
    pub fn stored(&self) -> Vec<String> {
        names(&self.documents())
    }

    /// The names and the contents in the folder for removed originals.
    pub fn set_aside(&self) -> Vec<(String, String)> {
        let names = names(&self.folder()).into_iter();
        let read = |name: String| {
            let content = fs::read_to_string(self.folder().join(&name)).unwrap();
            (name, content)
        };
        names.map(read).collect()
    }
}

/// An old database that names the files in the list. Without a list, nobody can
/// read it.
#[derive(Clone, Default)]
pub struct OldDatabase(Arc<Mutex<Option<Vec<FilePlace>>>>);

impl OldDatabase {
    pub fn names(&self, files: &[(Folder, &str)]) {
        let files = files.iter().map(|(folder, path)| (*folder, (*path).into()));
        *self.0.lock().unwrap() = Some(files.collect());
    }

    /// Nobody can read it anymore.
    pub fn close(&self) {
        *self.0.lock().unwrap() = None;
    }

    pub fn question(&self) -> OldFiles {
        let old = self.clone();
        let form = |file: &FilePlace| (file.0, folded_path(&file.1));
        OldFiles::new(move |files| {
            let named = old.0.lock().unwrap().clone();
            async move {
                let asked: Vec<_> = files.iter().map(form).collect();
                let mut named = named.ok_or("it is locked")?;
                named.retain(|file| asked.contains(&form(file)));
                Ok(named)
            }
        })
    }
}

/// The files and the empty folders below a folder.
fn names(folder: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let entries = fs::read_dir(folder).unwrap();
    for entry in entries {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        if !entry.file_type().unwrap().is_dir() {
            names.push(name);
            continue;
        }
        let below = self::names(&entry.path());
        if below.is_empty() {
            names.push(format!("{name}/"));
        }
        names.extend(below.into_iter().map(|below| format!("{name}/{below}")));
    }
    names.sort();
    names
}
