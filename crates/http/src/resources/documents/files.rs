//! The files of a document for its reader: the download, the preview and the
//! thumbnail.

use std::path::Path;

use axum::extract;
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use depaper_core::{Action, Kind, Right, StoredVersion};
use depaper_storage::{Error, Folder, default_name, extension, thumbnail_name};

use crate::api::{
    ANY, Call, Endpoint, Failure, FileAnswer, Parameter, Permission, StoredFile, Use, Validators,
    blocking, digits, disposition,
};
use crate::notices::escaped;
use crate::redirect;

pub(super) fn endpoints() -> [Endpoint<Call>; 3] {
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    let version = || {
        let text = "The ID of a version. Without it, the newest one counts.";
        Parameter::number("version", text)
    };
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

/// The version that the client asks for. This checks all rights, so nothing
/// about a file can be in an answer before.
async fn version(call: &Call) -> Result<StoredVersion, Failure> {
    let version = call.request.query.get("version");
    let version = version.filter(|version| !version.is_empty());
    let version = version.map(|version| digits(version).ok_or_else(Failure::not_found));
    let (id, version) = (call.request.id()?, version.transpose()?);
    let archive = &call.request.state.archive;
    Ok(archive.stored_version(&call.actor, id, version).await?)
}

async fn send(call: Call, usage: Use) -> Result<FileAnswer, Failure> {
    let version = version(&call).await?;
    let query = &call.request.query;
    // Only this spelling counts, as in the reference.
    let wants_original = query.get("original") == Some("true");
    let archive = version.archive_path.clone().filter(|_| !wants_original);
    let (folder, path, media_type, checksum) = match archive {
        Some(path) => (
            Folder::ArchiveFiles,
            path,
            "application/pdf",
            // An archive file without a checksum comes from an old database.
            version.archive_checksum.as_deref().unwrap_or("archive"),
        ),
        None => (
            Folder::Originals,
            original_path(&version),
            &*version.mime_type,
            &*version.checksum,
        ),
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
        // A download is for a disk and not for a cache.
        checksum: (usage == Use::Show).then_some(checksum),
    };
    file.send(&call, &version).await
}

async fn send_thumbnail(call: Call) -> Result<FileAnswer, Failure> {
    let version = version(&call).await?;
    let path = thumbnail_name(version.id);
    let disposition = format!("inline; filename=\"{path}\"");
    let file = StoredName {
        folder: Folder::Thumbnails,
        path,
        media_type: "image/webp",
        disposition: HeaderValue::from_str(&disposition)
            .unwrap_or(HeaderValue::from_static("inline")),
        checksum: Some(&version.checksum),
    };
    file.send(&call, &version).await
}

fn original_path(version: &StoredVersion) -> String {
    let default = || default_name(version.id, &extension(&version.mime_type, false));
    version.original_path.clone().unwrap_or_else(default)
}

/// A file that is not open yet.
struct StoredName<'a> {
    folder: Folder,
    path: String,
    media_type: &'a str,
    disposition: HeaderValue,
    /// Of the content, for a client that may keep the file.
    checksum: Option<&'a str>,
}

impl StoredName<'_> {
    async fn send(self, call: &Call, version: &StoredVersion) -> Result<FileAnswer, Failure> {
        let media = call.request.state.media.clone();
        let opened = blocking(move || {
            let file = media.open_file(self.folder, &self.path)?;
            let metadata = file.metadata().map_err(|source| Error::Io {
                path: self.path.into(),
                source,
            })?;
            Ok((file, metadata))
        });
        let (file, metadata) = opened.await.map_err(|error| missing(version, &error))?;
        let validators = self
            .checksum
            .map(|checksum| Validators::new(checksum, &metadata, version.modified_at));
        let file = StoredFile {
            file,
            metadata,
            media_type: self.media_type.to_owned(),
            disposition: self.disposition,
            validators,
        };
        Ok(call.request.send(file))
    }
}

/// The client learns what happened, and only the log has the place of the file.
fn missing(version: &StoredVersion, error: &Error) -> Failure {
    let (document, id) = (version.document_id, version.id);
    let text = escaped(&error.to_string());
    tracing::error!("cannot send the file {id} of the document {document}: {text}");
    let (status, detail) = match error {
        Error::Missing { .. } | Error::OtherUnicodeForm { .. } | Error::NotAFolder { .. } => (
            StatusCode::NOT_FOUND,
            "The file of this document is missing on the server. The log of the server says where \
             it must be.",
        ),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "The server cannot read the file of this document. Its log has the reason.",
        ),
    };
    Failure::Refused(status, detail.into())
}
