//! The complete lists for the administrator.

use std::fmt::Write as _;

use depaper_database::{DatabaseSettings, Snapshot, System, counted, escaped};

use super::LastLook;
use super::hints::OldDocuments;
use super::removed::{old_names, only_in_depaper, waiting_bundles, waiting_files};
use super::versions::{FILES, IDENTITIES, IN_ORDER, IS_LOST, Part, Version};
use crate::check::{OldDatabase, place};
use crate::{Error, Places};

/// How many rows of the old database have secrets that Depaper encrypts, and what they
/// are.
const OLD_SECRETS: [(&str, &str, &str); 2] = [
    (
        "SELECT COUNT(*) FROM paperless_mail_mailaccount",
        "passwords",
        "mail account",
    ),
    (
        "SELECT COUNT(*) FROM documents_workflowaction AS action \
         LEFT JOIN documents_workflowactionwebhook AS webhook ON webhook.id = action.webhook_id \
         WHERE CAST(action.passwords AS TEXT) NOT IN ('null', '[]') \
         OR CAST(webhook.headers AS TEXT) NOT IN ('null', '{}')",
        "passwords and headers",
        "workflow action",
    ),
];

/// A version with files that are not there.
#[derive(sqlx::FromRow)]
pub struct Loss {
    pub id: i64,
    lost_files: String,
    has_archive_note: bool,
    has_thumbnail_note: bool,
    old_original_path: Option<String>,
    old_archive_path: Option<String>,
}

impl Loss {
    /// Whether Depaper has ever noted what one of the lost files is. Each
    /// original has a checksum.
    pub fn is_known(&self) -> bool {
        self.lost_files.split(',').any(|name| match name {
            "archive" => self.has_archive_note,
            "thumbnail" => self.has_thumbnail_note,
            _ => true,
        })
    }

    /// paperless-ngx deletes the thumbnail together with its document.
    pub fn is_only_thumbnail(&self) -> bool {
        self.lost_files == Part::Thumbnail.name()
    }

    pub async fn read(settings: &DatabaseSettings, only_news: bool) -> Result<Vec<Self>, Error> {
        let mut snapshot = Snapshot::open(settings).await?;
        let condition = match (only_news, snapshot.system()) {
            (false, _) => "",
            (true, System::Postgres) => "AND NOT loss_is_known",
            (true, _) => "AND loss_is_known = 0",
        };
        let sql = format!(
            "SELECT id, lost_files, old_original_path, old_archive_path, \
             COALESCE(archive_checksum, archive) IS NOT NULL AS has_archive_note, \
             COALESCE(thumbnail_checksum, thumbnail) IS NOT NULL AS has_thumbnail_note \
             FROM {FILES} LEFT JOIN {IDENTITIES} ON file_id = id \
             WHERE {IS_LOST} {condition} {IN_ORDER}"
        );
        Ok(snapshot.all(sql).await?)
    }
}

/// Every file that the last look did not find. After a takeover, also every
/// document that only the old database has.
pub async fn report(places: &Places, is_taken_over: bool) -> Result<String, Error> {
    let last = LastLook::read(&places.database).await?;
    if !is_taken_over && last.seen.is_none() {
        return Err(Error::NoTakeover);
    }
    let mut text = String::new();
    let lost = Version::read(&places.database, true).await?;
    let old_places = Loss::read(&places.database, false).await?;
    if lost.is_empty() {
        text.push_str("No file of a document is lost.\n");
    } else {
        text.push_str("These files are not at their places, or other files are there:\n");
    }
    for (version, old) in lost.iter().zip(old_places) {
        let old_paths = [old.old_original_path, old.old_archive_path, None];
        for (part, old_path) in Part::ALL.into_iter().zip(old_paths) {
            let Some(place) = version.place(part, &places.media_directory) else {
                continue;
            };
            if !version.is_lost[part as usize] {
                continue;
            }
            let _ = write!(text, "  {}: {place}", version.named(part));
            if let Some(old_path) = old_path {
                let folder = places.media_directory.join(version.folder(part).path());
                let old_path = escaped(folder.join(old_path).display());
                let _ = write!(
                    text,
                    ". It was {old_path} before another document got that place"
                );
            }
            text.push('\n');
        }
    }
    if !lost.is_empty() {
        text.push_str(
            "Put a copy at the place that is named first, and start Depaper again. It uses the \
             copy only if the content is the same.\n",
        );
    }

    for part in [
        waiting_files(&places.database, &places.media_directory).await?,
        old_names(&places.database, &places.media_directory).await?,
        waiting_bundles(&places.database).await?,
    ] {
        text.push_str(&part);
    }
    if !is_taken_over {
        return Ok(text);
    }
    let place = place(places);
    let Some(mut old) = OldDatabase::find(places).await? else {
        let _ = writeln!(text, "{place} has no data of paperless-ngx.");
        return Ok(text);
    };
    for (sql, what, noun) in OLD_SECRETS {
        let count: Vec<(i64,)> = old.snapshot.all(sql.into()).await?;
        if let [(count @ 1..,)] = count[..] {
            let _ = writeln!(
                text,
                "{place} still has the {what} of {} in clear text, and so does each backup of it. \
                 Depaper encrypts only its own copies.",
                counted(count, noun)
            );
        }
    }
    let versions = Version::read(&places.database, false).await?;
    let documents = OldDocuments::read(&mut old.snapshot, &versions, &last.takeover).await?;
    let gone = only_in_depaper(&places.database, &documents.gone).await?;
    if !gone.is_empty() {
        let _ = writeln!(
            text,
            "{place} does not have these documents and versions anymore. Depaper has given other \
             names to their files, so it still has them. If nobody should have them, delete them \
             in Depaper too, and empty the trash:"
        );
    }
    for version in gone {
        for part in Part::WITH_PATH {
            if let Some(place) = version.place(part, &places.media_directory) {
                let _ = writeln!(text, "  {}: {place}", version.named(part));
            }
        }
    }
    let new = documents.new;
    if new.is_empty() {
        let _ = writeln!(text, "{place} has no document that Depaper does not have.");
    } else {
        let _ = writeln!(
            text,
            "Only {place} has the documents and versions with these IDs:"
        );
    }
    for (id, _) in new {
        let _ = writeln!(text, "  {id}");
    }
    Ok(text)
}
