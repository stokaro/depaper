//! The files of a document for its reader: the download, the preview and the
//! thumbnail.

use std::path::Path;

use axum::extract;
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use depaper_core::{Action, FileCheck, Kind, Location, Right, StoredVersion};
use depaper_storage::{Error, Folder, Refusal};

use crate::api::{
    ANY, Call, Content, Endpoint, Failure, FileAnswer, Parameter, Permission, StoredFile, Use,
    Validators, blocking, digits, disposition, mark_of,
};
use crate::notices::escaped;
use crate::redirect;
use crate::texts::Text;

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

async fn send(call: Call, usage: Use) -> Result<FileAnswer, Failure> {
    let version = version(&call).await?;
    let query = &call.request.query;
    // Only this spelling counts, as in the reference.
    let wants_original = query.get("original") == Some("true");
    let archive = version.archive().filter(|_| !wants_original);
    let (location, media_type, checksum) = match archive {
        Some(archive) => (
            archive,
            "application/pdf",
            // An archive file without a checksum comes from an old database.
            version.archive_checksum.as_deref().unwrap_or("archive"),
        ),
        None => (version.original(), &*version.mime_type, &*version.checksum),
    };
    let Location::At(folder, path) = location else {
        return Err(lost(&version));
    };
    let wants_path = query.get("follow_formatting");
    let wants_path = wants_path.is_some_and(|value| {
        !value.is_empty() && value != "0" && !value.eq_ignore_ascii_case("false")
    });
    let name = match wants_path && !version.has_hidden_name() {
        true => path.clone(),
        false => {
            let extension = Path::new(&path).extension().unwrap_or_default();
            version.file_name(&extension.to_string_lossy())
        }
    };
    let file = StoredName {
        folder,
        path: path.clone(),
        media_type: match (usage, media_type) {
            // A browser would save a table and not show it.
            (Use::Show, "text/csv" | "application/csv") => "text/plain",
            (_, media_type) => media_type,
        },
        disposition: disposition(usage, &name),
        checksum,
        // A download is for a disk and not for a cache.
        is_kept: usage == Use::Show,
    };
    file.send(&call, &version).await
}

async fn send_thumbnail(call: Call) -> Result<FileAnswer, Failure> {
    let version = version(&call).await?;
    let Location::At(folder, path) = version.thumbnail() else {
        return Err(lost(&version));
    };
    let disposition = format!("inline; filename=\"{path}\"");
    let file = StoredName {
        folder,
        path,
        media_type: "image/webp",
        disposition: HeaderValue::from_str(&disposition)
            .unwrap_or(HeaderValue::from_static("inline")),
        checksum: &version.checksum,
        is_kept: true,
    };
    file.send(&call, &version).await
}

/// A file that is not open yet.
struct StoredName<'a> {
    folder: Folder,
    path: String,
    media_type: &'a str,
    disposition: HeaderValue,
    /// Of the content. A thumbnail has the one of the original.
    checksum: &'a str,
    /// A client may keep the file and ask whether it is still current.
    is_kept: bool,
}

impl StoredName<'_> {
    async fn send(self, call: &Call, version: &StoredVersion) -> Result<FileAnswer, Failure> {
        let state = &call.request.state;
        let media = state.media.clone();
        let (known, folder) = (version.clone(), self.folder);
        let path = media.folder(folder).join(&self.path);
        let self_path = self.path.clone();
        let opened = blocking(move || {
            // Paperless-ngx writes over a thumbnail in place. The originals can
            // be too large for the memory.
            if matches!(folder, Folder::Thumbnails | Folder::OldThumbnails) {
                let file = media.load(folder, &self.path)?;
                let check = known.check_loaded(folder, &file);
                return Ok((check, Content::Loaded(file.content.into()), file.metadata));
            }
            let file = media.open_file(self.folder, &self.path)?;
            let metadata = file.metadata().map_err(|source| Error::Io {
                path: self.path.clone().into(),
                source,
            })?;
            let check = known.check(&media, self.folder, &self.path, &metadata)?;
            Ok((check, Content::Open(file), metadata))
        });
        let (check, content, metadata) = opened.await.map_err(|error| missing(version, &error))?;
        note(call, version, folder, &self_path, &check).await;
        if check == FileCheck::Other {
            return Err(another(version, folder, &path, metadata.len()));
        }
        let mark = mark_of(self.checksum, &metadata);
        let validators = self
            .is_kept
            .then(|| Validators::new(&mark, &metadata, version.modified_at));
        let file = StoredFile {
            content,
            metadata,
            media_type: self.media_type.to_owned(),
            disposition: self.disposition,
            mark: Some(mark),
            validators,
        };
        Ok(call.request.send(file))
    }
}

/// Notes what a look at a file has found.
pub(super) async fn note(
    call: &Call,
    version: &StoredVersion,
    folder: Folder,
    path: &str,
    check: &FileCheck,
) {
    let state = &call.request.state;
    if let Err(error) = state.archive.note_check(version, folder, check).await {
        let path = state.media.folder(folder).join(path);
        tracing::warn!(
            "cannot note what is at {}, so the next request reads all of it again: {error}",
            escaped(path.display().to_string())
        );
    }
}

/// The client learns what happened, and only the log has the place of the file.
pub(super) fn missing(version: &StoredVersion, error: &Error) -> Failure {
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
pub(super) fn another(version: &StoredVersion, folder: Folder, path: &Path, size: u64) -> Failure {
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
        _ => {
            "Depaper cannot make it again from the original yet, see \
             https://github.com/stokaro/depaper/issues/118"
        }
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
pub(super) fn lost(version: &StoredVersion) -> Failure {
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
