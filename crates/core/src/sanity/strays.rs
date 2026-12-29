//! Files in the media folder that belong to nothing.

use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};
use std::time::Duration;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_storage::{Folder, Found, FoundFile, Identity, MediaStore};
use tokio::time::sleep;

use super::{Interest, OtherProblem, Sanity};
use crate::document::holders::{OldNames, names_in_database};
use crate::import::blocking;
use crate::{Error, FilePlace, moves};

/// How many files one question to the database gets.
const AT_ONCE: usize = 200;

/// A logo is there for a moment before the database names it.
const PAUSE: Duration = Duration::from_secs(1);

/// The start of the path of a logo in the database and in the settings.
const LOGO: &str = "logo/";

/// The names that the database knows. Only a number for each is in the memory, so the names of a
/// million files need some megabytes. The chance that two of these have the same number is
/// less than one in ten million.
#[derive(Default)]
pub(super) struct Names {
    numbers: HashSet<u64>,
    state: RandomState,
}

impl Names {
    pub fn add_all(&mut self, places: impl IntoIterator<Item = FilePlace>) {
        for (folder, name) in places {
            let number = self.number(folder, &name);
            self.numbers.insert(number);
        }
    }

    fn has(&self, (folder, name): &FilePlace) -> bool {
        self.numbers.contains(&self.number(*folder, name))
    }

    /// The system ignores empty parts and single dots in a path, and so does this.
    fn number(&self, folder: Folder, name: &str) -> u64 {
        let parts = name.split('/').filter(|part| !["", "."].contains(part));
        let parts: Vec<_> = parts.collect();
        self.state.hash_one((folder, parts))
    }
}

impl Sanity {
    /// Goes through the folders. The result has the files that nothing of `names` has.
    pub(super) async fn walk(
        &self,
        mut names: Names,
        interest: &Interest,
    ) -> Result<Vec<Found>, Error> {
        names.add_all(self.own_names().await?);
        let (media, others) = (self.media.clone(), self.other_folders.clone());
        let goes_on = interest.question();
        let work = move || {
            let mut strays = Vec::new();
            media.walk(&others, |found| {
                let is_known = match &found {
                    Found::File(file) => file.place.as_ref().is_some_and(|file| names.has(file)),
                    Found::ClosedFolder(_) => false,
                };
                if !is_known {
                    strays.push(found);
                }
                goes_on()
            });
            strays
        };
        Ok(blocking(work).await)
    }

    /// The files that belong to no document: the logo, and the bundles of share links.
    async fn own_names(&self) -> Result<Vec<FilePlace>, Error> {
        let logos = [self.archive.appearance().await?.logo, self.logo.clone()];
        let logos = logos.into_iter().flatten().filter_map(|logo| {
            let name = logo.trim_start_matches('/').strip_prefix(LOGO)?;
            Some((Folder::Logo, name.to_owned()))
        });
        let bundles = Query::select()
            .column(Alias::new("file_path"))
            .from(Alias::new("depaper_share_link_bundles"))
            .and_where(Expr::col(Alias::new("file_path")).is_not_null())
            .take();
        let mut connection = self.archive.database().connection().await?;
        let bundles: Vec<(String,)> = connection.fetch_all(&bundles).await?;
        let bundles = bundles.into_iter();
        let bundles = bundles.map(|(name,)| (Folder::ShareLinkBundles, name));
        let scans = Query::select()
            .column(Alias::new("storage_id"))
            .from(Alias::new("depaper_scan_sources"))
            .take();
        let scans: Vec<(String,)> = connection.fetch_all(&scans).await?;
        let scans = scans.into_iter().map(|(name,)| (Folder::ScanSources, name));
        Ok(logos.chain(bundles).chain(scans).collect())
    }

    /// Asks once more who knows these files.
    pub(super) async fn still_stray(&self, found: Vec<Found>) -> Result<Vec<OtherProblem>, Error> {
        let mut problems = Vec::new();
        let mut files = Vec::new();
        for found in found {
            match found {
                Found::File(file) => files.push(file),
                Found::ClosedFolder(error) => {
                    problems.push(OtherProblem::ClosedFolder(error.to_string()));
                }
            }
        }
        let (mut unknown, mut reason) = (0, String::new());
        for these in files.chunks(AT_ONCE) {
            let mut strays = match self.strays_of(these.to_vec()).await {
                Err(Error::OldFilesUnknown(why)) => {
                    (unknown, reason) = (unknown + these.len(), why);
                    continue;
                }
                strays => strays?,
            };
            let is_new = |file: &FoundFile| {
                let folder = file.place.as_ref().map(|(folder, _)| *folder);
                matches!(
                    folder,
                    Some(Folder::Logo | Folder::ShareLinkBundles | Folder::ScanSources)
                )
            };
            if strays.iter().any(is_new) {
                sleep(PAUSE).await;
                strays = self.strays_of(strays).await?;
            }
            problems.extend(strays.into_iter().map(|file| self.stray(file)));
        }
        if unknown > 0 {
            problems.push(OtherProblem::NobodyKnows {
                files: unknown,
                reason,
            });
        }
        Ok(problems)
    }

    fn stray(&self, file: FoundFile) -> OtherProblem {
        /// Enough to find the file, and far too few to guess the rest.
        const START: usize = 4;
        match file.place {
            Some((Folder::ShareLinkBundles, name)) => OtherProblem::StrayBundle {
                folder: self.media.folder(Folder::ShareLinkBundles),
                start: name.chars().take(START).collect(),
            },
            _ => OtherProblem::Stray(file.path),
        }
    }

    /// Those of these files that belong to nothing at this moment.
    ///
    /// Nobody holds a lock here, so each file is looked at before and after the questions, and
    /// only one that has not changed counts. The questions have an order, too: whoever stores or
    /// moves a file writes a note first, then the document gets the name, and the note goes when
    /// the old name is gone. So a file on its way is in the notes, or in the document that is asked
    /// after them. A move that begins between these two has a note at the end.
    async fn strays_of(&self, files: Vec<FoundFile>) -> Result<Vec<FoundFile>, Error> {
        let seen = blocking(move || {
            let seen = files.into_iter().filter_map(|file| {
                let identity = MediaStore::identity_at(&file.path)?;
                Some((file, identity))
            });
            seen.collect::<Vec<_>>()
        });
        let seen = seen.await;
        let places = seen.iter().filter_map(|(file, _)| file.place.clone());
        let places: Vec<_> = places.collect();
        let database = self.archive.database();
        let old = OldNames::Ask(self.old_files.as_ref());
        let mut known = names_in_database(database, &places, old).await?;
        let mut connection = database.connection().await?;
        let moving = moves::all_places(&mut connection).await?;
        drop(connection);
        let more = moving.into_iter().chain(self.own_names().await?);
        known.extend(more.map(|(folder, name)| ((folder, name.clone()), name)));

        let media = self.media.clone();
        let strays = move || {
            let mut names = Names::default();
            // A disk that ignores capital letters shows one file under both names.
            let own = known.into_iter().filter_map(|(place, name)| {
                let is_same = place.1 == name || {
                    let folder = media.folder(place.0);
                    let at = |name: &str| MediaStore::identity_at(&folder.join(name));
                    at(&name).is_some_and(|file: Identity| Some(file) == at(&place.1))
                };
                is_same.then_some(place)
            });
            names.add_all(own);
            let strays = seen.into_iter().filter(|(file, identity)| {
                let is_known = file.place.as_ref().is_some_and(|place| names.has(place));
                !is_known && MediaStore::identity_at(&file.path).as_ref() == Some(identity)
            });
            strays.map(|(file, _)| file).collect()
        };
        Ok(blocking(strays).await)
    }
}
