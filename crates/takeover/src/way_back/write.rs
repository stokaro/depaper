//! Writes what a look at the files has found.

use std::collections::HashSet;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, OnConflict, Query};
use depaper_database::{Connection, Database, Transaction};
use depaper_storage::{Folder, MediaStore, default_name, extension};

use super::STEP;
use super::disk::{Check, Found};
use super::versions::{FILES, IDENTITIES, Part, names};
use crate::Error;

/// The columns of the original and of the archive file.
const PATHS: [&str; 2] = ["original_path", "archive_path"];
const OLD_PATHS: [&str; 2] = ["old_original_path", "old_archive_path"];

/// A version whose place another one gets.
#[derive(sqlx::FromRow)]
struct Holder {
    id: i64,
    mime_type: String,
    path: String,
    lost_files: Option<String>,
}

impl Check {
    fn id(&self) -> i64 {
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
            }) => moved_to.is_some() || identity.is_some() || checksum.is_some(),
            _ => false,
        };
        self.is_lost() != self.stored.version.is_lost || self.results.iter().any(is_new)
    }

    /// Whether this look has lost a file that nobody has ever noted.
    pub fn has_unknown_loss(&self) -> bool {
        let lost = self.results.iter().zip(self.stored.version.is_lost);
        lost.into_iter().any(|(result, was_lost)| {
            !was_lost
                && matches!(
                    result,
                    Some(Found::Lost {
                        is_unknown: true,
                        ..
                    })
                )
        })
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
    }
    transaction.commit().await?;
    Ok(())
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
    let column = || Alias::new(PATHS[part as usize]);
    let moved = checks.iter().filter_map(|check| {
        let path = check.moved_to(part)?;
        Some((check.id(), path))
    });
    let moved: Vec<_> = moved.collect();
    for step in moved.chunks(STEP) {
        let clear = Query::update()
            .table(Alias::new(FILES))
            .value(column(), None::<String>)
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
            .value(column(), place)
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
            .and_where(Expr::col(Alias::new(PATHS[part as usize])).eq(name.as_str()))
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
            change.value(Alias::new(PATHS[part as usize]), path);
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
    // The log names a loss until the administrator knows it. One that is only
    // about missing notes has a message of its own.
    let was_lost = check.stored.version.is_lost;
    let new = Part::ALL.map(|part| lost[part as usize] && !was_lost[part as usize]);
    let is_unknown = |part: &Part| {
        let result = &check.results[*part as usize];
        matches!(
            result,
            Some(Found::Lost {
                is_unknown: true,
                ..
            })
        )
    };
    let mut new = Part::ALL.into_iter().filter(|part| new[*part as usize]);
    let only_unknown = new.clone().all(|part| is_unknown(&part));
    if !lost.contains(&true) || !only_unknown {
        change.value(Alias::new("loss_is_known"), false);
    } else if new.next().is_some() && !was_lost.contains(&true) {
        change.value(Alias::new("loss_is_known"), true);
    }
    change.and_where(Expr::col(Alias::new("id")).eq(id));
    connection.execute(&change).await?;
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
