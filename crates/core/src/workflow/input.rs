//! What a client can set. A field with `None` keeps its value, and in something new it gets
//! the default.

use serde_json::Value;

use super::{WorkflowAction, WorkflowTrigger};
use crate::Kind;

#[derive(Clone, Debug, Default)]
pub struct WorkflowInput {
    /// Confirm the submitted webhooks after an upgrade or a restore.
    pub approve_webhooks: bool,
    pub name: Option<String>,
    pub position: Option<i32>,
    pub is_enabled: Option<bool>,
    /// The complete new list, and the same for the actions. The actions run in this order.
    pub triggers: Option<Vec<WorkflowTriggerInput>>,
    pub actions: Option<Vec<WorkflowActionInput>>,
}

/// The IDs for a field of the API, such as `filter_has_tags`. See
/// [`WorkflowTrigger::REFERENCES`] and [`WorkflowAction::REFERENCES`].
pub type ReferenceInput = Vec<(&'static str, Vec<i64>)>;

/// A field of the API that names other objects, their kind, and whether it can have several.
pub type ReferenceField = (&'static str, Kind, bool);

#[derive(Clone, Debug, Default)]
pub struct WorkflowTriggerInput {
    /// Only for the list in a workflow
    pub id: Option<i64>,
    pub kind: Option<i32>,
    pub sources: Option<Vec<i32>>,
    pub filter_path: Option<Option<String>>,
    pub filter_filename: Option<Option<String>>,
    pub match_text: Option<String>,
    pub match_algorithm: Option<i32>,
    pub match_ignores_case: Option<bool>,
    pub filter_custom_field_query: Option<Option<String>>,
    pub schedule_offset_days: Option<i32>,
    pub schedule_is_recurring: Option<bool>,
    pub schedule_interval_days: Option<i32>,
    pub schedule_date_field: Option<&'static str>,
    pub references: ReferenceInput,
    /// Whether the request says itself that there is no mail rule. The interface always
    /// does, and means every file from the sources with it.
    pub is_for_every_file: bool,
    /// Where the values come from that the request does not have, if the workflow does not
    /// have this trigger yet.
    pub(super) model: Model<WorkflowTrigger>,
}

#[derive(Clone, Debug, Default)]
pub struct WorkflowActionInput {
    /// Only for the list in a workflow
    pub id: Option<i64>,
    pub kind: Option<i32>,
    pub assign_title: Option<Option<String>>,
    pub assign_custom_field_values: Option<Value>,
    pub remove_all_tags: Option<bool>,
    pub remove_all_correspondents: Option<bool>,
    pub remove_all_document_types: Option<bool>,
    pub remove_all_storage_paths: Option<bool>,
    pub remove_all_custom_fields: Option<bool>,
    pub remove_all_owners: Option<bool>,
    pub remove_all_permissions: Option<bool>,
    pub passwords: Option<InputSecret>,
    pub ai_suggestion_fields: Option<Value>,
    pub ai_create_missing: Option<bool>,
    pub ai_overwrite_existing: Option<bool>,
    pub references: ReferenceInput,
    pub email: Option<WorkflowEmailInput>,
    pub webhook: Option<WorkflowWebhookInput>,
    pub(super) model: Model<WorkflowAction>,
}

/// A mail as a whole. It replaces the one that the action has.
#[derive(Clone, Debug, Default)]
pub struct WorkflowEmailInput {
    pub subject: String,
    pub body: String,
    pub recipients: String,
    pub include_document: bool,
}

/// A web request as a whole. It replaces the one that the action has.
#[derive(Clone, Debug, Default)]
pub struct WorkflowWebhookInput {
    pub url: String,
    pub use_params: bool,
    pub as_json: bool,
    pub params: Value,
    pub body: Option<String>,
    pub headers: InputSecret,
    pub include_document: bool,
}

/// Passwords or headers in clear text, as the client sent them.
#[derive(Clone, Default)]
pub struct InputSecret {
    pub(super) value: Value,
    /// The client sent back what it had received. So the stored values stay, also those
    /// that nobody could enter today.
    pub(super) is_stored: bool,
}

impl InputSecret {
    pub fn new(value: Value) -> Self {
        Self {
            value,
            is_stored: false,
        }
    }
}

impl std::fmt::Debug for InputSecret {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("[hidden]")
    }
}

/// What an ID stands for that is not in the workflow.
#[derive(Clone, Debug, Default)]
pub(super) enum Model<T> {
    /// Nobody has looked it up, or it is for the workflow itself to say.
    #[default]
    Open,
    /// Something new, with these values in place of the defaults.
    Like(Box<T>),
}
