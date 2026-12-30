//! Workflows with their triggers and actions.

use std::time::Duration;

use axum::Json;
use depaper_core::{
    Action, Found, InputSecret, Kind, Order, ReferenceField, ReferenceInput, Right, ScheduledRuns,
    Workflow, WorkflowAction, WorkflowActionInput, WorkflowEmail, WorkflowEmailInput,
    WorkflowInput, WorkflowTrigger, WorkflowTriggerInput, WorkflowWebhook, WorkflowWebhookInput,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::api::{
    Body, Call, EditableResource, Endpoint, Failure, Fields, Filters, Input, Permission, Resource,
    Shown,
};

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Workflow")]
pub(crate) struct WorkflowJson {
    id: i64,
    name: String,
    /// The workflows run in the order of this number.
    order: i32,
    enabled: bool,
    /// Only after restoring a schedule from an export without run history.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    schedule_needs_review: bool,
    /// A local administrator must save the mail actions before they can send.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    mail_needs_review: bool,
    /// A local administrator must confirm these webhooks before delivery.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    webhook_needs_review: bool,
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
            mail_needs_review: self.mail_needs_review(),
            webhook_needs_review: self.webhook_needs_review(),
            id: self.id,
            name: self.name,
            order: self.position,
            enabled: self.is_enabled,
            schedule_needs_review: self.schedule_needs_review,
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

/// What the paths of the parts say about a missing value.
const KEEPS: &str = "Without it, a stored value stays.";

/// Leaves out what the client has not changed. It keeps the name `filter_mailrule`, because
/// `null` says something there, and the fields in `needed`.
fn leave_out_same(sent: &mut Map<String, Value>, current: &Value, needed: &[&str]) {
    sent.retain(|name, value| {
        let is_needed = name == "filter_mailrule" || needed.contains(&name.as_str());
        is_needed || current.get(name) != Some(value)
    });
}

/// A client can submit a whole action, including a dormant destination.
/// A port that is no longer allowed must not prevent turning off a webhook.
fn confirm_hook(sent: &Map<String, Value>, old: &Value, approve: bool) -> bool {
    let webhook = |kind: &Value| kind == 4 || kind == "4";
    webhook(sent.get("type").unwrap_or(&old["type"])) && (approve || !webhook(&old["type"]))
}

/// The same for the entries of a list with a known ID.
fn leave_out_same_in(sent: &mut Map<String, Value>, current: &Value, list: &str) {
    let approve = list == "actions"
        && sent.get("approve_webhooks").and_then(Fields::boolean_value) == Some(true);
    let entries = sent.get_mut(list).and_then(Value::as_array_mut);
    let known = current[list]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    for entry in entries
        .into_iter()
        .flatten()
        .filter_map(Value::as_object_mut)
    {
        let id = entry.get("id").filter(|id| !id.is_null()).cloned();
        let old = known
            .iter()
            .find(|old| id.is_some() && old.get("id") == id.as_ref());
        if let Some(old) = old {
            let needed: &[&str] = if list == "actions" && confirm_hook(entry, old, approve) {
                &["id", "webhook"]
            } else {
                &["id"]
            };
            leave_out_same(entry, old, needed);
        }
    }
}

impl EditableResource for Workflow {
    const LEAVES_OUT_SAME: bool = true;

    fn leave_out_same(sent: &mut Map<String, Value>, current: &Value) {
        leave_out_same_in(sent, current, "triggers");
        leave_out_same_in(sent, current, "actions");
    }

    fn input(fields: &mut Fields<'_>) -> WorkflowInput {
        let about = "The complete list. An entry with the ID of a trigger changes it, one without \
                     an ID adds one, and a trigger that is not in the list goes away.";
        let triggers = fields.field("triggers").required().about(about);
        let triggers = triggers.objects(|fields| {
            let id = fields.field("id").or_null(|field| field.id()).flatten();
            let mut input = trigger(fields, false);
            input.id = id;
            input
        });
        let about = "The complete list, in the order in which they run. The IDs count as for the \
                     triggers. In a new workflow, all actions are new.";
        let approve_webhooks = fields.field("approve_webhooks").boolean().unwrap_or(false);
        let actions = fields.field("actions").required().about(about);
        let actions = actions.objects(|fields| {
            let id = fields.field("id").or_null(|field| field.id()).flatten();
            let mut input = action(fields, approve_webhooks);
            input.id = id;
            input
        });
        WorkflowInput {
            approve_webhooks,
            name: fields.field("name").required().text(Self::LONGEST_NAME),
            position: fields.field("order").number_in(i32::MIN..=i32::MAX),
            is_enabled: fields.field("enabled").boolean(),
            triggers,
            actions,
        }
    }
}

struct Preview {
    workflow: Option<i64>,
    triggers: Vec<WorkflowTriggerInput>,
}

impl Input for Preview {
    fn name() -> String {
        "WorkflowSchedulePreview".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let workflow = fields
            .field("workflow")
            .about("Use this workflow's previous runs. Omit for a new workflow.")
            .id();
        let triggers = fields
            .field("triggers")
            .required()
            .about("For new schedules, send the complete triggers. For a saved trigger, send its ID and changes.")
            .objects(|fields| {
                let id = fields.field("id").or_null(|field| field.id()).flatten();
                let mut input = trigger(fields, false);
                input.id = id;
                input
            })
            .unwrap_or_default();
        Self { workflow, triggers }
    }
}

#[derive(Serialize, JsonSchema)]
struct WorkflowSchedulePreview {
    /// Distinct visible documents due now. Null if a filter failed or the time ran out.
    due: Option<usize>,
    /// Only a superuser can count the entire archive.
    all_documents: bool,
}

pub(super) fn preview_endpoint() -> Endpoint<Call> {
    let permission = Permission::Either(
        Right::To(Action::Add, Kind::Workflow),
        Right::To(Action::Change, Kind::Workflow),
    );
    Endpoint::new("workflows/schedule_preview/", permission).post("preview", preview)
}

async fn preview(
    call: Call,
    body: Body<Preview>,
) -> Result<Json<WorkflowSchedulePreview>, Failure> {
    let input = body.read(&call.request).await?;
    let scheduled = ScheduledRuns::new(call.request.state.imports.clone());
    let count = scheduled.preview(&call.actor, input.workflow, input.triggers);
    let due = tokio::time::timeout(Duration::from_secs(60), count)
        .await
        .unwrap_or(Ok(None))?;
    Ok(Json(WorkflowSchedulePreview {
        due,
        all_documents: call.actor.is_superuser(),
    }))
}

impl EditableResource for WorkflowTrigger {
    const LEAVES_OUT_SAME: bool = true;

    fn leave_out_same(sent: &mut Map<String, Value>, current: &Value) {
        leave_out_same(sent, current, &["type"]);
    }

    fn input(fields: &mut Fields<'_>) -> WorkflowTriggerInput {
        trigger(fields, true)
    }
}

impl EditableResource for WorkflowAction {
    const LEAVES_OUT_SAME: bool = true;

    fn leave_out_same(sent: &mut Map<String, Value>, current: &Value) {
        let activate = confirm_hook(sent, current, false);
        leave_out_same(sent, current, if activate { &["webhook"] } else { &[] });
    }

    fn input(fields: &mut Fields<'_>) -> WorkflowActionInput {
        action(fields, false)
    }
}

/// The IDs in all fields that name other objects.
fn references(fields: &mut Fields<'_>, names: &[ReferenceField]) -> ReferenceInput {
    let ids = names.iter().filter_map(|(name, _, has_several)| {
        let field = fields.field(name);
        let ids = match *has_several {
            true => field.ids(),
            false => {
                let id = field.or_null(|field| field.id());
                id.map(|id| id.into_iter().collect())
            }
        };
        Some((*name, ids?))
    });
    ids.collect()
}

fn trigger(fields: &mut Fields<'_>, needs_kind: bool) -> WorkflowTriggerInput {
    let kinds = &WorkflowTrigger::KINDS;
    let kind = fields.field("type");
    let kind = match needs_kind {
        true => kind.required().one_of(kinds),
        false => kind.about("A new trigger needs it.").one_of(kinds),
    };
    let sources = fields
        .field("sources")
        .about("An empty list stands for all of them. Without it, a new trigger gets 1, 2 and 3.");
    let sources = sources.some_of(&WorkflowTrigger::SOURCES);
    let mut text = |name| {
        let field = fields.field(name);
        field.text_or_null(WorkflowTrigger::LONGEST)
    };
    let (filter_path, filter_filename) = (text("filter_path"), text("filter_filename"));
    let query = fields.field("filter_custom_field_query");
    let query = query.about("A query as JSON in a text, as in the list of documents");
    let query = query.or_null(|field| field.long_text());
    let words = WorkflowTrigger::DATE_FIELDS.map(|name| (name, name));
    let days = i32::MIN..=i32::MAX;
    let references = references(fields, &WorkflowTrigger::REFERENCES);
    let mail_rule = references
        .iter()
        .find(|(name, _)| *name == "filter_mailrule");
    let mut input = WorkflowTriggerInput::default();
    input.is_for_every_file = mail_rule.is_some_and(|(_, ids)| ids.is_empty());
    input.kind = kind;
    input.sources = sources;
    input.filter_path = filter_path;
    input.filter_filename = filter_filename;
    input.match_text = fields
        .field("match")
        .text_or_empty(WorkflowTrigger::LONGEST);
    input.match_algorithm = fields
        .field("matching_algorithm")
        .one_of(&WorkflowTrigger::ALGORITHMS);
    input.match_ignores_case = fields.field("is_insensitive").boolean();
    input.filter_custom_field_query = query;
    input.schedule_offset_days = fields.field("schedule_offset_days").number_in(days);
    input.schedule_is_recurring = fields.field("schedule_is_recurring").boolean();
    input.schedule_interval_days = fields
        .field("schedule_recurring_interval_days")
        .number_in(1..=i32::MAX);
    input.schedule_date_field = fields.field("schedule_date_field").word(&words);
    input.references = references;
    input
}

fn action(fields: &mut Fields<'_>, approve_webhooks: bool) -> WorkflowActionInput {
    let title = fields
        .field("assign_title")
        .about("A template with placeholders");
    let title = title.or_null(|field| field.long_text());
    let values = fields.field("assign_custom_fields_values");
    let values = values
        .about("An object. The ID of a custom field is the name of its value.")
        .any();
    let passwords = fields
        .field("passwords")
        .about("A list of texts. Ten asterisks in each place stand for the stored passwords.");
    let passwords = passwords.any().map(InputSecret::new);
    let suggestions = fields.field("ai_suggestion_fields");
    let suggestions = suggestions
        .about("A list of names, such as `title` and `tags`")
        .any();
    let email = fields.field("email").about(KEEPS);
    let email = email.or_null(|field| field.object(email_input)).flatten();
    let webhook = fields.field("webhook").about(KEEPS);
    let webhook = webhook
        .or_null(|field| field.object(|fields| webhook_input(fields, approve_webhooks)))
        .flatten();
    let references = references(fields, &WorkflowAction::REFERENCES);
    let kind = fields.field("type").one_of(&WorkflowAction::KINDS);
    let mut flag = |name| fields.field(name).boolean();
    let mut input = WorkflowActionInput::default();
    input.kind = kind;
    input.assign_title = title;
    input.assign_custom_field_values = values;
    input.remove_all_tags = flag("remove_all_tags");
    input.remove_all_correspondents = flag("remove_all_correspondents");
    input.remove_all_document_types = flag("remove_all_document_types");
    input.remove_all_storage_paths = flag("remove_all_storage_paths");
    input.remove_all_custom_fields = flag("remove_all_custom_fields");
    input.remove_all_owners = flag("remove_all_owners");
    input.remove_all_permissions = flag("remove_all_permissions");
    input.passwords = passwords;
    input.ai_suggestion_fields = suggestions;
    input.ai_create_missing = flag("ai_create_missing");
    input.ai_overwrite_existing = flag("ai_overwrite_existing");
    input.references = references;
    input.email = email;
    input.webhook = webhook;
    input
}

/// A field that is missing here is a problem of the request, and nobody uses the value.
fn email_input(fields: &mut Fields<'_>) -> WorkflowEmailInput {
    let longest = WorkflowAction::LONGEST;
    let subject = fields.field("subject").required().text(longest);
    let body = fields.field("body").required().filled_text();
    let to = fields
        .field("to")
        .required()
        .about("Addresses with commas between them");
    let to = to.filled_text();
    WorkflowEmailInput {
        subject: subject.unwrap_or_default(),
        body: body.unwrap_or_default(),
        recipients: to.unwrap_or_default(),
        include_document: fields.field("include_document").boolean().unwrap_or(false),
    }
}

fn webhook_input(fields: &mut Fields<'_>, approve: bool) -> WorkflowWebhookInput {
    let url = fields.field("url").required().text(WorkflowAction::LONGEST);
    let headers = fields.field("headers").required_if(approve).about(
        "An object with names and values. Ten asterisks in each place stand for the stored \
         values, as long as the address is the same.",
    );
    let headers = InputSecret::new(headers.any().unwrap_or_default());
    let params = fields
        .field("params")
        .required_if(approve)
        .about("An object with names and values");
    let params = params.any().unwrap_or_default();
    let body = fields
        .field("body")
        .required_if(approve)
        .long_text_or_null()
        .flatten();
    let mut flag = |name| fields.field(name).required_if(approve).boolean();
    WorkflowWebhookInput {
        url: url.unwrap_or_default(),
        use_params: flag("use_params").unwrap_or(true),
        as_json: flag("as_json").unwrap_or(false),
        params,
        body,
        headers,
        include_document: flag("include_document").unwrap_or(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_old_destination_only_needs_checking_when_it_will_be_used() {
        let hook = json!({"url":"https://receiver.example.test:8443/hook"});
        for (old, new, approval, needed) in [
            (4, "1", false, false),
            (1, "4", false, true),
            (4, "4", false, false),
            (4, "4", true, true),
            (4, "1", true, false),
        ] {
            let before = json!({"id":9, "type":old, "webhook":hook});
            let next = json!({"id":9, "type":new, "webhook":hook});
            let mut workflow = json!({"actions":[next], "approve_webhooks":approval});
            let current = json!({"actions":[before]});
            Workflow::leave_out_same(workflow.as_object_mut().unwrap(), &current);
            assert_eq!(workflow["actions"][0].get("webhook").is_some(), needed);
            if !approval {
                let mut action = next;
                WorkflowAction::leave_out_same(action.as_object_mut().unwrap(), &before);
                assert_eq!(action.get("webhook").is_some(), needed);
            }
        }
    }
}
