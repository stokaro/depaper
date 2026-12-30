use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order as Direction, Query};
use depaper_database::{Connection, FromRow};
use depaper_texts::Text;
use time::OffsetDateTime;

use super::input::{Model, ReferenceField, WorkflowTriggerInput};
use super::{Parts, References, hold_workflow_of};
use crate::document::FieldQuery;
use crate::object::Change;
use crate::{
    Actor, Column, Editable, Error, Kind, MatchAlgorithm, Object, Order, Problems, Reading,
};

/// The table with the references, and its column for the trigger.
const OBJECTS: (&str, &str) = ("depaper_workflow_trigger_objects", "trigger_id");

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
    pub(super) sources: String,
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

    /// One trigger, whoever may see it.
    pub(super) async fn one(connection: &mut Connection, id: i64) -> Result<Option<Self>, Error> {
        let row = Query::select()
            .columns(COLUMNS.map(Alias::new))
            .from(Alias::new(Self::KIND.place().table))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .take();
        let mut triggers: Vec<Self> = connection.fetch_all(&row).await?;
        Self::read_references(connection, &mut triggers).await?;
        Ok(triggers.pop())
    }

    async fn read_references(
        connection: &mut Connection,
        triggers: &mut [Self],
    ) -> Result<(), Error> {
        let ids: Vec<_> = triggers.iter().map(|trigger| trigger.id).collect();
        let mut references = References::read(connection, OBJECTS, &ids).await?;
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

impl WorkflowTrigger {
    pub const KINDS: [(i32, &'static str); 5] = [
        (Self::CONSUMPTION, "The import begins"),
        (2, "A document is new"),
        (3, "A document has changed"),
        (4, "At a time"),
        (5, "By hand"),
    ];
    pub(super) const CONSUMPTION: i32 = 1;

    pub const SOURCES: [(i32, &'static str); 4] = [
        (1, "The consumption folder"),
        (2, "The API"),
        (3, "A mail"),
        (4, "The web interface"),
    ];

    pub const ALGORITHMS: [(i32, &'static str); 6] = [
        (0, "None"),
        (1, "One of the words"),
        (2, "All words"),
        (3, "The exact text"),
        (
            MatchAlgorithm::RegularExpression as i32,
            "A regular expression",
        ),
        (5, "A similar text"),
    ];

    pub const DATE_FIELDS: [&'static str; 4] = ["added", "created", "modified", "custom_field"];

    /// The longest text of each field.
    pub const LONGEST: usize = 256;

    pub const REFERENCES: [ReferenceField; 14] = [
        ("filter_mailrule", Kind::MailRule, false),
        ("filter_has_tags", Kind::Tag, true),
        ("filter_has_all_tags", Kind::Tag, true),
        ("filter_has_not_tags", Kind::Tag, true),
        ("filter_has_correspondent", Kind::Correspondent, false),
        ("filter_has_any_correspondents", Kind::Correspondent, true),
        ("filter_has_not_correspondents", Kind::Correspondent, true),
        ("filter_has_document_type", Kind::DocumentType, false),
        ("filter_has_any_document_types", Kind::DocumentType, true),
        ("filter_has_not_document_types", Kind::DocumentType, true),
        ("filter_has_storage_path", Kind::StoragePath, false),
        ("filter_has_any_storage_paths", Kind::StoragePath, true),
        ("filter_has_not_storage_paths", Kind::StoragePath, true),
        ("schedule_date_custom_field", Kind::CustomField, false),
    ];

    /// A new trigger before anybody has said anything about it.
    pub(super) fn usual() -> Self {
        Self {
            id: 0,
            workflow_id: None,
            position: 0,
            kind: 0,
            // Not the web interface, as in v3.6.3.
            sources: "1,2,3".into(),
            filter_path: None,
            filter_filename: None,
            match_text: String::new(),
            match_algorithm: 0,
            match_ignores_case: true,
            filter_custom_field_query: None,
            schedule_offset_days: 0,
            schedule_is_recurring: false,
            schedule_interval_days: 1,
            schedule_date_field: Self::DATE_FIELDS[0].into(),
            references: References::default(),
        }
    }

    /// The same trigger without an ID.
    pub(super) fn into_model(mut self) -> Self {
        (self.id, self.workflow_id) = (0, None);
        self
    }

    /// The trigger after a change, with everything checked that needs no database. What was
    /// there before passes, because an old installation can have more than the API allows.
    pub(super) fn merged(
        old: Option<&Self>,
        input: WorkflowTriggerInput,
    ) -> Result<Self, Problems> {
        let model = match input.model {
            Model::Like(model) => Some(*model),
            Model::Open => None,
        };
        let has_kind = input.kind.is_some() || old.is_some() || model.is_some();
        let mut trigger = old.cloned().or(model).unwrap_or_else(Self::usual);
        macro_rules! set {
            ($($name:ident)*) => {
                $(if let Some(value) = input.$name {
                    trigger.$name = value;
                })*
            };
        }
        set! {
            kind match_text match_algorithm match_ignores_case schedule_offset_days
            schedule_is_recurring schedule_interval_days
        }
        // Without a text, a filter is none.
        let filled = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
        if let Some(path) = input.filter_path {
            trigger.filter_path = filled(path);
        }
        if let Some(name) = input.filter_filename {
            trigger.filter_filename = filled(name);
        }
        if let Some(query) = input.filter_custom_field_query {
            trigger.filter_custom_field_query = filled(query);
        }
        if let Some(field) = input.schedule_date_field {
            trigger.schedule_date_field = field.into();
        }
        if let Some(sources) = input.sources {
            let mut kept: Vec<String> = Vec::new();
            for source in sources.iter().map(ToString::to_string) {
                if !kept.contains(&source) {
                    kept.push(source);
                }
            }
            trigger.sources = kept.join(",");
        }
        trigger.references = trigger.references.with(input.references);

        let mut problems = Problems::default();
        if !has_kind {
            problems.add("type", Text::FieldRequired);
        }
        if old == Some(&trigger) {
            return problems.into_result(trigger);
        }
        let has_filter = trigger.filter_filename.is_some()
            || trigger.filter_path.is_some()
            || trigger.references.one("filter_mailrule").is_some();
        if trigger.kind == Self::CONSUMPTION && !has_filter && !input.is_for_every_file {
            problems.add(Problems::WHOLE, Text::ConsumptionWithoutFilter);
        }
        let rule = |trigger: &Self| (trigger.match_algorithm, trigger.match_text.clone());
        if trigger.match_algorithm == MatchAlgorithm::RegularExpression as i32
            && old.map(rule) != Some(rule(&trigger))
            && let Err(mistake) = depaper_matching::check(&trigger.match_text)
        {
            let reason = mistake.to_string();
            problems.add("match", Text::WrongExpression { reason });
        }
        problems.into_result(trigger)
    }

    /// The checks that need the database.
    pub(super) async fn problems(
        &self,
        connection: &mut Connection,
        actor: &Actor,
        old: Option<&Self>,
    ) -> Result<Problems, Error> {
        if old == Some(self) {
            return Ok(Problems::default());
        }
        let before = old.map(|old| &old.references);
        let checked = self
            .references
            .check(connection, actor, before, &Self::REFERENCES);
        let mut problems = checked.await?;
        let query = self.filter_custom_field_query.as_deref();
        let before = old.and_then(|old| old.filter_custom_field_query.as_deref());
        if let Some(query) = query.filter(|query| Some(*query) != before) {
            // Any day shows whether the query is right.
            let today = OffsetDateTime::now_utc().date();
            let checked = match FieldQuery::read(query) {
                Ok(query) => match query.condition(actor, connection, today).await {
                    Ok(_) => Ok(()),
                    Err(Error::WrongQuery(problem)) => Err(problem.message),
                    Err(error) => return Err(error),
                },
                Err(problem) => Err(problem.message),
            };
            if let Err(message) = checked {
                problems.add("filter_custom_field_query", message);
            }
        }
        Ok(problems)
    }
}

impl Editable for WorkflowTrigger {
    // Nothing in this table is unique.
    const TAKEN: (&'static str, Text) = (Problems::WHOLE, Text::NameTaken);
    type Input = WorkflowTriggerInput;

    fn changed(old: Option<&Self>, input: WorkflowTriggerInput) -> Result<Self, Problems> {
        Self::merged(old, input)
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        let text = |text: &Option<String>| Expr::from(text.as_deref());
        vec![
            ("position", self.position.into()),
            ("kind", self.kind.into()),
            ("sources", self.sources.as_str().into()),
            ("filter_path", text(&self.filter_path)),
            ("filter_filename", text(&self.filter_filename)),
            ("match_text", self.match_text.as_str().into()),
            ("match_algorithm", self.match_algorithm.into()),
            ("match_ignores_case", self.match_ignores_case.into()),
            (
                "filter_custom_field_query",
                text(&self.filter_custom_field_query),
            ),
            ("schedule_offset_days", self.schedule_offset_days.into()),
            ("schedule_is_recurring", self.schedule_is_recurring.into()),
            ("schedule_interval_days", self.schedule_interval_days.into()),
            (
                "schedule_date_field",
                self.schedule_date_field.as_str().into(),
            ),
        ]
    }

    async fn check(
        connection: &mut Connection,
        actor: &Actor,
        old: Option<&Self>,
        new: Option<&Self>,
    ) -> Result<(), Error> {
        Parts::check_deliveries(
            connection,
            actor,
            old.or(new).and_then(|trigger| trigger.workflow_id),
        )
        .await?;
        let Some(new) = new else {
            return Ok(());
        };
        let mut problems = new.problems(connection, actor, old).await?;
        if let Some(workflow) = new.workflow_id {
            let mut parts = Parts::read(connection, workflow).await?;
            let before = parts.problems();
            parts.replace_trigger(new);
            problems.extend(parts.new_problems(&before));
        }
        Ok(problems.into_result(())?)
    }

    /// Locks the workflow first, as a change of the workflow does.
    async fn hold_documents(
        connection: &mut Connection,
        id: i64,
        _: Option<(&Self, &WorkflowTriggerInput)>,
    ) -> Result<(), Error> {
        hold_workflow_of(connection, Self::KIND, id).await
    }

    async fn save_parts(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        if old.is_some_and(|old| old.references == self.references) {
            return Ok(());
        }
        let connection = &mut *change.connection;
        let written = self
            .references
            .write(connection, OBJECTS, id, &Self::REFERENCES);
        written.await
    }
}
