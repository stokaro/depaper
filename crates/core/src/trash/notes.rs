//! Notes in the database about files that have to go.
//!
//! The database and the media folder are two systems, and the server can stop
//! between them. So the transaction that removes a version writes down which
//! files belong to it. Only then they go. Whoever finds a note does what it
//! says. The paths can contain a title, so a note goes with the last file.
//!
//! A version that is read again gets new files, and the old ones go in the same
//! way. Before the transaction that gives them to the version, the note has the
//! new files, because nobody needs them without it. The same transaction puts the
//! old ones in their place. So whenever the server stops, the note has the files
//! that the version does not have.

use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, OnConflict, Order, Query};
use depaper_database::{Connection, Error, FromRow, escaped};
use depaper_storage::{
    Folder, Identity, default_name, extension, new_thumbnail_name, thumbnail_name,
};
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

/// A new thumbnail that has to take the place of the old one. The database has it
/// only after that. A reader who finds it earlier looks here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NewThumbnail {
    pub identity: String,
    pub checksum: String,
}

/// The version is still there. It was read again, and the files of the note are
/// not the ones that it has.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Renewal {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<NewThumbnail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive: Option<ReturnedName>,
}

/// The new archive file has another name for a moment, and gets this one when the old
/// file is gone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReturnedName {
    pub name: String,
    /// The name that the file has until then. With another one, somebody has looked at the
    /// names since, for example after a new title.
    pub from: String,
    /// The mark that the reading has made because of the name, see [`moves`]. If it was
    /// there before, there is none here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<i64>,
}

/// What is left to do for one removed version, or for one that was read again.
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub renewal: Option<Renewal>,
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
            let mut file = match name.folder {
                Folder::ArchiveFiles => {
                    let checksum = row.archive_checksum.clone();
                    file(Part::Archive, path, row.archive.clone(), checksum)
                }
                _ => {
                    let checksum = Some(row.checksum.clone());
                    file(Part::Originals, path, original.clone(), checksum)
                }
            };
            if let Some(link) = &name.link {
                // A competing move left a hard link. A checksum would also
                // accept an independent replacement of it.
                file.identity = Some(link.clone());
                file.checksum = None;
            }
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
            renewal: None,
            lost,
        }
    }

    /// Adds what is left of an earlier renewal of this version, which is gone now.
    fn take_over(&mut self, earlier: Self) {
        if let Some(NewThumbnail { identity, checksum }) = earlier.new_thumbnail() {
            let new = |path| NotedFile {
                folder: Part::Thumbnails,
                path,
                identity: Some(identity.clone()),
                checksum: Some(checksum.clone()),
                begun: None,
                new_name: None,
                is_extra: true,
            };
            // It has its place, or the name beside it.
            let mut files = self.files.iter_mut();
            match files.find(|file| file.folder == Part::Thumbnails) {
                Some(file) => file.begun = Some(identity.clone()),
                // The old one was lost, or paperless-ngx has made it.
                None => self.files.push(new(thumbnail_name(self.version))),
            }
            self.files.push(new(new_thumbnail_name(self.version)));
        }
        let known: Vec<_> = self.files.iter().map(NotedFile::place).collect();
        let mut files = earlier.files;
        files.retain(|file| !known.contains(&file.place()));
        self.files.extend(files);
    }

    /// Whose files these are, for the log.
    pub fn owner(&self) -> &'static str {
        match &self.renewal {
            Some(_) => "document that was read again",
            None => "removed document",
        }
    }

    pub fn new_thumbnail(&self) -> Option<NewThumbnail> {
        self.renewal.as_ref()?.thumbnail.clone()
    }

    /// The version stays, and its archive file waits for no certain name.
    pub fn is_about_other_files(&self) -> bool {
        let renewal = self.renewal.as_ref();
        renewal.is_some_and(|renewal| renewal.archive.is_none())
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
    let rows = rows(connection, versions).await?;
    let earlier = read(connection, Some(versions)).await?;
    let mut earlier: BTreeMap<_, _> = earlier.into_iter().map(|n| (n.version, n)).collect();
    let notes = rows.into_iter().map(|row| {
        let mut note = Note::new(row, more_names);
        if let Some(earlier) = earlier.remove(&note.version) {
            note.take_over(earlier);
        }
        note
    });
    let notes: Vec<_> = notes.collect();
    for note in notes.iter().filter(|note| !note.files.is_empty()) {
        note.save(connection).await?;
    }
    Ok(notes.into_iter().flat_map(|note| note.lost).collect())
}

async fn rows(connection: &mut Connection, versions: &[i64]) -> Result<Vec<VersionRow>, Error> {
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
    connection.fetch_all(&rows).await
}

impl Note {
    fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a note is JSON")
    }

    /// Writes the note in place of the one that is there. Without files, nothing is
    /// left to do.
    pub async fn save(&self, connection: &mut Connection) -> Result<(), Error> {
        let is_named = self
            .renewal
            .as_ref()
            .is_none_or(|renewal| renewal.archive.is_none());
        if self.files.is_empty() && self.new_thumbnail().is_none() && is_named {
            let delete = Query::delete()
                .from_table(Alias::new(TABLE))
                .and_where(Expr::col(Alias::new("file_id")).eq(self.version))
                .take();
            connection.execute(&delete).await?;
            return Ok(());
        }
        let again = OnConflict::column(Alias::new("file_id"))
            .update_column(Alias::new("note"))
            .to_owned();
        let write = Query::insert()
            .into_table(Alias::new(TABLE))
            .columns(["file_id", "note"].map(Alias::new))
            .values_panic([self.version.into(), self.to_json().into()])
            .on_conflict(again)
            .take();
        connection.execute(&write).await?;
        Ok(())
    }
}

/// A file that a renewal is going to give a version, or its last name for it.
#[derive(Clone, Debug)]
pub(crate) struct NewFile {
    pub folder: Folder,
    /// Below the folder.
    pub path: String,
    pub identity: Identity,
    pub checksum: String,
}

impl NewFile {
    fn is_at(&self, noted: &NotedFile) -> bool {
        self.folder == noted.folder.folder() && self.path == noted.path
    }
}

/// Says that these files belong to nobody until [`give_new_files`]. The caller has
/// locked the document, and holds the lock of the media folder.
pub(crate) async fn begin_renewal(
    connection: &mut Connection,
    version: i64,
    files: &[NewFile],
) -> Result<(), Error> {
    let mut note = renewal_of(connection, version).await?;
    // Whoever has the lock now has ended the work of everybody before.
    note.renewal = Some(Renewal::default());
    // An older file can still wait, but now there is more to do.
    note.waits = false;
    note.files
        .retain(|noted| !files.iter().any(|file| file.is_at(noted)));
    note.files.extend(files.iter().map(|file| NotedFile {
        folder: match file.folder {
            Folder::ArchiveFiles => Part::Archive,
            _ => Part::Thumbnails,
        },
        path: file.path.clone(),
        identity: Some(file.identity.as_str().into()),
        checksum: Some(file.checksum.clone()),
        // The server can stop before the file has this name. Then nothing is
        // missing.
        begun: Some(file.identity.as_str().into()),
        new_name: None,
        is_extra: false,
    }));
    note.save(connection).await
}

/// The transaction of the caller gives a version these files, so the old ones
/// have to go in their place. Call it before the change of the version. A new
/// thumbnail comes to its place after the transaction, see [`Renewal`].
///
/// `more_names` are those of the old archive file, if there is a new one, and
/// `returned` is the one that the new file gets back.
pub(crate) async fn give_new_files(
    connection: &mut Connection,
    version: i64,
    new: &[NewFile],
    more_names: &[MoreName],
    returned: Option<ReturnedName>,
) -> Result<(), Error> {
    let mut note = renewal_of(connection, version).await?;
    note.waits = false;
    note.files
        .retain(|noted| !new.iter().any(|file| file.is_at(noted)));
    let has_new = |folder| new.iter().any(|file| file.folder == folder);
    for row in rows(connection, &[version]).await? {
        let old = Note::new(row, more_names).files.into_iter();
        // The place of an own thumbnail stays the same.
        note.files.extend(old.filter(|file| match file.folder {
            Part::Archive => has_new(Folder::ArchiveFiles),
            Part::OldThumbnails => has_new(Folder::Thumbnails),
            Part::Originals | Part::Thumbnails => false,
        }));
    }
    let thumbnail = new.iter().find(|file| file.folder == Folder::Thumbnails);
    note.renewal = Some(Renewal {
        thumbnail: thumbnail.map(|file| NewThumbnail {
            identity: file.identity.as_str().into(),
            checksum: file.checksum.clone(),
        }),
        archive: returned,
    });
    note.save(connection).await
}

/// The note about a version that is there. It can have files that wait for the end
/// of the old data.
async fn renewal_of(connection: &mut Connection, version: i64) -> Result<Note, Error> {
    let found = read(connection, Some(&[version])).await?.pop();
    let found = found.filter(|note| {
        // Somebody has put an older database back. The files of a removal stay then, as
        // they do when a server finds the note.
        if note.renewal.is_none() {
            tracing::warn!(
                "the version {version} was removed and is there again, so its files stay"
            );
        }
        note.renewal.is_some()
    });
    let mut note = found.unwrap_or(Note {
        version,
        files: Vec::new(),
        waits: false,
        renewal: None,
        lost: Vec::new(),
    });
    note.renewal.get_or_insert_default();
    Ok(note)
}

/// The thumbnail that this version gets, until the database has it.
pub(crate) async fn coming_thumbnail(
    connection: &mut Connection,
    version: i64,
) -> Result<Option<NewThumbnail>, Error> {
    let note = read(connection, Some(&[version])).await?.pop();
    Ok(note.and_then(|note| note.new_thumbnail()))
}

/// The versions that were read again and have something left to do now, with their notes.
pub(super) async fn open_renewals(
    connection: &mut Connection,
) -> Result<Vec<(i64, String)>, Error> {
    // There can be thousands of notes that wait, and this happens every half minute.
    let note = || Expr::col(Alias::new("note"));
    let notes = Query::select()
        .columns(["file_id", "note"].map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(note().like(r#"%"renewal":{%"#))
        .and_where(note().not_like(r#"%"waits":true%"#))
        .order_by(Alias::new("file_id"), Order::Asc)
        .take();
    connection.fetch_all(&notes).await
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

/// The files in the note about one version, wherever they are at this moment.
pub(crate) async fn places_of(
    connection: &mut Connection,
    version: i64,
) -> Result<Vec<FilePlace>, Error> {
    let note = read(connection, Some(&[version])).await?.pop();
    let files = note.into_iter().flat_map(|note| note.files);
    Ok(files.map(|file| file.place()).collect())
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
            link: None,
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
