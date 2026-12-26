use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Expr, Order as Direction, Query};
use depaper_database::{Connection, FromRow, Record};
use serde_json::Value;

use super::References;
use super::secrets::Stored;
use crate::{Actor, Column, Error, Kind, Object, Order, Reading};

const COLUMNS: [&str; 17] = [
    "id",
    "workflow_id",
    "kind",
    "assign_title",
    "assign_custom_field_values",
    "remove_all_tags",
    "remove_all_correspondents",
    "remove_all_document_types",
    "remove_all_storage_paths",
    "remove_all_custom_fields",
    "remove_all_owners",
    "remove_all_permissions",
    "passwords",
    "ai_suggestion_fields",
    "ai_create_missing",
    "ai_overwrite_existing",
    "position",
];

/// Something that a workflow does with a document.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct WorkflowAction {
    pub id: i64,
    /// Empty for an action that was created alone.
    pub workflow_id: Option<i64>,
    /// The place among the actions of the workflow.
    pub position: i32,
    /// What it does, with the number of the API.
    pub kind: i32,
    pub assign_title: Option<String>,
    assign_custom_field_values: Option<String>,
    pub remove_all_tags: bool,
    pub remove_all_correspondents: bool,
    pub remove_all_document_types: bool,
    pub remove_all_storage_paths: bool,
    pub remove_all_custom_fields: bool,
    pub remove_all_owners: bool,
    pub remove_all_permissions: bool,
    /// For protected files. [`Archive::action_secrets`] opens them.
    ///
    /// [`Archive::action_secrets`]: crate::Archive::action_secrets
    #[sqlx(try_from = "Option<String>")]
    pub(super) passwords: Stored,
    ai_suggestion_fields: Option<String>,
    pub ai_create_missing: bool,
    pub ai_overwrite_existing: bool,
    #[sqlx(skip)]
    pub references: References,
    #[sqlx(skip)]
    pub email: Option<WorkflowEmail>,
    #[sqlx(skip)]
    pub webhook: Option<WorkflowWebhook>,
}

/// The mail of an action.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct WorkflowEmail {
    pub id: i64,
    action_id: i64,
    pub subject: String,
    pub body: String,
    /// Addresses with commas between them.
    pub recipients: String,
    pub include_document: bool,
}

/// The web request of an action.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct WorkflowWebhook {
    pub id: i64,
    action_id: i64,
    pub url: String,
    pub use_params: bool,
    pub as_json: bool,
    params: Option<String>,
    pub body: Option<String>,
    /// [`Archive::action_secrets`] opens them.
    ///
    /// [`Archive::action_secrets`]: crate::Archive::action_secrets
    #[sqlx(try_from = "Option<String>")]
    pub(super) headers: Stored,
    pub include_document: bool,
}

/// What the database has as a text, or `null`.
fn json(text: Option<&String>) -> Value {
    text.and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default()
}

impl WorkflowWebhook {
    /// The names and values that go into the request.
    pub fn params(&self) -> Value {
        json(self.params.as_ref())
    }
}

impl WorkflowAction {
    pub const BY_ID: Order<Self> = Order::by("id");

    /// The values for the assigned custom fields, with the ID of the field as the key.
    pub fn custom_field_values(&self) -> Value {
        json(self.assign_custom_field_values.as_ref())
    }

    /// The names of the fields that get suggestions of a language model.
    pub fn suggestion_fields(&self) -> Value {
        json(self.ai_suggestion_fields.as_ref())
    }

    /// The actions of these workflows in their order, by the ID of the workflow.
    pub(super) async fn of_workflows(
        connection: &mut Connection,
        workflows: &[i64],
    ) -> Result<BTreeMap<i64, Vec<Self>>, Error> {
        let workflow = Expr::col(Alias::new("workflow_id"));
        let rows = Query::select()
            .columns(COLUMNS.map(Alias::new))
            .from(Alias::new(Self::KIND.place().table))
            .and_where(connection.system().id_in_set(workflow, workflows))
            .order_by(Alias::new("position"), Direction::Asc)
            .order_by(Alias::new("id"), Direction::Asc)
            .take();
        let mut actions: Vec<Self> = connection.fetch_all(&rows).await?;
        Self::read_parts(connection, &mut actions).await?;
        let mut of_workflows: BTreeMap<i64, Vec<Self>> = BTreeMap::new();
        for action in actions {
            if let Some(workflow) = action.workflow_id {
                of_workflows.entry(workflow).or_default().push(action);
            }
        }
        Ok(of_workflows)
    }

    async fn read_parts(connection: &mut Connection, actions: &mut [Self]) -> Result<(), Error> {
        let ids: Vec<_> = actions.iter().map(|action| action.id).collect();
        let table = ("depaper_workflow_action_objects", "action_id");
        let mut references = References::read(connection, table, &ids).await?;
        let mut emails: BTreeMap<_, _> = parts(
            connection,
            "depaper_workflow_emails",
            &[
                "id",
                "action_id",
                "subject",
                "body",
                "recipients",
                "include_document",
            ],
            &ids,
        )
        .await?
        .into_iter()
        .map(|email: WorkflowEmail| (email.action_id, email))
        .collect();
        let mut webhooks: BTreeMap<_, _> = parts(
            connection,
            super::secrets::WEBHOOKS,
            &[
                "id",
                "action_id",
                "url",
                "use_params",
                "as_json",
                "params",
                "body",
                "headers",
                "include_document",
            ],
            &ids,
        )
        .await?
        .into_iter()
        .map(|webhook: WorkflowWebhook| (webhook.action_id, webhook))
        .collect();
        for action in actions {
            action.references = references.remove(&action.id).unwrap_or_default();
            action.email = emails.remove(&action.id);
            action.webhook = webhooks.remove(&action.id);
        }
        Ok(())
    }
}

/// The rows of a table that belong to these actions.
async fn parts<T: Record>(
    connection: &mut Connection,
    table: &'static str,
    columns: &[&'static str],
    actions: &[i64],
) -> Result<Vec<T>, Error> {
    let action = Expr::col(Alias::new("action_id"));
    let rows = Query::select()
        .columns(columns.iter().copied().map(Alias::new))
        .from(Alias::new(table))
        .and_where(connection.system().id_in_set(action, actions))
        .take();
    Ok(connection.fetch_all(&rows).await?)
}

impl Object for WorkflowAction {
    const KIND: Kind = Kind::WorkflowAction;
    type Details = ();

    fn columns(_: &Actor) -> Vec<Column> {
        COLUMNS.map(|name| Column::stored(Self::KIND, name)).into()
    }

    fn id(&self) -> i64 {
        self.id
    }

    async fn complete(
        connection: &mut Connection,
        _: &Reading<'_, Self>,
        actions: &mut [Self],
    ) -> Result<(), Error> {
        Self::read_parts(connection, actions).await
    }
}
