//! Who changed what in a document.

use axum::Json;
use depaper_core::{Action, HistoryActor, HistoryEntry, Kind, Right};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::api::{Call, Endpoint, Failure, Permission};

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "LogEntry")]
pub(super) struct EntryJson {
    id: i64,
    #[schemars(extend("format" = "date-time"))]
    timestamp: String,
    /// `create` or `update`
    action: String,
    /// The name of each changed field. Usually, it has a list with the old and the
    /// new value. For tags and custom fields it is an object with a `type`. In
    /// `objects` are the names of the tags that you can see now, and `hidden` is
    /// the number of the others. Only Depaper has `hidden`.
    changes: Map<String, Value>,
    /// Null for a change by the server, or if the account is gone
    actor: Option<ActorJson>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "LogEntryActor")]
struct ActorJson {
    id: i64,
    /// Empty without the permission to view users, except for your own changes
    username: String,
}

pub(super) fn endpoint() -> Endpoint<Call> {
    // The archive asks for the permission to view the history. If the history
    // is off, the answer says so before.
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    Endpoint::new("documents/{id}/history/", permission).get("list", list)
}

/// A plain list without pages, as in v3.6.3.
async fn list(call: Call) -> Result<Json<Vec<EntryJson>>, Failure> {
    let archive = &call.request.state.archive;
    let entries = archive.history(&call.actor, call.request.id()?).await?;
    let entries = entries
        .into_iter()
        .map(|entry| EntryJson::new(entry, &call));
    Ok(Json(entries.collect()))
}

impl EntryJson {
    fn new(entry: HistoryEntry, call: &Call) -> Self {
        Self {
            id: entry.id,
            timestamp: call.utc_time(entry.recorded_at),
            action: entry.action,
            changes: entry.changes,
            actor: entry
                .actor
                .map(|HistoryActor { id, username }| ActorJson { id, username }),
        }
    }
}
