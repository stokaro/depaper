//! The check of all files in the media folder. Disks fail, and people change files by hand,
//! and nobody notices it before somebody needs the document.
//!
//! It never repairs or deletes a file. It can take hours, and everybody else goes on meanwhile:
//! documents come, go, and get other names. So the check takes no lock and works in two
//! steps:
//!
//! 1. It reads each file that the database names, and walks through the folders. What looks
//!    wrong is only a suspicion, because the database can have changed a moment before or
//!    after.
//! 2. It looks at each suspicion again at the end, with what the database says then. Only what
//!    is still wrong is a problem.
//!
//! `docs/file-check.md` is for the people who read the result.

mod report;
mod strays;
mod versions;

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use depaper_storage::{Folder, MediaStore};

pub use self::report::{DamagedDocument, Level, OtherProblem, Problem, SanityCounts, SanityReport};
use self::strays::Names;
use self::versions::Doubt;
use crate::import::blocking;
use crate::{Archive, Error, OldFiles, moves};

/// Checks the files of an archive.
#[derive(Clone, Debug)]
pub struct Sanity {
    archive: Archive,
    media: MediaStore,
    /// Knows the names that an old installation uses.
    old_files: Option<OldFiles>,
    /// Folders inside of the media folder that belong to somebody else.
    other_folders: Vec<PathBuf>,
    /// The logo of the settings. Its file can be in the media folder.
    logo: Option<String>,
}

/// Lets a thread know that nobody waits for its work any more.
struct Interest(Arc<AtomicBool>);

impl Interest {
    fn new() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }

    /// For the thread: whether it should go on.
    fn question(&self) -> impl Fn() -> bool + Clone + Send + 'static {
        let is_there = Arc::clone(&self.0);
        move || is_there.load(Relaxed)
    }
}

impl Drop for Interest {
    fn drop(&mut self) {
        self.0.store(false, Relaxed);
    }
}

impl Sanity {
    /// Without `old_files`, the check cannot say which files belong to nothing in an
    /// installation that has seen an old database.
    pub fn new(archive: Archive, media: MediaStore, old_files: Option<OldFiles>) -> Self {
        Self {
            archive,
            media,
            old_files,
            other_folders: Vec::new(),
            logo: None,
        }
    }

    /// The files in this folder are nobody's business, also if it is in the media folder. An
    /// example is the folder for removed originals.
    #[must_use]
    pub fn without_folder(mut self, folder: Option<PathBuf>) -> Self {
        self.other_folders.extend(folder);
        self
    }

    /// The logo that the settings name, as a path below the media folder.
    #[must_use]
    pub fn with_logo(mut self, logo: Option<String>) -> Self {
        self.logo = logo;
        self
    }

    /// An import needs an original at its recorded path. A read-only check can also
    /// recognize this archive by a thumbnail, an archive file or a file in a move.
    async fn check_media(&self) -> Result<(), Error> {
        let Some(path) = self.archive.missing_media(&self.media).await? else {
            return Ok(());
        };
        if path == self.media.folder(Folder::Originals) {
            return Err(Error::MediaMissing { path });
        }
        let has_one = |places: Vec<crate::FilePlace>| {
            let media = self.media.clone();
            blocking(move || {
                places
                    .into_iter()
                    .any(|(folder, name)| media.open_file(folder, &name).is_ok())
            })
        };
        let mut last = 0;
        loop {
            let rows = self.versions_after(last).await?;
            let Some(row) = rows.last() else { break };
            last = row.id;
            if has_one(rows.iter().flat_map(versions::Row::places).collect()).await {
                return Ok(());
            }
        }
        let mut connection = self.archive.database().connection().await?;
        let moving = moves::all_places(&mut connection).await?;
        drop(connection);
        if has_one(moving).await {
            return Ok(());
        }
        Err(Error::MediaMissing { path })
    }

    /// Checks everything. `progress` gets the number of the versions that are done, and of
    /// all. The work ends soon after somebody drops the future.
    ///
    /// # Errors
    ///
    /// Only if the check itself is not possible: the media folder is not there, or goes away
    /// before the end, or the database does not answer.
    pub async fn check(&self, progress: impl Fn(usize, usize)) -> Result<SanityReport, Error> {
        self.check_media().await?;
        let interest = Interest::new();
        let mut names = Names::default();
        let mut report = SanityReport::default();

        let all = self.count_versions().await?;
        let (mut last, mut done) = (0, 0);
        let mut doubts: Vec<Doubt> = Vec::new();
        let mut checked = HashSet::new();
        loop {
            let rows = self.versions_after(last).await?;
            let Some(row) = rows.last() else { break };
            last = row.id;
            done += rows.len();
            for row in &rows {
                names.add_all(row.places());
                checked.insert(row.document_id);
            }
            let (media, goes_on) = (self.media.clone(), interest.question());
            let found = blocking(move || versions::doubts(&media, rows, goes_on)).await;
            doubts.extend(found);
            progress(done, all.max(done));
        }

        report.checked = checked.len();

        let strays = self.walk(names, &interest).await?;
        self.check_media().await?;
        let mut documents = BTreeMap::new();
        for doubt in doubts {
            let Some((row, problems)) = self.look_again(doubt, &interest).await? else {
                continue;
            };
            let document = documents
                .entry(row.document_id)
                .or_insert_with(|| DamagedDocument {
                    id: row.document_id,
                    title: String::new(),
                    problems: Vec::new(),
                });
            document.title = row.title;
            let version = (row.version_number > 0).then_some(row.id);
            let problems = problems.into_iter().map(|problem| (version, problem));
            document.problems.extend(problems);
        }
        report.documents = documents.into_values().collect();
        report.others = self.still_stray(strays).await?;
        // A disk that has gone away meanwhile is one problem, and not one for each file.
        self.check_media().await?;
        report.sort();
        Ok(report)
    }
}
