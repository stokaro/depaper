//! The files of documents that Depaper has removed for good. The old
//! installation can still have the documents, and the way back needs the files.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::Path;

use depaper_database::{DatabaseSettings, Snapshot, System, escaped, folded};
use depaper_storage::{Folder, default_name, extension, thumbnail_name};
use futures_util::TryStreamExt;
use serde_json::Value;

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

/// Which of these files the old database names, for any of its documents. The
/// names are below their folders. Without an old database, it is none of them.
///
/// Two names that differ only in their case, or in the Unicode form, can be one
/// file, so they count as the same.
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
        .map(|(folder, path)| (*folder, folded(path)))
        .collect();
    let mut named = HashSet::new();
    let mut add = |folder, path: &str| {
        let file = (folder, folded(path));
        if wanted.contains(&file) {
            named.insert(file);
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
    let files = files.into_iter();
    let files = files.filter(|(folder, path)| named.contains(&(*folder, folded(path))));
    Ok(files.collect())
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
