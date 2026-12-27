//! How much the archive has. The dashboard shows it, and programs watch it.

use std::time::Duration;

use axum::Json;
use depaper_core::Statistics;
use schemars::JsonSchema;
use serde::Serialize;

use crate::api::{Call, Endpoint, Failure, Permission};

/// The numbers are less important than everything else that the server does. A
/// client gets 503 after this time and can ask later.
const LONGEST: Duration = Duration::from_secs(5);

/// How much the archive has. Everything counts only what the user can see. A
/// superuser and a user with `view_global_statistics` get the numbers of the
/// whole archive. Documents in the trash and older versions do not count.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Statistics")]
struct StatisticsJson {
    documents_total: u64,
    /// The documents with an inbox tag. Null if there is no such tag.
    documents_inbox: Option<u64>,
    /// The first inbox tag, or null
    inbox_tag: Option<i64>,
    /// All inbox tags, or null
    inbox_tags: Option<Vec<i64>>,
    /// The types of the original files, the largest number first
    document_file_type_counts: Vec<FileTypeCount>,
    /// The characters in the texts of all documents
    character_count: u64,
    /// Only Depaper has this. False for some time after an update of the server,
    /// while it still counts the texts of an older version
    character_count_is_complete: bool,
    tag_count: u64,
    correspondent_count: u64,
    document_type_count: u64,
    storage_path_count: u64,
    /// The highest archive serial number, or 0 if no document has one
    current_asn: i64,
}

#[derive(Serialize, JsonSchema)]
struct FileTypeCount {
    mime_type: String,
    mime_type_count: u64,
}

impl From<Statistics> for StatisticsJson {
    fn from(statistics: Statistics) -> Self {
        let inbox = statistics.inbox;
        Self {
            documents_total: statistics.documents,
            documents_inbox: inbox.as_ref().map(|inbox| inbox.documents),
            inbox_tag: inbox.as_ref().and_then(|inbox| inbox.tags.first().copied()),
            inbox_tags: inbox.map(|inbox| inbox.tags),
            document_file_type_counts: statistics
                .file_types
                .into_iter()
                .map(|(mime_type, mime_type_count)| FileTypeCount {
                    mime_type,
                    mime_type_count,
                })
                .collect(),
            character_count: statistics.characters.count,
            character_count_is_complete: statistics.characters.is_complete,
            tag_count: statistics.tags,
            correspondent_count: statistics.correspondents,
            document_type_count: statistics.document_types,
            storage_path_count: statistics.storage_paths,
            current_asn: statistics.highest_serial_number.unwrap_or(0),
        }
    }
}

pub(super) fn endpoint() -> Endpoint<Call> {
    // The numbers have the limits of the user already.
    Endpoint::new("statistics/", Permission::SignedIn).get("retrieve", read)
}

async fn read(call: Call) -> Result<Json<StatisticsJson>, Failure> {
    let archive = &call.request.state.archive;
    let statistics = archive.statistics(&call.actor, LONGEST).await?;
    Ok(Json(statistics.into()))
}
