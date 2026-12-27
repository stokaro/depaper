//! The files of many documents as one ZIP file.
//!
//! Only a finished archive is sent to the client.

use std::collections::VecDeque;
use std::fs;
use std::sync::Arc;
use std::vec;

use axum::http::header::{
    CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE, SET_COOKIE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use depaper_archive::{CancelHandle, FileToPack, Job, Zip, ZipMethod, portable};
use depaper_core::{Action, DownloadVersion, Kind, PlacesById, Right, StoredVersion};
use depaper_storage::{Folder, extension};
use schemars::SchemaGenerator;
use serde_json::{Value, json};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::files;
use super::selection::SelectionRequest;
use crate::api::{ANY, Answer, Body, Call, Endpoint, Failure, Fields, Input, Permission};
use crate::api::{blocking, read_file};
use crate::texts::Text;

/// Each download holds space on disk until the response ends.
const MOST: usize = 32;
const MOST_OF_USER: usize = 4;

const MISSING_FILES: &str = "missing-files.txt";

pub(super) fn endpoint() -> Endpoint<Call> {
    // The user reads documents here and does not add one.
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    let endpoint = Endpoint::new("documents/bulk_download/", permission);
    // Some clients ask for JSON everywhere, and others for the type of the file.
    endpoint.post("bulk_download", send).formats(&[ANY])
}

/// Which files of a document the client gets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Files {
    /// The archive file, or the original if there is none.
    Archive,
    Originals,
    Both,
}

struct DownloadRequest {
    selection: SelectionRequest,
    files: Files,
    method: ZipMethod,
    follows_folders: bool,
}

impl Input for DownloadRequest {
    fn name() -> String {
        "BulkDownload".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let of_content = "`archive`: the archive file of each document, or the original if there \
                          is none. `originals`: the original. `both`: all of them, in the folders \
                          `archive` and `originals`. `archive` if it is missing.";
        let contents = [
            ("archive", Files::Archive),
            ("originals", Files::Originals),
            ("both", Files::Both),
        ];
        let of_compression = "How the files are packed. Few programs outside of 7-Zip and Python \
                              read `bzip2` and `lzma`. `none` if it is missing.";
        let methods = [
            ("none", ZipMethod::Stored),
            ("deflated", ZipMethod::Deflate),
            ("bzip2", ZipMethod::Bzip2),
            ("lzma", ZipMethod::Lzma),
        ];
        let of_formatting = "Names the files like the ones in the media folder, with their \
                             subfolders";
        let files = fields.field("content").about(of_content).word(&contents);
        let method = fields.field("compression").about(of_compression);
        let method = method.word(&methods);
        let follows_folders = fields.field("follow_formatting").about(of_formatting);
        Self {
            files: files.unwrap_or(Files::Archive),
            method: method.unwrap_or(ZipMethod::Stored),
            follows_folders: follows_folders.boolean() == Some(true),
            selection: SelectionRequest::read(fields),
        }
    }
}

/// The downloads that run now.
pub(crate) struct Downloads {
    all: Arc<Semaphore>,
    of_user: PlacesById,
}

struct Place {
    _shared: OwnedSemaphorePermit,
    _own: Option<OwnedSemaphorePermit>,
}

impl Downloads {
    pub fn new() -> Self {
        Self {
            all: Arc::new(Semaphore::new(MOST)),
            of_user: PlacesById::new(MOST_OF_USER),
        }
    }

    fn enter(&self, user: Option<i64>) -> Result<Place, Failure> {
        let own = user.map(|user| {
            let own = self.of_user.try_enter(user);
            own.ok_or_else(|| {
                let most = MOST_OF_USER as u64;
                Failure::Refused(
                    StatusCode::TOO_MANY_REQUESTS,
                    Text::TooManyDownloads { most },
                )
            })
        });
        let own = own.transpose()?;
        let shared = Arc::clone(&self.all).try_acquire_owned();
        let crowd = |_| Failure::Refused(StatusCode::SERVICE_UNAVAILABLE, Text::DownloadsBusy);
        Ok(Place {
            _shared: shared.map_err(crowd)?,
            _own: own,
        })
    }
}

pub(super) struct ZipAnswer(Response);

impl Answer for ZipAnswer {
    const STATUS: StatusCode = StatusCode::OK;
    const MEDIA_TYPE: &'static str = "application/zip";

    fn schema(_: &mut SchemaGenerator) -> Option<Value> {
        Some(json!({ "type": "string", "format": "binary" }))
    }

    fn into_response(self) -> Response {
        self.0
    }
}

async fn send(call: Call, body: Body<DownloadRequest>) -> Result<ZipAnswer, Failure> {
    let request = body.read(&call.request).await?;
    let selection = request.selection.selection(&call).await?;
    let state = &call.request.state;
    let place = state.downloads.enter(call.actor.user_id())?;
    let documents = state
        .archive
        .documents_for_download(&call.actor, &selection)
        .await?;
    let folder = state.settings.scratch.clone();
    let is_empty = documents.is_empty();
    let mut source = Source {
        call,
        files: request.files,
        follows_folders: request.follows_folders,
        documents: documents.into_iter(),
        packed: Vec::new(),
        versions: VecDeque::new(),
        missing: Vec::new(),
    };
    let job = Job::new();
    let _stop = Stop(job.cancel_handle());
    let mut zip = blocking(move || {
        // Only the open file holds the contents. Even an interrupted request
        // leaves no archive in the scratch folder.
        fs::create_dir_all(&folder).map_err(failed)?;
        let file = tempfile::tempfile_in(&folder).map_err(failed)?;
        Zip::new(file, request.method, &job, MISSING_FILES).map_err(failed)
    })
    .await?;
    let mut any = false;
    while let Some(file) = source.next().await? {
        zip = blocking(move || {
            zip.add(file).map_err(failed)?;
            Ok::<_, Failure>(zip)
        })
        .await?;
        any = true;
    }
    if !any && !is_empty {
        return Err(Failure::Refused(StatusCode::NOT_FOUND, Text::NoStoredFile));
    }
    let missing = (!source.missing.is_empty()).then(|| source.list_of_missing());
    let (file, length) = blocking(move || {
        if let Some(list) = missing {
            zip.add_report(&list).map_err(failed)?;
        }
        zip.finish().map_err(failed)
    })
    .await?;

    // A grant can change while a large file is being packed. Check the same
    // documents again, even when the request named a filter.
    let call = source.call;
    let archive = &call.request.state.archive;
    archive.check_download(&call.actor, &source.packed).await?;
    let headers = [
        (CONTENT_TYPE, HeaderValue::from_static("application/zip")),
        (
            CONTENT_DISPOSITION,
            HeaderValue::from_static("attachment; filename=\"documents.zip\""),
        ),
        (X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
        (CONTENT_LENGTH, HeaderValue::from(length)),
    ];
    let body = read_file(file, 0..length, place);
    let mut response = (headers, body).into_response();
    if let Some(id) = call.request.query.get("download_id")
        && let Some(cookie) = call.request.state.cookies.download_started(id)
    {
        response.headers_mut().append(SET_COOKIE, cookie);
    }
    Ok(ZipAnswer(response))
}

/// Dropping an async request cannot stop a blocking write. The writer checks
/// this handle between reads, even inside a single large file.
struct Stop(CancelHandle);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

fn failed(reason: impl std::fmt::Debug) -> Failure {
    tracing::error!("cannot prepare a ZIP file: {reason:?}");
    Failure::Refused(StatusCode::INTERNAL_SERVER_ERROR, Text::DownloadFailed)
}

/// A file that the client does not get.
struct Missing {
    document: i64,
    name: String,
}

/// Opens one file after the other.
struct Source {
    call: Call,
    files: Files,
    follows_folders: bool,
    documents: vec::IntoIter<i64>,
    packed: Vec<DownloadVersion>,
    /// The next files, with the folders of the media folder that have them.
    versions: VecDeque<(StoredVersion, Folder)>,
    missing: Vec<Missing>,
}

impl Source {
    /// The next file that is there. The log has the reasons for the others.
    async fn next(&mut self) -> Result<Option<FileToPack>, Failure> {
        loop {
            let Some((mut version, folder)) = self.versions.pop_front() else {
                match self.load().await? {
                    true => continue,
                    false => return Ok(None),
                }
            };
            let opened = match files::open(
                &self.call.request.state,
                &self.call.actor,
                &mut version,
                folder,
            )
            .await
            {
                Ok(opened) => opened,
                Err(Failure::Refused(
                    StatusCode::NOT_FOUND | StatusCode::INTERNAL_SERVER_ERROR,
                    _,
                )) => {
                    let name = self.in_folder(folder, &portable(&version.name_of(folder)));
                    self.missing.push(Missing {
                        document: version.document_id,
                        name,
                    });
                    continue;
                }
                Err(failure) => return Err(failure),
            };
            let name = match self.follows_folders && !version.has_hidden_name() {
                true => opened.path,
                false => version.name_of(folder),
            };
            let document = version.document_id;
            let name = self.in_folder(folder, &name);
            let extension = match folder {
                Folder::ArchiveFiles => ".pdf".into(),
                _ => extension(&version.mime_type, false),
            };
            let plain_name = format!("document-{document}{extension}");
            let file = FileToPack {
                name,
                plain_name: self.in_folder(folder, &plain_name),
                modified: opened.metadata.modified().ok(),
                size: opened.metadata.len(),
                file: opened.file,
            };
            return Ok(Some(file));
        }
    }

    /// Asks the database for the next document. There is none if the result is `false`.
    ///
    /// A large selection can take a long time. Check access before each document.
    async fn load(&mut self) -> Result<bool, Failure> {
        let Some(document) = self.documents.next() else {
            return Ok(false);
        };
        let archive = &self.call.request.state.archive;
        self.call.actor = archive.renewed(&self.call.actor).await?;
        let version = archive.newest_version(&self.call.actor, document).await?;
        let Some(version) = version else {
            return Err(Failure::Refused(
                StatusCode::FORBIDDEN,
                Text::DocumentHidden,
            ));
        };
        self.packed.push(version.for_download());
        let has_archive = version.archive().is_some();
        if has_archive && self.files != Files::Originals {
            let version = version.clone();
            self.versions.push_back((version, Folder::ArchiveFiles));
        }
        if !has_archive || self.files != Files::Archive {
            self.versions.push_back((version, Folder::Originals));
        }
        Ok(true)
    }

    fn in_folder(&self, folder: Folder, name: &str) -> String {
        match (self.files, folder) {
            (Files::Both, Folder::ArchiveFiles) => format!("archive/{name}"),
            (Files::Both, _) => format!("originals/{name}"),
            _ => name.to_owned(),
        }
    }

    fn list_of_missing(&self) -> String {
        let language = self.call.language();
        let lead = Text::MissingFiles;
        let mut list = language.plain_text(&lead) + "\n\n";
        for missing in &self.missing {
            let document = missing.document;
            let line = Text::MissingFile {
                document,
                name: missing.name.clone(),
            };
            list.push_str(&language.plain_text(&line));
            list.push('\n');
        }
        list
    }
}
