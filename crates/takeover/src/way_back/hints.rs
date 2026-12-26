//! What the old database says about the files of Depaper: where one of them can
//! be now. It never proves that a file is the right one, because it can be
//! newer or older than the media folder, or belong to another one.

use depaper_database::Snapshot;
use depaper_storage::{default_name, extension};
use futures_util::TryStreamExt;

use super::versions::{Part, Version};
use crate::Error;
use crate::old::{Kind, expression};

/// Another place for the original and for the archive file of one version.
pub type Hints = [Option<String>; 2];

/// What tells the documents that paperless-ngx has added since the takeover.
pub struct TakenOver {
    pub began_at: i64,
    /// The highest number of the old database at that time.
    pub last_number: i64,
}

pub struct OldDocuments {
    /// In the order of the versions.
    pub hints: Vec<Hints>,
    /// The numbers of the documents and versions that only the old database
    /// has, with the time when they were added.
    pub new: Vec<(i64, i64)>,
    /// The numbers of the versions from the takeover that the old database does
    /// not have anymore.
    pub gone: Vec<i64>,
}

/// The export of v3.6.3 cuts a time after its milliseconds.
pub fn milliseconds(microseconds: i64) -> i64 {
    microseconds.div_euclid(1000)
}

impl OldDocuments {
    /// Reads only columns that have an index. SQLite finds them there, and does
    /// not read the texts of all documents, which are in the same table.
    ///
    /// `versions` are all versions in the order of their numbers.
    pub async fn read(
        old: &mut Snapshot,
        versions: &[Version],
        takeover: &TakenOver,
    ) -> Result<Self, Error> {
        let find = |id: i64| versions.binary_search_by_key(&id, |version| version.id);
        // The same number alone does not say that it is the same document: a
        // new or a restored database gives it to another one.
        let mut is_same = vec![false; versions.len()];
        let mut new = Vec::new();
        let added = expression(old.system(), "added", Kind::Time);
        let sql = format!("SELECT CAST(id AS BIGINT), {added} FROM documents_document");
        let mut rows = old.rows::<(i64, i64)>(sql);
        while let Some((id, added)) = rows.try_next().await? {
            match find(id) {
                Ok(index) if milliseconds(versions[index].added_at) == milliseconds(added) => {
                    is_same[index] = true;
                }
                // Somebody deleted it in Depaper, or the takeover left it out,
                // because it was a version of nothing.
                Err(_) if id <= takeover.last_number && added < takeover.began_at => {}
                _ => new.push((id, added)),
            }
        }
        drop(rows);
        new.sort_unstable();
        let gone = versions.iter().zip(&is_same).filter(|(version, is_same)| {
            let is_old = version.id <= takeover.last_number && version.added_at < takeover.began_at;
            is_old && !**is_same
        });
        let gone = gone.map(|(version, _)| version.id).collect();

        let mut hints = vec![Hints::default(); versions.len()];
        let mut add = |part: Part, id: i64, path: String| {
            if let Some(index) = find(id).ok().filter(|index| is_same[*index])
                && versions[index].paths[part as usize].as_ref() != Some(&path)
            {
                hints[index][part as usize] = Some(path);
            }
        };
        for (part, column) in Part::WITH_PATH
            .into_iter()
            .zip(["filename", "archive_filename"])
        {
            let sql = format!(
                "SELECT CAST(id AS BIGINT), CAST({column} AS TEXT) FROM documents_document \
                 WHERE {column} IS NOT NULL"
            );
            let mut rows = old.rows::<(i64, String)>(sql);
            while let Some((id, path)) = rows.try_next().await? {
                add(part, id, path);
            }
        }
        let sql = "SELECT CAST(id AS BIGINT), CAST(mime_type AS TEXT) FROM documents_document \
                   WHERE filename IS NULL";
        let mut rows = old.rows::<(i64, String)>(sql.into());
        while let Some((id, media_type)) = rows.try_next().await? {
            let path = default_name(id, &extension(&media_type, false));
            add(Part::Original, id, path);
        }
        drop(rows);
        Ok(Self { hints, new, gone })
    }
}

/// The newest change in the old database. Together with the files of a running
/// paperless-ngx, it shows whether that program has worked since the last look.
pub async fn newest_change(old: &mut Snapshot) -> Result<String, Error> {
    let sql = "SELECT CAST(COUNT(*) AS BIGINT), CAST(COALESCE(MAX(id), 0) AS BIGINT) \
               FROM documents_document";
    let (count, highest) = old.all::<(i64, i64)>(sql.into()).await?[0];
    let sql = "SELECT COALESCE(CAST(MAX(modified) AS TEXT), '-') FROM documents_document";
    let (modified,) = old.all::<(String,)>(sql.into()).await?.swap_remove(0);
    Ok(format!("{count} {highest} {modified}"))
}
