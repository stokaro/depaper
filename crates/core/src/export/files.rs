//! Copies the files of the documents.
//!
//! The work on the archive goes on meanwhile. A file can get another name, or its document can
//! go. The checksum in the database says which file is the right one, whatever its name is.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use depaper_database::sea_query::{Alias, ExprTrait, Query};
use depaper_database::{FromRow, PathColumn};
use depaper_storage::{
    Error as StorageError, ExportFile, ExportFolder, Folder, MediaStore, is_same_time,
};
use serde::{Deserialize, Serialize};
use tokio::time::sleep;

use super::written::Written;
use super::{Choices, FileToCopy, Last, Reader, at_target};
use crate::access::column;
use crate::document::parts::FILES;
use crate::import::blocking;
use crate::{Archive, Error, escaped, moves, reasons, trash};

/// How often somebody looks for a file that is on its way to another name.
const ROUNDS: u32 = 5;
const PAUSE: Duration = Duration::from_millis(20);

/// A file of the export with another content than the one that the database knows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Damaged {
    /// The number of the document or of the version.
    pub document: i64,
    /// `original` or `archive`.
    pub file: String,
    pub name: String,
    /// The checksum of the file in the export.
    pub sha256: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Done {
    pub copied: u64,
    pub unchanged: u64,
    /// Originals and archive files that nobody can find.
    pub missing: u64,
    pub problems: u64,
}

pub(super) struct Copier<'a> {
    archive: &'a Archive,
    media: &'a MediaStore,
    folder: Arc<ExportFolder>,
    compares: bool,
    pub last: Last,
    pub done: Done,
    pub damaged: Vec<Damaged>,
    /// See [`super::PreparedExport`].
    pub foreign: Vec<String>,
    pub written: Written,
}

/// What a look at one place has found.
enum Found {
    /// The target has the file already, with this checksum if somebody knows it.
    Unchanged(Option<String>),
    /// The right file, or one that nobody can check.
    Right(ExportFile),
    /// The content is not the one of the database, but has this checksum.
    Other(ExportFile, String),
    /// Nobody can read it, for this reason.
    Nothing(StorageError),
}

/// The names that the database has for the files of a version now.
#[derive(FromRow)]
struct Now {
    document_id: i64,
    original_path: Option<String>,
    archive_path: Option<String>,
    note: Option<String>,
    old_names: Option<String>,
}

/// The word for a kind of file in the messages and in the metadata.
fn part(folder: Folder) -> &'static str {
    match folder {
        Folder::Originals => "original",
        Folder::ArchiveFiles => "archive",
        Folder::Thumbnails | Folder::OldThumbnails => "thumbnail",
        Folder::ShareLinkBundles => "bundle",
        Folder::ScanSources => "original scan",
        Folder::Logo => "logo",
    }
}

impl FileToCopy {
    /// Without it, the backup is not complete. Everything else can be made again.
    fn is_needed(&self) -> bool {
        matches!(
            self.folder,
            Folder::Originals | Folder::ArchiveFiles | Folder::ScanSources
        )
    }

    fn shown(&self, media: &MediaStore) -> String {
        let folder = media.folder(self.folder);
        let path = self.path.as_ref().map(|path| folder.join(path));
        escaped(path.unwrap_or(folder).display())
    }

    fn title(&self) -> String {
        match (self.document, self.folder) {
            (Some(id), _) => format!("the {} file of the document {id}", part(self.folder)),
            (_, Folder::ShareLinkBundles) => {
                format!("the file of the share link bundle {}", self.owner)
            }
            _ => format!("the {}", part(self.folder)),
        }
    }
}

/// Looks at one place, and copies the file from there if the target does not have it.
///
/// If the size and the time of the file there cannot be `believed`, its content decides.
/// `needs_sum` says that nobody else knows the checksum of a file that stays.
///
/// An error is one of the target. Nobody can go on with the export then.
fn fetch(
    media: &MediaStore,
    target: &ExportFolder,
    file: &FileToCopy,
    path: &str,
    believed: bool,
    needs_sum: bool,
) -> Result<Found, StorageError> {
    let source = media.open_file(file.folder, path);
    let source = source.and_then(|source| {
        let metadata = source.metadata().map_err(|source| StorageError::Io {
            path: media.folder(file.folder).join(path),
            source,
        })?;
        Ok((source, metadata))
    });
    let (mut source, metadata) = match source {
        Ok(source) => source,
        Err(error) => return Ok(Found::Nothing(error)),
    };
    let modified = metadata.modified().ok();
    if let Some(there) = target.look(&file.name)? {
        let mut sum = file.checksum.clone();
        let is_same = there.size == metadata.len()
            && match &file.checksum {
                _ if believed => modified.is_some_and(|time| is_same_time(time, there.modified)),
                Some(checksum) => target.read(&file.name)?.sha256 == *checksum,
                // A different spelling can still lead to the same thumbnail. Without
                // a stored checksum or a known owner, compare both files.
                None => match media.checksum(file.folder, path) {
                    Ok(actual) => {
                        let is_same = target.read(&file.name)? == actual;
                        sum = Some(actual.sha256);
                        is_same
                    }
                    Err(error) => return Ok(Found::Nothing(error)),
                },
            };
        if is_same {
            if sum.is_none() && needs_sum {
                sum = Some(target.read(&file.name)?.sha256);
            }
            return Ok(Found::Unchanged(sum));
        }
    }
    let (new, stored) = match target.copy(&mut source, modified) {
        Err(error @ StorageError::ReadSource(_)) => return Ok(Found::Nothing(error)),
        new => new?,
    };
    let checksum = file.checksum.as_ref();
    let is_right = checksum.is_none_or(|checksum| *checksum == stored.sha256);
    Ok(match is_right {
        true => Found::Right(new),
        false => Found::Other(new, stored.sha256),
    })
}

impl<'a> Copier<'a> {
    pub fn new(
        archive: &'a Archive,
        media: &'a MediaStore,
        folder: Arc<ExportFolder>,
        choices: &Choices,
        last: Last,
        written: Written,
    ) -> Self {
        Self {
            archive,
            media,
            folder,
            compares: choices.compare_checksums,
            last,
            done: Done::default(),
            damaged: Vec::new(),
            foreign: Vec::new(),
            written,
        }
    }

    /// The export has this file now.
    fn has(&mut self, file: &FileToCopy, sha256: Option<&str>) -> Result<(), Error> {
        let added = self.written.add(&file.name, sha256);
        added.map_err(|error| at_target(&self.folder, error))
    }

    pub(super) async fn copy(
        &mut self,
        list: Reader,
        show: &dyn Fn(u64, u64),
        remember: &mut dyn FnMut(&str) -> std::io::Result<()>,
    ) -> Result<(), Error> {
        let count = list.count;
        for (number, file) in (1..).zip(list) {
            let file = file.map_err(|error| at_target(&self.folder, error))?;
            self.copy_one(file, remember).await?;
            show(number, count);
        }
        Ok(())
    }

    async fn copy_one(
        &mut self,
        file: FileToCopy,
        remember: &mut dyn FnMut(&str) -> std::io::Result<()>,
    ) -> Result<(), Error> {
        let file = Arc::new(file);
        // The size and the time say nothing about a file that was damaged before.
        let was_damaged = file
            .document
            .is_some_and(|id| self.last.damaged.contains(&(id, part(file.folder).into())));
        let compares = file.checksum.is_some() && (self.compares || was_damaged);
        // A new ZIP keeps the name and ID of its predecessor. Even its size
        // and time may be the same, so compare the actual content.
        let believed = !matches!(file.folder, Folder::ShareLinkBundles | Folder::ScanSources)
            && !compares
            && self.last.known.has(&file.name, &file.owner);
        let (mut other, mut reason) = (None, None);
        let mut paths: Vec<String> = file.path.iter().cloned().collect();
        let mut tried = HashSet::new();
        for round in 1..=ROUNDS {
            for path in paths {
                let found = {
                    let (media, folder) = (self.media.clone(), Arc::clone(&self.folder));
                    let (file, path) = (Arc::clone(&file), path.clone());
                    let needs_sum = !self.last.files.list.is_there();
                    blocking(move || fetch(&media, &folder, &file, &path, believed, needs_sum))
                        .await?
                };
                match found {
                    Found::Unchanged(sum) => {
                        self.has(&file, sum.as_deref())?;
                        remember(&file.name).map_err(|error| at_target(&self.folder, error))?;
                        self.done.unchanged += 1;
                        return Ok(());
                    }
                    Found::Right(new) => {
                        let sum = new.sha256();
                        self.place(new, &file, false).await?;
                        self.has(&file, sum.as_deref())?;
                        remember(&file.name).map_err(|error| at_target(&self.folder, error))?;
                        self.done.copied += 1;
                        return Ok(());
                    }
                    Found::Other(new, sha256) => {
                        other.get_or_insert((new, sha256));
                    }
                    Found::Nothing(error) => {
                        reason.get_or_insert(error);
                    }
                }
                tried.insert(path);
            }
            let Some(version) = file.document.filter(|_| file.path.is_some()) else {
                break;
            };
            if round > 1 {
                sleep(PAUSE).await;
            }
            let (names, is_moving) = self.names_now(version, file.folder).await?;
            paths = names;
            // Without a move, nothing new can be at a place where somebody has looked.
            if !is_moving {
                paths.retain(|path| !tried.contains(path));
                if paths.is_empty() {
                    break;
                }
            }
        }
        self.tell(file, other, reason).await
    }

    async fn place(&self, new: ExportFile, file: &FileToCopy, waits: bool) -> Result<(), Error> {
        let (folder, name) = (Arc::clone(&self.folder), file.name.clone());
        Ok(blocking(move || folder.place(new, &name, waits)).await?)
    }

    /// Nobody has found the right file.
    async fn tell(
        &mut self,
        file: Arc<FileToCopy>,
        other: Option<(ExportFile, String)>,
        reason: Option<StorageError>,
    ) -> Result<(), Error> {
        let (title, shown) = (file.title(), file.shown(self.media));
        let reason = match &reason {
            None if other.is_some() => "the checksum does not match".into(),
            // Whoever knows the name of a bundle can open its link.
            Some(_) if file.folder == Folder::ShareLinkBundles => "nobody can read it".into(),
            Some(error) => reasons(error),
            None => "Depaper has lost it before".into(),
        };
        if !file.is_needed() {
            tracing::warn!("{title} is not in the export: {reason}");
            let keeps = if file.folder == Folder::ShareLinkBundles {
                self.good_copy(&file).await?.is_some()
            } else {
                self.last.known.has(&file.name, &file.owner)
            };
            match keeps {
                true => {
                    let mut sum = file.checksum.clone();
                    if sum.is_none() && !self.last.files.list.is_there() {
                        let (folder, name) = (Arc::clone(&self.folder), file.name.clone());
                        let read = blocking(move || folder.read(&name)).await;
                        sum = read.ok().map(|content| content.sha256);
                    }
                    self.has(&file, sum.as_deref())?;
                }
                false => self.foreign.push(file.name.clone()),
            }
            return Ok(());
        }
        self.done.problems += 1;
        if let Some(copy) = self.good_copy(&file).await? {
            self.done.unchanged += 1;
            self.has(&file, file.checksum.as_deref())?;
            let what = match other {
                Some(_) => "is damaged",
                None => "is missing",
            };
            tracing::error!(
                "{title} {what} in the media folder; the export keeps the good copy {copy} of an \
                 earlier run, so copy it back to {shown}"
            );
            return Ok(());
        }
        if file.folder == Folder::ScanSources && other.is_some() {
            self.done.missing += 1;
            tracing::error!(
                "the original scan has the wrong checksum, so the export is incomplete"
            );
            return Ok(());
        }
        let Some((new, sha256)) = other else {
            self.done.missing += 1;
            tracing::error!("{title} is missing: {reason}");
            // Perhaps the disk is away, and then all the others are missing too.
            if self.done.missing.is_power_of_two() {
                self.archive.check_media(self.media).await?;
            }
            return Ok(());
        };
        tracing::error!(
            "{title} is damaged: {shown} does not have the content that the database knows; the \
             export has it as it is, with a note; if an older backup has a good copy, bring it back"
        );
        self.has(&file, Some(&sha256))?;
        self.damaged.push(Damaged {
            document: file.document.unwrap_or_default(),
            file: part(file.folder).into(),
            name: file.name.clone(),
            sha256,
        });
        self.done.copied += 1;
        // If this export does not get complete, the next one must see the damage again.
        self.place(new, &file, true).await
    }

    /// The path of the file from an earlier export, if it has the right content.
    async fn good_copy(&self, file: &Arc<FileToCopy>) -> Result<Option<String>, Error> {
        let (folder, file) = (Arc::clone(&self.folder), Arc::clone(file));
        let copy = blocking(move || {
            if folder.look(&file.name)?.is_none() {
                return Ok(None);
            }
            let is_good = file.checksum.as_ref() == Some(&folder.read(&file.name)?.sha256);
            let path = folder.path().join(&file.name);
            Ok::<_, StorageError>(is_good.then(|| escaped(path.display())))
        });
        Ok(copy.await?)
    }

    /// All names that this file can have now: the one of the database, those of a move, and
    /// those in the note about its removal. The second value says whether a move goes on.
    async fn names_now(&self, version: i64, folder: Folder) -> Result<(Vec<String>, bool), Error> {
        let mut connection = self.archive.database().connection().await?;
        let notes = moves::NOTES;
        let [original, archive] = PathColumn::ALL.map(PathColumn::name);
        let now = Query::select()
            .expr(column(FILES, "document_id"))
            .exprs([original, archive].map(|name| column(FILES, name)))
            .exprs(["note", "old_names"].map(|name| column(notes, name)))
            .from(Alias::new(FILES))
            .left_join(
                Alias::new(notes),
                column(notes, "document_id").equals((Alias::new(FILES), Alias::new("document_id"))),
            )
            .and_where(column(FILES, "id").eq(version))
            .take();
        let now: Option<Now> = connection.fetch_optional(&now).await?;
        let (mut names, mut is_moving) = (Vec::new(), false);
        if let Some(now) = now {
            is_moving = now.note.is_some();
            names.extend(match folder {
                Folder::ArchiveFiles => now.archive_path,
                _ => now.original_path,
            });
            let notes = [now.note.as_deref(), now.old_names.as_deref()];
            names.extend(moves::all_names(now.document_id, version, folder, notes));
        }
        let noted = trash::places_of(&mut connection, version).await?;
        let noted = noted.into_iter().filter(|(of, _)| *of == folder);
        names.extend(noted.map(|(_, path)| path));
        let mut known = HashSet::new();
        names.retain(|name| known.insert(name.clone()));
        Ok((names, is_moving))
    }
}
