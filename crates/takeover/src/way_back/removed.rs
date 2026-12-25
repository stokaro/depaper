//! The files of documents that Depaper has removed for good. The old
//! installation can still have the documents, and the way back needs the files.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::Path;

use depaper_database::{Database, DatabaseSettings, Snapshot, System, escaped, folded_path};
use depaper_storage::{
    Extra, Folder, LOCK_LIMIT, MediaStore, NameRemoved, default_name, extension, thumbnail_name,
};
use futures_util::TryStreamExt;
use serde_json::Value;

use super::versions::{FILES, MOVES, OldName, Part, Stored, Version};
use super::{STEP, blocking};
use crate::check::OldDatabase;
use crate::{Error, Places};

const REMOVALS: &str = "depaper_unfinished_removals";

/// The names of the folders in a note.
const FOLDERS: [(&str, Folder); 4] = [
    ("originals", Folder::Originals),
    ("archive", Folder::ArchiveFiles),
    ("thumbnails", Folder::Thumbnails),
    ("old_thumbnails", Folder::OldThumbnails),
];

/// The names in the old database, for any of its documents, that some disk takes
/// for one of these names. They are below their folders, and in the form that the
/// old database has. Without an old database, there are none.
pub async fn named_files(
    places: &Places,
    files: Vec<(Folder, String)>,
) -> Result<Vec<(Folder, String)>, Error> {
    let places = &places.settled().await?;
    let Some(OldDatabase { mut snapshot, .. }) = OldDatabase::find(places).await? else {
        return Ok(Vec::new());
    };
    let old = &mut snapshot;
    let (text, number) = match old.system() {
        System::MariaDb => ("CHAR", "SIGNED"),
        System::Sqlite | System::Postgres => ("TEXT", "BIGINT"),
    };
    let wanted: HashSet<_> = files
        .iter()
        .map(|(folder, path)| (*folder, folded_path(path)))
        .collect();
    let mut named = HashSet::new();
    let mut add = |folder, path: &str| {
        if wanted.contains(&(folder, folded_path(path))) {
            named.insert((folder, path.to_owned()));
        }
    };
    for (folder, column) in [
        (Folder::Originals, "filename"),
        (Folder::ArchiveFiles, "archive_filename"),
    ] {
        let sql = format!(
            "SELECT CAST({column} AS {text}) FROM documents_document WHERE {column} IS NOT NULL"
        );
        let mut paths = old.rows::<(String,)>(sql);
        while let Some((path,)) = paths.try_next().await? {
            add(folder, &path);
        }
    }
    let sql = format!(
        "SELECT CAST(id AS {number}), CAST(mime_type AS {text}), \
         CAST(CASE WHEN filename IS NULL THEN 1 ELSE 0 END AS {number}) \
         FROM documents_document"
    );
    let mut rows = old.rows::<(i64, String, i64)>(sql);
    while let Some((id, media_type, has_default_name)) = rows.try_next().await? {
        add(Folder::OldThumbnails, &thumbnail_name(id));
        if has_default_name != 0 {
            let path = default_name(id, &extension(&media_type, false));
            add(Folder::Originals, &path);
        }
    }
    let mut named: Vec<_> = named.into_iter().collect();
    named.sort_by(|one, other| one.1.cmp(&other.1));
    Ok(named)
}

/// The part of the report about files that wait until the old data is gone.
pub async fn waiting_files(database: &DatabaseSettings, media: &Path) -> Result<String, Error> {
    let mut snapshot = Snapshot::open(database).await?;
    let mut columns = snapshot.columns().await?.into_iter();
    // The last start can have been one of an older Depaper.
    if !columns.any(|(table, _)| table == REMOVALS) {
        return Ok(String::new());
    }
    let sql = format!("SELECT file_id, note FROM {REMOVALS} ORDER BY file_id");
    let notes: Vec<(i64, String)> = snapshot.all(sql).await?;
    let mut text = String::new();
    for (id, note) in notes {
        let note: Value = serde_json::from_str(&note).unwrap_or_default();
        if note["waits"] != true {
            continue;
        }
        for file in note["files"].as_array().into_iter().flatten() {
            let folder = FOLDERS.iter().find(|(name, _)| file["folder"] == **name);
            let Some(((_, folder), path)) = folder.zip(file["path"].as_str()) else {
                continue;
            };
            let path = media.join(folder.path()).join(path);
            let _ = writeln!(text, "  {id}: {}", escaped(path.display()));
        }
    }
    if text.is_empty() {
        return Ok(text);
    }
    Ok(format!(
        "These documents and versions are removed for good, but the old database still names their \
         files:\n{text}Depaper deletes the files after the old data is gone. Until then, \
         paperless-ngx can use them again.\n"
    ))
}

/// The part of the report about files with two names.
pub async fn old_names(database: &DatabaseSettings, media: &Path) -> Result<String, Error> {
    let mut snapshot = Snapshot::open(database).await?;
    let mut columns = snapshot.columns().await?.into_iter();
    if !columns.any(|(table, _)| table == MOVES) {
        return Ok(String::new());
    }
    let sql = format!(
        "SELECT document_id, old_names FROM {MOVES} WHERE old_names IS NOT NULL \
         ORDER BY document_id"
    );
    let rows: Vec<(i64, String)> = snapshot.all(sql).await?;
    let versions = Version::with_old_names(&mut snapshot).await?;
    let mut text = String::new();
    for (_, names) in rows {
        let names: Vec<OldName> = serde_json::from_str(&names).unwrap_or_default();
        for name in names {
            let part = match name.part == Part::Archive.name() {
                true => Part::Archive,
                false => Part::Original,
            };
            let Some(version) = versions.get(&name.version) else {
                continue;
            };
            let folder = media.join(version.folder(part).path());
            let old = folder.join(name.path);
            let _ = write!(text, "  {}: {}", name.version, escaped(old.display()));
            if let Some(new) = &version.paths[part as usize] {
                let _ = write!(text, " is now {}", escaped(folder.join(new).display()));
            }
            text.push('\n');
        }
    }
    if text.is_empty() {
        return Ok(text);
    }
    Ok(format!(
        "Depaper has given new names to files of these documents and versions:\n{text}Both names \
         lead to one file, so paperless-ngx can still use the old one. Depaper removes it after \
         the old data is gone. If you go back to paperless-ngx, its check of the files does not \
         know the new names.\n"
    ))
}

/// Takes the names away that Depaper has given to the files of the old
/// installation, before the data of Depaper goes. Nobody would know them
/// afterward, and they would keep the file of a document that somebody deletes.
///
/// A name goes only if the same file is there under a name of the old database.
pub async fn remove_new_names(places: &Places) -> Result<(), Error> {
    let mut snapshot = Snapshot::open(&places.database).await?;
    let mut columns = snapshot.columns().await?.into_iter();
    if !columns.any(|(table, _)| table == MOVES) {
        return Ok(());
    }
    let versions: Vec<(i64,)> = snapshot
        .all(format!(
            "SELECT id FROM {FILES} WHERE document_id IN \
             (SELECT document_id FROM {MOVES} WHERE old_names IS NOT NULL OR note IS NOT NULL)"
        ))
        .await?;
    drop(snapshot);
    let versions: Vec<_> = versions.into_iter().map(|(id,)| id).collect();
    if versions.is_empty() {
        return Ok(());
    }
    let database = Database::connect(&places.database).await?;
    let mut files: Vec<(Folder, Vec<String>)> = Vec::new();
    for step in versions.chunks(STEP) {
        let stored = Stored::read(&mut database.connection().await?, step).await?;
        for stored in stored.values() {
            files.extend(
                Part::WITH_PATH.map(|part| (stored.version.folder(part), stored.names(part))),
            );
        }
    }
    database.close().await;
    let all = files.iter().flat_map(|(folder, names)| {
        let names = names.iter();
        names.map(|name| (*folder, name.clone()))
    });
    let named: HashSet<_> = named_files(places, all.collect())
        .await?
        .into_iter()
        .collect();
    let media = MediaStore::find(&places.media_directory)?;
    blocking(move || {
        let lock = media.lock(LOCK_LIMIT)?;
        for (folder, names) in files {
            let (kept, new): (Vec<_>, Vec<_>) = names
                .into_iter()
                .partition(|name| named.contains(&(folder, name.clone())));
            for new in new {
                for kept in &kept {
                    let Some(identity) = media.identity(folder, kept) else {
                        continue;
                    };
                    let (new, kept) = ((&*new, Extra::Copy), (&**kept, &identity));
                    match lock.remove_name(folder, new, kept) {
                        Ok(NameRemoved::Yes) => break,
                        Ok(_) => {}
                        Err(error) => tracing::warn!(
                            "cannot take the name away that Depaper has given to a file, so it \
                             stays: {error}"
                        ),
                    }
                }
            }
        }
        Ok(())
    })
    .await
}
