//! The files of a document for its reader: the download, the preview and the
//! thumbnail.

use std::fs::Metadata;
use std::path::Path;

use axum::extract;
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use depaper_core::{
    Action, Actor, FileCheck, Kind, Location, NotOpened, OpenedFile, Right, StoredVersion,
};
use depaper_storage::{Error, Folder, Refusal};

use crate::api::{
    ANY, Call, Content, Endpoint, Failure, FileAnswer, Parameter, Permission, StoredFile, Use,
    Validators, blocking, digits, disposition, mark_of,
};
use crate::notices::escaped;
use crate::texts::Text;
use crate::{State, redirect};

pub(super) fn endpoints() -> [Endpoint<Call>; 3] {
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    let version = version_parameter;
    let parameters = || {
        let original = "Sends the original, also if there is an archive file";
        let name = "Names the file like the one in the media folder, with its subfolders";
        vec![
            version(),
            Parameter::boolean("original", original),
            Parameter::boolean("follow_formatting", name),
        ]
    };
    [
        Endpoint::new("documents/{id}/download/", permission)
            .get("retrieve", |call| send(call, Use::Save))
            .parameters(parameters()),
        Endpoint::new("documents/{id}/preview/", permission)
            .get("retrieve", |call| send(call, Use::Show))
            .parameters(parameters()),
        Endpoint::new("documents/{id}/thumb/", permission)
            .get("retrieve", send_thumbnail)
            .parameters(vec![version()]),
    ]
    .map(|endpoint| endpoint.formats(&[ANY]))
}

pub(super) fn version_parameter() -> Parameter {
    let text = "The ID of a version. Without it, the newest one counts.";
    Parameter::number("version", text)
}

/// Old releases of the reference had these addresses, and they are in e-mails
/// and notes. The new address checks the rights.
pub(crate) fn from_old_address(
    base: &str,
    path: &extract::Path<(String, String)>,
) -> Option<Response> {
    let (name, id) = &path.0;
    let name = match name.as_str() {
        "doc" => "download",
        "preview" => "preview",
        "thumb" => "thumb",
        _ => return None,
    };
    let id = digits(id)?;
    Some(redirect(&format!("{base}/api/documents/{id}/{name}/")))
}

/// The numbers of the document and of the version that the client asks for.
pub(super) fn numbers(call: &Call) -> Result<(i64, Option<i64>), Failure> {
    let version = call.request.query.get("version");
    let version = version.filter(|version| !version.is_empty());
    let version = version.map(|version| digits(version).ok_or_else(Failure::not_found));
    Ok((call.request.id()?, version.transpose()?))
}

/// The version that the client asks for. This checks all rights, so nothing
/// about a file can be in an answer before.
async fn version(call: &Call) -> Result<StoredVersion, Failure> {
    let (id, version) = numbers(call)?;
    let archive = &call.request.state.archive;
    Ok(archive.stored_version(&call.actor, id, version).await?)
}

/// Opens the original or the archive file, also while it gets another name. The
/// version has the present names afterward.
pub(crate) async fn open(
    state: &State,
    actor: &Actor,
    version: &mut StoredVersion,
    folder: Folder,
) -> Result<OpenedFile, Failure> {
    let archive = &state.archive;
    let opened = archive.open_version(actor, &state.media, version, folder);
    let opened = opened.await.map_err(|reason| match reason {
        NotOpened::Lost => lost(version),
        NotOpened::Storage(error) => missing(version, &error),
        NotOpened::Archive(error) => error.into(),
    })?;
    note(state, version, folder, &opened.path, &opened.check).await;
    if opened.check == FileCheck::Other {
        let path = state.media.folder(folder).join(&opened.path);
        return Err(another(version, folder, &path, opened.metadata.len()));
    }
    Ok(opened)
}

async fn send(call: Call, usage: Use) -> Result<FileAnswer, Failure> {
    let mut version = version(&call).await?;
    let query = &call.request.query;
    // Only this spelling counts, as in the reference.
    let wants_original = query.get("original") == Some("true");
    let folder = match version.archive() {
        Some(_) if !wants_original => Folder::ArchiveFiles,
        _ => Folder::Originals,
    };
    let state = &call.request.state;
    let opened = open(state, &call.actor, &mut version, folder).await?;
    let (media_type, checksum) = match folder {
        // An archive file without a checksum comes from an old database.
        Folder::ArchiveFiles => (
            "application/pdf",
            version.archive_checksum.as_deref().unwrap_or("archive"),
        ),
        _ => (&*version.mime_type, &*version.checksum),
    };
    let wants_path = query.get("follow_formatting");
    let wants_path = wants_path.is_some_and(|value| {
        !value.is_empty() && value != "0" && !value.eq_ignore_ascii_case("false")
    });
    let name = match wants_path && !version.has_hidden_name() {
        true => opened.path,
        false => name_of(&version, &opened),
    };
    let file = ToSend {
        media_type: match (usage, media_type) {
            (Use::Show, media_type) => shown_as(media_type),
            (Use::Save, media_type) => media_type,
        },
        disposition: disposition(usage, &name),
        checksum,
        // A download is for a disk and not for a cache.
        is_kept: usage == Use::Show,
    };
    Ok(file.send(&call, &version, Content::Open(opened.file), opened.metadata))
}

/// The name for a client, with the extension of the stored file.
pub(crate) fn name_of(version: &StoredVersion, opened: &OpenedFile) -> String {
    let extension = Path::new(&opened.path).extension().unwrap_or_default();
    version.file_name(&extension.to_string_lossy())
}

/// The type for a file that a browser shall show. It would save a table.
pub(crate) fn shown_as(media_type: &str) -> &str {
    match media_type {
        "text/csv" | "application/csv" => "text/plain",
        media_type => media_type,
    }
}

async fn send_thumbnail(call: Call) -> Result<FileAnswer, Failure> {
    let version = version(&call).await?;
    let Location::At(folder, path) = version.thumbnail() else {
        return Err(lost(&version));
    };
    // Paperless-ngx writes over a thumbnail in place.
    let (media, name) = (call.request.state.media.clone(), path.clone());
    let loaded = blocking(move || media.load(folder, &name)).await;
    let loaded = loaded.map_err(|error| missing(&version, &error))?;
    let mut check = version.check_loaded(folder, &loaded);
    if check == FileCheck::Other {
        // A new thumbnail has just got the place of the old one.
        let archive = &call.request.state.archive;
        let is_coming = archive.is_coming_thumbnail(&version, &loaded);
        if is_coming.await? {
            check = FileCheck::Known;
        }
    }
    note(&call.request.state, &version, folder, &path, &check).await;
    if check == FileCheck::Other {
        let path = call.request.state.media.folder(folder).join(&path);
        return Err(another(&version, folder, &path, loaded.metadata.len()));
    }
    let disposition = format!("inline; filename=\"{path}\"");
    let file = ToSend {
        media_type: "image/webp",
        disposition: HeaderValue::from_str(&disposition)
            .unwrap_or(HeaderValue::from_static("inline")),
        checksum: &version.checksum,
        is_kept: true,
    };
    let content = Content::Loaded(loaded.content.into());
    Ok(file.send(&call, &version, content, loaded.metadata))
}

/// How a client gets a file.
struct ToSend<'a> {
    media_type: &'a str,
    disposition: HeaderValue,
    /// Of the content. A thumbnail has the one of the original.
    checksum: &'a str,
    /// A client may keep the file and ask whether it is still current.
    is_kept: bool,
}

impl ToSend<'_> {
    fn send(
        self,
        call: &Call,
        version: &StoredVersion,
        content: Content,
        metadata: Metadata,
    ) -> FileAnswer {
        let mark = mark_of(self.checksum, &metadata);
        let validators = self
            .is_kept
            .then(|| Validators::new(&mark, &metadata, version.modified_at));
        call.request.send(StoredFile {
            content,
            metadata,
            media_type: self.media_type.to_owned(),
            disposition: self.disposition,
            mark: Some(mark),
            validators,
        })
    }
}

/// Notes what a look at a file has found.
async fn note(
    state: &State,
    version: &StoredVersion,
    folder: Folder,
    path: &str,
    check: &FileCheck,
) {
    if let Err(error) = state.archive.note_check(version, folder, check).await {
        let path = state.media.folder(folder).join(path);
        tracing::warn!(
            "cannot note what is at {}, so the next request reads all of it again: {error}",
            escaped(path.display().to_string())
        );
    }
}

/// The client learns what happened, and only the log has the place of the file.
fn missing(version: &StoredVersion, error: &Error) -> Failure {
    let (document, id) = (version.document_id, version.id);
    let text = escaped(error.to_string());
    tracing::error!("cannot send the file {id} of the document {document}: {text}");
    match error {
        Error::Missing { .. }
        | Error::OtherUnicodeForm { .. }
        | Error::NotAFolder { .. }
        | Error::NotAFile { .. }
        | Error::NameRefused {
            reason: Refusal::SymbolicLink(_),
            ..
        } => not_there(),
        _ => Failure::Refused(
            StatusCode::INTERNAL_SERVER_ERROR,
            Text::StoredFileUnreadable,
        ),
    }
}

/// Another file is at the place of this one. The client does not learn that
/// there is something.
fn another(version: &StoredVersion, folder: Folder, path: &Path, size: u64) -> Failure {
    let path = escaped(path.display().to_string());
    let reason = match size {
        0 => "has no content",
        _ => {
            "is not the file that Depaper knows. paperless-ngx has replaced it, or somebody has \
             changed it, and Depaper cannot tell the two apart"
        }
    };
    let other_way = match folder {
        Folder::Originals => "If the new content is right, upload it as a new document",
        Folder::ArchiveFiles => "\"document_archiver\" makes it again from the original",
        _ => "\"document_thumbnails\" makes it again",
    };
    tracing::error!(
        "cannot send the file {} of the document {}: {path} {reason}. Put the known file back, for \
         example from a backup, and start Depaper again. {other_way}",
        version.id,
        version.document_id,
    );
    not_there()
}

/// An earlier look did not find the file.
fn lost(version: &StoredVersion) -> Failure {
    tracing::error!(
        "cannot send the file {} of the document {}: it is lost. \"depaper old-database report\" \
         says where it must be. Put it back and start Depaper again",
        version.id,
        version.document_id
    );
    not_there()
}

fn not_there() -> Failure {
    Failure::Refused(StatusCode::NOT_FOUND, Text::StoredFileMissing)
}
