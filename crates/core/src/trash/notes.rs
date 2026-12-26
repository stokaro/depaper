//! Notes in the database about the files of removed versions.
//!
//! The database and the media folder are two systems, and the server can stop
//! between them. So the transaction that removes a version writes down which
//! files belong to it. Only then they go. Whoever finds a note does what it
//! says. The paths can contain a title, so a note goes with the last file.

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_database::{Connection, Error, FromRow, escaped};
use depaper_storage::{Folder, Identity, default_name, extension, thumbnail_name};
use serde::{Deserialize, Serialize};

use super::FilePlace;
use crate::access::column;
use crate::document::parts::FILES;
use crate::document::stored::{IDENTITIES, is_lost};
use crate::moves::MoreName;

const TABLE: &str = "depaper_unfinished_removals";

/// A folder in the words of a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Part {
    Originals,
    Archive,
    Thumbnails,
    /// Those of paperless-ngx, for documents from a takeover.
    OldThumbnails,
}

impl Part {
    pub fn folder(self) -> Folder {
        match self {
            Self::Originals => Folder::Originals,
            Self::Archive => Folder::ArchiveFiles,
            Self::Thumbnails => Folder::Thumbnails,
            Self::OldThumbnails => Folder::OldThumbnails,
        }
    }
}

/// One file of a removed version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct NotedFile {
    pub folder: Part,
    /// Below the folder.
    pub path: String,
    /// The file that Depaper has seen there: its number, its size and its time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
    /// SHA-256 of its content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checksum: Option<String>,
    /// The file that was there when its removal began. If nothing is there
    /// later, then Depaper has removed it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub begun: Option<String>,
    /// The name that it gets in the folder for removed originals.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_name: Option<String>,
    /// Whether this is only one more name, from a move of the files. The file
    /// itself has another place in the note.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_extra: bool,
}

impl NotedFile {
    pub fn place(&self) -> FilePlace {
        (self.folder.folder(), self.path.clone())
    }

    /// Whether Depaper has seen this file before, at its import or when its
    /// removal began.
    pub fn is(&self, found: &Identity) -> bool {
        let known = [self.identity.as_deref(), self.begun.as_deref()];
        known.contains(&Some(found.as_str()))
    }
}

/// What is left to do for one removed version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Note {
    /// The number of the version.
    #[serde(skip)]
    pub version: i64,
    /// The original is the first one, if it is there.
    pub files: Vec<NotedFile>,
    /// The old database names these files. The log has said so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waits: bool,
    /// The files that were lost before. Nobody touches what is at their places.
    #[serde(skip)]
    pub lost: Vec<NotedFile>,
}

#[derive(FromRow)]
struct VersionRow {
    id: i64,
    mime_type: String,
    checksum: String,
    original_path: Option<String>,
    archive_path: Option<String>,
    archive_checksum: Option<String>,
    has_own_thumbnail: bool,
    lost_files: Option<String>,
    original: Option<String>,
    archive: Option<String>,
    thumbnail: Option<String>,
    thumbnail_checksum: Option<String>,
}

impl Note {
    /// A lost file is not in the note, because something else can be at its
    /// place. An old thumbnail that Depaper does not know is not in it either.
    fn new(row: VersionRow, more_names: &[MoreName]) -> Self {
        let default = || default_name(row.id, &extension(&row.mime_type, false));
        let file = |folder, path, identity, checksum| NotedFile {
            folder,
            path,
            identity,
            checksum,
            begun: None,
            new_name: None,
            is_extra: false,
        };
        let more = more_names.iter().filter(|name| name.version == row.id);
        let more = more.map(|name| {
            let (path, original) = (name.path.clone(), &row.original);
            let file = match name.folder {
                Folder::ArchiveFiles => {
                    let checksum = row.archive_checksum.clone();
                    file(Part::Archive, path, row.archive.clone(), checksum)
                }
                _ => {
                    let checksum = Some(row.checksum.clone());
                    file(Part::Originals, path, original.clone(), checksum)
                }
            };
            NotedFile {
                is_extra: true,
                ..file
            }
        });
        let more: Vec<_> = more.collect();
        let original = file(
            Part::Originals,
            row.original_path.unwrap_or_else(default),
            row.original,
            Some(row.checksum),
        );
        let archive = row
            .archive_path
            .map(|path| file(Part::Archive, path, row.archive, row.archive_checksum));
        let folder = match row.has_own_thumbnail {
            true => Some(Part::Thumbnails),
            false if row.thumbnail_checksum.is_some() => Some(Part::OldThumbnails),
            false => None,
        };
        let thumbnail = folder.map(|folder| {
            let name = thumbnail_name(row.id);
            file(folder, name, row.thumbnail, row.thumbnail_checksum)
        });
        let files = [Some(original), archive, thumbnail].into_iter().flatten();
        let lost = row.lost_files.unwrap_or_default();
        let (lost, mut files): (Vec<_>, Vec<_>) =
            files.partition(|file| is_lost(&lost, file.folder.folder()));
        let is_known = |more: &NotedFile| files.iter().any(|file| file.place() == more.place());
        let mut more: Vec<_> = more.into_iter().filter(|more| !is_known(more)).collect();
        // In place of a lost file, its other name counts.
        for lost in &lost {
            if let Some(more) = more.iter_mut().find(|more| more.folder == lost.folder) {
                more.is_extra = false;
            }
        }
        files.extend(more);
        Self {
            version: row.id,
            files,
            waits: false,
            lost,
        }
    }
}

/// Writes a note for each of these versions, in the transaction that removes
/// them. `more_names` are those of files that are on their way to another name.
/// Returns the files that were lost before.
pub(super) async fn write(
    connection: &mut Connection,
    versions: &[i64],
    more_names: &[MoreName],
) -> Result<Vec<NotedFile>, Error> {
    let these = connection.system().id_in_set(column(FILES, "id"), versions);
    let rows = Query::select()
        .exprs(
            [
                "id",
                "mime_type",
                "checksum",
                "original_path",
                "archive_path",
                "archive_checksum",
                "has_own_thumbnail",
                "lost_files",
            ]
            .map(|name| column(FILES, name)),
        )
        .exprs(
            ["original", "archive", "thumbnail", "thumbnail_checksum"]
                .map(|name| column(IDENTITIES, name)),
        )
        .from(Alias::new(FILES))
        .left_join(
            Alias::new(IDENTITIES),
            column(IDENTITIES, "file_id").equals((Alias::new(FILES), Alias::new("id"))),
        )
        .and_where(these)
        .take();
    let rows: Vec<VersionRow> = connection.fetch_all(&rows).await?;
    let notes = rows.into_iter().map(|row| Note::new(row, more_names));
    let notes: Vec<_> = notes.collect();
    for note in notes.iter().filter(|note| !note.files.is_empty()) {
        note.insert(connection).await?;
    }
    Ok(notes.into_iter().flat_map(|note| note.lost).collect())
}

impl Note {
    async fn insert(&self, connection: &mut Connection) -> Result<(), Error> {
        let insert = Query::insert()
            .into_table(Alias::new(TABLE))
            .columns(["file_id", "note"].map(Alias::new))
            .values_panic([self.version.into(), self.to_json().into()])
            .take();
        connection.execute(&insert).await?;
        Ok(())
    }

    fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a note is JSON")
    }

    /// Replaces the note. Without files, nothing is left to do.
    pub async fn save(&self, connection: &mut Connection) -> Result<(), Error> {
        let is_this = || Expr::col(Alias::new("file_id")).eq(self.version);
        if self.files.is_empty() {
            let delete = Query::delete()
                .from_table(Alias::new(TABLE))
                .and_where(is_this())
                .take();
            connection.execute(&delete).await?;
            return Ok(());
        }
        let update = Query::update()
            .table(Alias::new(TABLE))
            .value(Alias::new("note"), self.to_json())
            .and_where(is_this())
            .take();
        connection.execute(&update).await?;
        Ok(())
    }
}

/// The notes of these versions, or all of them.
pub(super) async fn read(
    connection: &mut Connection,
    versions: Option<&[i64]>,
) -> Result<Vec<Note>, Error> {
    let id = || Expr::col(Alias::new("file_id"));
    let mut notes = Query::select()
        .columns(["file_id", "note"].map(Alias::new))
        .from(Alias::new(TABLE))
        .order_by_expr(id(), Order::Asc)
        .take();
    if let Some(versions) = versions {
        notes.and_where(connection.system().id_in_set(id(), versions));
    }
    let notes: Vec<(i64, String)> = connection.fetch_all(&notes).await?;
    let notes =
        notes.into_iter().filter_map(
            |(version, text)| match serde_json::from_str::<Note>(&text) {
                Ok(note) => Some(Note { version, ..note }),
                Err(_) => {
                    tracing::warn!(
                        "cannot read the note about the files of the removed version {version}, so \
                     they stay: {}",
                        escaped(&text)
                    );
                    None
                }
            },
        );
    Ok(notes.collect())
}

/// The files in all notes, with the number of their version. Nobody follows a
/// note that nobody can read, so it holds no name.
pub(crate) async fn noted_places(
    connection: &mut Connection,
) -> Result<Vec<(i64, FilePlace)>, Error> {
    let notes = Query::select()
        .columns(["file_id", "note"].map(Alias::new))
        .from(Alias::new(TABLE))
        .take();
    let notes: Vec<(i64, String)> = connection.fetch_all(&notes).await?;
    let places = notes.into_iter().flat_map(|(version, text)| {
        let files =
            serde_json::from_str(&text).map_or_else(|_| Vec::new(), |note: Note| note.files);
        files.into_iter().map(move |file| (version, file.place()))
    });
    Ok(places.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> VersionRow {
        VersionRow {
            id: 12,
            mime_type: "application/pdf".into(),
            checksum: "0a".into(),
            original_path: Some("2024/Rent.pdf".into()),
            archive_path: Some("0000012.pdf".into()),
            archive_checksum: Some("0b".into()),
            has_own_thumbnail: true,
            lost_files: None,
            original: Some("1-2-3.4".into()),
            archive: None,
            thumbnail: Some("5-6-7.8".into()),
            thumbnail_checksum: Some("0c".into()),
        }
    }

    fn paths(row: VersionRow) -> Vec<(Part, String)> {
        let note = Note::new(row, &[]);
        let files = note.files.into_iter();
        files.map(|file| (file.folder, file.path)).collect()
    }

    #[test]
    fn a_note_survives_the_database() {
        let mut note = Note::new(row(), &[]);
        note.files[0].begun = Some("1-2-3.4".into());
        note.files[0].new_name = Some("Rent_01.pdf".into());
        note.waits = true;
        let read: Note = serde_json::from_str(&note.to_json()).unwrap();
        assert_eq!(
            Note {
                version: 12,
                ..read
            },
            note
        );
    }

    #[test]
    fn a_note_has_the_other_names_of_a_moved_file_too() {
        let name = |version, folder, path: &str| MoreName {
            version,
            folder,
            path: path.into(),
        };
        let names = [
            name(12, Folder::Originals, "2024/New.pdf"),
            name(12, Folder::Originals, "2024/Rent.pdf"),
            name(12, Folder::ArchiveFiles, "2024/New.pdf"),
            name(13, Folder::Originals, "Other.pdf"),
        ];
        let lost = VersionRow {
            lost_files: Some("archive".into()),
            ..row()
        };
        let note = Note::new(lost, &names);
        let more = note.files[2..].iter();
        let more: Vec<_> = more
            .map(|file| (file.place(), file.identity.as_deref(), file.is_extra))
            .collect();
        let path = || "2024/New.pdf".to_owned();
        let original = (Folder::Originals, path());
        // The archive file was lost at its place, and perhaps it is here.
        let archive = (Folder::ArchiveFiles, path());
        let expected = [(original, Some("1-2-3.4"), true), (archive, None, false)];
        assert_eq!(more, expected);
        assert_eq!(note.lost.len(), 1);
    }

    #[test]
    fn a_note_has_only_the_files_that_depaper_may_remove() {
        let original = (Part::Originals, "2024/Rent.pdf".to_owned());
        let archive = (Part::Archive, "0000012.pdf".to_owned());
        let thumbnail = (Part::Thumbnails, "0000012.webp".to_owned());
        assert_eq!(
            paths(row()),
            [original.clone(), archive.clone(), thumbnail.clone()]
        );
        // The thumbnail is the one of paperless-ngx.
        let old = VersionRow {
            has_own_thumbnail: false,
            ..row()
        };
        let old_thumbnail = (Part::OldThumbnails, "0000012.webp".to_owned());
        assert_eq!(
            paths(old),
            [original.clone(), archive.clone(), old_thumbnail]
        );
        let unknown = VersionRow {
            has_own_thumbnail: false,
            thumbnail_checksum: None,
            ..row()
        };
        assert_eq!(paths(unknown), [original, archive]);
        let lost = VersionRow {
            lost_files: Some("original,archive".into()),
            ..row()
        };
        assert_eq!(paths(lost), [thumbnail]);
        let without_paths = VersionRow {
            original_path: None,
            archive_path: None,
            has_own_thumbnail: false,
            thumbnail_checksum: None,
            ..row()
        };
        let default = (Part::Originals, "0000012.pdf".to_owned());
        assert_eq!(paths(without_paths), [default]);
    }
}
