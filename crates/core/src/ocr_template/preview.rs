//! The editor may inspect one page or rectangle of a document it can see.
//! Neither operation saves a template, edits the document or creates a task.
use std::fs::{File, Metadata};

use depaper_matching::{Limit, Runner};
use depaper_processing::{Processor, Source, Stop, processor};
use depaper_storage::Folder;
use depaper_texts::Text;

use super::OcrZone;
use crate::document::EndOfRequest;
use crate::{
    Action, Actor, Archive, Error, FileCheck, Imports, Kind, NotOpened, Problems, Right,
    StoredVersion,
};

/// The page may be the original picture or a JPEG drawn from a PDF.
pub struct OcrPage {
    pub file: File,
    pub metadata: Metadata,
    pub media_type: String,
}

#[derive(Default)]
pub struct OcrSample {
    pub raw_text: Option<String>,
    pub value: Option<String>,
    pub regex_match: Option<bool>,
}

impl Archive {
    /// Check the document first. A version ID on its own or a document
    /// in the trash must not make an otherwise hidden file available.
    async fn form_version(
        &self,
        actor: &Actor,
        id: i64,
        version: Option<i64>,
        testing: bool,
    ) -> Result<StoredVersion, Error> {
        actor.require(Right::To(Action::View, Kind::OcrTemplate))?;
        let Some(latest) = self.newest_version(actor, id).await? else {
            return if testing {
                Err(Problems::one("document", Text::DocumentHidden).into())
            } else {
                Err(Error::NotFound)
            };
        };
        match version {
            None => Ok(latest),
            Some(_) => match self.stored_version(actor, id, version).await {
                Err(Error::Forbidden(_)) => Err(Error::NotFound),
                result => result,
            },
        }
    }
}

pub(super) fn source(version: &StoredVersion) -> Option<(Folder, Source)> {
    if version.archive().is_some() {
        return Some((Folder::ArchiveFiles, Source::Pdf));
    }
    match processor(&version.mime_type, false) {
        Some(Processor::Depaper(kind @ (Source::Picture | Source::Pdf))) => {
            Some((Folder::Originals, kind))
        }
        _ => None,
    }
}

impl Imports {
    pub(super) async fn form_input(
        &self,
        actor: &Actor,
        version: &mut StoredVersion,
        folder: Folder,
    ) -> Result<crate::OpenedFile, Error> {
        // A name refresh can also pick up a newly generated archive. Never
        // interpret an original that we already opened as the new archive.
        let expected = source(version);
        match self
            .archive()
            .open_version(actor, self.media(), version, folder)
            .await
        {
            Ok(opened) if opened.check != FileCheck::Other && source(version) == expected => {
                Ok(opened)
            }
            Err(NotOpened::Archive(error)) => Err(error),
            _ => Err(Error::NotFound),
        }
    }

    /// The request can outlive a permission, a version, or the choice of
    /// archive file for that version. Do not send an answer from the past.
    async fn check_form_input(
        &self,
        actor: &Actor,
        version: &StoredVersion,
        requested: Option<i64>,
        testing: bool,
    ) -> Result<(), Error> {
        let actor = self.archive().renewed(actor).await?;
        let now = self
            .archive()
            .form_version(&actor, version.document_id, requested, testing)
            .await?;
        if now.id != version.id
            || now.checksum != version.checksum
            || now.archive_checksum != version.archive_checksum
            || source(&now) != source(version)
        {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    /// A one-based page number. Only a picture with no archive file is sent directly.
    pub async fn ocr_page(
        &self,
        actor: &Actor,
        id: i64,
        requested: Option<i64>,
        page: i32,
    ) -> Result<OcrPage, Error> {
        let mut version = self
            .archive()
            .form_version(actor, id, requested, false)
            .await?;
        let (folder, kind) = source(&version).ok_or(Error::NotFound)?;
        if page < 1 || (kind == Source::Picture && page != 1) {
            return Err(Error::NotFound);
        }
        let _place = self.place_for_properties(actor).await;
        let opened = self.form_input(actor, &mut version, folder).await?;
        let image = if kind == Source::Picture {
            OcrPage {
                file: opened.file,
                metadata: opened.metadata,
                media_type: version.mime_type.clone(),
            }
        } else {
            let end = EndOfRequest(Stop::new());
            let copy = self
                .private_copy(opened.file, &end.0)
                .await?
                .ok_or(Error::NotFound)?;
            let stop = end.0.clone();
            let worker = self.clone();
            self.with_files(move || {
                let file = worker
                    .processing()
                    .form_page(copy.path(), page, &stop)
                    .ok()?;
                Some(OcrPage {
                    metadata: file.metadata().ok()?,
                    file,
                    media_type: "image/jpeg".into(),
                })
            })
            .await
            .ok_or(Error::NotFound)?
        };
        self.check_form_input(actor, &version, requested, false)
            .await?;
        Ok(image)
    }

    /// An unreadable rectangle has no text. A failure to find the requested
    /// version is a request error, even if the rectangle is outside the page.
    pub async fn test_ocr_zone(
        &self,
        actor: &Actor,
        id: i64,
        requested: Option<i64>,
        zone: OcrZone,
    ) -> Result<OcrSample, Error> {
        let mut problems = Problems::default();
        super::checks::zone(&zone, |_, text| problems.add("zone", text));
        problems.into_result(())?;
        let mut version = self
            .archive()
            .form_version(actor, id, requested, true)
            .await?;
        let Some((folder, kind)) = source(&version) else {
            return Ok(OcrSample::default());
        };
        let _place = self.place_for_properties(actor).await;
        let opened = self.form_input(actor, &mut version, folder).await?;
        let end = EndOfRequest(Stop::new());
        let copy = self
            .private_copy(opened.file, &end.0)
            .await?
            .ok_or(Error::NotFound)?;
        let pixels = self.current_settings().await?.pixel_limit();
        let worker = self.clone();
        let stop = end.0.clone();
        let sample = self
            .with_files(move || {
                let page = worker
                    .processing()
                    .zone_page(copy.path(), kind, zone.page.unwrap_or(1), pixels, &stop)
                    .ok()?;
                let raw = zone
                    .read_from(&page, None, &stop)
                    .filter(|s| !s.is_empty())?;
                let limit = Limit::new(worker.settings().expression_time);
                let runner = Runner::new(worker.own_program().to_owned(), limit, stop);
                let order = worker.settings().printed_dates.in_text.order();
                let result = zone.read_text(&raw, order, &runner);
                Some(OcrSample {
                    raw_text: Some(raw),
                    value: result.value,
                    regex_match: result.regex_match,
                })
            })
            .await;
        self.check_form_input(actor, &version, requested, true)
            .await?;
        Ok(sample.unwrap_or_default())
    }
}
