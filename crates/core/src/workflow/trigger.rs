use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Expr, Order as Direction, Query};
use depaper_database::{Connection, FromRow};

use super::References;
use crate::{Actor, Column, Error, Kind, Object, Order, Reading};

const COLUMNS: [&str; 15] = [
    "id",
    "workflow_id",
    "position",
    "kind",
    "sources",
    "filter_path",
    "filter_filename",
    "match_text",
    "match_algorithm",
    "match_ignores_case",
    "filter_custom_field_query",
    "schedule_offset_days",
    "schedule_is_recurring",
    "schedule_interval_days",
    "schedule_date_field",
];

/// An event that starts a workflow, and the documents that it is for.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct WorkflowTrigger {
    pub id: i64,
    /// Empty for a trigger that was created alone.
    pub workflow_id: Option<i64>,
    pub position: i32,
    /// The event, with the number of the API.
    pub kind: i32,
    /// Numbers with commas between them.
    sources: String,
    pub filter_path: Option<String>,
    pub filter_filename: Option<String>,
    pub match_text: String,
    pub match_algorithm: i32,
    pub match_ignores_case: bool,
    /// A query for custom fields, as JSON.
    pub filter_custom_field_query: Option<String>,
    pub schedule_offset_days: i32,
    pub schedule_is_recurring: bool,
    pub schedule_interval_days: i32,
    pub schedule_date_field: String,
    #[sqlx(skip)]
    pub references: References,
}

impl WorkflowTrigger {
    pub const BY_ID: Order<Self> = Order::by("id");

    /// The ways of a file into the archive that count, with the numbers of the API. An
    /// empty list stands for all of them.
    pub fn sources(&self) -> Vec<i32> {
        let numbers = self.sources.split(',');
        numbers
            .filter_map(|number| number.trim().parse().ok())
            .collect()
    }

    /// The triggers of these workflows, by the ID of the workflow.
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
        let mut triggers: Vec<Self> = connection.fetch_all(&rows).await?;
        Self::read_references(connection, &mut triggers).await?;
        let mut of_workflows: BTreeMap<i64, Vec<Self>> = BTreeMap::new();
        for trigger in triggers {
            if let Some(workflow) = trigger.workflow_id {
                of_workflows.entry(workflow).or_default().push(trigger);
            }
        }
        Ok(of_workflows)
    }

    async fn read_references(
        connection: &mut Connection,
        triggers: &mut [Self],
    ) -> Result<(), Error> {
        let ids: Vec<_> = triggers.iter().map(|trigger| trigger.id).collect();
        let table = ("depaper_workflow_trigger_objects", "trigger_id");
        let mut references = References::read(connection, table, &ids).await?;
        for trigger in triggers {
            trigger.references = references.remove(&trigger.id).unwrap_or_default();
        }
        Ok(())
    }
}

impl Object for WorkflowTrigger {
    const KIND: Kind = Kind::WorkflowTrigger;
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
        triggers: &mut [Self],
    ) -> Result<(), Error> {
        Self::read_references(connection, triggers).await
    }
}
