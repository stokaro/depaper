//! Which files of a document should have another name.

use std::collections::{BTreeMap, HashSet};

use depaper_database::sea_query::{Alias, ExprTrait, Order, Query};
use depaper_database::{Connection, FromRow, PathColumn};
use depaper_storage::{Error as StorageError, Identity, MediaStore, default_name, extension};

use super::files::identity;
use super::notes::{NotedMove, OldName, Part};
use crate::access::column;
use crate::document::holders::Holder;
use crate::document::naming::{NamedFile, NewName, NoName};
use crate::document::parts::{FILES, is_kept};
use crate::document::stored::{IDENTITIES, is_lost};
use crate::{Error, FilePlace, Kind, reasons};

/// A version of a document that is not in the trash, with what the database
/// knows about its files.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub(super) struct Version {
    pub id: i64,
    pub document_id: i64,
    pub version_number: i32,
    mime_type: String,
    checksum: String,
    original_path: Option<String>,
    archive_path: Option<String>,
    archive_checksum: Option<String>,
    lost_files: Option<String>,
    pub has_followed_path: bool,
    /// A version can be in the trash alone.
    pub deleted_at: Option<i64>,
    /// The identities of the files.
    original: Option<String>,
    archive: Option<String>,
}

impl Version {
    /// A move of the archive file to another name, if Depaper knows the file.
    pub fn move_of_archive(&self, to: &str) -> Option<NotedMove> {
        Some(NotedMove {
            version: self.id,
            part: Part::Archive,
            from: self.archive_path.clone()?,
            to: to.into(),
            identity: self.archive.clone()?,
            checksum: self.archive_checksum.clone(),
            was_there: false,
        })
    }

    fn extension(&self, part: Part) -> String {
        match part {
            Part::Original => extension(&self.mime_type, false),
            Part::Archive => ".pdf".into(),
        }
    }

    /// The name of a file below its folder, if there is one.
    pub fn path(&self, part: Part) -> Option<String> {
        match part {
            Part::Original => {
                let default = || default_name(self.id, &self.extension(part));
                Some(self.original_path.clone().unwrap_or_else(default))
            }
            Part::Archive => self.archive_path.clone(),
        }
    }

    /// Its files, each with the name that it should have.
    pub fn named(&self, base: &str) -> Vec<(Part, NamedFile)> {
        let named = [Part::Original, Part::Archive].map(|part| {
            let file = NamedFile {
                version: self.id,
                folder: part.folder(),
                path: self.path(part)?,
                base: base.into(),
                extension: self.extension(part),
            };
            Some((part, file))
        });
        named.into_iter().flatten().collect()
    }

    /// The identity and the checksum of a file, as far as the database has them.
    pub fn known(&self, part: Part) -> (Option<&str>, Option<&str>) {
        let (identity, checksum) = match part {
            Part::Original => (&self.original, Some(&self.checksum)),
            Part::Archive => (&self.archive, self.archive_checksum.as_ref()),
        };
        (identity.as_deref(), checksum.map(String::as_str))
    }
}

/// Which versions [`versions`] finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Which {
    All,
    /// A file in the trash keeps its name.
    OutsideTheTrash,
}

/// The versions of these documents. A document without one is not in the result.
pub(super) async fn versions(
    connection: &mut Connection,
    documents: &[i64],
    which: Which,
) -> Result<BTreeMap<i64, Vec<Version>>, Error> {
    let [original, archive] = PathColumn::ALL.map(PathColumn::name);
    let columns = [
        "id",
        "document_id",
        "version_number",
        "mime_type",
        "checksum",
        original,
        archive,
        "archive_checksum",
        "lost_files",
        "has_followed_path",
        "deleted_at",
    ];
    let (files, table) = (Alias::new(FILES), Alias::new(Kind::Document.place().table));
    let these = column(FILES, "document_id");
    let mut versions = Query::select()
        .exprs(columns.map(|name| column(FILES, name)))
        .exprs(["original", "archive"].map(|name| column(IDENTITIES, name)))
        .from(files.clone())
        .inner_join(
            table.clone(),
            column(FILES, "document_id").equals((table, Alias::new("id"))),
        )
        .left_join(
            Alias::new(IDENTITIES),
            column(IDENTITIES, "file_id").equals((files, Alias::new("id"))),
        )
        .and_where(connection.system().id_in_set(these, documents))
        .order_by_expr(column(FILES, "id"), Order::Asc)
        .take();
    if which == Which::OutsideTheTrash {
        versions
            .and_where(is_kept())
            .and_where(Kind::Document.column("deleted_at").is_null());
    }
    let versions: Vec<Version> = connection.fetch_all(&versions).await?;
    let mut of_documents: BTreeMap<i64, Vec<Version>> = BTreeMap::new();
    for version in versions {
        of_documents
            .entry(version.document_id)
            .or_default()
            .push(version);
    }
    Ok(of_documents)
}

/// What a look at a file before its move has found.
#[derive(Debug)]
enum Seen {
    Right(Identity),
    /// The file has the wanted name already. Its old one is perhaps there too.
    HasPlainName(Identity),
    Missing,
    /// The start of the server has not found it.
    Lost,
    Other,
    Unknown(StorageError),
}

/// Why the files of a version keep their names.
#[derive(Debug)]
pub(super) struct Reason {
    pub text: String,
    /// A file is missing. It can come back without a change of the document.
    pub is_missing: bool,
    /// The disk is the reason, and not this file.
    pub trouble: Option<StorageError>,
}

impl From<String> for Reason {
    fn from(text: String) -> Self {
        Self {
            text,
            is_missing: false,
            trouble: None,
        }
    }
}

impl From<&StorageError> for Reason {
    fn from(error: &StorageError) -> Self {
        Self {
            text: reasons(error),
            is_missing: false,
            trouble: error.of_the_disk(),
        }
    }
}

impl From<NoName> for Reason {
    fn from(error: NoName) -> Self {
        let text = reasons(&error);
        let trouble = match error {
            NoName::Folder(_, trouble) => trouble,
            NoName::Storage(error) => error.of_the_disk(),
            NoName::Name(_) | NoName::OldFiles(_) => None,
        };
        Self {
            text,
            is_missing: false,
            trouble,
        }
    }
}

/// A file whose name is not the best one that it can have.
#[derive(Debug)]
pub(super) struct Candidate {
    part: Part,
    pub named: NamedFile,
    known: Option<String>,
    checksum: Option<String>,
    /// The checksum of the file that is there. Somebody can have changed it by
    /// hand.
    content: Option<String>,
    is_lost: bool,
    /// Whether paperless-ngx has the wanted name for this very file.
    was_plain: bool,
    /// A deferred link can never be reclaimed by content alone.
    plain_link: Option<String>,
    seen: Seen,
}

impl Candidate {
    pub fn new(version: &Version, part: Part, named: NamedFile, old_names: &[OldName]) -> Self {
        let (known, checksum) = version.known(part);
        let plain = named.plain_name();
        let previous = old_names
            .iter()
            .filter(|old| old.version == version.id && old.part == part);
        let was_plain = previous.clone().any(|old| old.path == plain);
        // A different case or normalization can still open the same file.
        // This stricter check can refuse a name, never grant it.
        let plain_link = previous
            .filter(|old| old.link.is_some())
            .find(|old| {
                depaper_database::folded_path(&old.path) == depaper_database::folded_path(&plain)
            })
            .and_then(|old| old.link.clone());
        Self {
            part,
            known: known.map(Into::into),
            checksum: checksum.map(Into::into),
            content: None,
            is_lost: is_lost(
                version.lost_files.as_deref().unwrap_or_default(),
                named.folder,
            ),
            was_plain,
            plain_link,
            seen: Seen::Missing,
            named,
        }
    }

    /// Looks at the file. In an installation that has seen an old one, only the
    /// file that Depaper knows counts, or one with the same content. Elsewhere a
    /// user can have changed it by hand.
    ///
    /// Afterward, the checksum of the file is known in each case. If the server
    /// stops while the file has only its new name, nothing else can tell whose
    /// file it is: a disk can give it another number at the next mount.
    pub fn look(&mut self, media: &MediaStore, has_old_data: bool) {
        self.seen = self
            .looked(media, has_old_data)
            .unwrap_or_else(Seen::Unknown);
    }

    fn looked(&mut self, media: &MediaStore, has_old_data: bool) -> Result<Seen, StorageError> {
        if self.is_lost {
            return Ok(Seen::Lost);
        }
        let checksum = self.checksum.clone();
        let has_content = |path: &str| match &checksum {
            Some(checksum) => {
                let found = media.checksum(self.named.folder, path)?;
                Ok::<_, StorageError>(found.sha256 == *checksum)
            }
            None => Ok(false),
        };
        self.content.clone_from(&checksum);
        let plain = self.named.plain_name();
        let matches_link = |file: &Identity| {
            self.plain_link
                .as_deref()
                .is_none_or(|link| link == file.as_str())
        };
        let Some(mut found) = identity(media, self.named.folder, &self.named.path)? else {
            // An interrupted takeover or an administrator can have moved it.
            return Ok(match identity(media, self.named.folder, &plain)? {
                Some(moved) if matches_link(&moved) && has_content(&plain)? => {
                    Seen::HasPlainName(moved)
                }
                _ => Seen::Missing,
            });
        };
        let is_known = self.known.as_deref() == Some(found.as_str());
        if !is_known || self.checksum.is_none() {
            let content;
            (found, content) = media.read_identity(self.named.folder, &self.named.path)?;
            if has_old_data && !is_known && self.checksum.as_ref() != Some(&content) {
                return Ok(Seen::Other);
            }
            self.content = Some(content);
        }
        if self.was_plain
            && let Some(old) = identity(media, self.named.folder, &plain)?
            && matches_link(&old)
            && (old == found || has_content(&plain)?)
        {
            if old != found {
                self.content = checksum;
            }
            return Ok(Seen::HasPlainName(old));
        }
        Ok(Seen::Right(found))
    }

    pub fn is_missing(&self) -> bool {
        matches!(self.seen, Seen::Missing)
    }

    /// The names that somebody else can know: the present one, and the new one
    /// if the file has it already.
    pub fn places(&self) -> Vec<FilePlace> {
        let mut paths = vec![self.named.path.clone()];
        if let Seen::HasPlainName(_) = self.seen {
            paths.push(self.named.plain_name());
        }
        let folder = self.named.folder;
        paths.into_iter().map(|path| (folder, path)).collect()
    }

    /// The move of this file, if it needs one. The error says why the files of
    /// the version keep their names.
    fn decide(
        self,
        new: NewName,
        holders: &[(Holder, FilePlace)],
    ) -> Result<Option<(NotedMove, Option<Identity>)>, Reason> {
        let is_missing = |text| {
            Err(Reason {
                text,
                is_missing: true,
                trouble: None,
            })
        };
        let is_of_others = |path: &str| {
            holders.iter().any(|(holder, (folder, held))| {
                let is_mine = match holder {
                    Holder::Version(version) => *version == self.named.version,
                    // Its file is this one.
                    Holder::OldDatabase => true,
                    _ => false,
                };
                *folder == self.named.folder && held == path && !is_mine
            })
        };
        let from = depaper_database::escaped(&self.named.path);
        let to = match (new, &self.seen) {
            (_, Seen::HasPlainName(_)) if !is_of_others(&self.named.plain_name()) => {
                self.named.plain_name()
            }
            (NewName::Same | NewName::Later, _) => return Ok(None),
            (NewName::None(error), _) => return Err(error.into()),
            (NewName::Free(name), Seen::Right(_)) => name,
            (_, Seen::Missing | Seen::HasPlainName(_)) => {
                return is_missing(format!("the file {from} is missing"));
            }
            (_, Seen::Lost) => {
                return is_missing(format!(
                    "the start of the server has not found the right file at {from}"
                ));
            }
            (_, Seen::Other) => {
                return Err(format!("{from} is not the file of this document").into());
            }
            (_, Seen::Unknown(error)) => return Err(error.into()),
        };
        if is_of_others(&self.named.path) {
            return Err(format!("something else has the name {from} too").into());
        }
        let (identity, new_identity, was_there) = match self.seen {
            Seen::HasPlainName(found) => (found.as_str().to_owned(), Some(found), true),
            Seen::Right(found) => {
                // Otherwise the next move would read the file again.
                let is_new = self.known.as_deref() != Some(found.as_str());
                let is_right = self.checksum.is_some() && self.content == self.checksum;
                let text = found.as_str().to_owned();
                (text, (is_new && is_right).then_some(found), false)
            }
            _ => unreachable!("every other file has returned an error"),
        };
        let file = NotedMove {
            version: self.named.version,
            part: self.part,
            from: self.named.path,
            to,
            identity,
            checksum: self.content,
            was_there,
        };
        Ok(Some((file, new_identity)))
    }
}

/// What happens to the files of one version. They get their names together, or
/// they keep them.
#[derive(Debug)]
pub(super) enum Decision {
    Nothing,
    Move {
        files: Vec<NotedMove>,
        /// For the files whose number, size or time was not in the database.
        identities: Vec<(Part, Identity)>,
        /// Whether paperless-ngx still needs one of the old names. Then each
        /// file must have both.
        needs_both: bool,
    },
    Keep(Reason),
}

pub(super) fn decide(
    candidates: Vec<(Candidate, NewName)>,
    holders: &[(Holder, FilePlace)],
    of_old: &HashSet<FilePlace>,
) -> Decision {
    let (mut files, mut identities) = (Vec::new(), Vec::new());
    for (candidate, new) in candidates {
        match candidate.decide(new, holders) {
            Err(reason) => return Decision::Keep(reason),
            Ok(None) => {}
            Ok(Some((file, identity))) => {
                identities.extend(identity.map(|identity| (file.part, identity)));
                files.push(file);
            }
        }
    }
    if files.is_empty() {
        return Decision::Nothing;
    }
    let needs_both = files
        .iter()
        .any(|file| of_old.contains(&(file.part.folder(), file.from.clone())));
    Decision::Move {
        files,
        identities,
        needs_both,
    }
}

/// The places that the old database knows.
pub(super) fn of_old(holders: &[(Holder, FilePlace)]) -> HashSet<FilePlace> {
    let old = holders
        .iter()
        .filter(|(holder, _)| *holder == Holder::OldDatabase);
    old.map(|(_, place)| place.clone()).collect()
}

/// A version that is there, and one of its files at a place that the caller
/// expects.
pub(super) fn path_of(
    versions: &BTreeMap<i64, Vec<Version>>,
    document: i64,
    version: i64,
    part: Part,
) -> Option<String> {
    let versions = versions.get(&document)?;
    versions.iter().find(|one| one.id == version)?.path(part)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// After a stop, the note can be all that is known about the file.
    #[test]
    fn a_note_has_the_checksum_of_the_file_that_is_there() {
        let folder = tempfile::tempdir().unwrap();
        let media = MediaStore::open(folder.path()).unwrap();
        let place = Part::Original.folder();
        let path = media.folder(place).join("a.pdf");
        fs::write(&path, "as it was stored").unwrap();
        let (identity, checksum) = media.read_identity(place, "a.pdf").unwrap();
        // A file from a backup has another number and the same content.
        for (content, has_checksum, is_known_now) in [
            ("as it was stored", true, true),
            ("as it was stored", false, false),
            ("changed by hand", true, false),
        ] {
            fs::write(&path, content).unwrap();
            let version = Version {
                id: 12,
                document_id: 12,
                version_number: 0,
                mime_type: "application/pdf".into(),
                checksum: checksum.clone(),
                original_path: Some("a.pdf".into()),
                archive_path: None,
                archive_checksum: None,
                lost_files: None,
                has_followed_path: false,
                deleted_at: None,
                original: Some(identity.as_str().into()),
                archive: None,
            };
            let named = version.named("Rent").into_iter().next().unwrap().1;
            let mut candidate = Candidate::new(&version, Part::Original, named, &[]);
            if !has_checksum {
                candidate.checksum = None;
            }
            candidate.look(&media, false);
            let new = NewName::Free("Rent.pdf".into());
            let (noted, identity) = candidate.decide(new, &[]).unwrap().unwrap();
            let there = media.read_identity(place, "a.pdf").unwrap();
            assert_eq!(noted.identity, there.0.as_str());
            assert_eq!(identity, is_known_now.then_some(there.0), "{content}");
            assert_eq!(noted.checksum, Some(there.1), "{content} {has_checksum}");
        }
    }
}
