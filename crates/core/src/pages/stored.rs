//! Stored PDF files for qpdf, which opens them by their path, and more than
//! once.
//!
//! A file can get another name at any moment, and its old name can go to the
//! file of another document. So a result counts only if no file has moved until
//! the end. Otherwise the work runs again with the new paths.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use depaper_processing::{Error as ProcessingError, FileError};
use depaper_storage::Folder;
use tokio::time::sleep;

use super::work::{MakeError, PDF, Problem};
use crate::import::blocking;
use crate::{Actor, Error, FileCheck, Imports, NotOpened, StoredVersion, reasons};

/// How long to wait before another look at files that were on their way.
const PAUSE: Duration = Duration::from_millis(50);

/// One of the files that an operation reads.
#[derive(Clone, Copy)]
pub(super) struct Wanted {
    pub document: i64,
    pub file: i64,
    /// Whether the archive file is good too, if the original is no PDF.
    pub archive_too: bool,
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
        let mut has_failed = false;
        loop {
            let (mut versions, mut paths) = (Vec::new(), Vec::new());
            for wanted in wanted {
                let found = self.pdf_of(*wanted).await?;
                paths.push(found.map(|(version, path)| {
                    versions.push(version);
                    path
                }));
            }
            let this = Arc::clone(&work);
            let result = blocking(move || this(paths)).await;
            let mut has_moved = false;
            for version in &versions {
                has_moved = has_moved
                    || match self.archive().has_moved(version).await {
                        // The caller finds that out too, and knows what to say.
                        Err(Error::NotFound) => false,
                        moved => moved?,
                    };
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
    async fn pdf_of(
        &self,
        wanted: Wanted,
    ) -> Result<Result<(StoredVersion, PathBuf), Problem>, Error> {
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
                let path = media.folder(opened.folder).join(&opened.path);
                return Ok(Ok((stored, path)));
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
