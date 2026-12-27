//! Workflows with their triggers and actions. A client can only read them (#127).

use depaper_core::{
    Found, Order, Workflow, WorkflowAction, WorkflowEmail, WorkflowTrigger, WorkflowWebhook,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use crate::api::{Call, Failure, Filters, Resource, Shown};

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Workflow")]
pub(crate) struct WorkflowJson {
    id: i64,
    name: String,
    /// The workflows run in the order of this number.
    order: i32,
    enabled: bool,
    triggers: Vec<Shown<WorkflowTrigger>>,
    /// In the order in which they run
    actions: Vec<Shown<WorkflowAction>>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "WorkflowTrigger")]
pub(crate) struct TriggerJson {
    id: i64,
    /// 1 the import begins, 2 a document is new, 3 a document has changed, 4 at a time, 5 by
    /// hand
    r#type: i32,
    /// 1 the consumption folder, 2 the API, 3 a mail, 4 the web interface. An empty list
    /// stands for all of them.
    sources: Vec<i32>,
    filter_path: Option<String>,
    filter_filename: Option<String>,
    /// The ID of a mail rule
    filter_mailrule: Option<i64>,
    /// 0 none, 1 one of the words, 2 all words, 3 the exact text, 4 a regular expression, 5 a
    /// similar text
    matching_algorithm: i32,
    r#match: String,
    is_insensitive: bool,
    /// One of these tags
    filter_has_tags: Vec<i64>,
    filter_has_all_tags: Vec<i64>,
    filter_has_not_tags: Vec<i64>,
    filter_has_correspondent: Option<i64>,
    filter_has_any_correspondents: Vec<i64>,
    filter_has_not_correspondents: Vec<i64>,
    filter_has_document_type: Option<i64>,
    filter_has_any_document_types: Vec<i64>,
    filter_has_not_document_types: Vec<i64>,
    filter_has_storage_path: Option<i64>,
    filter_has_any_storage_paths: Vec<i64>,
    filter_has_not_storage_paths: Vec<i64>,
    /// A query as JSON in a text
    filter_custom_field_query: Option<String>,
    /// Days after the date, or before it with a minus
    schedule_offset_days: i32,
    schedule_is_recurring: bool,
    schedule_recurring_interval_days: i32,
    /// `added`, `created`, `modified` or `custom_field`
    schedule_date_field: String,
    schedule_date_custom_field: Option<i64>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "WorkflowAction")]
pub(crate) struct ActionJson {
    id: i64,
    /// 1 assign, 2 remove, 3 a mail, 4 a webhook, 5 remove a password, 6 the trash, 7 an
    /// external OCR service, 8 suggestions of a language model
    r#type: i32,
    /// A template with placeholders
    assign_title: Option<String>,
    assign_tags: Vec<i64>,
    assign_correspondent: Option<i64>,
    assign_document_type: Option<i64>,
    assign_storage_path: Option<i64>,
    /// The ID of a user
    assign_owner: Option<i64>,
    assign_view_users: Vec<i64>,
    assign_view_groups: Vec<i64>,
    assign_change_users: Vec<i64>,
    assign_change_groups: Vec<i64>,
    assign_custom_fields: Vec<i64>,
    /// The ID of a custom field is the name of its value.
    #[schemars(with = "Option<serde_json::Map<String, Value>>")]
    assign_custom_fields_values: Value,
    remove_all_tags: bool,
    remove_tags: Vec<i64>,
    remove_all_correspondents: bool,
    remove_correspondents: Vec<i64>,
    remove_all_document_types: bool,
    remove_document_types: Vec<i64>,
    remove_all_storage_paths: bool,
    remove_storage_paths: Vec<i64>,
    remove_all_custom_fields: bool,
    remove_custom_fields: Vec<i64>,
    remove_all_owners: bool,
    remove_owners: Vec<i64>,
    remove_all_permissions: bool,
    remove_view_users: Vec<i64>,
    remove_view_groups: Vec<i64>,
    remove_change_users: Vec<i64>,
    remove_change_groups: Vec<i64>,
    email: Option<EmailJson>,
    webhook: Option<WebhookJson>,
    /// For protected files. A user who may not change workflows gets ten asterisks for each
    /// password.
    #[schemars(with = "Option<Vec<String>>")]
    passwords: Value,
    /// Names of fields, such as `title` and `tags`
    #[schemars(with = "Option<Vec<String>>")]
    ai_suggestion_fields: Value,
    ai_create_missing: bool,
    ai_overwrite_existing: bool,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "WorkflowEmail")]
struct EmailJson {
    id: i64,
    /// A template with placeholders
    subject: String,
    /// A template with placeholders
    body: String,
    /// Addresses with commas between them
    to: String,
    include_document: bool,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "WorkflowWebhook")]
struct WebhookJson {
    id: i64,
    url: String,
    /// Whether `params` are the content, and not `body`
    use_params: bool,
    as_json: bool,
    /// Names and values. The values are templates.
    #[schemars(with = "Option<serde_json::Map<String, Value>>")]
    params: Value,
    body: Option<String>,
    /// Names and values. A user who may not change workflows gets ten asterisks for each
    /// value.
    #[schemars(with = "Option<serde_json::Map<String, Value>>")]
    headers: Value,
    include_document: bool,
}

impl TriggerJson {
    fn new(trigger: WorkflowTrigger) -> Self {
        let all = |field| trigger.references.all(field);
        let one = |field| trigger.references.one(field);
        Self {
            id: trigger.id,
            r#type: trigger.kind,
            sources: trigger.sources(),
            filter_mailrule: one("filter_mailrule"),
            matching_algorithm: trigger.match_algorithm,
            is_insensitive: trigger.match_ignores_case,
            filter_has_tags: all("filter_has_tags"),
            filter_has_all_tags: all("filter_has_all_tags"),
            filter_has_not_tags: all("filter_has_not_tags"),
            filter_has_correspondent: one("filter_has_correspondent"),
            filter_has_any_correspondents: all("filter_has_any_correspondents"),
            filter_has_not_correspondents: all("filter_has_not_correspondents"),
            filter_has_document_type: one("filter_has_document_type"),
            filter_has_any_document_types: all("filter_has_any_document_types"),
            filter_has_not_document_types: all("filter_has_not_document_types"),
            filter_has_storage_path: one("filter_has_storage_path"),
            filter_has_any_storage_paths: all("filter_has_any_storage_paths"),
            filter_has_not_storage_paths: all("filter_has_not_storage_paths"),
            schedule_date_custom_field: one("schedule_date_custom_field"),
            filter_path: trigger.filter_path,
            filter_filename: trigger.filter_filename,
            r#match: trigger.match_text,
            filter_custom_field_query: trigger.filter_custom_field_query,
            schedule_offset_days: trigger.schedule_offset_days,
            schedule_is_recurring: trigger.schedule_is_recurring,
            schedule_recurring_interval_days: trigger.schedule_interval_days,
            schedule_date_field: trigger.schedule_date_field,
        }
    }
}

impl ActionJson {
    /// The passwords and headers depend on who asks.
    fn new(action: WorkflowAction, call: &Call) -> Self {
        let archive = &call.request.state.archive;
        let secrets = archive.action_secrets(&call.actor, &action);
        let all = |field| action.references.all(field);
        let one = |field| action.references.one(field);
        Self {
            id: action.id,
            r#type: action.kind,
            assign_tags: all("assign_tags"),
            assign_correspondent: one("assign_correspondent"),
            assign_document_type: one("assign_document_type"),
            assign_storage_path: one("assign_storage_path"),
            assign_owner: one("assign_owner"),
            assign_view_users: all("assign_view_users"),
            assign_view_groups: all("assign_view_groups"),
            assign_change_users: all("assign_change_users"),
            assign_change_groups: all("assign_change_groups"),
            assign_custom_fields: all("assign_custom_fields"),
            assign_custom_fields_values: action.custom_field_values(),
            remove_all_tags: action.remove_all_tags,
            remove_tags: all("remove_tags"),
            remove_all_correspondents: action.remove_all_correspondents,
            remove_correspondents: all("remove_correspondents"),
            remove_all_document_types: action.remove_all_document_types,
            remove_document_types: all("remove_document_types"),
            remove_all_storage_paths: action.remove_all_storage_paths,
            remove_storage_paths: all("remove_storage_paths"),
            remove_all_custom_fields: action.remove_all_custom_fields,
            remove_custom_fields: all("remove_custom_fields"),
            remove_all_owners: action.remove_all_owners,
            remove_owners: all("remove_owners"),
            remove_all_permissions: action.remove_all_permissions,
            remove_view_users: all("remove_view_users"),
            remove_view_groups: all("remove_view_groups"),
            remove_change_users: all("remove_change_users"),
            remove_change_groups: all("remove_change_groups"),
            passwords: secrets.passwords,
            ai_suggestion_fields: action.suggestion_fields(),
            ai_create_missing: action.ai_create_missing,
            ai_overwrite_existing: action.ai_overwrite_existing,
            assign_title: action.assign_title,
            email: action.email.map(EmailJson::new),
            webhook: action
                .webhook
                .map(|webhook| WebhookJson::new(webhook, secrets.headers)),
        }
    }
}

impl EmailJson {
    fn new(email: WorkflowEmail) -> Self {
        Self {
            id: email.id,
            subject: email.subject,
            body: email.body,
            to: email.recipients,
            include_document: email.include_document,
        }
    }
}

impl WebhookJson {
    fn new(webhook: WorkflowWebhook, headers: Value) -> Self {
        Self {
            id: webhook.id,
            params: webhook.params(),
            url: webhook.url,
            use_params: webhook.use_params,
            as_json: webhook.as_json,
            body: webhook.body,
            headers,
            include_document: webhook.include_document,
        }
    }
}

/// The triggers or the actions of a workflow look as on their own paths.
fn parts<T: Resource>(objects: Vec<T>, call: &Call) -> Result<Vec<Shown<T>>, Failure> {
    let found = objects.into_iter().map(|object| Found {
        object,
        sharing: None,
    });
    found.map(|found| Shown::new(found, call)).collect()
}

impl Resource for Workflow {
    const PATHS: [&'static str; 2] = ["workflows/", "workflows/{id}/"];
    type Json = WorkflowJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_POSITION];

    fn json(self, call: &Call) -> Result<WorkflowJson, Failure> {
        Ok(WorkflowJson {
            id: self.id,
            name: self.name,
            order: self.position,
            enabled: self.is_enabled,
            triggers: parts(self.triggers, call)?,
            actions: parts(self.actions, call)?,
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        filters.ids();
        filters.boolean("enabled", "Whether it is turned on", Self::enabled);
        filters.number(
            "trigger_type",
            "The number of an event, for workflows with a trigger for it",
            Self::with_trigger,
        );
    }
}

impl Resource for WorkflowTrigger {
    const PATHS: [&'static str; 2] = ["workflow_triggers/", "workflow_triggers/{id}/"];
    type Json = TriggerJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_ID];

    fn json(self, _: &Call) -> Result<TriggerJson, Failure> {
        Ok(TriggerJson::new(self))
    }

    fn filters(_: &mut Filters<'_, Self>) {}
}

impl Resource for WorkflowAction {
    const PATHS: [&'static str; 2] = ["workflow_actions/", "workflow_actions/{id}/"];
    type Json = ActionJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_ID];

    fn json(self, call: &Call) -> Result<ActionJson, Failure> {
        Ok(ActionJson::new(self, call))
    }

    fn filters(_: &mut Filters<'_, Self>) {}
}
