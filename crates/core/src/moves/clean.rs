//! The end of a move, also of an interrupted one.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use depaper_database::escaped;
use depaper_storage::{Identity, MediaLock};

use super::Inner;
use super::files::{self, Extra, Settled};
use super::notes::{self, Note, NotedMove, OldName, Row};
use super::plan::{Version, Which, versions};
use super::trouble::check_folder;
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
struct Left {
    /// For a name that waited, this has the old name and the present one.
    file: NotedMove,
    /// What the database says about the file.
    known: Option<String>,
    /// A deferred hard link is never a possible copy.
    link: Option<String>,
    way: Way,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Way {
    /// The database has the old name, so the new one has to go.
    Back,
    /// The database has the new name, so the old one has to go.
    Forward,
    /// An old name that waited has to go.
    Name,
    /// The database has this name, which the note does not know.
    Other(String),
}

/// How it ended.
#[derive(Clone, Debug, PartialEq, Eq)]
enum End {
    /// The file is at its place, and nobody has to look again.
    Done,
    /// The same, and somebody else can have the other name.
    GivenUp,
    /// Release the claim, but remember the link that reached disk.
    SharedLink(String),
    /// Somebody tries it again later. The text is for the administrator.
    Again(String),
    /// The old database names the file, or something else can have this name. The
    /// name stays in the list of the document until that is over.
    Waits,
    /// Perhaps the other name has a copy of the file, and nobody can prove it. The
    /// name stays in the list as long as the document. So the trash removes the
    /// copy together with the document, and nobody looks again before the next
    /// start.
    PerhapsCopy,
}

impl Left {
    /// The name that the database has, and the other one.
    fn names(&self) -> (&str, &str) {
        match &self.way {
            Way::Back => (&self.file.from, &self.file.to),
            Way::Forward | Way::Name => (&self.file.to, &self.file.from),
            Way::Other(path) => (path, &self.file.to),
        }
    }

    /// Without a result, the file has this name now, or the version is gone.
    fn name(old: &OldName, version: &Version) -> Option<Self> {
        let path = version.path(old.part).filter(|path| *path != old.path)?;
        let (known, checksum) = version.known(old.part);
        Some(Self {
            file: NotedMove {
                version: old.version,
                part: old.part,
                from: old.path.clone(),
                to: path,
                identity: known.unwrap_or_default().into(),
                checksum: checksum.map(Into::into),
                was_there: false,
            },
            known: known.map(Into::into),
            link: old.link.clone(),
            way: Way::Name,
        })
    }

    fn other_name(&self) -> OldName {
        OldName {
            version: self.file.version,
            part: self.file.part,
            path: self.names().1.into(),
            link: self.link.clone(),
        }
    }

    /// Brings the file to its place. If another file stays for good, or for now,
    /// `stays` has the reason for the log.
    fn end(
        &self,
        lock: &MediaLock,
        of_old: &HashSet<FilePlace>,
        is_in_use: bool,
        stays: &mut Option<String>,
    ) -> End {
        let (media, folder) = (lock.media(), self.file.part.folder());
        let (kept, extra) = self.names();
        let shown = |path: &str| escaped(media.folder(folder).join(path).display());
        let known = self.known.as_deref();
        if let Way::Other(_) = self.way {
            return match files::is_at(media, &self.file, known, kept) {
                Ok(true) => End::Done,
                Ok(false) => End::Again(format!(
                    "{} is not the right file, and perhaps it is at {} or {}",
                    shown(kept),
                    shown(&self.file.from),
                    shown(&self.file.to)
                )),
                Err(error) => End::Again(reasons(&error)),
            };
        }
        if let Some(link) = &self.link {
            // Somebody may have replaced the link while it waited. Even the
            // same bytes do not make a separate file part of this move.
            match files::link(lock, &self.file, known, kept, extra, Some(link)) {
                Ok(Some(_)) => {}
                Ok(None) => return End::Done,
                Err(error) => return End::Again(reasons(&error)),
            }
        }
        let place = (folder, extra.to_owned());
        // The note knows the file with the old name. If this one goes, and it is
        // still that file, it is the one of this document.
        let noted = Identity::from_text(&self.file.identity);
        let what = if is_in_use && self.way == Way::Back {
            Extra::InDoubt
        } else if is_in_use || of_old.contains(&place) {
            Extra::Needed
        } else if self.way == Way::Back && self.file.was_there {
            Extra::Leave
        } else if self.way == Way::Forward && !self.file.was_there {
            Extra::Goes(Some(&noted))
        } else {
            Extra::Goes(None)
        };
        let settled = match files::settle(lock, &self.file, known, (kept, extra), what) {
            Ok(settled) => settled,
            Err(error) => {
                return End::Again(format!(
                    "{} should be the only name of a file, and {} is not gone yet: {}",
                    shown(kept),
                    shown(extra),
                    reasons(&error)
                ));
            }
        };
        match settled {
            Settled::Done if is_in_use => End::GivenUp,
            Settled::Done => End::Done,
            Settled::PerhapsCopy => {
                *stays = Some(format!(
                    "{} is probably a copy of {}, but nothing proves it, so both stay until the \
                     document is gone for good",
                    shown(extra),
                    shown(kept)
                ));
                End::PerhapsCopy
            }
            Settled::OtherFile if self.way == Way::Back => {
                *stays = Some(format!(
                    "{} should get the name {}, and another file is there, so both stay",
                    shown(kept),
                    shown(extra)
                ));
                End::Done
            }
            Settled::OtherFile => {
                *stays = Some(format!(
                    "{} was the old name of {}, but another file is there now, so it stays",
                    shown(extra),
                    shown(kept)
                ));
                End::Done
            }
            // The file does not need the new name anymore. Two documents that
            // wait for each other would wait forever.
            Settled::Both if self.way == Way::Back && !self.file.was_there => {
                // Both moves can give up the same destination. Release both
                // claims, but track the second link until the holders and
                // the file have been checked again.
                match files::link(lock, &self.file, known, kept, extra, None) {
                    Ok(Some(link)) => return End::SharedLink(link),
                    Ok(None) => {}
                    Err(error) => return End::Again(reasons(&error)),
                }
                *stays = Some(format!(
                    "{} should get the name {}, and the file there perhaps belongs to somebody \
                     else, so both stay",
                    shown(kept),
                    shown(extra)
                ));
                End::GivenUp
            }
            Settled::Both => {
                // `Rent.pdf` and `rent.pdf` can be one file. If one of them is
                // missing, nobody can say it, but its note goes sooner or later.
                if is_in_use && self.way == Way::Forward {
                    *stays = Some(format!(
                        "{} is the old name of {}, and perhaps it belongs to another document or \
                         import now, so it stays until that is clear",
                        shown(extra),
                        shown(kept)
                    ));
                }
                End::Waits
            }
            Settled::OnlyExtra => End::Again(format!(
                "{} is missing. The file is at {}, and it cannot get its name, because somebody \
                 else can need this one",
                shown(kept),
                shown(extra)
            )),
            Settled::Missing => End::Again(format!(
                "the right file is neither at {} nor at {}",
                shown(kept),
                shown(extra)
            )),
            // Its own file has the old name, so that one stays.
            Settled::Taken if self.way == Way::Name => {
                *stays = Some(format!(
                    "{} is not the file that had the name {} before, so both stay",
                    shown(kept),
                    shown(extra)
                ));
                End::Done
            }
            Settled::Taken => End::Again(format!(
                "another file is at {}, and perhaps the right one is at {}",
                shown(kept),
                shown(extra)
            )),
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
            match (&left.way, end) {
                (_, End::Done | End::GivenUp) => {}
                (_, End::SharedLink(link)) => {
                    let mut name = left.other_name();
                    name.link = Some(link.clone());
                    self.old_names.push(name);
                }
                (Way::Name, _) | (_, End::Waits | End::PerhapsCopy) => {
                    self.old_names.push(left.other_name());
                }
                (_, End::Again(_)) => files.push(left.file.clone()),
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
    ///
    /// A note goes only when the right file is at the place that the database
    /// has. Before that, it can be the only way to the file.
    pub(super) async fn clean(
        &self,
        lock: &Arc<MediaLock>,
        documents: &[i64],
        clean: Clean,
    ) -> Result<(), Error> {
        let mut open = documents.to_vec();
        loop {
            let ends = self.clean_once(lock, &open, &clean).await?;
            let mut has_given_up = false;
            let mut again = BTreeMap::new();
            for (document, ends) in &ends {
                let mut stay = ends.iter().map(|(_, end)| end);
                let has_copy = stay.clone().any(|end| *end == End::PerhapsCopy);
                self.know_copy(
                    *document,
                    has_copy && stay.all(|end| !matches!(end, End::Waits | End::SharedLink(_))),
                );
                has_given_up |= ends
                    .iter()
                    .any(|(_, end)| matches!(end, End::GivenUp | End::SharedLink(_)));
                let reasons = ends.iter().filter_map(|(_, end)| match end {
                    End::Again(reason) => Some(&**reason),
                    _ => None,
                });
                let reasons: Vec<_> = reasons.collect();
                match reasons.is_empty() {
                    true => self.forget(*document),
                    false => _ = again.insert(*document, reasons.join("; ")),
                }
            }
            // A document whose file has only its new name can have waited for
            // another one that does not need this name anymore. Each round ends
            // at least one note.
            if has_given_up && !again.is_empty() {
                open = again.into_keys().collect();
                continue;
            }
            for (document, reasons) in again {
                if self.is_news(document, &reasons) {
                    tracing::error!(
                        "cannot end the last move of the files of the document {document}, and \
                         the server tries it again: {reasons}"
                    );
                }
            }
            return Ok(());
        }
    }

    async fn clean_once(
        &self,
        lock: &Arc<MediaLock>,
        documents: &[i64],
        clean: &Clean,
    ) -> Result<BTreeMap<i64, Vec<(Left, End)>>, Error> {
        let mut connection = self.connection().await?;
        let rows = notes::read(&mut connection, documents).await?;
        let versions = versions(&mut connection, documents, Which::All).await?;
        drop(connection);
        let mut open = Vec::new();
        for (document, row) in &rows {
            let version = |id: i64| {
                let versions = versions.get(document)?;
                versions.iter().find(|version| version.id == id)
            };
            for file in row.note.iter().flat_map(|note| &note.files) {
                // A version without a path is gone for good, and so are its files.
                let Some((version, path)) =
                    version(file.version).and_then(|one| Some((one, one.path(file.part)?)))
                else {
                    continue;
                };
                let way = match path {
                    path if path == file.from => Way::Back,
                    path if path == file.to => Way::Forward,
                    path => Way::Other(path),
                };
                let known = version.known(file.part).0.map(Into::into);
                let file = file.clone();
                open.push((
                    *document,
                    Left {
                        file,
                        known,
                        link: None,
                        way,
                    },
                ));
            }
            for old in row.old_names.iter().filter(|_| clean.old_names) {
                let version = version(old.version);
                let Some(left) = version.and_then(|version| Left::name(old, version)) else {
                    continue;
                };
                open.push((*document, left));
            }
        }
        if open.is_empty() && rows.values().all(|row| row.note.is_none()) {
            return Ok(BTreeMap::new());
        }
        let has_other = |left: &Left| !matches!(left.way, Way::Other(_));
        let places = open.iter().filter(|(_, left)| has_other(left));
        let places = places.map(|(document, left)| {
            let other = left.other_name();
            (*document, other.version, other.place())
        });
        let places: Vec<_> = places.collect();
        let (mut of_old, mut in_use) = (clean.known.clone().unwrap_or_default(), HashSet::new());
        // Before a move, somebody has asked for the old names only.
        if clean.known.is_none() || open.iter().any(|(_, left)| left.way == Way::Back) {
            let wanted: Vec<_> = places.iter().map(|(.., place)| place.clone()).collect();
            let question = self.question(lock);
            let database = self.imports.archive().database();
            for (holder, place) in question.holders(database, &wanted).await? {
                if holder == Holder::OldDatabase {
                    of_old.insert(place);
                    continue;
                }
                // Several documents can ask for one name.
                for (document, version, other) in &places {
                    let is_mine = match holder {
                        Holder::Version(holder) => holder == *version,
                        Holder::Move(holder) => holder == *document,
                        _ => false,
                    };
                    if *other == place && !is_mine {
                        in_use.insert((*document, place.clone()));
                    }
                }
            }
        }

        let media_lock = Arc::clone(lock);
        let ended = blocking(move || {
            // Without any file, nobody can say where one is.
            check_folder(media_lock.media())?;
            let ended = open.into_iter().map(|(document, left)| {
                let is_in_use = in_use.contains(&(document, left.other_name().place()));
                let mut stays = None;
                let end = left.end(&media_lock, &of_old, is_in_use, &mut stays);
                (document, (left, end), stays)
            });
            Ok::<_, Error>(ended.collect::<Vec<_>>())
        });
        let mut ends: BTreeMap<i64, Vec<(Left, End)>> = BTreeMap::new();
        for (document, end, stays) in ended.await? {
            if let Some(stays) = stays {
                tracing::warn!("the document {document} leaves a file behind: {stays}");
            }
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
        .await?;
        Ok(ends)
    }
}
