//! The end of a move, also of an interrupted one.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use depaper_database::escaped;
use depaper_storage::MediaLock;

use super::Inner;
use super::files::{self, OldPlace};
use super::notes::{self, Note, NotedMove, OldName, Part, Row};
use super::plan::{Which, path_of, versions};
use super::turn::lock_documents;
use crate::document::holders::Holder;
use crate::import::blocking;
use crate::object::repeated;
use crate::{Error, FilePlace, reasons};

/// How [`Inner::clean`] works.
#[derive(Clone, Default)]
pub(super) struct Clean {
    /// The places that the old database names, if the caller has asked under the
    /// same lock.
    pub known: Option<HashSet<FilePlace>>,
    /// Whether to look at the names that waited for the end of the old data too.
    pub old_names: bool,
}

/// What is left to do for one file.
enum Left {
    /// The database has the old name, so the new one has to go.
    Back(NotedMove),
    /// The database has the new name, so the old one has to go.
    Forward(NotedMove),
    /// An old name that waited, and the present one.
    Name(OldName, String),
}

/// How it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// Nobody has to look again.
    Done,
    /// Somebody tries it again later.
    Again,
    /// The old database names the file, or something else can have this name. The
    /// name stays in the list of the document until that is over.
    Waits,
}

impl Left {
    /// The name that has to go, and the one that the database has.
    fn old_name(&self) -> Option<(OldName, &str)> {
        match self {
            Self::Back(_) => None,
            Self::Forward(file) => {
                let old = OldName {
                    version: file.version,
                    part: file.part,
                    path: file.from.clone(),
                };
                Some((old, &file.to))
            }
            Self::Name(old, kept) => Some((old.clone(), kept)),
        }
    }

    fn end(
        &self,
        lock: &MediaLock,
        of_old: &HashSet<FilePlace>,
        in_use: &HashSet<FilePlace>,
    ) -> End {
        let media = lock.media();
        let shown =
            |part: Part, path: &str| escaped(media.folder(part.folder()).join(path).display());
        if let Self::Back(file) = self {
            let Err(error) = files::take_back(lock, file) else {
                return End::Done;
            };
            tracing::error!(
                "cannot give {} its old name {} back, and the server tries it again: {}",
                shown(file.part, &file.to),
                shown(file.part, &file.from),
                reasons(&error)
            );
            return End::Again;
        }
        let Some((old, kept)) = self.old_name() else {
            return End::Done;
        };
        let (place, path) = (old.place(), shown(old.part, &old.path));
        let is_there = |path: &str| !matches!(files::identity(media, place.0, path), Ok(None));
        let is_in_use = in_use.contains(&place);
        if of_old.contains(&place) || is_in_use {
            if !is_there(&old.path) {
                return End::Done;
            }
            // `Rent.pdf` and `rent.pdf` can be one file. If one of them is
            // missing, nobody can say it, but its note goes sooner or later.
            if is_in_use && matches!(self, Self::Forward(_)) {
                tracing::warn!(
                    "{path} is the old name of {}, and perhaps it belongs to another document or \
                     import now, so it stays until that is clear",
                    shown(old.part, kept)
                );
            }
            return End::Waits;
        }
        let removed = match files::remove_old_name(lock, place.0, &old.path, kept) {
            // Somebody has taken the new name away. The file is still here.
            Ok(OldPlace::NothingKept) if is_there(&old.path) => lock
                .move_file(place.0, &old.path, kept)
                .map(|()| OldPlace::Gone),
            removed => removed,
        };
        match removed {
            Ok(OldPlace::Gone) => End::Done,
            Ok(OldPlace::Stays) => {
                tracing::warn!(
                    "{path} was the old name of {}, but another file is there now, so it stays",
                    shown(old.part, kept)
                );
                End::Done
            }
            Ok(OldPlace::NothingKept) => {
                tracing::error!(
                    "a document has lost a file: neither {path} nor {} is there",
                    shown(old.part, kept)
                );
                // Without any file, the folder is perhaps not mounted.
                match media.has_documents() {
                    true => End::Done,
                    false => End::Again,
                }
            }
            Err(error) => {
                tracing::warn!(
                    "cannot remove {path}, the old name of {}, and the server tries it again: {}",
                    shown(old.part, kept),
                    reasons(&error)
                );
                End::Again
            }
        }
    }
}

impl Row {
    /// Keeps what is still to do. `has_looked` says that the old names were a
    /// part of the work.
    fn take_ends(&mut self, ends: &[(Left, End)], has_looked: bool) {
        self.note = None;
        if has_looked {
            self.old_names.clear();
        }
        let mut files = Vec::new();
        for (left, end) in ends {
            match (left, end) {
                (_, End::Done) => {}
                (Left::Back(file) | Left::Forward(file), End::Again) => files.push(file.clone()),
                (Left::Name(old, _), _) => self.old_names.push(old.clone()),
                (_, End::Waits) => self.old_names.extend(left.old_name().map(|(old, _)| old)),
            }
        }
        // The start of the server can have found the same name.
        let mut known = Vec::new();
        self.old_names.retain(|old| {
            let is_new = !known.contains(old);
            known.extend(is_new.then(|| old.clone()));
            is_new
        });
        if !files.is_empty() {
            self.note = Some(Note { files });
        }
    }
}

impl Inner {
    /// Ends what the notes of these documents say. The path in the database
    /// decides for each file: it gets its old name back, or loses it.
    pub(super) async fn clean(
        &self,
        lock: &Arc<MediaLock>,
        documents: &[i64],
        clean: Clean,
    ) -> Result<(), Error> {
        let mut connection = self.connection().await?;
        let rows = notes::read(&mut connection, documents).await?;
        let versions = versions(&mut connection, documents, Which::All).await?;
        drop(connection);
        let mut open = Vec::new();
        for (document, row) in &rows {
            for file in row.note.iter().flat_map(|note| &note.files) {
                let path = path_of(&versions, *document, file.version, file.part);
                if path.as_ref() == Some(&file.from) {
                    open.push((*document, Left::Back(file.clone())));
                } else if path.as_ref() == Some(&file.to) {
                    open.push((*document, Left::Forward(file.clone())));
                } else {
                    tracing::warn!(
                        "a note says that {} becomes {}, and the document {document} has neither \
                         of them, so both stay as they are",
                        escaped(&file.from),
                        escaped(&file.to)
                    );
                }
            }
            for old in row.old_names.iter().filter(|_| clean.old_names) {
                if let Some(path) = path_of(&versions, *document, old.version, old.part) {
                    open.push((*document, Left::Name(old.clone(), path)));
                }
            }
        }
        if open.is_empty() && rows.values().all(|row| row.note.is_none()) {
            return Ok(());
        }
        let places = open.iter().filter_map(|(document, left)| {
            let (old, _) = left.old_name()?;
            Some((*document, old.version, old.place()))
        });
        let places: Vec<_> = places.collect();
        let (mut of_old, mut in_use) = (clean.known.clone().unwrap_or_default(), HashSet::new());
        if clean.known.is_none() {
            let wanted: Vec<_> = places.iter().map(|(.., place)| place.clone()).collect();
            let question = self.question(lock);
            let database = self.imports.archive().database();
            for (holder, place) in question.holders(database, &wanted).await? {
                let is_mine = |(document, version, own): &(i64, i64, FilePlace)| {
                    *own == place
                        && match holder {
                            Holder::Version(other) => other == *version,
                            Holder::Move(other) => other == *document,
                            _ => false,
                        }
                };
                match holder {
                    Holder::OldDatabase => _ = of_old.insert(place),
                    _ if places.iter().any(is_mine) => {}
                    _ => _ = in_use.insert(place),
                }
            }
        }

        let media_lock = Arc::clone(lock);
        let ended = blocking(move || {
            let ended = open.into_iter().map(|(document, left)| {
                let end = left.end(&media_lock, &of_old, &in_use);
                (document, (left, end))
            });
            ended.collect::<Vec<_>>()
        });
        let mut ends: BTreeMap<i64, Vec<(Left, End)>> = BTreeMap::new();
        for (document, end) in ended.await {
            ends.entry(document).or_default().push(end);
        }
        repeated(|| async {
            let mut transaction = self.imports.archive().database().begin().await?;
            let documents: Vec<_> = rows.keys().copied().collect();
            let there = lock_documents(&mut transaction, &documents).await?;
            let mut now = notes::read(&mut transaction, &documents).await?;
            for document in rows.keys().filter(|id| there.contains_key(id)) {
                let Some(mut row) = now.remove(document) else {
                    continue;
                };
                let ends = ends.get(document).map_or(&[][..], Vec::as_slice);
                row.take_ends(ends, clean.old_names);
                notes::write(&mut transaction, *document, &row).await?;
            }
            Ok::<_, Error>(transaction.commit().await?)
        })
        .await
    }
}
