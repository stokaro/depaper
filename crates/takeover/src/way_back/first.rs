//! The notes about the files at the end of a takeover. At this moment, the media
//! folder and the old database belong together, so what is there is right.

use std::sync::Arc;

use depaper_database::counted;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_storage::MediaStore;

use super::disk::{Content, Progress};
use super::versions::{FILES, IDENTITIES, Part, Stored, Version, names};
use super::{INSTALLATION, STEP, blocking};
use crate::portion::{Portion, Writer};
use crate::{Error, Places};

/// What a takeover finds beside the notes.
#[derive(Default)]
struct Rest {
    /// The checksums of archive files that had none.
    checksums: Vec<(i64, String)>,
    /// The old installation has lost them before, so this is no news.
    lost: Vec<(i64, String)>,
}

/// Writes down which files the documents have. It reads all files without a
/// checksum: the thumbnails, and archive files of old installations.
pub async fn note_files(places: &Places, writer: &mut Writer<'_>, seen: &str) -> Result<(), Error> {
    let media = Arc::new(MediaStore::find(&places.media_directory)?);
    let versions = Version::read(&places.database, false).await?;
    let files = versions.iter().flat_map(|it| it.paths.iter().flatten());
    let files = files.count();
    tracing::info!(
        "Depaper notes what the {} are, and reads the thumbnails for it",
        counted(files, "file")
    );
    let mut progress = Progress::new(files);
    for step in versions.chunks(STEP) {
        let ids: Vec<_> = step.iter().map(|version| version.id).collect();
        let stored = writer.change(async |transaction, _| Stored::read(transaction, &ids).await);
        let stored = stored.await?;
        let media = Arc::clone(&media);
        let (portion, rest);
        (portion, rest, progress) = blocking(move || {
            let mut portion = Portion::default();
            let mut rest = Rest::default();
            for stored in stored.into_values() {
                look(&stored, &media, &mut portion, &mut rest, &mut progress);
            }
            (portion, rest, progress)
        })
        .await;
        writer.write(portion).await?;
        write_rest(writer, rest).await?;
    }
    let seen = Query::update()
        .table(Alias::new(INSTALLATION))
        .value(Alias::new("old_installation_seen"), seen)
        .take();
    writer
        .change(async |transaction, _| {
            transaction.execute(&seen).await?;
            Ok(())
        })
        .await
}

fn look(
    stored: &Stored,
    media: &MediaStore,
    portion: &mut Portion,
    rest: &mut Rest,
    progress: &mut Progress,
) {
    let id = stored.version.id;
    let mut checksum = None;
    let mut lost = [false; 3];
    let identities = Part::ALL.map(|part| {
        let slot = part as usize;
        let path = stored.version.paths[slot].as_ref()?;
        progress.count();
        let found = if stored.checksums[slot].is_some() {
            media.identity(stored.version.folder(part), path)
        } else {
            match Content::read(media, stored, part, path) {
                Content::Read(identity, content) if part == Part::Archive => {
                    rest.checksums.push((id, content));
                    Some(identity)
                }
                Content::Read(identity, content) => {
                    checksum = Some(content);
                    Some(identity)
                }
                Content::Missing | Content::Other => None,
            }
        };
        lost[slot] = found.is_none();
        found.map(|identity| identity.as_str().to_owned())
    });
    if let Some(lost) = names(lost) {
        rest.lost.push((id, lost));
    }
    let [original, archive, thumbnail] = identities;
    portion.add(
        IDENTITIES,
        [
            ("file_id", id.into()),
            ("original", original.into()),
            ("archive", archive.into()),
            ("thumbnail", thumbnail.into()),
            ("thumbnail_checksum", checksum.into()),
        ],
    );
}

async fn write_rest(writer: &mut Writer<'_>, rest: Rest) -> Result<(), Error> {
    if rest.checksums.is_empty() && rest.lost.is_empty() {
        return Ok(());
    }
    let checksums = rest.checksums.into_iter().map(|(id, checksum)| {
        let mut change = Query::update();
        change.value(Alias::new("archive_checksum"), checksum);
        (id, change)
    });
    let lost = rest.lost.into_iter().map(|(id, lost)| {
        let mut change = Query::update();
        change
            .value(Alias::new("lost_files"), lost)
            .value(Alias::new("loss_is_known"), true);
        (id, change)
    });
    writer
        .change(async |transaction, _| {
            for (id, mut change) in checksums.chain(lost) {
                change
                    .table(Alias::new(FILES))
                    .and_where(Expr::col(Alias::new("id")).eq(id));
                transaction.execute(&change).await?;
            }
            Ok(())
        })
        .await
}
