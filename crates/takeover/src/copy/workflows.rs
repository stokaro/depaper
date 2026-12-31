use std::collections::{HashMap, HashSet};

use super::labels::Position;
use super::secrets::values_in_clear;
use super::{Copy, last_number, row};
use crate::Error;
use crate::old::{
    ACTION_OBJECTS, Action, Email, Link, TRIGGER_OBJECTS, Trigger, Webhook, Workflow,
    WorkflowAction, WorkflowRun, WorkflowTrigger,
};
use crate::portion::Portion;

/// In the old database, several workflows can use one trigger or action. In
/// Depaper it belongs to one workflow. The first one keeps the number, and each
/// other one gets a copy with a new number.
struct Numbers {
    given: HashSet<i64>,
    last: i64,
}

impl Numbers {
    fn next(&mut self, id: i64) -> i64 {
        if self.given.insert(id) {
            return id;
        }
        self.last += 1;
        self.last
    }
}

const NUMBERS: &str =
    "numbers of workflows that do not fit, which are the nearest possible ones now";
const COPIES: &str = "triggers and actions that several workflows shared, which are copies now";
const WITHOUT_PARTNER: &str =
    "triggers and actions of workflows, where the workflow or the other one does not exist";

/// An object in a filter of a trigger, or one that an action assigns: the role,
/// the kind and the number.
type Object = (&'static str, &'static str, i64);

impl Copy<'_, '_> {
    pub async fn workflows(&mut self) -> Result<(), Error> {
        // A direct takeover also copies the run history. The export format omits it.
        // Even a workflow with several kinds of triggers has a single switch.
        let mut scheduled = HashSet::new();
        let restore = self.writer.is_restore();
        if restore {
            let sql = "SELECT DISTINCT link.workflow_id FROM documents_workflow_triggers AS link \
                       JOIN documents_workflowtrigger AS event ON event.id = link.workflowtrigger_id \
                       WHERE event.type = 4";
            for (id,) in self.old.all::<(i64,)>(sql.into()).await? {
                scheduled.insert(id);
            }
        }
        self.each("ORDER BY id", |known, portion, workflow: Workflow| {
            known.add("workflow", workflow.id);
            let review = scheduled.contains(&workflow.id);
            known.paused_schedules += usize::from(review && workflow.enabled);
            known.enabled_workflows += usize::from(workflow.enabled && !review);
            portion.add(
                "depaper_workflows",
                row! {
                    id: workflow.id,
                    name: workflow.name,
                    position: known.in_32_bits(workflow.order, NUMBERS),
                    is_enabled: workflow.enabled && !review,
                    schedule_needs_review: review,
                    // Even when replacing the same ID, never reuse the old approval.
                    mail_revision: Option::<String>::None,
                    webhook_revision: Option::<String>::None,
                    // Restoring into the same installation must invalidate its
                    // local approval, even for an identical workflow ID.
                    ai_revision: restore.then(|| uuid::Uuid::new_v4().to_string()),
                },
            );
            Ok(())
        })
        .await?;
        self.triggers().await?;
        self.actions().await?;
        self.each("ORDER BY id", |known, portion, run: WorkflowRun| {
            if !known.has("workflow", run.workflow_id)
                || run.document_id.is_some_and(|id| !known.has("document", id))
            {
                known.leave_out("workflow runs without a workflow or document");
                return Ok(());
            }
            let transaction = run.transaction_id.as_deref();
            // Without a document, a deleted run was deleted for itself.
            let document = run.document_id.unwrap_or_default();
            if known.is_deleted_alone(document, run.deleted_at, transaction) {
                known.leave_out("deleted workflow runs");
                return Ok(());
            }
            portion.add(
                "depaper_workflow_runs",
                row! {
                    id: run.id,
                    workflow_id: run.workflow_id,
                    document_id: run.document_id,
                    trigger_kind: run.kind,
                    run_at: run.run_at,
                },
            );
            Ok(())
        })
        .await
    }

    async fn triggers(&mut self) -> Result<(), Error> {
        let used = self
            .all::<WorkflowTrigger>("ORDER BY workflow_id, id")
            .await?;
        let used: Vec<_> = used
            .into_iter()
            .map(|row| (row.workflow_id, row.trigger_id))
            .collect();
        let triggers = self.all::<Trigger>("ORDER BY id").await?;
        self.count_without_partner(&used, triggers.iter().map(|trigger| trigger.id).collect());
        let users = users(used.into_iter());
        let mut objects = self.objects(TRIGGER_OBJECTS).await?;
        let mut numbers = self
            .numbers("documents_workflowtrigger", "depaper_workflow_triggers")
            .await?;
        let mut portion = Portion::default();
        for old in triggers {
            let mut objects = objects.remove(&old.id).unwrap_or_default();
            let single = [
                (
                    "filter_has_correspondent",
                    "correspondent",
                    old.filter_has_correspondent_id,
                ),
                (
                    "filter_has_document_type",
                    "document_type",
                    old.filter_has_document_type_id,
                ),
                (
                    "filter_has_storage_path",
                    "storage_path",
                    old.filter_has_storage_path_id,
                ),
                ("filter_mailrule", "mail_rule", old.filter_mailrule_id),
                (
                    "schedule_date_custom_field",
                    "custom_field",
                    old.schedule_date_custom_field_id,
                ),
            ];
            objects.extend(references(single));
            for (n, (workflow, position)) in
                self.workflows_of(&users, old.id).into_iter().enumerate()
            {
                if n > 0 {
                    self.known.change(COPIES);
                }
                let id = numbers.next(old.id);
                portion.add(
                    "depaper_workflow_triggers",
                    row! {
                        id: id,
                        workflow_id: workflow,
                        position: position,
                        kind: old.kind,
                        sources: old.sources.as_str(),
                        filter_path: old.filter_path.as_deref(),
                        filter_filename: old.filter_filename.as_deref(),
                        match_text: old.matching.as_str(),
                        match_algorithm: old.matching_algorithm,
                        match_ignores_case: old.is_insensitive,
                        filter_custom_field_query: old.filter_custom_field_query.as_deref(),
                        schedule_offset_days:
                            self.known.in_32_bits(old.schedule_offset_days, NUMBERS),
                        schedule_is_recurring: old.schedule_is_recurring,
                        schedule_interval_days:
                            self.known.in_32_bits(old.schedule_recurring_interval_days, NUMBERS),
                        schedule_date_field: old.schedule_date_field.as_str(),
                    },
                );
                for (role, kind, object) in &objects {
                    portion.add(
                        "depaper_workflow_trigger_objects",
                        row! { trigger_id: id, role: *role, object_kind: *kind, object_id: *object, },
                    );
                }
            }
        }
        self.count_without_owner(&objects);
        self.writer.write(portion).await?;
        self.known
            .last_numbers
            .push(("depaper_workflow_triggers", numbers.last));
        Ok(())
    }

    async fn actions(&mut self) -> Result<(), Error> {
        let credentials = self.credentials;
        // The protected reader has sealed every password and header for its
        // destination. Never decide this from the spelling of a password.
        let store = |text: &str| {
            if credentials.is_protected() {
                text.to_owned()
            } else {
                values_in_clear(text)
            }
        };
        let used = self
            .all::<WorkflowAction>("ORDER BY workflow_id, id")
            .await?;
        let used: Vec<_> = used
            .into_iter()
            .map(|row| (row.workflow_id, row.action_id))
            .collect();
        let actions = self.all::<Action>("ORDER BY id").await?;
        self.count_without_partner(&used, actions.iter().map(|action| action.id).collect());
        let users = users(used.into_iter());
        let mut objects = self.objects(ACTION_OBJECTS).await?;
        let emails = self.all::<Email>("").await?;
        let emails: HashMap<_, _> = emails.into_iter().map(|email| (email.id, email)).collect();
        let webhooks = self.all::<Webhook>("").await?;
        let webhooks: HashMap<_, _> = webhooks.into_iter().map(|hook| (hook.id, hook)).collect();
        let mut numbers = self
            .numbers("documents_workflowaction", "depaper_workflow_actions")
            .await?;
        let mut email_numbers = self
            .numbers("documents_workflowactionemail", "depaper_workflow_emails")
            .await?;
        let mut webhook_numbers = self
            .numbers(
                "documents_workflowactionwebhook",
                "depaper_workflow_webhooks",
            )
            .await?;
        let mut portion = Portion::default();
        for old in actions {
            let mut objects = objects.remove(&old.id).unwrap_or_default();
            let single = [
                (
                    "assign_correspondent",
                    "correspondent",
                    old.assign_correspondent_id,
                ),
                (
                    "assign_document_type",
                    "document_type",
                    old.assign_document_type_id,
                ),
                (
                    "assign_storage_path",
                    "storage_path",
                    old.assign_storage_path_id,
                ),
                ("assign_owner", "user", old.assign_owner_id),
            ];
            objects.extend(references(single));
            for (n, (workflow, _)) in self.workflows_of(&users, old.id).into_iter().enumerate() {
                if n > 0 {
                    self.known.change(COPIES);
                }
                let id = numbers.next(old.id);
                portion.add(
                    "depaper_workflow_actions",
                    row! {
                        id: id,
                        workflow_id: workflow,
                        position: self.known.in_32_bits(old.order, NUMBERS),
                        kind: old.kind,
                        assign_title: old.assign_title.as_deref(),
                        assign_custom_field_values: old.assign_custom_fields_values.as_deref(),
                        remove_all_tags: old.remove_all_tags,
                        remove_all_correspondents: old.remove_all_correspondents,
                        remove_all_document_types: old.remove_all_document_types,
                        remove_all_storage_paths: old.remove_all_storage_paths,
                        remove_all_custom_fields: old.remove_all_custom_fields,
                        remove_all_owners: old.remove_all_owners,
                        remove_all_permissions: old.remove_all_permissions,
                        passwords: old.passwords.as_deref().map(store),
                        ai_suggestion_fields: old.ai_suggestion_fields.as_deref(),
                        ai_create_missing: old.ai_create_missing,
                        ai_overwrite_existing: old.ai_overwrite_existing,
                    },
                );
                for (role, kind, object) in &objects {
                    portion.add(
                        "depaper_workflow_action_objects",
                        row! { action_id: id, role: *role, object_kind: *kind, object_id: *object, },
                    );
                }
                let email = old.email_id.and_then(|id| emails.get(&id));
                if old.email_id.is_some() && email.is_none() {
                    self.known
                        .leave_out("mails of workflow actions that do not exist");
                }
                if let Some(email) = email {
                    portion.add(
                        "depaper_workflow_emails",
                        row! {
                            id: email_numbers.next(email.id),
                            action_id: id,
                            subject: email.subject.as_str(),
                            body: email.body.as_str(),
                            recipients: email.to.as_str(),
                            include_document: email.include_document,
                        },
                    );
                }
                let webhook = old.webhook_id.and_then(|id| webhooks.get(&id));
                if old.webhook_id.is_some() && webhook.is_none() {
                    self.known
                        .leave_out("web requests of workflow actions that do not exist");
                }
                if let Some(webhook) = webhook {
                    let open = |name, text| {
                        credentials.open("documents.workflowactionwebhook", webhook.id, name, text)
                    };
                    let url = open("url", webhook.url.clone())?;
                    let params = webhook
                        .params
                        .clone()
                        .map(|s| open("params", s))
                        .transpose()?;
                    let body = webhook.body.clone().map(|s| open("body", s)).transpose()?;
                    portion.add(
                        "depaper_workflow_webhooks",
                        row! {
                            id: webhook_numbers.next(webhook.id),
                            action_id: id,
                            url: url,
                            use_params: webhook.use_params,
                            as_json: webhook.as_json,
                            params: params,
                            body: body,
                            headers: webhook.headers.as_deref().map(store),
                            include_document: webhook.include_document,
                        },
                    );
                }
            }
        }
        self.count_without_owner(&objects);
        self.writer.write(portion).await?;
        self.known.last_numbers.extend([
            ("depaper_workflow_actions", numbers.last),
            ("depaper_workflow_emails", email_numbers.last),
            ("depaper_workflow_webhooks", webhook_numbers.last),
        ]);
        Ok(())
    }

    /// The workflows that use a trigger or an action, and its position there. A
    /// row that no workflow uses stays as it is.
    fn workflows_of(
        &self,
        users: &HashMap<i64, Vec<(i64, i64)>>,
        id: i64,
    ) -> Vec<(Option<i64>, i64)> {
        let users = users.get(&id).into_iter().flatten();
        let known: Vec<_> = users
            .filter(|(workflow, _)| self.known.has("workflow", *workflow))
            .map(|(workflow, position)| (Some(*workflow), *position))
            .collect();
        match known.is_empty() {
            true => vec![(None, 0)],
            false => known,
        }
    }

    /// Counts the pairs of a workflow and a trigger or action that have only one
    /// side.
    fn count_without_partner(&mut self, pairs: &[(i64, i64)], ids: HashSet<i64>) {
        for (workflow, id) in pairs {
            if !self.known.has("workflow", *workflow) || !ids.contains(id) {
                self.known.leave_out(WITHOUT_PARTNER);
            }
        }
    }

    /// Counts the objects that no trigger or action has taken.
    fn count_without_owner(&mut self, objects: &HashMap<i64, Vec<Object>>) {
        for _ in objects.values().flatten() {
            self.known
                .leave_out("objects of triggers and actions that do not exist");
        }
    }

    /// The numbers for a new table. Those of rows that are there already are not free.
    async fn numbers(&mut self, old: &str, new: &str) -> Result<Numbers, Error> {
        let given = self.writer.others.numbers.remove(new).unwrap_or_default();
        let last = given.iter().copied().max().unwrap_or_default();
        let last = last.max(last_number(&mut self.old, old).await?);
        Ok(Numbers { given, last })
    }

    async fn objects(&mut self, links: &[Link]) -> Result<HashMap<i64, Vec<Object>>, Error> {
        let mut objects: HashMap<_, Vec<_>> = HashMap::new();
        for link in links {
            let sql = format!(
                "SELECT CAST({} AS BIGINT), CAST({} AS BIGINT) FROM {} ORDER BY id",
                link.own_column,
                link.object_column,
                link.table()
            );
            for (owner, object) in self.old.all::<(i64, i64)>(sql).await? {
                let row = (link.role, link.kind, object);
                objects.entry(owner).or_default().push(row);
            }
        }
        Ok(objects)
    }
}

/// Groups pairs of a workflow and a trigger or action by the second number.
fn users(pairs: impl Iterator<Item = (i64, i64)>) -> HashMap<i64, Vec<(i64, i64)>> {
    let mut position = Position::default();
    let mut users: HashMap<_, Vec<_>> = HashMap::new();
    for (workflow, id) in pairs {
        let position = position.next(workflow);
        users.entry(id).or_default().push((workflow, position));
    }
    users
}

fn references<const N: usize>(
    single: [(&'static str, &'static str, Option<i64>); N],
) -> impl Iterator<Item = Object> {
    single
        .into_iter()
        .filter_map(|(role, kind, id)| Some((role, kind, id?)))
}
