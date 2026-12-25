//! Writes what a look at the files has found.

use std::collections::{BTreeMap, HashMap, HashSet};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, OnConflict, Query};
use depaper_database::{Connection, Database, PathColumn, Transaction, path_key};
use depaper_storage::{Folder, MediaStore, default_name, extension};

use super::STEP;
use super::disk::{Check, Found};
use super::versions::{FILES, IDENTITIES, MOVES, OldName, OtherNames, Part, names};
use crate::Error;

/// The columns of the original and of the archive file.
const PATHS: [PathColumn; 2] = PathColumn::ALL;
const OLD_PATHS: [&str; 2] = ["old_original_path", "old_archive_path"];
const CHECKSUMS: [&str; 2] = ["checksum", "archive_checksum"];

/// A version whose place another one gets.
#[derive(sqlx::FromRow)]
struct Holder {
    id: i64,
    mime_type: String,
    path: String,
    lost_files: Option<String>,
}

impl Check {
    pub fn id(&self) -> i64 {
        self.stored.version.id
    }

    pub fn is_lost(&self) -> [bool; 3] {
        let lost = |part| matches!(self.results[part as usize], Some(Found::Lost { .. }));
        Part::ALL.map(lost)
    }

    /// The new place of a file.
    fn moved_to(&self, part: Part) -> Option<&str> {
        match &self.results[part as usize] {
            Some(Found::There { moved_to, .. }) => moved_to.as_deref(),
            _ => None,
        }
    }

    pub fn has_moved(&self) -> bool {
        let mut parts = Part::WITH_PATH.into_iter();
        parts.any(|part| self.moved_to(part).is_some())
    }

    /// Whether the database needs a change.
    pub fn is_news(&self) -> bool {
        let is_new = |result: &Option<Found>| match result {
            Some(Found::There {
                moved_to,
                identity,
                checksum,
                other_name,
                ..
            }) => {
                moved_to.is_some()
                    || identity.is_some()
                    || checksum.is_some()
                    || other_name.is_some()
            }
            _ => false,
        };
        self.is_lost() != self.stored.version.is_lost || self.results.iter().any(is_new)
    }

    /// The new place of a file that only its content tells.
    fn copied_to(&self, part: Part) -> Option<&str> {
        match &self.results[part as usize] {
            Some(Found::There { is_copy: true, .. }) => self.moved_to(part),
            _ => None,
        }
    }

    fn identity(&self, part: Part) -> Option<&str> {
        let slot = part as usize;
        let found = match &self.results[slot] {
            Some(Found::There { identity, .. }) => identity.as_ref(),
            _ => None,
        };
        let identity = found.or(self.stored.identities[slot].as_ref());
        identity.map(|identity| identity.as_str())
    }

    /// The names of files with two names that are not their paths now, and that
    /// nobody has noted.
    fn new_old_names(&self) -> impl Iterator<Item = OldName> {
        Part::WITH_PATH.into_iter().filter_map(|part| {
            let Some(Found::There { other_name, .. }) = &self.results[part as usize] else {
                return None;
            };
            Some(OldName {
                version: self.id(),
                part: part.name().into(),
                path: other_name.clone()?,
            })
        })
    }

    /// The checksum that nobody had before.
    fn new_checksum(&self, part: Part) -> Option<&str> {
        match &self.results[part as usize] {
            Some(Found::There { checksum, .. }) => checksum.as_deref(),
            _ => None,
        }
    }
}

/// Writes one part of the results. A start that ends before the next one goes
/// on behind it, because a noted file needs no second look at its content.
pub async fn write(database: &Database, media: &MediaStore, checks: &[Check]) -> Result<(), Error> {
    if checks.is_empty() {
        return Ok(());
    }
    let mut transaction = database.begin().await?;
    let mut given_up = HashSet::new();
    for part in Part::WITH_PATH {
        for id in make_room(&mut transaction, media, part, checks).await? {
            given_up.insert((id, part));
        }
    }
    for check in checks {
        write_version(&mut transaction, check, &given_up).await?;
    }
    for step in checks.chunks(STEP) {
        write_notes(&mut transaction, step, &given_up).await?;
        write_old_names(&mut transaction, step).await?;
    }
    transaction.commit().await?;
    Ok(())
}

/// Two documents can have the same content, and the old database can be older or
/// newer than the files. So a new place counts only if no other document has its
/// right file there, or if the file system says that it is the known file. The
/// caller has to look again for a file that does not get its new place.
///
/// The result says whether there is such a file.
pub async fn leave_held_places(database: &Database, checks: &mut [Check]) -> Result<bool, Error> {
    let mut has_changed = false;
    for part in Part::WITH_PATH {
        let slot = part as usize;
        let copied: HashMap<_, _> = checks
            .iter()
            .enumerate()
            .filter_map(|(index, check)| Some((check.copied_to(part)?.to_owned(), index)))
            .collect();
        if copied.is_empty() {
            continue;
        }
        let paths: Vec<_> = copied.keys().collect();
        let mut holders: Vec<(String, Option<String>)> = Vec::new();
        for step in paths.chunks(STEP) {
            let find = Query::select()
                .columns([PATHS[slot].name(), CHECKSUMS[slot]].map(Alias::new))
                .from(Alias::new(FILES))
                .and_where(Expr::col(Alias::new(PATHS[slot].name())).is_in(step.iter().copied()))
                .take();
            holders.extend(database.connection().await?.fetch_all(&find).await?);
        }
        for (path, checksum) in holders {
            let check = &mut checks[copied[&path]];
            // The new place has the content of this version.
            if checksum == check.stored.checksums[slot] {
                check.held[slot] = check.hints[slot].take();
                check.results[slot] = None;
                has_changed = true;
            }
        }
    }
    Ok(has_changed)
}

/// A path can be in the database once. Two files can have changed their places,
/// and a document whose place another one gets has no file there anymore. The
/// result has the numbers of the latter.
async fn make_room(
    transaction: &mut Transaction,
    media: &MediaStore,
    part: Part,
    checks: &[Check],
) -> Result<Vec<i64>, Error> {
    let path = PATHS[part as usize];
    let column = || Alias::new(path.name());
    let values = |to: Option<&str>| {
        let values = path.values(to).into_iter();
        values.map(|(name, value)| (Alias::new(name), Expr::from(value)))
    };
    let moved = checks.iter().filter_map(|check| {
        let path = check.moved_to(part)?;
        Some((check.id(), path))
    });
    let moved: Vec<_> = moved.collect();
    for step in moved.chunks(STEP) {
        let clear = Query::update()
            .table(Alias::new(FILES))
            .values(values(None))
            .and_where(Expr::col(Alias::new("id")).is_in(step.iter().map(|(id, _)| *id)))
            .take();
        transaction.execute(&clear).await?;
    }
    let mut holders: Vec<Holder> = Vec::new();
    for step in moved.chunks(STEP) {
        let find = Query::select()
            .columns(["id", "mime_type", "lost_files"].map(Alias::new))
            .expr_as(Expr::col(column()), Alias::new("path"))
            .from(Alias::new(FILES))
            .and_where(Expr::col(column()).is_in(step.iter().map(|(_, path)| *path)))
            .take();
        holders.extend(transaction.fetch_all(&find).await?);
    }
    for holder in &holders {
        let place = free_place(transaction, media, part, holder).await?;
        let lost = holder.lost_files.as_deref().unwrap_or_default();
        let lost = Part::ALL.map(|other| {
            let mut lost = lost.split(',');
            other == part || lost.any(|name| name == other.name())
        });
        let change = Query::update()
            .table(Alias::new(FILES))
            .values(values(Some(&place)))
            .value(Alias::new("lost_files"), names(lost))
            .value(Alias::new("loss_is_known"), false)
            .and_where(Expr::col(Alias::new("id")).eq(holder.id))
            .take();
        transaction.execute(&change).await?;
        let old = OLD_PATHS[part as usize];
        let update = OnConflict::column(Alias::new("file_id"))
            .update_column(Alias::new(old))
            .to_owned();
        let note = Query::insert()
            .into_table(Alias::new(IDENTITIES))
            .columns(["file_id", old].map(Alias::new))
            .values_panic([holder.id.into(), holder.path.as_str().into()])
            .on_conflict(update)
            .take();
        transaction.execute(&note).await?;
    }
    Ok(holders.into_iter().map(|holder| holder.id).collect())
}

/// Where an administrator can put a lost file back, if its old place belongs to
/// another document now: the usual name for its number, or a similar one.
async fn free_place(
    connection: &mut Connection,
    media: &MediaStore,
    part: Part,
    holder: &Holder,
) -> Result<String, Error> {
    let (folder, extension) = match part {
        Part::Archive => (Folder::ArchiveFiles, ".pdf".into()),
        _ => (Folder::Originals, extension(&holder.mime_type, false)),
    };
    let mut name = default_name(holder.id, &extension);
    for number in 1.. {
        let find = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(FILES))
            .and_where(Expr::col(Alias::new(PATHS[part as usize].key())).eq(path_key(&name)))
            .take();
        let is_used = connection.fetch_optional::<(i64,)>(&find).await?.is_some();
        if !is_used && media.identity(folder, &name).is_none() {
            break;
        }
        name = default_name(holder.id, &format!("_{number:02}{extension}"));
    }
    Ok(name)
}

async fn write_version(
    connection: &mut Connection,
    check: &Check,
    given_up: &HashSet<(i64, Part)>,
) -> Result<(), Error> {
    let id = check.id();
    let mut change = Query::update();
    change.table(Alias::new(FILES));
    for part in Part::WITH_PATH {
        if let Some(path) = check.moved_to(part) {
            let values = PATHS[part as usize].values(Some(path)).into_iter();
            change.values(values.map(|(name, value)| (Alias::new(name), value.into())));
        }
    }
    if check.has_moved() {
        change.value(Alias::new("has_followed_path"), true);
    }
    if let Some(checksum) = check.new_checksum(Part::Archive) {
        change.value(Alias::new("archive_checksum"), checksum);
    }
    let mut lost = check.is_lost();
    for part in Part::ALL {
        lost[part as usize] |= given_up.contains(&(id, part));
    }
    change.value(Alias::new("lost_files"), names(lost));
    // The log names a loss until the administrator knows it.
    let was_lost = check.stored.version.is_lost;
    let mut parts = lost.iter().zip(was_lost);
    if parts.any(|(is_lost, was_lost)| *is_lost && !was_lost) || !lost.contains(&true) {
        change.value(Alias::new("loss_is_known"), false);
    }
    change.and_where(Expr::col(Alias::new("id")).eq(id));
    connection.execute(&change).await?;
    Ok(())
}

/// Adds the names that a file has beside its path to those that Depaper has left
/// to paperless-ngx: a new one of that program, or the former one of Depaper.
/// Without the old data, nobody needs them anymore, and the server removes them.
async fn write_old_names(connection: &mut Connection, checks: &[Check]) -> Result<(), Error> {
    let mut new: BTreeMap<i64, Vec<OldName>> = BTreeMap::new();
    for check in checks {
        for name in check.new_old_names() {
            let document = check.stored.version.document_id;
            new.entry(document).or_default().push(name);
        }
    }
    if new.is_empty() {
        return Ok(());
    }
    let documents: Vec<_> = new.keys().copied().collect();
    let mut old = OtherNames::read(connection, &documents).await?;
    let update = OnConflict::column(Alias::new("document_id"))
        .update_column(Alias::new("old_names"))
        .to_owned();
    let mut write = Query::insert()
        .into_table(Alias::new(MOVES))
        .columns(["document_id", "waits", "old_names"].map(Alias::new))
        .on_conflict(update)
        .take();
    for (document, new) in new {
        let mut names = old.remove(&document).unwrap_or_default().old;
        names.extend(new);
        let names = serde_json::to_string(&names).expect("names are JSON");
        write.values_panic([document.into(), false.into(), names.into()]);
    }
    connection.execute(&write).await?;
    Ok(())
}

async fn write_notes(
    connection: &mut Connection,
    checks: &[Check],
    given_up: &HashSet<(i64, Part)>,
) -> Result<(), Error> {
    let columns = ["original", "archive", "thumbnail", "thumbnail_checksum"].map(Alias::new);
    let update = OnConflict::column(Alias::new("file_id"))
        .update_columns(columns.clone())
        .to_owned();
    let mut note = Query::insert();
    note.into_table(Alias::new(IDENTITIES))
        .columns([Alias::new("file_id")].into_iter().chain(columns))
        .on_conflict(update);
    for check in checks {
        let [original, archive, thumbnail] = Part::ALL.map(|part| check.identity(part));
        let known = check.stored.checksums[Part::Thumbnail as usize].as_deref();
        note.values_panic([
            check.id().into(),
            original.into(),
            archive.into(),
            thumbnail.into(),
            check.new_checksum(Part::Thumbnail).or(known).into(),
        ]);
    }
    connection.execute(&note).await?;
    for part in Part::WITH_PATH {
        let slot = part as usize;
        let found = checks.iter().filter(|check| {
            check.stored.old_paths[slot].is_some()
                && matches!(check.results[slot], Some(Found::There { .. }))
                && !given_up.contains(&(check.id(), part))
        });
        let found: Vec<_> = found.map(Check::id).collect();
        if !found.is_empty() {
            let clear = Query::update()
                .table(Alias::new(IDENTITIES))
                .value(Alias::new(OLD_PATHS[slot]), None::<String>)
                .and_where(Expr::col(Alias::new("file_id")).is_in(found))
                .take();
            connection.execute(&clear).await?;
        }
    }
    Ok(())
}
