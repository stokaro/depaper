//! Workflows with their triggers and actions.

use std::collections::HashMap;

use depaper_database::FromRow;

use super::Records;
use super::record::{Field, Pair, Record, fields};
use crate::{Error, workflow};

#[derive(FromRow)]
struct Workflow {
    id: i64,
    name: String,
    position: i32,
    is_enabled: bool,
}

#[derive(FromRow)]
struct Trigger {
    id: i64,
    kind: i32,
    sources: String,
    filter_path: Option<String>,
    filter_filename: Option<String>,
    match_text: String,
    match_algorithm: i32,
    match_ignores_case: bool,
    filter_custom_field_query: Option<String>,
    schedule_offset_days: i32,
    schedule_is_recurring: bool,
    schedule_interval_days: i32,
    schedule_date_field: String,
}

#[derive(FromRow)]
struct Action {
    id: i64,
    position: i32,
    kind: i32,
    assign_title: Option<String>,
    assign_custom_field_values: Option<String>,
    remove_all_tags: bool,
    remove_all_correspondents: bool,
    remove_all_document_types: bool,
    remove_all_storage_paths: bool,
    remove_all_custom_fields: bool,
    remove_all_owners: bool,
    remove_all_permissions: bool,
    passwords: Option<String>,
    ai_suggestion_fields: Option<String>,
    ai_create_missing: bool,
    ai_overwrite_existing: bool,
}

#[derive(FromRow)]
struct Email {
    id: i64,
    subject: String,
    body: String,
    recipients: String,
    include_document: bool,
}

#[derive(FromRow)]
struct Webhook {
    id: i64,
    url: String,
    use_params: bool,
    as_json: bool,
    params: Option<String>,
    body: Option<String>,
    headers: Option<String>,
    include_document: bool,
}

/// The objects of a trigger or an action by their role.
type Objects = HashMap<String, Vec<i64>>;

/// These roles have one object.
const OF_TRIGGER: [&str; 5] = [
    "filter_mailrule",
    "filter_has_document_type",
    "filter_has_correspondent",
    "filter_has_storage_path",
    "schedule_date_custom_field",
];
const OF_ACTION: [&str; 4] = [
    "assign_document_type",
    "assign_correspondent",
    "assign_storage_path",
    "assign_owner",
];

/// These have a list.
const LISTS_OF_TRIGGER: [&str; 9] = [
    "filter_has_tags",
    "filter_has_all_tags",
    "filter_has_not_tags",
    "filter_has_any_document_types",
    "filter_has_not_document_types",
    "filter_has_any_correspondents",
    "filter_has_not_correspondents",
    "filter_has_any_storage_paths",
    "filter_has_not_storage_paths",
];
const LISTS_OF_ACTION: [&str; 16] = [
    "assign_tags",
    "assign_view_users",
    "assign_view_groups",
    "assign_change_users",
    "assign_change_groups",
    "assign_custom_fields",
    "remove_tags",
    "remove_document_types",
    "remove_correspondents",
    "remove_storage_paths",
    "remove_owners",
    "remove_view_users",
    "remove_view_groups",
    "remove_change_users",
    "remove_change_groups",
    "remove_custom_fields",
];

fn single<'a>(roles: &'a [&'static str], objects: &'a Objects) -> impl Iterator<Item = Pair> + 'a {
    roles.iter().map(|role| {
        let object = objects.get(*role).and_then(|objects| objects.first());
        (*role, Field::from(object.copied()))
    })
}

fn lists<'a>(roles: &'a [&'static str], objects: &'a Objects) -> impl Iterator<Item = Pair> + 'a {
    roles.iter().map(|role| {
        let objects = objects.get(*role).cloned().unwrap_or_default();
        (*role, Field::from(objects))
    })
}

impl Records<'_> {
    pub(super) async fn workflows(&mut self) -> Result<(), Error> {
        let triggers = self.triggers().await?;
        let actions = self.actions().await?;
        let sql = "SELECT * FROM depaper_workflows ORDER BY id";
        self.each(sql, |out, workflow: Workflow| {
            let id = workflow.id;
            let of_this = |lists: &HashMap<i64, Vec<i64>>| lists.get(&id).cloned();
            let fields = fields! {
                "name": workflow.name,
                "order": workflow.position,
                "enabled": workflow.is_enabled,
                "triggers": of_this(&triggers).unwrap_or_default(),
                "actions": of_this(&actions).unwrap_or_default(),
            };
            out.add(&Record::new("documents.workflow", id, fields))
        })
        .await
    }

    async fn objects_of(&mut self, owner: &str) -> Result<HashMap<i64, Objects>, Error> {
        let sql = format!(
            "SELECT {owner}_id, role, object_id FROM depaper_workflow_{owner}_objects \
             ORDER BY {owner}_id, role, object_id"
        );
        let mut all: HashMap<i64, Objects> = HashMap::new();
        for (id, role, object) in self.snapshot.all::<(i64, String, i64)>(sql).await? {
            let objects = all.entry(id).or_default();
            objects.entry(role).or_default().push(object);
        }
        Ok(all)
    }

    /// The triggers or actions of each workflow in their order.
    async fn of_workflows(&mut self, table: &str) -> Result<HashMap<i64, Vec<i64>>, Error> {
        let sql = format!(
            "SELECT workflow_id, id FROM {table} WHERE workflow_id IS NOT NULL \
             ORDER BY workflow_id, position, id"
        );
        self.lists(&sql).await
    }

    async fn triggers(&mut self) -> Result<HashMap<i64, Vec<i64>>, Error> {
        let mut objects = self.objects_of("trigger").await?;
        let sql = "SELECT * FROM depaper_workflow_triggers ORDER BY id";
        self.each(sql, |out, trigger: Trigger| {
            let id = trigger.id;
            let objects = objects.remove(&id).unwrap_or_default();
            let mut fields = Vec::from(fields! {
                "type": trigger.kind,
                "sources": trigger.sources,
                "filter_path": trigger.filter_path,
                "filter_filename": trigger.filter_filename,
                "match": trigger.match_text,
                "matching_algorithm": trigger.match_algorithm,
                "is_insensitive": trigger.match_ignores_case,
                "filter_custom_field_query": trigger.filter_custom_field_query,
                "schedule_offset_days": trigger.schedule_offset_days,
                "schedule_is_recurring": trigger.schedule_is_recurring,
                "schedule_recurring_interval_days": trigger.schedule_interval_days,
                "schedule_date_field": trigger.schedule_date_field,
            });
            fields.extend(single(&OF_TRIGGER, &objects));
            fields.extend(lists(&LISTS_OF_TRIGGER, &objects));
            out.add(&Record::new("documents.workflowtrigger", id, fields))
        })
        .await?;
        self.of_workflows("depaper_workflow_triggers").await
    }

    async fn actions(&mut self) -> Result<HashMap<i64, Vec<i64>>, Error> {
        let mut objects = self.objects_of("action").await?;
        let ids = |table: &str| format!("SELECT action_id, id FROM {table}");
        let emails: Vec<(i64, i64)> = self.snapshot.all(ids("depaper_workflow_emails")).await?;
        let emails: HashMap<_, _> = emails.into_iter().collect();
        let webhooks: Vec<(i64, i64)> = self.snapshot.all(ids("depaper_workflow_webhooks")).await?;
        let webhooks: HashMap<_, _> = webhooks.into_iter().collect();
        let sql = "SELECT * FROM depaper_workflow_actions ORDER BY id";
        self.each(sql, |out, action: Action| {
            let id = action.id;
            let objects = objects.remove(&id).unwrap_or_default();
            let passwords = action.passwords.map(|stored| {
                let (passwords, is_whole) = workflow::passwords_in_clear(out.seal, id, stored);
                out.opened(is_whole, &format!("a password of the workflow action {id}"));
                passwords
            });
            let mut fields = Vec::from(fields! {
                "type": action.kind,
                "order": action.position,
                "assign_title": action.assign_title,
            });
            let values = Field::stored(action.assign_custom_field_values);
            fields.push(("assign_custom_fields_values", values));
            fields.extend(fields! {
                "remove_all_tags": action.remove_all_tags,
                "remove_all_document_types": action.remove_all_document_types,
                "remove_all_correspondents": action.remove_all_correspondents,
                "remove_all_storage_paths": action.remove_all_storage_paths,
                "remove_all_owners": action.remove_all_owners,
                "remove_all_permissions": action.remove_all_permissions,
                "remove_all_custom_fields": action.remove_all_custom_fields,
                "email": emails.get(&id).copied(),
                "webhook": webhooks.get(&id).copied(),
                "passwords": passwords,
            });
            let suggestions = Field::stored(action.ai_suggestion_fields);
            fields.push(("ai_suggestion_fields", suggestions));
            fields.extend(fields! {
                "ai_create_missing": action.ai_create_missing,
                "ai_overwrite_existing": action.ai_overwrite_existing,
            });
            fields.extend(single(&OF_ACTION, &objects));
            fields.extend(lists(&LISTS_OF_ACTION, &objects));
            out.add(&Record::new("documents.workflowaction", id, fields))
        })
        .await?;
        let sql = "SELECT * FROM depaper_workflow_emails ORDER BY id";
        self.each(sql, |out, email: Email| {
            let fields = fields! {
                "subject": email.subject,
                "body": email.body,
                "to": email.recipients,
                "include_document": email.include_document,
            };
            let model = "documents.workflowactionemail";
            out.add(&Record::new(model, email.id, fields))
        })
        .await?;
        let sql = "SELECT * FROM depaper_workflow_webhooks ORDER BY id";
        self.each(sql, |out, webhook: Webhook| {
            let id = webhook.id;
            let headers = webhook.headers.map(|stored| {
                let (headers, is_whole) =
                    workflow::headers_in_clear(out.seal, id, &webhook.url, stored);
                out.opened(is_whole, &format!("a header of the webhook {id}"));
                headers
            });
            let mut fields = Vec::from(fields! {
                "url": webhook.url,
                "use_params": webhook.use_params,
                "as_json": webhook.as_json,
            });
            fields.push(("params", Field::stored(webhook.params)));
            fields.extend(fields! {
                "body": webhook.body,
                "headers": headers,
                "include_document": webhook.include_document,
            });
            let model = "documents.workflowactionwebhook";
            out.add(&Record::new(model, id, fields))
        })
        .await?;
        self.of_workflows("depaper_workflow_actions").await
    }
}
