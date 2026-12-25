//! Which files of a document should have another name.

use std::collections::{BTreeMap, HashSet};

use depaper_database::sea_query::{Alias, ExprTrait, Order, Query};
use depaper_database::{Connection, FromRow, PathColumn};
use depaper_storage::{Error as StorageError, Identity, MediaStore, default_name, extension};

use super::files::identity;
use super::notes::{NotedMove, OldName, Part};
use crate::access::column;
use crate::document::holders::Holder;
use crate::document::naming::{NamedFile, NewName};
use crate::document::parts::FILES;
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
    /// The identities of the files.
    original: Option<String>,
    archive: Option<String>,
}

impl Version {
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

    fn known(&self, part: Part) -> (Option<&str>, Option<&str>) {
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
            .and_where(column(FILES, "deleted_at").is_null())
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

/// A file whose name is not the best one that it can have.
#[derive(Debug)]
pub(super) struct Candidate {
    part: Part,
    pub named: NamedFile,
    known: Option<String>,
    checksum: Option<String>,
    is_lost: bool,
    /// Whether paperless-ngx has the wanted name for this very file.
    was_plain: bool,
    seen: Seen,
}

impl Candidate {
    pub fn new(version: &Version, part: Part, named: NamedFile, old_names: &[OldName]) -> Self {
        let (known, checksum) = version.known(part);
        let plain = named.plain_name();
        let was_plain = old_names
            .iter()
            .any(|old| (old.version, old.part, &old.path) == (version.id, part, &plain));
        Self {
            part,
            known: known.map(Into::into),
            checksum: checksum.map(Into::into),
            is_lost: is_lost(
                version.lost_files.as_deref().unwrap_or_default(),
                named.folder,
            ),
            was_plain,
            seen: Seen::Missing,
            named,
        }
    }

    /// Looks at the file. In an installation that has seen an old one, only the
    /// file that Depaper knows counts, or one with the same content. Elsewhere a
    /// user can have changed it by hand.
    pub fn look(&mut self, media: &MediaStore, has_old_data: bool) {
        self.seen = self
            .looked(media, has_old_data)
            .unwrap_or_else(Seen::Unknown);
    }

    fn looked(&self, media: &MediaStore, has_old_data: bool) -> Result<Seen, StorageError> {
        if self.is_lost {
            return Ok(Seen::Lost);
        }
        let has_content = |path: &str| match &self.checksum {
            Some(checksum) => {
                let found = media.checksum(self.named.folder, path)?;
                Ok::<_, StorageError>(found.sha256 == *checksum)
            }
            None => Ok(false),
        };
        let plain = self.named.plain_name();
        let Some(found) = identity(media, self.named.folder, &self.named.path)? else {
            // An interrupted takeover or an administrator can have moved it.
            return Ok(match identity(media, self.named.folder, &plain)? {
                Some(moved) if has_content(&plain)? => Seen::HasPlainName(moved),
                _ => Seen::Missing,
            });
        };
        let is_known = !has_old_data || self.known.as_deref() == Some(found.as_str());
        if !is_known && !has_content(&self.named.path)? {
            return Ok(Seen::Other);
        }
        if self.was_plain
            && let Some(old) = identity(media, self.named.folder, &plain)?
            && (old == found || has_content(&plain)?)
        {
            return Ok(Seen::HasPlainName(old));
        }
        Ok(Seen::Right(found))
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
    ) -> Result<Option<(NotedMove, Option<Identity>)>, String> {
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
            (NewName::Same, _) => return Ok(None),
            (NewName::None(error), _) => return Err(reasons(&error)),
            (NewName::Free(name), Seen::Right(_)) => name,
            (_, Seen::Missing | Seen::HasPlainName(_)) => {
                return Err(format!("the file {from} is missing"));
            }
            (_, Seen::Lost) => {
                return Err(format!(
                    "the start of the server has not found the right file at {from}"
                ));
            }
            (_, Seen::Other) => {
                return Err(format!("{from} is not the file of this document"));
            }
            (_, Seen::Unknown(error)) => return Err(reasons(error)),
        };
        if is_of_others(&self.named.path) {
            return Err(format!("something else has the name {from} too"));
        }
        let (identity, new_identity, was_there) = match self.seen {
            Seen::HasPlainName(found) => (found.as_str().to_owned(), Some(found), true),
            Seen::Right(found) => (found.as_str().to_owned(), None, false),
            _ => unreachable!("every other file has returned an error"),
        };
        let file = NotedMove {
            version: self.named.version,
            part: self.part,
            from: self.named.path,
            to,
            identity,
            checksum: self.checksum,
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
        /// For the files that Depaper has not seen at their new places.
        identities: Vec<(Part, Identity)>,
        /// Whether paperless-ngx still needs one of the old names. Then each
        /// file must have both.
        needs_both: bool,
    },
    Keep(String),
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
