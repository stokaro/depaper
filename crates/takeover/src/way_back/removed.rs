//! The files of documents that Depaper has removed for good. The old
//! installation can still have the documents, and the way back needs the files.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::Path;

use depaper_database::{Database, DatabaseSettings, Snapshot, counted, escaped, folded_path};
use depaper_storage::{
    Extra, Folder, LOCK_LIMIT, MediaStore, NameRemoved, default_name, extension, thumbnail_name,
};
use futures_util::TryStreamExt;
use serde_json::Value;

use super::versions::{FILES, MOVES, OldName, Part, REMOVALS, Stored, Version};
use super::{STEP, blocking};
use crate::check::OldDatabase;
use crate::{Error, Places};

/// The notes about the ZIP files that have to go.
const BUNDLE_FILES: &str = "depaper_unfinished_bundle_files";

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
            "SELECT CAST({column} AS TEXT) FROM documents_document WHERE {column} IS NOT NULL"
        );
        let mut paths = old.rows::<(String,)>(sql);
        while let Some((path,)) = paths.try_next().await? {
            add(folder, &path);
        }
    }
    // Few ask for them, and the other names are in one table.
    if wanted
        .iter()
        .any(|(folder, _)| *folder == Folder::ShareLinkBundles)
    {
        let sql = "SELECT CAST(file_path AS TEXT) FROM documents_sharelinkbundle";
        let mut paths = old.rows::<(String,)>(sql.into());
        while let Some((path,)) = paths.try_next().await? {
            add(Folder::ShareLinkBundles, &path);
        }
    }
    let sql = "SELECT CAST(id AS BIGINT), CAST(mime_type AS TEXT), \
               CAST(CASE WHEN filename IS NULL THEN 1 ELSE 0 END AS BIGINT) \
               FROM documents_document";
    let mut rows = old.rows::<(i64, String, i64)>(sql.into());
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
    let (mut removed, mut replaced) = (String::new(), String::new());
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
            // A version that was read again has other files now.
            let text = match note["renewal"].is_null() {
                true => &mut removed,
                false => &mut replaced,
            };
            let _ = writeln!(text, "  {id}: {}", escaped(path.display()));
        }
    }
    let mut text = String::new();
    if !removed.is_empty() {
        let _ = write!(
            text,
            "These documents and versions are removed for good, but the old database still names \
             their files:\n{removed}Depaper deletes the files after the old data is gone. Until \
             then, paperless-ngx can use them again.\n"
        );
    }
    if !replaced.is_empty() {
        let _ = write!(
            text,
            "Depaper has read these documents and versions again and made new files for them, but \
             the old database still names the old ones:\n{replaced}Depaper deletes the old files \
             after the old data is gone. Until then, paperless-ngx can use them again.\n"
        );
    }
    Ok(text)
}

/// The part of the report about the ZIP files of share links. It has no names, because
/// a name is the address of its link.
pub async fn waiting_bundles(database: &DatabaseSettings) -> Result<String, Error> {
    let mut snapshot = Snapshot::open(database).await?;
    let mut columns = snapshot.columns().await?.into_iter();
    if !columns.any(|(table, _)| table == BUNDLE_FILES) {
        return Ok(String::new());
    }
    let sql = format!("SELECT COUNT(*) FROM {BUNDLE_FILES}");
    let count: Vec<(i64,)> = snapshot.all(sql).await?;
    Ok(match count.first() {
        None | Some((0,)) => String::new(),
        Some((count,)) => format!(
            "Depaper has removed or replaced {} of share links, but the old database still names \
             them. Nobody gets them from Depaper anymore, and it deletes them after the old data is \
             gone.\n",
            counted(*count, "ZIP file")
        ),
    })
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

/// Those of these versions that Depaper has only because it has given other names
/// to their files. paperless-ngx has deleted the documents, or nobody knows it.
pub async fn only_in_depaper(
    database: &DatabaseSettings,
    gone: &[i64],
) -> Result<Vec<Version>, Error> {
    let mut snapshot = Snapshot::open(database).await?;
    let mut columns = snapshot.columns().await?.into_iter();
    if gone.is_empty() || !columns.any(|(table, _)| table == MOVES) {
        return Ok(Vec::new());
    }
    let mut versions = Version::with_old_names(&mut snapshot).await?;
    let gone = gone.iter().filter_map(|id| versions.remove(id));
    let there = gone.filter(|version| !version.is_lost[Part::Original as usize]);
    Ok(there.collect())
}

/// Takes the names away that Depaper has given to the files of the old
/// installation, before the data of Depaper goes. Nobody would know them
/// afterward, and they would keep the file of a document that somebody deletes.
///
/// A name goes only if the same file is there under a name of the old database.
/// The log has the others.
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
    let stay = blocking(move || {
        let lock = media.lock(LOCK_LIMIT)?;
        let mut stay = Vec::new();
        let shown = |folder, name: &str| escaped(media.folder(folder).join(name).display());
        for (folder, names) in files {
            let (kept, new): (Vec<_>, Vec<_>) = names
                .into_iter()
                .partition(|name| named.contains(&(folder, name.clone())));
            for new in new {
                let mut is_gone = media.identity(folder, &new).is_none();
                for kept in &kept {
                    let Some(identity) = media.identity(folder, kept) else {
                        continue;
                    };
                    let names = ((&*new, Extra::Copy), (&**kept, &identity));
                    match lock.remove_name(folder, names.0, names.1) {
                        Ok(NameRemoved::Yes | NameRemoved::WasMissing | NameRemoved::SameName) => {
                            is_gone = true;
                            break;
                        }
                        Ok(NameRemoved::OtherFile) => {}
                        Err(error) => tracing::warn!(
                            "cannot take the name away that Depaper has given to a file, so it \
                             stays: {error}"
                        ),
                    }
                }
                if !is_gone {
                    stay.push(shown(folder, &new).to_string());
                }
            }
        }
        Ok::<_, Error>(stay)
    });
    for path in stay.await? {
        tracing::warn!(
            "{path} stays, and Depaper does not know it anymore. It has the name of a document \
             that the new takeover removes, and the old database has no file that is surely the \
             same. Delete it if nobody needs it"
        );
    }
    Ok(())
}
