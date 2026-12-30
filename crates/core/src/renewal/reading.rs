//! The first part of the work, without the lock of the media folder.

use std::path::PathBuf;

use depaper_processing::{
    ArchiveFile, Error as ProcessingError, FileError, Missing, Processed, Processor, Source,
    neutral_thumbnail, processor,
};
use depaper_storage::{Error as StorageError, Folder, Identity};

use super::task::note_copy;
use super::{Caller, Renewals, Trouble, WhatAgain};
use crate::document::renewed::{current_version, text_of};
use crate::import::{Incoming, about_pixels, blocking, read_file, tell_log};
use crate::{Actor, Error, FileCheck, NotOpened, StoredVersion, escaped, reasons};

/// What the engines have found, and what they have read.
pub(super) struct Reading {
    pub version: StoredVersion,
    pub folder: Folder,
    /// The file at this moment, and its SHA-256.
    pub identity: Identity,
    pub checksum: String,
    pub text: Option<String>,
    pub barcodes: Option<Vec<depaper_processing::PageCode>>,
    /// The one of the document before that.
    pub old_text: Option<String>,
    pub page_count: Option<i32>,
    pub archive: Option<ArchiveFile>,
    /// Nothing if the old one stays.
    pub thumbnail: Option<Vec<u8>>,
    pub missing: Vec<Missing>,
}

/// A private copy of a stored file, so nobody can change it or give it another name
/// while the engines read it.
struct Copy {
    file: Incoming,
    folder: Folder,
    identity: Identity,
}

impl Renewals {
    pub(super) async fn read(
        &self,
        caller: Caller<'_>,
        document: i64,
        what: WhatAgain,
    ) -> Result<Reading, Trouble> {
        let mut version = self.version(caller, document).await?;
        let copy = match what {
            WhatAgain::Everything => self.copy(caller, &mut version, Folder::Originals).await?,
            WhatAgain::Thumbnail => self.copy_for_thumbnail(caller, &mut version).await?,
        };
        self.note_copy(caller, document).await?;
        let mut reading = Reading {
            folder: copy.folder,
            identity: copy.identity.clone(),
            checksum: copy.file.checksum(),
            text: None,
            barcodes: None,
            old_text: None,
            page_count: None,
            archive: None,
            thumbnail: None,
            missing: Vec::new(),
            version,
        };
        let processor = self.processor(&reading.version, copy.folder)?;
        let mut pages = None;
        if what == WhatAgain::Everything {
            reading.old_text = self.text_now(caller, &reading.version).await?;
            self.read_text(caller, &copy, processor, &mut reading)
                .await?;
        } else if matches!(processor, Processor::Office | Processor::Mail) {
            // Nobody can read its archive file, and nothing else has a picture.
            let processed = self.process(caller, &copy, processor, &reading.version);
            pages = processed.await?.0.archive;
        }
        let drawn = self
            .draw(caller, &copy, processor, &mut reading, pages.as_ref())
            .await;
        reading.thumbnail = match drawn {
            Ok(Some(thumbnail)) => Some(thumbnail),
            Ok(None) => {
                let has_one = self.has_thumbnail(&reading.version).await;
                (!has_one).then(|| neutral_thumbnail().webp)
            }
            Err(ProcessingError::Canceled) => return Err(Trouble::Stopped),
            Err(error) => {
                let has_one = self.has_thumbnail(&reading.version).await;
                let what = if has_one {
                    "keeps its"
                } else {
                    "gets a neutral"
                };
                tracing::warn!(
                    document,
                    "the document {what} thumbnail, because its first page cannot be drawn: {}",
                    escaped(&error)
                );
                (!has_one).then(|| neutral_thumbnail().webp)
            }
        };
        Ok(reading)
    }

    /// From now on, the file can be the reason for an end of the server.
    async fn note_copy(&self, caller: Caller<'_>, document: i64) -> Result<(), Trouble> {
        let Caller::Task(task, _) = caller else {
            return Ok(());
        };
        let database = self.imports.archive().database();
        let noted = self.persist(caller, document, || async {
            let mut transaction = database.begin().await?;
            // Otherwise somebody else has it, and this attempt ends soon.
            if task.is_ours(&mut transaction).await? {
                note_copy(&mut transaction, task, document).await?;
                transaction.commit().await?;
            }
            Ok(())
        });
        noted.await
    }

    /// The text that a person sees now. If somebody corrects it later, theirs counts.
    async fn text_now(
        &self,
        caller: Caller<'_>,
        version: &StoredVersion,
    ) -> Result<Option<String>, Trouble> {
        let database = self.imports.archive().database();
        let text = self.persist(caller, version.document_id, || async {
            let mut connection = database.connection().await?;
            text_of(&mut connection, version.id).await
        });
        text.await
    }

    /// The version that counts now.
    async fn version(&self, caller: Caller<'_>, document: i64) -> Result<StoredVersion, Trouble> {
        let archive = self.imports.archive();
        let version = self.persist(caller, document, || async {
            let mut connection = archive.database().connection().await?;
            let current = current_version(&mut connection, document).await?;
            drop(connection);
            let Some(current) = current else {
                return Ok(None);
            };
            let system = Actor::system();
            match archive
                .stored_version(&system, document, Some(current))
                .await
            {
                Ok(version) => Ok(Some(version)),
                Err(Error::NotFound | Error::Forbidden(_)) => Ok(None),
                Err(error) => Err(error),
            }
        });
        version.await?.ok_or(Trouble::NotThere)
    }

    /// The archive file shows the pages as a reader sees them, and an office file has
    /// no other picture.
    async fn copy_for_thumbnail(
        &self,
        caller: Caller<'_>,
        version: &mut StoredVersion,
    ) -> Result<Copy, Trouble> {
        if version.archive().is_some() {
            match self.copy(caller, version, Folder::ArchiveFiles).await {
                Err(Trouble::Refused(_, message)) => tracing::warn!(
                    document = version.document_id,
                    "the thumbnail shows the original, because nobody can read the archive file: \
                     {message}"
                ),
                copy => return copy,
            }
        }
        self.copy(caller, version, Folder::Originals).await
    }

    async fn copy(
        &self,
        caller: Caller<'_>,
        version: &mut StoredVersion,
        folder: Folder,
    ) -> Result<Copy, Trouble> {
        let name = match folder {
            Folder::ArchiveFiles => "archive file",
            _ => "original",
        };
        let document = version.document_id;
        let (archive, system) = (self.imports.archive(), Actor::system());
        let opened = archive.open_version(&system, self.imports.media(), version, folder);
        let opened = match opened.await {
            Ok(opened) if opened.check == FileCheck::Other => {
                return Err(self.gone(caller, document, name).await);
            }
            Ok(opened) => opened,
            Err(NotOpened::Lost | NotOpened::Storage(StorageError::Missing { .. })) => {
                return Err(self.gone(caller, document, name).await);
            }
            Err(NotOpened::Storage(error)) => {
                tracing::error!("cannot open the {name} of a document: {}", reasons(&error));
                return Err(Trouble::of_server(&format!(
                    "Depaper cannot open the {name}. The log of the server has the reason."
                )));
            }
            Err(NotOpened::Archive(Error::NotFound | Error::Forbidden(_))) => {
                return Err(Trouble::NotThere);
            }
            Err(NotOpened::Archive(error)) => return Err(error.into()),
        };
        let identity = Identity::of(&opened.metadata);
        let copied = self.imports.private_copy(opened.file, caller.stop()).await;
        let file = match copied {
            Ok(Some(file)) => file,
            Ok(None) => return Err(Trouble::Stopped),
            Err(error @ Error::NoSpace) => return Err(error.into()),
            Err(error) => {
                tracing::error!("cannot copy the {name} of a document: {}", reasons(&error));
                return Err(Trouble::of_server(&format!(
                    "Depaper cannot copy the {name}. The log of the server has the reason."
                )));
            }
        };
        // An archive file that needs no look is the one that the database has. An
        // original counts as it is, also if somebody has changed it by hand.
        Ok(Copy {
            file,
            folder,
            identity,
        })
    }

    /// Why a file is not at its place. If its disk is not mounted, all documents have
    /// the same problem, and a command ends.
    async fn gone(&self, caller: Caller<'_>, document: i64, name: &str) -> Trouble {
        let (archive, media) = (self.imports.archive(), self.imports.media());
        let missing = self.persist(caller, document, || archive.missing_media(media));
        match missing.await {
            Ok(Some(path)) => Trouble::Failed(Error::MediaMissing { path }),
            Ok(None) => Trouble::of_document(format!(
                "The {name} is not at its place in the media folder, or another file is there."
            )),
            Err(trouble) => trouble,
        }
    }

    /// Who reads or draws the copy.
    fn processor(&self, version: &StoredVersion, folder: Folder) -> Result<Processor, Trouble> {
        if folder == Folder::ArchiveFiles {
            return Ok(Processor::Depaper(Source::Pdf));
        }
        let media_type = version.mime_type.clone();
        let takes_office_files = self.imports.settings().takes_office_files;
        processor(&media_type, takes_office_files).ok_or_else(|| {
            let error = FileError::Unsupported { media_type };
            Trouble::of_document(format!("{error}."))
        })
    }

    async fn read_text(
        &self,
        caller: Caller<'_>,
        copy: &Copy,
        processor: Processor,
        reading: &mut Reading,
    ) -> Result<(), Trouble> {
        let (processed, barcodes) = self
            .process(caller, copy, processor, &reading.version)
            .await?;
        reading.barcodes = barcodes;
        let pages = processed.page_count;
        reading.page_count = pages.and_then(|count| i32::try_from(count).ok());
        reading.text = Some(processed.text);
        reading.archive = processed.archive;
        reading.missing = processed.missing;
        Ok(())
    }

    /// Lets the engines work with the settings of this moment.
    async fn process(
        &self,
        caller: Caller<'_>,
        copy: &Copy,
        processor: Processor,
        version: &StoredVersion,
    ) -> Result<(Processed, Option<Vec<depaper_processing::PageCode>>), Trouble> {
        let document = version.document_id;
        let archive = self.imports.archive();
        // An administrator can change the settings while a server works.
        let saved = self.persist(caller, document, || archive.saved_configuration());
        let saved = saved.await?;
        let choice = self.imports.remote_reading(&saved);
        let (requester, service) = match caller {
            Caller::Command(_) => (None, choice.for_document(false)),
            Caller::Task(task, _) => match super::task::remote_request(task) {
                Some((user, requested)) => (Some(user), choice.for_document(requested)),
                None => (None, None),
            },
        };
        let effect = self.imports.effect_of(&saved);
        let pixels_from = effect.pixels_from;
        let problem = |error| match about_pixels(&error, pixels_from) {
            Some(message) => Trouble::of_document(message),
            None => Trouble::of_processing(&error),
        };
        let scan = self
            .imports
            .remote_scan(copy.file.path(), processor, &effect, service, caller.stop())
            .await
            .map_err(problem)?;
        if scan.is_some()
            && let Caller::Task(task, _) = caller
        {
            // The parent checked the selection before it queued this job.
            // The requester and the current version can change in between.
            let allowed = self
                .persist(caller, document, || async {
                    let Some(user) = requester.filter(|user| task.owner_id == Some(*user)) else {
                        return Ok(false);
                    };
                    let mut connection = archive.database().connection().await?;
                    let Some(actor) = Actor::of_user(&mut connection, user).await? else {
                        return Ok(false);
                    };
                    match actor
                        .require_all(
                            &mut connection,
                            crate::Access::Change,
                            crate::Kind::Document,
                            &[document],
                        )
                        .await
                    {
                        Ok(()) => {
                            Ok(current_version(&mut connection, document).await?
                                == Some(version.id))
                        }
                        Err(Error::Forbidden(_) | Error::NotFound) => Ok(false),
                        Err(error) => Err(error),
                    }
                })
                .await?;
            if !allowed {
                return Err(Trouble::of_document(
                    "The document changed or the requester can no longer change it.",
                ));
            }
        }
        let kind = (version.mime_type.clone(), processor, version.mail_layout);
        let processed = read_file(
            &self.imports,
            copy.file.path(),
            kind,
            effect,
            scan,
            caller.stop(),
        );
        let processed = processed.await.map_err(problem)?;
        tell_log(&format!("the document {document}"), &processed.0);
        Ok(processed)
    }

    /// The thumbnail of the new archive file, of these `pages`, of the archive file that
    /// the document has, or of the original. Nothing if none of them has a picture.
    async fn draw(
        &self,
        caller: Caller<'_>,
        copy: &Copy,
        processor: Processor,
        reading: &mut Reading,
        pages: Option<&ArchiveFile>,
    ) -> Result<Option<Vec<u8>>, ProcessingError> {
        let mut own = None;
        let (path, source) = match (reading.archive.as_ref().or(pages), processor) {
            (Some(archive), _) => (archive.to_path_buf(), Source::Pdf),
            (None, _) if copy.folder == Folder::ArchiveFiles => {
                (copy.file.path().to_owned(), Source::Pdf)
            }
            (None, processor) => {
                if reading.version.archive().is_some() {
                    let version = &mut reading.version;
                    match self.copy(caller, version, Folder::ArchiveFiles).await {
                        Ok(archive) => own = Some(archive),
                        Err(Trouble::Stopped) => return Err(ProcessingError::Canceled),
                        // The original is as good for a picture.
                        Err(_) => {}
                    }
                }
                match (&own, processor) {
                    (Some(archive), _) => (archive.file.path().to_owned(), Source::Pdf),
                    (None, Processor::Depaper(source)) => (copy.file.path().to_owned(), source),
                    (None, _) => return Ok(None),
                }
            }
        };
        let picture = self.picture(caller, path, source).await;
        drop(own);
        picture.map(Some)
    }

    async fn picture(
        &self,
        caller: Caller<'_>,
        path: PathBuf,
        source: Source,
    ) -> Result<Vec<u8>, ProcessingError> {
        let (imports, stop) = (self.imports.clone(), caller.stop().clone());
        let picture = blocking(move || {
            let settings = &imports.settings().thumbnails;
            imports
                .processing()
                .thumbnail(&path, source, settings, &stop)
        });
        Ok(picture.await?.webp)
    }

    async fn has_thumbnail(&self, version: &StoredVersion) -> bool {
        let crate::Location::At(folder, name) = version.thumbnail() else {
            return false;
        };
        let media = self.imports.media().clone();
        blocking(move || media.identity(folder, &name).is_some()).await
    }
}
