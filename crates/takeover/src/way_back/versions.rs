//! The files that Depaper has in its database, and what tells whether a file is
//! still the right one.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, DatabaseSettings, Snapshot, escaped};
use depaper_storage::{Folder, Identity, default_name, extension, thumbnail_name};
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};

use crate::Error;

pub const FILES: &str = "depaper_document_files";
pub const IDENTITIES: &str = "depaper_file_identities";
pub const MOVES: &str = "depaper_unfinished_moves";
pub const REMOVALS: &str = "depaper_unfinished_removals";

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

    /// Where a file is, for a message.
    pub fn place(&self, part: Part, media_directory: &Path) -> Option<String> {
        let folder = media_directory.join(self.folder(part).path());
        let path = folder.join(self.paths[part as usize].as_ref()?);
        Some(escaped(path.display()).to_string())
    }

    /// The version and one of its files, for a list.
    pub fn named(&self, part: Part) -> String {
        let mut text = format!("document {}", self.document_id);
        if self.id != self.document_id {
            let _ = write!(text, ", version {}", self.id);
        }
        let name = match part {
            Part::Archive => "archive file",
            part => part.name(),
        };
        text + ", " + name
    }

    /// All versions in the order of their numbers, or only those with a lost
    /// file.
    pub async fn read(settings: &DatabaseSettings, only_lost: bool) -> Result<Vec<Self>, Error> {
        let condition = match only_lost {
            true => format!("WHERE {IS_LOST} {IN_ORDER}"),
            false => "ORDER BY id".into(),
        };
        Self::read_these(&mut Snapshot::open(settings).await?, &condition).await
    }

    /// The versions of the documents whose files have another name for
    /// paperless-ngx.
    pub async fn with_old_names(snapshot: &mut Snapshot) -> Result<BTreeMap<i64, Self>, Error> {
        let condition = format!(
            "WHERE document_id IN (SELECT document_id FROM {MOVES} WHERE old_names IS NOT NULL)"
        );
        let versions = Self::read_these(snapshot, &condition).await?.into_iter();
        Ok(versions.map(|version| (version.id, version)).collect())
    }

    async fn read_these(snapshot: &mut Snapshot, condition: &str) -> Result<Vec<Self>, Error> {
        let sql = format!("SELECT {} FROM {FILES} {condition}", COLUMNS.join(", "));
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
    /// The names that Depaper has left to paperless-ngx when it gave the files
    /// other ones.
    pub old_names: Vec<OldName>,
    /// The files that Depaper gave other names when it was stopped.
    pub on_the_way: Vec<OnTheWay>,
    /// The new thumbnail of a version that was read again when Depaper was stopped.
    pub coming_thumbnail: Option<ComingThumbnail>,
}

/// A thumbnail that is perhaps at its place already, in the form of the table
/// [`REMOVALS`]. The server tells the database about it when it has started.
#[derive(Clone, Debug, Deserialize)]
pub struct ComingThumbnail {
    pub identity: String,
    pub checksum: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RemovalNote {
    renewal: Option<Renewal>,
}

#[derive(Deserialize)]
struct Renewal {
    thumbnail: Option<ComingThumbnail>,
}

impl ComingThumbnail {
    async fn read(connection: &mut Connection, ids: &[i64]) -> Result<HashMap<i64, Self>, Error> {
        let notes = Query::select()
            .columns(["file_id", "note"].map(Alias::new))
            .from(Alias::new(REMOVALS))
            .and_where(Expr::col(Alias::new("file_id")).is_in(ids.iter().copied()))
            .take();
        let notes: Vec<(i64, String)> = connection.fetch_all(&notes).await?;
        let notes = notes.into_iter().filter_map(|(id, note)| {
            let note: RemovalNote = serde_json::from_str(&note).ok()?;
            Some((id, note.renewal?.thumbnail?))
        });
        Ok(notes.collect())
    }
}

/// A file that is getting another name, in the form of the table [`MOVES`].
#[derive(Clone, Debug, Deserialize)]
pub struct OnTheWay {
    pub version: i64,
    /// See [`Part::name`].
    pub part: String,
    pub from: String,
    pub to: String,
}

#[derive(Default, Deserialize)]
struct MoveNote {
    files: Vec<OnTheWay>,
}

/// One more name of a file, in the form of the table [`MOVES`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OldName {
    pub version: i64,
    /// See [`Part::name`].
    pub part: String,
    pub path: String,
}

/// What the table says about the names of the files of a document. The part of the
/// server that moves files tells about a text that nobody can read.
#[derive(Default)]
pub struct OtherNames {
    pub old: Vec<OldName>,
    on_the_way: Vec<OnTheWay>,
}

impl OtherNames {
    /// Those of all versions of these documents.
    pub async fn read(
        connection: &mut Connection,
        documents: &[i64],
    ) -> Result<HashMap<i64, Self>, Error> {
        let names = Query::select()
            .columns(["document_id", "old_names", "note"].map(Alias::new))
            .from(Alias::new(MOVES))
            .and_where(Expr::col(Alias::new("document_id")).is_in(documents.iter().copied()))
            .take();
        let names: Vec<(i64, Option<String>, Option<String>)> =
            connection.fetch_all(&names).await?;
        let names = names.into_iter().map(|(id, old, note)| {
            let note = note.and_then(|note| serde_json::from_str::<MoveNote>(&note).ok());
            let old = old.and_then(|old| serde_json::from_str(&old).ok());
            let names = Self {
                old: old.unwrap_or_default(),
                on_the_way: note.unwrap_or_default().files,
            };
            (id, names)
        });
        Ok(names.collect())
    }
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
    /// All names of a file, each of them once.
    pub fn names(&self, part: Part) -> Vec<String> {
        let own = self.version.paths[part as usize].iter();
        let old = self
            .old_names
            .iter()
            .filter(|name| name.part == part.name());
        let on_the_way = self.on_the_way.iter();
        let on_the_way = on_the_way.filter(|file| file.part == part.name());
        let names = own.chain(old.map(|name| &name.path));
        let names = names.chain(on_the_way.flat_map(|file| [&file.from, &file.to]));
        let names: BTreeSet<_> = names.cloned().collect();
        names.into_iter().collect()
    }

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
        let documents: Vec<_> = rows.iter().map(|row| row.version.document_id).collect();
        let others = OtherNames::read(connection, &documents).await?;
        let mut coming = ComingThumbnail::read(connection, ids).await?;
        let stored = rows.into_iter().map(|row| {
            let identities = [row.original, row.archive, row.thumbnail];
            let id = row.version.id;
            let others = others.get(&row.version.document_id);
            let old_names = others.into_iter().flat_map(|others| &others.old);
            let old_names = old_names.filter(|name| name.version == id);
            let on_the_way = others.into_iter().flat_map(|others| &others.on_the_way);
            let on_the_way = on_the_way.filter(|file| file.version == id);
            let stored = Self {
                version: row.version.into(),
                identities: identities.map(|text| Some(Identity::from_text(&text?))),
                checksums: [
                    Some(row.checksum),
                    row.archive_checksum,
                    row.thumbnail_checksum,
                ],
                old_paths: [row.old_original_path, row.old_archive_path],
                old_names: old_names.cloned().collect(),
                on_the_way: on_the_way.cloned().collect(),
                coming_thumbnail: coming.remove(&id),
            };
            (stored.version.id, stored)
        });
        Ok(stored.collect())
    }
}
