//! The stored files that make a file of a user superfluous.

use std::collections::HashSet;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_storage::{Error as StorageError, Folder, MediaStore, SourceFolder};

use super::duplicate::{self, Match};
use crate::Error;

/// The files of the archive with one content, by the records of the documents.
///
/// A mistake in the settings can lead the consumption folder to the files of the
/// archive. Then the file that seems superfluous is one of these.
#[derive(Debug)]
pub(super) struct Copies {
    media: MediaStore,
    places: Vec<(Folder, String)>,
    scan_checksum: Option<String>,
    /// More names of the same files, see [`Match::other_names`].
    other_names: Vec<(Folder, String)>,
}

impl Copies {
    pub fn new(media: &MediaStore, found: &[Match]) -> Self {
        Self {
            media: media.clone(),
            places: found.iter().filter_map(Match::place).collect(),
            scan_checksum: None,
            other_names: found.iter().flat_map(Match::other_names).collect(),
        }
    }

    pub async fn find(
        connection: &mut Connection,
        media: &MediaStore,
        checksum: &str,
    ) -> Result<Self, Error> {
        let found = duplicate::find(connection, checksum).await?;
        let mut copies = Self::new(media, &found);
        let scans = Query::select()
            .column(Alias::new("storage_id"))
            .from(Alias::new("depaper_scan_sources"))
            .and_where(Expr::col(Alias::new("checksum")).eq(checksum))
            .take();
        let keys: Vec<(String,)> = connection.fetch_all(&scans).await?;
        if !keys.is_empty() {
            copies.scan_checksum = Some(checksum.to_owned());
            copies
                .places
                .extend(keys.into_iter().map(|(key,)| (Folder::ScanSources, key)));
        }
        Ok(copies)
    }

    /// Without the documents that have lost their file already.
    pub fn only_present(&self) -> Self {
        let is_there =
            |(folder, name): &&(Folder, String)| self.media.open_file(*folder, name).is_ok();
        Self {
            media: self.media.clone(),
            places: self.places.iter().filter(is_there).cloned().collect(),
            scan_checksum: self.scan_checksum.clone(),
            other_names: self.other_names.iter().filter(is_there).cloned().collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    /// Whether there is one, and none of them is missing. This opens each file,
    /// because a share can remember a name for some time.
    pub fn are_there(&self) -> bool {
        let mut places = self.places.iter();
        let is_there = |(folder, name): &(Folder, String)| match (folder, &self.scan_checksum) {
            (Folder::ScanSources, Some(checksum)) => {
                self.media.open_verified(*folder, name, checksum)
            }
            _ => self.media.open_file(*folder, name),
        };
        !self.is_empty() && places.all(|place| is_there(place).is_ok())
    }

    /// Whether one of them is in this folder of a user, under any of its names. This is
    /// still needed beside `Apart`, see `Imports::refuse_own_file`.
    pub fn are_in(&self, folder: &SourceFolder) -> Result<bool, StorageError> {
        let mut seen = HashSet::new();
        for (kind, name) in self.places.iter().chain(&self.other_names) {
            let parent = name.rsplit_once('/').map_or("", |(parent, _)| parent);
            if seen.insert((*kind, parent)) && self.media.is_beside(*kind, name, folder)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
