//! The files that Depaper has in its database, and what tells whether a file is
//! still the right one.

use std::collections::HashMap;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, DatabaseSettings, Snapshot};
use depaper_storage::{Folder, Identity, default_name, extension, thumbnail_name};
use futures_util::TryStreamExt;

use crate::Error;

pub const FILES: &str = "depaper_document_files";
pub const IDENTITIES: &str = "depaper_file_identities";

/// A file of a document or a version. Each of them can get lost alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Original,
    Archive,
    Thumbnail,
}

impl Part {
    /// The order of all arrays with something for each part.
    pub const ALL: [Self; 3] = [Self::Original, Self::Archive, Self::Thumbnail];
    /// The files whose place is in the databases.
    pub const WITH_PATH: [Self; 2] = [Self::Original, Self::Archive];

    /// Its name in the column `lost_files`, which is also its column in the
    /// table of the identities.
    pub fn name(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Archive => "archive",
            Self::Thumbnail => "thumbnail",
        }
    }
}

/// The versions with a lost file in the order of their numbers. With `IS NOT
/// NULL`, or with the order of the table, SQLite would read the whole table and
/// not the index.
pub const IS_LOST: &str = "lost_files > ''";
pub const IN_ORDER: &str = "ORDER BY id + 0";

/// The text for the column `lost_files`.
pub fn names(lost: [bool; 3]) -> Option<String> {
    let lost = Part::ALL.into_iter().zip(lost);
    let names: Vec<_> = lost
        .filter_map(|(part, is_lost)| is_lost.then_some(part.name()))
        .collect();
    (!names.is_empty()).then(|| names.join(","))
}

/// The first file of a document or a newer version.
pub struct Version {
    pub id: i64,
    pub document_id: i64,
    pub added_at: i64,
    /// Without a path, there is no such file.
    pub paths: [Option<String>; 3],
    has_own_thumbnail: bool,
    /// What the last look found.
    pub is_lost: [bool; 3],
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    document_id: i64,
    added_at: i64,
    mime_type: String,
    original_path: Option<String>,
    archive_path: Option<String>,
    has_own_thumbnail: bool,
    lost_files: Option<String>,
}

const COLUMNS: [&str; 8] = [
    "id",
    "document_id",
    "added_at",
    "mime_type",
    "original_path",
    "archive_path",
    "has_own_thumbnail",
    "lost_files",
];

impl From<Row> for Version {
    fn from(row: Row) -> Self {
        let default = || default_name(row.id, &extension(&row.mime_type, false));
        let lost = row.lost_files.unwrap_or_default();
        Self {
            id: row.id,
            document_id: row.document_id,
            added_at: row.added_at,
            paths: [
                Some(row.original_path.unwrap_or_else(default)),
                row.archive_path,
                Some(thumbnail_name(row.id)),
            ],
            has_own_thumbnail: row.has_own_thumbnail,
            is_lost: Part::ALL.map(|part| lost.split(',').any(|name| name == part.name())),
        }
    }
}

impl Version {
    pub fn folder(&self, part: Part) -> Folder {
        match part {
            Part::Original => Folder::Originals,
            Part::Archive => Folder::ArchiveFiles,
            Part::Thumbnail if self.has_own_thumbnail => Folder::Thumbnails,
            Part::Thumbnail => Folder::OldThumbnails,
        }
    }

    /// All versions in the order of their numbers, or only those with a lost
    /// file.
    pub async fn read(settings: &DatabaseSettings, only_lost: bool) -> Result<Vec<Self>, Error> {
        let condition = match only_lost {
            true => format!("WHERE {IS_LOST} {IN_ORDER}"),
            false => "ORDER BY id".into(),
        };
        let sql = format!("SELECT {} FROM {FILES} {condition}", COLUMNS.join(", "));
        let mut snapshot = Snapshot::open(settings).await?;
        let rows = snapshot.rows::<Row>(sql);
        Ok(rows.map_ok(Self::from).try_collect().await?)
    }
}

/// A version with all that tells whether its files are the right ones.
pub struct Stored {
    pub version: Version,
    pub identities: [Option<Identity>; 3],
    pub checksums: [Option<String>; 3],
    /// Where the original and the archive file were before another document got
    /// the place.
    pub old_paths: [Option<String>; 2],
}

#[derive(sqlx::FromRow)]
struct StoredRow {
    #[sqlx(flatten)]
    version: Row,
    checksum: String,
    archive_checksum: Option<String>,
    original: Option<String>,
    archive: Option<String>,
    thumbnail: Option<String>,
    thumbnail_checksum: Option<String>,
    old_original_path: Option<String>,
    old_archive_path: Option<String>,
}

impl Stored {
    pub async fn read(
        connection: &mut Connection,
        ids: &[i64],
    ) -> Result<HashMap<i64, Self>, Error> {
        let of_files = |name| Expr::col((Alias::new(FILES), Alias::new(name)));
        let notes = [
            "original",
            "archive",
            "thumbnail",
            "thumbnail_checksum",
            "old_original_path",
            "old_archive_path",
        ];
        let query = Query::select()
            .exprs(COLUMNS.map(of_files))
            .exprs(["checksum", "archive_checksum"].map(of_files))
            .columns(notes.map(Alias::new))
            .from(Alias::new(FILES))
            .left_join(
                Alias::new(IDENTITIES),
                Expr::col(Alias::new("file_id")).eq(of_files("id")),
            )
            .and_where(of_files("id").is_in(ids.iter().copied()))
            .take();
        let rows: Vec<StoredRow> = connection.fetch_all(&query).await?;
        let stored = rows.into_iter().map(|row| {
            let identities = [row.original, row.archive, row.thumbnail];
            let stored = Self {
                version: row.version.into(),
                identities: identities.map(|text| Some(Identity::from_text(&text?))),
                checksums: [
                    Some(row.checksum),
                    row.archive_checksum,
                    row.thumbnail_checksum,
                ],
                old_paths: [row.old_original_path, row.old_archive_path],
            };
            (stored.version.id, stored)
        });
        Ok(stored.collect())
    }
}
