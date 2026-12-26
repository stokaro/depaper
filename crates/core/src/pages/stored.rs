//! Stored PDF files for qpdf, which opens them by their path, and more than
//! once.
//!
//! A file can get another name at any moment, and its old name can go to the
//! file of another document. So a result counts only if no file has moved until
//! the end. Otherwise the work runs again with the new paths. If a version is
//! gone, there is no result.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use depaper_processing::{Error as ProcessingError, FileError};
use depaper_storage::{Folder, Identity};
use tokio::time::sleep;

use super::work::{MakeError, PDF, Problem};
use crate::import::blocking;
use crate::{Actor, Error, FileCheck, Imports, NotOpened, StoredVersion, reasons};

/// How long to wait before another look at files that were on their way.
const PAUSE: Duration = Duration::from_millis(50);

/// How often a file can become another one without a move that Depaper knows,
/// before the operation fails. Some disks give a file a new number at any time.
const MOST_CHANGES: u32 = 5;

/// One of the files that an operation reads.
#[derive(Clone, Copy)]
pub(super) struct Wanted {
    pub document: i64,
    pub file: i64,
    /// Whether the archive file is good too, if the original is no PDF.
    pub archive_too: bool,
}

/// What qpdf opens for it.
struct Source {
    version: StoredVersion,
    folder: Folder,
    /// Below the folder.
    name: String,
    identity: Identity,
}

/// These do not depend on where the file is.
fn is_final(error: &ProcessingError) -> bool {
    matches!(
        error,
        ProcessingError::Canceled
            | ProcessingError::File(FileError::NeedsPassword | FileError::WrongPassword)
    )
}

impl Imports {
    /// Runs `work` on a thread with the paths of these files, in this order. It
    /// can run several times, and only the last result counts.
    pub(super) async fn with_pdfs<T, W>(&self, wanted: &[Wanted], work: W) -> Result<T, MakeError>
    where
        T: Send + 'static,
        W: Fn(Vec<Result<PathBuf, Problem>>) -> Result<T, ProcessingError> + Send + Sync + 'static,
    {
        let work = Arc::new(work);
        let (mut has_failed, mut changes) = (false, 0);
        loop {
            let media = self.media().clone();
            let (mut sources, mut paths) = (Vec::new(), Vec::new());
            for wanted in wanted {
                let found = self.pdf_of(*wanted).await?;
                paths.push(found.map(|source| {
                    let path = media.folder(source.folder).join(&source.name);
                    sources.push(source);
                    path
                }));
            }
            let this = Arc::clone(&work);
            let result = blocking(move || this(paths)).await;
            let mut has_moved = false;
            for source in &sources {
                has_moved = has_moved
                    || match self.archive().has_moved(&source.version).await {
                        // The name can have the file of somebody else now. The next
                        // look says that the version is gone.
                        Err(Error::NotFound) => true,
                        moved => moved?,
                    };
            }
            // This does not depend on what the database says.
            let are_same = blocking(move || {
                sources.iter().all(|source| {
                    let now = media.identity(source.folder, &source.name);
                    now.as_ref() == Some(&source.identity)
                })
            });
            if !are_same.await && !has_moved {
                changes += 1;
                if changes > MOST_CHANGES {
                    return Err(Error::ChangedMeanwhile.into());
                }
                has_moved = true;
            }
            // A move that did not work can have taken the name away for a moment.
            let counts = match &result {
                Ok(_) => true,
                Err(error) => has_failed || is_final(error),
            };
            if counts && !has_moved {
                return Ok(result?);
            }
            has_failed = !has_moved;
            sleep(PAUSE).await;
        }
    }

    /// The same for one file that has to be a PDF. If the file is the reason that
    /// there is no result, that is no failure of the operation.
    pub(super) async fn with_pdf<T, W>(
        &self,
        (document, file): (i64, i64),
        work: W,
    ) -> Result<Result<T, Problem>, MakeError>
    where
        T: Send + 'static,
        W: Fn(&Path) -> Result<T, ProcessingError> + Send + Sync + 'static,
    {
        let wanted = [Wanted {
            document,
            file,
            archive_too: false,
        }];
        let done = self.with_pdfs(&wanted, move |paths| {
            match paths.into_iter().next().expect("there is one file") {
                Ok(path) => work(&path).map(Ok),
                Err(problem) => Ok(Err(problem)),
            }
        });
        match done.await {
            Err(MakeError::Failed(Error::Processing(ProcessingError::File(error)))) => {
                Ok(Err(Problem::of(document, &error)))
            }
            done => done,
        }
    }

    /// The place of a stored PDF. It is the archive file only if the original is
    /// no PDF and the caller takes one.
    async fn pdf_of(&self, wanted: Wanted) -> Result<Result<Source, Problem>, Error> {
        let Wanted { document, file, .. } = wanted;
        let system = Actor::system();
        let stored = self.archive().stored_version(&system, document, Some(file));
        let mut stored = stored.await?;
        let folder = match stored.mime_type == PDF {
            true => Folder::Originals,
            false if wanted.archive_too && stored.archive().is_some() => Folder::ArchiveFiles,
            false => return Ok(Err(Problem::NotAPdf)),
        };
        let media = self.media();
        let opened = self
            .archive()
            .open_version(&system, media, &mut stored, folder);
        let error = match opened.await {
            Ok(opened) if opened.check == FileCheck::Other => None,
            Ok(opened) => {
                return Ok(Ok(Source {
                    version: stored,
                    folder: opened.folder,
                    name: opened.path,
                    identity: Identity::of(&opened.metadata),
                }));
            }
            Err(NotOpened::Lost) => None,
            Err(NotOpened::Storage(error)) => Some(error),
            Err(NotOpened::Archive(error)) => return Err(error),
        };
        if let Some(error) = error {
            let what = match folder {
                Folder::Originals => "original",
                _ => "archive file",
            };
            tracing::error!(
                document,
                "cannot read the {what} of a document: {}",
                reasons(&error)
            );
        }
        Ok(Err(Problem::FileMissing))
    }
}
