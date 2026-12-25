//! The technical details of the stored files, for a user who checks a file or
//! looks for it on the server.

use std::time::SystemTime;

use axum::Json;
use depaper_core::{
    Action, FileCheck, FileFacts, Kind, Location, ProcessingError, Property, Right, StoredVersion,
    escaped, has_properties,
};
use depaper_storage::{Error, Folder, Identity};
use schemars::JsonSchema;
use serde::Serialize;

use super::files;
use crate::api::{Call, Conditional, Endpoint, Failure, Permission, Validators, blocking};

const PDF: &str = "application/pdf";

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Metadata")]
struct MetadataJson {
    /// SHA-256 of the original
    original_checksum: String,
    /// In bytes. Null if the file is not at its place.
    original_size: Option<u64>,
    original_mime_type: String,
    /// The path below the folder of the originals. Only the owner of the document
    /// and superusers see it, because it can have the name of a label or a title
    /// that the document had before. For everybody else it is empty.
    media_filename: String,
    has_archive_version: bool,
    /// The properties inside a PDF or an office file. Null without the file.
    original_metadata: Option<Vec<PropertyJson>>,
    archive_checksum: Option<String>,
    /// The path below the folder of the archive files, for the same users
    archive_media_filename: Option<String>,
    /// The name of the file at the upload
    original_filename: Option<String>,
    archive_size: Option<u64>,
    archive_metadata: Option<Vec<PropertyJson>>,
    /// The language of the text in two letters
    lang: &'static str,
    barcodes: Vec<BarcodeJson>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "FileProperty")]
struct PropertyJson {
    namespace: String,
    prefix: String,
    key: String,
    value: String,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Barcode")]
struct BarcodeJson {
    /// Counted from 1
    page: i32,
    value: String,
    format: String,
}

/// A file at its place, as it was at the first look.
struct Seen {
    folder: Folder,
    path: String,
    size: u64,
    modified: SystemTime,
    identity: Identity,
}

pub(super) fn endpoint() -> Endpoint<Call> {
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    Endpoint::new("documents/{id}/metadata/", permission)
        .get("retrieve", metadata)
        .parameters(vec![files::version_parameter()])
}

async fn metadata(call: Call) -> Result<Conditional<MetadataJson>, Failure> {
    let (id, version) = files::numbers(&call)?;
    let imports = &call.request.state.imports;
    let facts = imports.file_facts(&call.actor, id, version).await?;
    let stored = &facts.stored;
    let original = look(&call, stored, stored.original()).await;
    let archive = match stored.archive() {
        Some(archive) => look(&call, stored, archive).await,
        None => None,
    };
    let mut json = MetadataJson::new(&facts);
    json.original_size = original.as_ref().map(|seen| seen.size);
    json.archive_size = archive.as_ref().map(|seen| seen.size);

    // The files are read only for a client without a current copy.
    let times = [&original, &archive].map(|seen| seen.as_ref().map(|seen| seen.modified));
    let validators = Validators::of_answer(&json, &times, stored.modified_at);
    if call.request.has_current(&validators) {
        return Ok(Conditional::Current(validators));
    }
    let original_type = stored.mime_type.to_ascii_lowercase();
    let files = [(original, &*original_type), (archive, PDF)];
    [json.original_metadata, json.archive_metadata] = properties(&call, stored, files).await;
    if json.original_metadata.is_none() {
        json.original_size = None;
    }
    if json.archive_metadata.is_none() {
        json.archive_size = None;
    }
    Ok(Conditional::New(Json(json), validators))
}

impl MetadataJson {
    fn new(facts: &FileFacts) -> Self {
        let stored = &facts.stored;
        let barcodes = facts.barcodes.iter().map(|barcode| BarcodeJson {
            page: barcode.page,
            value: barcode.value.clone(),
            format: barcode.format.clone(),
        });
        Self {
            original_checksum: stored.checksum.clone(),
            original_size: None,
            original_mime_type: stored.mime_type.clone(),
            media_filename: stored.shown_original(),
            has_archive_version: stored.archive().is_some(),
            original_metadata: None,
            archive_checksum: stored.archive_checksum.clone(),
            archive_media_filename: stored.shown_archive(),
            original_filename: facts.original_name.clone(),
            archive_size: None,
            archive_metadata: None,
            lang: facts.language,
            barcodes: barcodes.collect(),
        }
    }
}

/// Looks for a file, and checks that it is the one of this version. Without it,
/// the rest of the answer is still useful.
async fn look(call: &Call, version: &StoredVersion, place: Location) -> Option<Seen> {
    let Location::At(folder, path) = place else {
        files::lost(version);
        return None;
    };
    let media = call.request.state.media.clone();
    let (known, name) = (version.clone(), path.clone());
    let looked = blocking(move || {
        let file = media.open_file(folder, &name)?;
        let metadata = file.metadata().map_err(|source| Error::Io {
            path: name.clone().into(),
            source,
        })?;
        let check = known.check(&media, folder, &name, &metadata)?;
        Ok((metadata, check))
    });
    let (metadata, check) = match looked.await {
        Ok(found) => found,
        Err(error) => {
            files::missing(version, &error);
            return None;
        }
    };
    files::note(call, version, folder, &path, &check).await;
    if check == FileCheck::Other {
        let place = call.request.state.media.folder(folder).join(&path);
        files::another(version, folder, &place, metadata.len());
        return None;
    }
    Some(Seen {
        folder,
        path,
        size: metadata.len(),
        modified: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        identity: Identity::of(&metadata),
    })
}

/// For each file: nothing if it is not there, and an empty list if its type has
/// no properties, or if nobody can read them.
async fn properties(
    call: &Call,
    version: &StoredVersion,
    files: [(Option<Seen>, &str); 2],
) -> [Option<Vec<PropertyJson>>; 2] {
    let state = &call.request.state;
    let readable = files.iter().filter(|(_, kind)| has_properties(kind));
    let readable = readable.filter_map(|(seen, kind)| Some((seen.as_ref()?, *kind)));
    let readable = readable.map(|(seen, kind)| (seen.folder, &*seen.path, kind));
    let readable: Vec<_> = readable.collect();
    let unread = |error| {
        note_unread(version.id, &error);
        Vec::new()
    };
    let read = state.imports.properties(&call.actor, &readable).await;
    let mut read = read
        .unwrap_or_else(|error| {
            note_unread(version.id, &error);
            Vec::new()
        })
        .into_iter();
    let mut lists = [None, None];
    for (list, (seen, kind)) in lists.iter_mut().zip(files) {
        let Some(seen) = seen else { continue };
        if !has_properties(kind) {
            *list = Some(Vec::new());
            continue;
        }
        let found = read
            .next()
            .map_or_else(Vec::new, |read| read.unwrap_or_else(unread));
        // An old installation can put the file of another document here at any time.
        let media = state.media.clone();
        let now = blocking(move || media.identity(seen.folder, &seen.path)).await;
        if now == Some(seen.identity) {
            *list = Some(found.into_iter().map(PropertyJson::from).collect());
        }
    }
    lists
}

fn note_unread(id: i64, error: &ProcessingError) {
    let reason = escaped(error.to_string());
    match error {
        ProcessingError::File(_) => {
            tracing::debug!("the file {id} has no properties that can be read: {reason}");
        }
        _ => tracing::warn!("cannot read the properties of the file {id}: {reason}"),
    }
}

impl From<Property> for PropertyJson {
    fn from(property: Property) -> Self {
        Self {
            namespace: property.namespace,
            prefix: property.prefix,
            key: property.key,
            value: property.value,
        }
    }
}
