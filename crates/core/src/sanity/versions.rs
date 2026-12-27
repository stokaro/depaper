//! The files of the documents and their versions.

use std::time::Duration;

use depaper_database::FromRow;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Func, Order, Query, SelectStatement};
use depaper_storage::{
    Error as StorageError, Folder, MediaStore, default_name, extension, thumbnail_name,
};
use tokio::time::sleep;

use super::{Interest, Problem, Sanity};
use crate::access::column;
use crate::document::parts::FILES;
use crate::document::stored::is_lost;
use crate::import::blocking;
use crate::{Error, FilePlace, Kind, moves};

const TEXTS: &str = "depaper_document_texts";

/// How many versions one question to the database gets. The files of these are read before
/// the next question.
const AT_ONCE: u64 = 50;

/// How often a second look begins again because somebody changes the document meanwhile, and
/// the pause between two of them.
const ROUNDS: u32 = 20;
const PAUSE: Duration = Duration::from_millis(100);

/// SHA-256 of nothing.
const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// One of the files of a version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Original,
    ArchiveFile,
    Thumbnail,
}

impl Part {
    const ALL: [Self; 3] = [Self::Thumbnail, Self::Original, Self::ArchiveFile];

    /// For the start of a sentence.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Original => "the original",
            Self::ArchiveFile => "the archive file",
            Self::Thumbnail => "the thumbnail",
        }
    }
}

/// A version of a document as the database has it, also from the trash.
#[derive(Clone, Debug, FromRow)]
pub(super) struct Row {
    pub id: i64,
    pub document_id: i64,
    pub version_number: i32,
    pub title: String,
    mime_type: String,
    checksum: String,
    original_path: Option<String>,
    archive_path: Option<String>,
    archive_checksum: Option<String>,
    has_own_thumbnail: bool,
    lost_files: Option<String>,
    moved_at: Option<i64>,
    has_text: bool,
}

impl Row {
    fn place(&self, part: Part) -> Option<FilePlace> {
        let default = || default_name(self.id, &extension(&self.mime_type, false));
        Some(match part {
            Part::Original => {
                let path = self.original_path.clone();
                (Folder::Originals, path.unwrap_or_else(default))
            }
            Part::ArchiveFile => (Folder::ArchiveFiles, self.archive_path.clone()?),
            Part::Thumbnail if self.has_own_thumbnail => {
                (Folder::Thumbnails, thumbnail_name(self.id))
            }
            Part::Thumbnail => (Folder::OldThumbnails, thumbnail_name(self.id)),
        })
    }

    pub fn places(&self) -> impl Iterator<Item = FilePlace> {
        Part::ALL.into_iter().filter_map(|part| self.place(part))
    }

    /// Whether both say the same about the files.
    fn has_same_files(&self, other: &Self) -> bool {
        let files = |row: &Self| {
            let row = row.clone();
            (
                row.checksum,
                row.original_path,
                row.archive_path,
                row.archive_checksum,
                row.has_own_thumbnail,
                row.lost_files,
                row.moved_at,
            )
        };
        files(self) == files(other)
    }

    /// Looks at one file. `others` has more names that it can have at this moment. Nothing if
    /// all is well, or if `goes_on` says no.
    fn look_at(
        &self,
        part: Part,
        media: &MediaStore,
        others: &[FilePlace],
        goes_on: &impl Fn() -> bool,
    ) -> Option<Problem> {
        let (folder, name) = self.place(part)?;
        let path = media.folder(folder).join(&name);
        // Something else can be at its place.
        if is_lost(self.lost_files.as_deref().unwrap_or_default(), folder) {
            return Some(Problem::Lost { part, path });
        }
        let names = others.iter().filter(|(other, _)| *other == folder);
        let names = std::iter::once(&name).chain(names.map(|(_, name)| name));
        let mut first = None;
        for name in names {
            let path = media.folder(folder).join(name);
            let problem = match (part, media.quiet_checksum(folder, name, goes_on)) {
                (_, Ok(None)) => return None,
                (_, Err(StorageError::Missing { path })) => Problem::Missing { part, path },
                (_, Err(error)) => {
                    let reason = error.to_string();
                    Problem::Unreadable { part, reason }
                }
                // It would be an empty picture in each list.
                (Part::Thumbnail, Ok(Some(found))) if found == EMPTY => Problem::Unreadable {
                    part,
                    reason: format!("{} is empty", path.display()),
                },
                (Part::Thumbnail, Ok(Some(_))) => return None,
                (_, Ok(Some(found))) => {
                    let stored = match part {
                        Part::Original => Some(&self.checksum),
                        _ => self.archive_checksum.as_ref(),
                    };
                    match stored {
                        Some(stored) if *stored != found => Problem::Changed {
                            part,
                            path,
                            stored: stored.clone(),
                            found,
                        },
                        _ => return None,
                    }
                }
            };
            // The name in the database is the one that a person can look for.
            first.get_or_insert(problem);
        }
        first
    }

    /// What the database itself says.
    fn problems(&self) -> impl Iterator<Item = Problem> {
        let archive = match (&self.archive_path, &self.archive_checksum) {
            (Some(_), None) => Some(Problem::ArchiveWithoutChecksum),
            (None, Some(_)) => Some(Problem::ChecksumWithoutArchive),
            _ => None,
        };
        let text = (!self.has_text).then_some(Problem::NoText);
        archive.into_iter().chain(text)
    }
}

/// A version that needs a second look.
pub(super) struct Doubt {
    version: i64,
    /// The files that looked wrong. The others are not read again.
    parts: Vec<Part>,
}

/// Reads all files of these versions.
pub(super) fn doubts(media: &MediaStore, rows: Vec<Row>, goes_on: impl Fn() -> bool) -> Vec<Doubt> {
    let doubts = rows.into_iter().map(|row| {
        let parts = Part::ALL.into_iter();
        let parts: Vec<_> = parts
            .filter(|part| row.look_at(*part, media, &[], &goes_on).is_some())
            .collect();
        let is_wrong = !parts.is_empty() || row.problems().next().is_some();
        is_wrong.then_some(Doubt {
            version: row.id,
            parts,
        })
    });
    doubts.flatten().collect()
}

fn versions() -> SelectStatement {
    let documents = Alias::new(Kind::Document.place().table);
    let has_text = column(TEXTS, "content").ne("");
    Query::select()
        .exprs(
            [
                "id",
                "document_id",
                "version_number",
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
        .exprs(["title", "moved_at"].map(|name| Kind::Document.column(name)))
        .expr_as(
            Expr::case(has_text, true).finally(false),
            Alias::new("has_text"),
        )
        .from(Alias::new(FILES))
        .inner_join(
            documents.clone(),
            column(FILES, "document_id").equals((documents, Alias::new("id"))),
        )
        .left_join(
            Alias::new(TEXTS),
            column(TEXTS, "file_id").equals((Alias::new(FILES), Alias::new("id"))),
        )
        .take()
}

impl Sanity {
    pub(super) async fn count_versions(&self) -> Result<usize, Error> {
        let count = Query::select()
            .expr(Func::count(column(FILES, "id")))
            .from(Alias::new(FILES))
            .take();
        let mut connection = self.archive.database().connection().await?;
        let (count,): (i64,) = connection.fetch_one(&count).await?;
        Ok(usize::try_from(count).unwrap_or_default())
    }

    /// The versions with the next higher numbers. A new version gets a higher number than all
    /// others, so the check sees it too.
    pub(super) async fn versions_after(&self, last: i64) -> Result<Vec<Row>, Error> {
        let rows = versions()
            .and_where(column(FILES, "id").gt(last))
            .order_by((Alias::new(FILES), Alias::new("id")), Order::Asc)
            .limit(AT_ONCE)
            .take();
        let mut connection = self.archive.database().connection().await?;
        Ok(connection.fetch_all(&rows).await?)
    }

    async fn version(&self, id: i64) -> Result<Option<Row>, Error> {
        let row = versions().and_where(column(FILES, "id").eq(id)).take();
        let mut connection = self.archive.database().connection().await?;
        Ok(connection.fetch_optional(&row).await?)
    }

    /// Looks at a version once more, with the names that its files have now. Nothing if it is
    /// gone, or if all is well.
    pub(super) async fn look_again(
        &self,
        doubt: Doubt,
        interest: &Interest,
    ) -> Result<Option<(Row, Vec<Problem>)>, Error> {
        let mut round = 0;
        loop {
            round += 1;
            let Some(row) = self.version(doubt.version).await? else {
                return Ok(None);
            };
            // While a file gets another name, it can have the old one, the new one or both.
            let mut connection = self.archive.database().connection().await?;
            let others = moves::names_on_the_way(&mut connection, row.document_id, row.id).await?;
            drop(connection);
            let is_moving = !others.is_empty();
            let look = {
                let (media, goes_on) = (self.media.clone(), interest.question());
                let (row, parts) = (row.clone(), doubt.parts.clone());
                move || {
                    let parts = parts.into_iter();
                    let look = |part| row.look_at(part, &media, &others, &goes_on);
                    parts.filter_map(look).collect::<Vec<_>>()
                }
            };
            let mut problems = blocking(look).await;
            let Some(now) = self.version(doubt.version).await? else {
                return Ok(None);
            };
            let is_certain = problems.is_empty() || !is_moving && now.has_same_files(&row);
            if is_certain || round >= ROUNDS {
                problems.extend(now.problems());
                return Ok((!problems.is_empty()).then_some((now, problems)));
            }
            sleep(PAUSE).await;
        }
    }
}
