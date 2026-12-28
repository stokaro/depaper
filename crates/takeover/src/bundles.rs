//! Verify snapshots from an old installation before the server can answer.
//! A foreign key can have erased a member while its bytes stayed in the ZIP.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::File;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use depaper_database::sea_query::{
    Alias, Expr, ExprTrait, Query, SelectStatement, UpdateStatement,
};
use depaper_database::{Connection, Database, FromRow, Transaction};
use depaper_storage::{Folder, MediaStore, SourceFolder, StoredFile, free_space};
use tempfile::Builder;

use crate::{Error, Places, Writer};

const BUNDLES: &str = "depaper_share_link_bundles";
const MEMBERS: &str = "depaper_share_link_bundle_documents";
const FILES: &str = "depaper_document_files";

pub(super) const MISSING: &str = r#"{"exception_type":"MissingBundleMember"}"#;
const QUARANTINED: &str = r#"{"exception_type":"QuarantinedBundle"}"#;

#[derive(FromRow)]
struct Snapshot {
    id: i64,
    file_path: Option<String>,
    status: String,
    file_version: String,
    size_bytes: Option<i64>,
    last_error: Option<String>,
}

/// The setup lock covers both a first takeover and the upgrade of an
/// installation that took over before checksums were recorded.
pub(super) async fn check(
    places: &Places,
    database: &Database,
    mut writer: Option<&mut Writer<'_>>,
) -> Result<(), Error> {
    let query = snapshots();
    let snapshots: Vec<Snapshot> = database.writer().await?.fetch_all(&query).await?;
    for snapshot in snapshots {
        let mut connection = database.writer().await?;
        let known = members(&mut connection, &snapshot).await?;
        drop(connection);
        let update = verify(
            snapshot,
            known,
            &places.media_directory,
            &places.data_directory,
        )
        .await?;
        if let Some(writer) = writer.as_deref_mut() {
            writer
                .change(async |transaction, _| {
                    transaction.execute(&update).await?;
                    Ok(())
                })
                .await?;
        } else {
            let mut transaction = database.begin().await?;
            transaction.execute(&update).await?;
            transaction.commit().await?;
        }
    }
    Ok(())
}

/// Check only the bundles of this export, while the import transaction
/// still owns the records and their members.
pub async fn verify_restored_bundles(
    transaction: &mut Transaction,
    ids: &[i64],
    directory: &Path,
    data: &Path,
) -> Result<(), Error> {
    if ids.is_empty() {
        return Ok(());
    }
    let mut query = snapshots();
    query.and_where(
        transaction
            .system()
            .id_in_set(Expr::col(Alias::new("id")), ids),
    );
    let snapshots: Vec<Snapshot> = transaction.fetch_all(&query).await?;
    for snapshot in snapshots {
        let known = members(transaction, &snapshot).await?;
        let update = verify(snapshot, known, directory, data).await?;
        transaction.execute(&update).await?;
    }
    Ok(())
}

fn unverified() -> Expr {
    let col = |name| Expr::col(Alias::new(name));

    col("status")
        .is_in(["ready", "pending", "processing"])
        .and(col("packing").eq(0))
        .and(col("file_checksum").is_null())
}

fn snapshots() -> SelectStatement {
    Query::select()
        .columns(
            [
                "id",
                "file_path",
                "status",
                "file_version",
                "size_bytes",
                "last_error",
            ]
            .map(Alias::new),
        )
        .from(Alias::new(BUNDLES))
        .and_where(unverified())
        .take()
}

async fn verify(
    snapshot: Snapshot,
    known: Positions,
    directory: &Path,
    data: &Path,
) -> Result<UpdateStatement, Error> {
    let col = |name| Expr::col(Alias::new(name));
    let id = snapshot.id;
    let media = MediaStore::find(directory)?;
    let data = data.to_owned();
    let path = snapshot.file_path.clone();
    let status = snapshot.status.clone();
    let checked = tokio::task::spawn_blocking(move || snapshot.inspect(&media, &data, known))
        .await
        .expect("checking an archive does not panic")
        .map_err(|source| Error::Quarantine { id, source })?;
    let mut update = Query::update();
    update
        .table(Alias::new(BUNDLES))
        .and_where(unverified())
        .and_where(col("id").eq(id))
        .and_where(col("status").eq(status))
        .and_where(match path {
            Some(path) => col("file_path").eq(path),
            None => col("file_path").is_null(),
        });
    if let Some((verified, files)) = checked {
        update
            .value(Alias::new("file_checksum"), verified.sha256)
            .value(
                Alias::new("packed_files"),
                serde_json::json!(files).to_string(),
            );
    } else {
        update
            .value(Alias::new("status"), "failed")
            .value(Alias::new("file_path"), Option::<String>::None)
            .value(Alias::new("built_at"), Option::<i64>::None)
            .value(Alias::new("size_bytes"), Option::<i64>::None)
            .value(Alias::new("last_error"), QUARANTINED);
        tracing::warn!(
            "blocked share link bundle {id}: its ZIP was missing or could not be verified against the remaining documents. Review the documents and rebuild the bundle to reopen the address"
        );
    }
    Ok(update)
}

// The latest version can have changed since packing. An explicit version
// permits only that file. A rebuild while a document was in the trash can
// legitimately contain fewer files than the current membership.
#[derive(Default)]
struct Positions {
    slots: BTreeMap<String, BTreeSet<i32>>,
    versions: BTreeMap<String, BTreeSet<i64>>,
}

impl Positions {
    fn add(&mut self, checksum: String, position: i32, version: i64) {
        self.slots
            .entry(checksum.clone())
            .or_default()
            .insert(position);
        self.versions.entry(checksum).or_default().insert(version);
    }
}

async fn members(connection: &mut Connection, snapshot: &Snapshot) -> Result<Positions, Error> {
    let member = |name| Expr::col((Alias::new(MEMBERS), Alias::new(name)));
    let file = |name| Expr::col((Alias::new(FILES), Alias::new(name)));
    let query = Query::select()
        .expr(member("position"))
        .expr(file("id"))
        .expr(file("checksum"))
        .expr(file("archive_checksum"))
        .from(Alias::new(MEMBERS))
        .inner_join(
            Alias::new(FILES),
            member("document_id").eq(file("document_id")),
        )
        .and_where(member("bundle_id").eq(snapshot.id))
        .and_where(
            member("file_id")
                .is_null()
                .or(member("file_id").eq(file("id"))),
        )
        .take();
    let rows: Vec<(i32, i64, String, Option<String>)> = connection.fetch_all(&query).await?;
    let mut known = Positions::default();
    for (position, version, original, archive) in rows {
        known.add(original, position, version);
        if snapshot.file_version == "archive"
            && let Some(checksum) = archive
        {
            known.add(checksum, position, version);
        }
    }
    Ok(known)
}

impl Snapshot {
    fn inspect(
        &self,
        media: &MediaStore,
        data: &Path,
        known: Positions,
    ) -> io::Result<Option<(StoredFile, BTreeSet<i64>)>> {
        let Some(path) = &self.file_path else {
            return Ok(None);
        };
        let Ok(mut source) = media.open_file(Folder::ShareLinkBundles, path) else {
            return Ok(None);
        };
        // Keep the same reserve as the document importer. Read only the
        // measured length so a growing source cannot fill the volume.
        let size = source.metadata()?.len();
        let free = free_space(data).map_err(io::Error::other)?;
        if free < size.saturating_add(512 << 20) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let mut private = Builder::new().prefix(".depaper-check-").tempfile_in(data)?;
        let stored = StoredFile::copy_from(&mut io::Read::take(&mut source, size), &mut private)?;
        if stored.size != size || source.metadata()?.len() != size {
            return Err(io::Error::other("the old ZIP changed while reading it"));
        }
        if self.status == "ready"
            && self.last_error.as_deref() != Some(MISSING)
            && self
                .size_bytes
                .is_none_or(|size| u64::try_from(size) == Ok(stored.size))
            && matches!(self.file_version.as_str(), "original" | "archive")
            && let Some(files) = matches_members(private.path(), &known)
        {
            return Ok(Some((stored, files)));
        }
        // A crash before committing the database can repeat the takeover.
        // Never overwrite an existing file or follow a link at this name.
        let name = format!(
            "depaper-quarantine-bundle-{}-{}.zip",
            self.id, stored.sha256
        );
        private.as_file().sync_all()?;
        if let Err(failure) = private.persist_noclobber(data.join(&name)) {
            if failure.error.kind() != io::ErrorKind::AlreadyExists {
                return Err(failure.error);
            }
            let folder = SourceFolder::open(data, Path::new(""))?;
            let mut existing = folder.open_file(name.as_ref())?;
            if existing.metadata()?.permissions().mode() & 0o077 != 0
                || StoredFile::copy_from(&mut existing, &mut io::sink())? != stored
            {
                return Err(io::Error::other("the private copy cannot be verified"));
            }
        }
        File::open(data)?.sync_all()?;
        Ok(None)
    }
}

fn matches_members(path: &Path, known: &Positions) -> Option<BTreeSet<i64>> {
    let members: BTreeSet<_> = known.slots.values().flatten().collect();
    let checksums = depaper_archive::member_checksums(path, members.len())?;
    let mut candidates = Vec::new();
    let mut files = BTreeSet::new();
    for checksum in checksums {
        candidates.push(known.slots.get(&checksum)?);
        // Equal bytes can have several origins. Keep all possible file IDs
        // so their permanent removal cannot leave a stale download.
        files.extend(known.versions.get(&checksum)?);
    }
    distinct(&candidates).then_some(files)
}

/// Assign each ZIP entry to a different position. If the first choice
/// was needed by another file, move it along a path to a free position.
/// Use an explicit queue so a large archive cannot exhaust the stack.
fn distinct(candidates: &[&BTreeSet<i32>]) -> bool {
    let mut taken: BTreeMap<i32, usize> = BTreeMap::new();
    for start in 0..candidates.len() {
        let mut queue = VecDeque::from([start]);
        let mut reached = BTreeMap::new();
        let mut free = None;
        while let Some(entry) = queue.pop_front() {
            for &slot in candidates[entry] {
                let Some(&next) = taken.get(&slot) else {
                    free = Some((entry, slot));
                    break;
                };
                if let std::collections::btree_map::Entry::Vacant(step) = reached.entry(next) {
                    step.insert((entry, slot));
                    queue.push_back(next);
                }
            }
            if free.is_some() {
                break;
            }
        }
        let Some((mut entry, mut slot)) = free else {
            return false;
        };
        loop {
            taken.insert(slot, entry);
            if entry == start {
                break;
            }
            (entry, slot) = reached[&entry];
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_copies_can_require_a_different_assignment() {
        let first = BTreeSet::from([0, 1]);
        let second = BTreeSet::from([0, 2]);
        assert!(distinct(&[&first, &second, &second]));
        assert!(!distinct(&[&first, &first, &first]));
    }
}
