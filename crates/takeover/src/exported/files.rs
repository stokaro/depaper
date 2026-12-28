//! The files that the records of an export name.

use depaper_database::Snapshot;
use depaper_storage::{Folder, default_name, extension, thumbnail_name};

use super::fill::FILES;
use super::mistake::Mistake;
use crate::Error;

const ORIGINAL: &str = "__exported_file_name__";
const ARCHIVE: &str = "__exported_archive_name__";
const THUMBNAIL: &str = "__exported_thumbnail_name__";
const BUNDLE: &str = "__exported_share_link_bundle_name__";
const LOGO: &str = "__exported_logo_name__";

/// Only these fields name a file outside the manifest.
pub(super) fn allowed(model: &str, name: &str) -> bool {
    matches!(
        (model, name),
        ("documents.document", ORIGINAL | ARCHIVE | THUMBNAIL)
            | ("documents.sharelinkbundle", BUNDLE)
            | ("paperless.applicationconfiguration", LOGO)
    )
}

/// A file of the export, and its place in the media folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportedFile {
    /// The number of the document, the version or the bundle.
    pub id: i64,
    pub folder: Folder,
    /// The name in the export.
    pub from: String,
    /// The name below the folder.
    pub to: String,
    /// What the content has to be, if the record says it.
    pub checksum: Option<String>,
}

/// The files of a document or of a later version of it.
#[derive(Debug, PartialEq, Eq)]
pub struct ExportedVersion {
    pub id: i64,
    pub original: ExportedFile,
    pub archive: Named,
    pub thumbnail: Named,
}

/// A file that an export can leave out.
#[derive(Debug, PartialEq, Eq)]
pub enum Named {
    Here(ExportedFile),
    /// The document has the file, and the export does not.
    LeftOut,
    /// The document has no such file.
    Nothing,
}

impl Named {
    pub fn file(&self) -> Option<&ExportedFile> {
        match self {
            Self::Here(file) => Some(file),
            Self::LeftOut | Self::Nothing => None,
        }
    }
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    mime_type: String,
    checksum: String,
    path: Option<String>,
    archive_path: Option<String>,
    archive_checksum: Option<String>,
    original: Option<String>,
    archive: Option<String>,
    thumbnail: Option<String>,
}

/// The next documents and versions after a number, at most `count`.
pub async fn versions(
    records: &mut Snapshot,
    after: i64,
    count: usize,
) -> Result<Vec<ExportedVersion>, Error> {
    let name = |kind| {
        format!(
            "(SELECT CAST(name AS TEXT) FROM {FILES} WHERE model = 'documents.document' \
             AND pk = d.id AND kind = '{kind}')"
        )
    };
    let sql = format!(
        "SELECT CAST(d.id AS INTEGER) AS id, CAST(d.mime_type AS TEXT) AS mime_type, \
         CAST(d.checksum AS TEXT) AS checksum, CAST(d.filename AS TEXT) AS path, \
         CAST(d.archive_filename AS TEXT) AS archive_path, \
         CAST(d.archive_checksum AS TEXT) AS archive_checksum, \
         {} AS original, {} AS archive, {} AS thumbnail \
         FROM documents_document AS d WHERE d.id > {after} ORDER BY d.id LIMIT {count}",
        name(ORIGINAL),
        name(ARCHIVE),
        name(THUMBNAIL),
    );
    let rows: Vec<Row> = records.all(sql).await?;
    let rows = rows.into_iter();
    rows.map(|row| {
        let Row {
            id,
            archive,
            thumbnail,
            ..
        } = row;
        let Some(from) = row.original else {
            let record = format!("documents.document {id}");
            let field = ORIGINAL.into();
            return Err(Mistake::Missing { record, field }.into());
        };
        let file = |folder, from, to, checksum| ExportedFile {
            id,
            folder,
            from,
            to,
            checksum,
        };
        let to = row.path.filter(|path| !path.is_empty());
        let to = to.unwrap_or_else(|| default_name(id, &extension(&row.mime_type, false)));
        Ok(ExportedVersion {
            id,
            original: file(Folder::Originals, from, to, Some(row.checksum)),
            archive: match (row.archive_path.filter(|path| !path.is_empty()), archive) {
                (None, _) => Named::Nothing,
                (Some(_), None) => Named::LeftOut,
                (Some(to), Some(from)) => {
                    let checksum = row.archive_checksum.filter(|checksum| !checksum.is_empty());
                    Named::Here(file(Folder::ArchiveFiles, from, to, checksum))
                }
            },
            thumbnail: match thumbnail {
                None => Named::LeftOut,
                Some(from) => Named::Here(file(Folder::Thumbnails, from, thumbnail_name(id), None)),
            },
        })
    })
    .collect()
}

/// The files that belong to no document: those of share links for several documents, and the logo.
pub async fn others(records: &mut Snapshot) -> Result<Vec<ExportedFile>, Error> {
    let bundles = format!(
        "SELECT CAST(b.id AS INTEGER), CAST(f.name AS TEXT), CAST(b.file_path AS TEXT) \
         FROM documents_sharelinkbundle AS b JOIN {FILES} AS f \
         ON f.model = 'documents.sharelinkbundle' AND f.pk = b.id AND f.kind = '{BUNDLE}' \
         WHERE b.file_path <> '' ORDER BY b.id"
    );
    let logo = format!(
        "SELECT CAST(c.id AS INTEGER), CAST(f.name AS TEXT), CAST(c.app_logo AS TEXT) \
         FROM paperless_applicationconfiguration AS c JOIN {FILES} AS f \
         ON f.model = 'paperless.applicationconfiguration' AND f.pk = c.id AND f.kind = '{LOGO}' \
         WHERE c.app_logo <> '' ORDER BY c.id"
    );
    let mut files = Vec::new();
    for (folder, sql) in [(Folder::ShareLinkBundles, bundles), (Folder::Logo, logo)] {
        let rows: Vec<(i64, String, String)> = records.all(sql).await?;
        files.extend(rows.into_iter().map(|(id, from, to)| ExportedFile {
            id,
            folder,
            from,
            // The record of the logo has the name with its folder.
            to: match folder {
                Folder::Logo => to.trim_start_matches("logo/").to_owned(),
                _ => to,
            },
            checksum: None,
        }));
    }
    Ok(files)
}
