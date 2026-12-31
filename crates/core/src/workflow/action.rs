use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order as Direction, Query};
use depaper_database::{Connection, FromRow, Record};
use depaper_texts::Text;
use serde_json::Value;

use super::input::{Model, ReferenceField, WorkflowActionInput, WorkflowWebhookInput};
use super::secrets::{ActionSecrets, Stored, WEBHOOKS};
use super::{Parts, References, hold_workflow_of, titles, write_row};
use crate::document::custom_field::read_fields;
use crate::object::Change;
use crate::{Actor, Archive, Column, Editable, Error, Kind, Object, Order, Problems, Reading};

/// The table with the references, and its column for the action.
const OBJECTS: (&str, &str) = ("depaper_workflow_action_objects", "action_id");
const EMAILS: &str = "depaper_workflow_emails";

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

    /// An assignment for a test of what actions do.
    #[cfg(test)]
    pub(super) fn assigning(references: References, values: &str) -> Self {
        Self {
            references,
            assign_custom_field_values: Some(values.into()),
            ..Self::usual()
        }
    }

    /// The values for the assigned custom fields, with the ID of the field as the key.
    pub fn custom_field_values(&self) -> Value {
        json(self.assign_custom_field_values.as_ref())
    }

    /// Use the same field list for the local preview and the background task.
    /// A malformed action must never turn into a request for all fields.
    pub fn suggested_names(fields: &Value) -> Option<Vec<&str>> {
        let mut names = Vec::new();
        for field in fields.as_array()? {
            let name = field.as_str()?;
            if !matches!(
                name,
                "title" | "created" | "correspondent" | "document_type" | "storage_path" | "tags"
            ) {
                return None;
            }
            if !names.contains(&name) {
                names.push(name);
            }
        }
        (!names.is_empty()).then_some(names)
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

    /// One action, whoever may see it.
    pub(super) async fn one(connection: &mut Connection, id: i64) -> Result<Option<Self>, Error> {
        let row = Query::select()
            .columns(COLUMNS.map(Alias::new))
            .from(Alias::new(Self::KIND.place().table))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .take();
        let mut actions: Vec<Self> = connection.fetch_all(&row).await?;
        Self::read_parts(connection, &mut actions).await?;
        Ok(actions.pop())
    }

    async fn read_parts(connection: &mut Connection, actions: &mut [Self]) -> Result<(), Error> {
        let ids: Vec<_> = actions.iter().map(|action| action.id).collect();
        let mut references = References::read(connection, OBJECTS, &ids).await?;
        let mut emails: BTreeMap<_, _> = parts(
            connection,
            EMAILS,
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
            WEBHOOKS,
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

impl WorkflowAction {
    pub const KINDS: [(i32, &'static str); 8] = [
        (1, "Assign something"),
        (2, "Remove something"),
        (Self::EMAIL, "Send a mail"),
        (Self::WEBHOOK, "Send a web request"),
        (Self::PASSWORDS, "Remove the password of a file"),
        (6, "Move the document to the trash"),
        (Self::REMOTE_OCR, "Read the text with a service"),
        (Self::SUGGESTIONS, "Apply suggestions of a language model"),
    ];
    const EMAIL: i32 = 3;

    pub(super) fn sends_mail(&self) -> bool {
        self.kind == Self::EMAIL
    }

    pub(super) fn sends_webhook(&self) -> bool {
        self.kind == Self::WEBHOOK
    }

    const WEBHOOK: i32 = 4;
    const PASSWORDS: i32 = 5;
    pub(super) const REMOTE_OCR: i32 = 7;
    pub(super) const SUGGESTIONS: i32 = 8;

    pub const SUGGESTION_FIELDS: [&'static str; 6] = [
        "correspondent",
        "created",
        "document_type",
        "storage_path",
        "tags",
        "title",
    ];

    /// The longest subject of a mail and the longest address of a web request.
    pub const LONGEST: usize = 256;

    pub const REFERENCES: [ReferenceField; 20] = [
        ("assign_tags", Kind::Tag, true),
        ("assign_correspondent", Kind::Correspondent, false),
        ("assign_document_type", Kind::DocumentType, false),
        ("assign_storage_path", Kind::StoragePath, false),
        ("assign_owner", Kind::User, false),
        ("assign_view_users", Kind::User, true),
        ("assign_view_groups", Kind::Group, true),
        ("assign_change_users", Kind::User, true),
        ("assign_change_groups", Kind::Group, true),
        (Self::ASSIGNED_FIELDS, Kind::CustomField, true),
        ("remove_tags", Kind::Tag, true),
        ("remove_correspondents", Kind::Correspondent, true),
        ("remove_document_types", Kind::DocumentType, true),
        ("remove_storage_paths", Kind::StoragePath, true),
        ("remove_custom_fields", Kind::CustomField, true),
        ("remove_owners", Kind::User, true),
        ("remove_view_users", Kind::User, true),
        ("remove_view_groups", Kind::Group, true),
        ("remove_change_users", Kind::User, true),
        ("remove_change_groups", Kind::Group, true),
    ];
    const ASSIGNED_FIELDS: &str = "assign_custom_fields";
    const FIELD_VALUES: &str = "assign_custom_fields_values";

    /// A new action before anybody has said anything about it.
    fn usual() -> Self {
        Self {
            id: 0,
            workflow_id: None,
            position: 0,
            kind: 1,
            assign_title: None,
            assign_custom_field_values: Some("{}".into()),
            remove_all_tags: false,
            remove_all_correspondents: false,
            remove_all_document_types: false,
            remove_all_storage_paths: false,
            remove_all_custom_fields: false,
            remove_all_owners: false,
            remove_all_permissions: false,
            passwords: Stored::default(),
            ai_suggestion_fields: None,
            ai_create_missing: false,
            ai_overwrite_existing: false,
            references: References::default(),
            email: None,
            webhook: None,
        }
    }

    /// The action after a change, with everything checked that needs no database. What was
    /// there before passes, because an old installation can have more than the API allows.
    pub(super) fn merged(old: Option<&Self>, input: WorkflowActionInput) -> Result<Self, Problems> {
        let model = match input.model {
            Model::Like(model) => Some(*model),
            Model::Open => None,
        };
        let mut problems = Problems::default();
        let mut action = old.cloned().or(model).unwrap_or_else(Self::usual);
        // A non-mail action can still have old addresses. Switching its type
        // must never activate them without an explicit mail configuration.
        if input.kind == Some(Self::EMAIL) && !action.sends_mail() && input.email.is_none() {
            return Err(Problems::one(Problems::WHOLE, Text::EmailMissing));
        }
        if input.kind == Some(Self::WEBHOOK) && !action.sends_webhook() && input.webhook.is_none() {
            return Err(Problems::one(Problems::WHOLE, Text::WebhookMissing));
        }
        macro_rules! set {
            ($($name:ident)*) => {
                $(if let Some(value) = input.$name {
                    action.$name = value;
                })*
            };
        }
        set! {
            kind remove_all_tags remove_all_correspondents remove_all_document_types
            remove_all_storage_paths remove_all_custom_fields remove_all_owners
            remove_all_permissions ai_create_missing ai_overwrite_existing
        }
        if let Some(title) = input.assign_title {
            action.assign_title = title.filter(|title| !title.trim().is_empty());
        }
        if let Some(values) = input.assign_custom_field_values
            && values != action.custom_field_values()
        {
            if !has_field_ids(&values) {
                problems.add(Self::FIELD_VALUES, Text::WrongFieldIds);
            }
            action.assign_custom_field_values = text_of(&values);
        }
        if let Some(fields) = input.ai_suggestion_fields {
            action.ai_suggestion_fields = text_of(&fields);
        }
        if let Some(sent) = input.passwords.filter(|sent| !sent.is_stored) {
            match action.passwords.passwords(sent.value) {
                Ok(passwords) => action.passwords = passwords,
                Err(message) => problems.add("passwords", message),
            }
        }
        if let Some(email) = input.email {
            action.email = Some(WorkflowEmail {
                id: action.email.map_or(0, |email| email.id),
                action_id: action.id,
                subject: email.subject,
                body: email.body,
                recipients: email.recipients,
                include_document: email.include_document,
            });
        }
        if let Some(webhook) = input.webhook {
            match WorkflowWebhook::merged(action.webhook.as_ref(), action.id, webhook) {
                Ok(webhook) => action.webhook = Some(webhook),
                Err(message) => problems.add("webhook", message),
            }
        }
        action.references = action.references.with(input.references);
        // One message about the same thing is enough.
        if old != Some(&action) && problems.is_empty() {
            action.check_kind(&mut problems);
        }
        problems.into_result(action)
    }

    /// Whether the action has what its kind needs.
    fn check_kind(&self, problems: &mut Problems) {
        let missing = match self.kind {
            Self::EMAIL if self.email.is_none() => Text::EmailMissing,
            Self::WEBHOOK if self.webhook.is_none() => Text::WebhookMissing,
            Self::PASSWORDS if !self.passwords.has_passwords() => Text::PasswordsMissing,
            Self::SUGGESTIONS if !self.has_suggestions() => Text::SuggestionFieldsMissing {
                fields: Self::SUGGESTION_FIELDS.join(", "),
            },
            _ => return,
        };
        problems.add(Problems::WHOLE, missing);
    }

    fn has_suggestions(&self) -> bool {
        let is_known = |field: &Value| {
            let name = field.as_str().unwrap_or_default();
            Self::SUGGESTION_FIELDS.contains(&name)
        };
        let fields = self.suggestion_fields();
        let fields = fields.as_array();
        fields.is_some_and(|fields| !fields.is_empty() && fields.iter().all(is_known))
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
        // A value that does not fit would stop the workflow at each document. Only the
        // assigned fields use theirs, so a value counts as an old one only if its field was
        // assigned before.
        let assigned = |action: &Self| action.references.all(Self::ASSIGNED_FIELDS);
        let assigned_before = old.map(assigned).unwrap_or_default();
        let values_before = old.map(Self::custom_field_values).unwrap_or_default();
        let values = self.custom_field_values();
        for (id, field) in read_fields(connection, &assigned(self)).await? {
            let name = id.to_string();
            let is_old =
                assigned_before.contains(&id) && values_before.get(&name) == values.get(&name);
            // An empty text stands for no value, as in v3.6.3.
            let value = values.get(&name).filter(|value| !is_old && **value != "");
            if let Some(Err(message)) = value.map(|value| field.read(value)) {
                problems.add(Self::FIELD_VALUES, message);
            }
        }
        Ok(problems)
    }
}

/// The text for the database, or nothing for `null`.
fn text_of(value: &Value) -> Option<String> {
    (!value.is_null()).then(|| value.to_string())
}

/// Whether the names are the IDs of custom fields.
fn has_field_ids(values: &Value) -> bool {
    match values {
        Value::Null => true,
        Value::Object(values) => values.keys().all(|name| name.parse::<i64>().is_ok()),
        _ => false,
    }
}

impl WorkflowWebhook {
    fn merged(old: Option<&Self>, action: i64, input: WorkflowWebhookInput) -> Result<Self, Text> {
        let same = old.filter(|old| old.url == input.url);
        if same.is_none() && !is_web_address(&input.url) {
            return Err(Text::WrongWebAddress);
        }
        let is_plain = |value: &Value| value.is_string() || value.is_number() || value.is_boolean();
        let has_names = match &input.params {
            Value::Null => true,
            Value::Object(params) => params.values().all(is_plain),
            _ => false,
        };
        if !has_names && old.is_none_or(|old| old.params() != input.params) {
            return Err(Text::WrongParams);
        }
        // The headers of another address do not count here.
        let stored = same.map(|old| old.headers.clone());
        // Another request can have changed the address since the look at the stored values.
        // Then the ones of this request are entered again, and asterisks are refused.
        let headers = match stored {
            Some(stored) if input.headers.is_stored => stored,
            stored => stored.unwrap_or_default().headers(input.headers.value)?,
        };
        Ok(Self {
            id: old.map_or(0, |old| old.id),
            action_id: action,
            headers,
            url: input.url,
            use_params: input.use_params,
            as_json: input.as_json,
            params: text_of(&input.params),
            body: input.body,
            include_document: input.include_document,
        })
    }

    fn values(&self, action: i64) -> Vec<(&'static str, Expr)> {
        vec![
            ("action_id", action.into()),
            ("url", self.url.as_str().into()),
            ("use_params", self.use_params.into()),
            ("as_json", self.as_json.into()),
            ("params", self.params.as_deref().into()),
            ("body", self.body.as_deref().into()),
            ("include_document", self.include_document.into()),
        ]
    }
}

impl WorkflowActionInput {
    pub(super) fn allowed_by(&self, archive: &Archive) -> bool {
        self.webhook.as_ref().is_none_or(|hook| {
            archive
                .webhooks
                .as_ref()
                .is_none_or(|sender| sender.accepts(&hook.url))
        })
    }
}

/// Other schemes could read files of the server.
fn is_web_address(address: &str) -> bool {
    url::Url::parse(address)
        .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
}

impl WorkflowEmail {
    fn values(&self, action: i64) -> Vec<(&'static str, Expr)> {
        vec![
            ("action_id", action.into()),
            ("subject", self.subject.as_str().into()),
            ("body", self.body.as_str().into()),
            ("recipients", self.recipients.as_str().into()),
            ("include_document", self.include_document.into()),
        ]
    }
}

impl Editable for WorkflowAction {
    // Nothing in this table is unique.
    const TAKEN: (&'static str, Text) = (Problems::WHOLE, Text::NameTaken);
    type Input = WorkflowActionInput;

    fn changed(old: Option<&Self>, input: WorkflowActionInput) -> Result<Self, Problems> {
        Self::merged(old, input)
    }

    /// Without the passwords. They get their key only with the ID of the action, and are
    /// never written in clear text.
    fn values(&self) -> Vec<(&'static str, Expr)> {
        let text = |text: &Option<String>| Expr::from(text.as_deref());
        vec![
            ("position", self.position.into()),
            ("kind", self.kind.into()),
            ("assign_title", text(&self.assign_title)),
            (
                "assign_custom_field_values",
                text(&self.assign_custom_field_values),
            ),
            ("remove_all_tags", self.remove_all_tags.into()),
            (
                "remove_all_correspondents",
                self.remove_all_correspondents.into(),
            ),
            (
                "remove_all_document_types",
                self.remove_all_document_types.into(),
            ),
            (
                "remove_all_storage_paths",
                self.remove_all_storage_paths.into(),
            ),
            (
                "remove_all_custom_fields",
                self.remove_all_custom_fields.into(),
            ),
            ("remove_all_owners", self.remove_all_owners.into()),
            ("remove_all_permissions", self.remove_all_permissions.into()),
            ("ai_suggestion_fields", text(&self.ai_suggestion_fields)),
            ("ai_create_missing", self.ai_create_missing.into()),
            ("ai_overwrite_existing", self.ai_overwrite_existing.into()),
        ]
    }

    async fn prepare(
        archive: &Archive,
        actor: &Actor,
        old: Option<&Self>,
        input: &mut WorkflowActionInput,
    ) -> Result<(), Error> {
        if let Some(old) = old {
            input.note_stored(&archive.action_secrets(actor, old), old);
        }
        let title = input.new_title(old).map(|title| (0, title.to_owned()));
        let mut problems = Problems::default();
        if !input.allowed_by(archive) {
            problems.add("webhook", Text::WrongWebAddress);
        }
        for (_, message) in titles::wrong(archive, actor, title.into_iter().collect()).await? {
            problems.add(titles::FIELD, message);
        }
        Ok(problems.into_result(())?)
    }

    async fn check(
        connection: &mut Connection,
        actor: &Actor,
        old: Option<&Self>,
        new: Option<&Self>,
    ) -> Result<(), Error> {
        if !actor.is_superuser() && old.into_iter().chain(new).any(Self::sends_mail) {
            return Err(Error::Forbidden(Text::WorkflowMailAdmin));
        }
        if !actor.is_superuser() && old.into_iter().chain(new).any(Self::sends_webhook) {
            return Err(Error::Forbidden(Text::WorkflowWebhookAdmin));
        }
        Parts::check_deliveries(
            connection,
            actor,
            old.or(new).and_then(|action| action.workflow_id),
        )
        .await?;
        let Some(new) = new else {
            return Ok(());
        };
        let mut problems = new.problems(connection, actor, old).await?;
        if let Some(workflow) = new.workflow_id {
            let mut parts = Parts::read(connection, workflow).await?;
            let before = parts.problems();
            parts.replace_action(new);
            problems.extend(parts.new_problems(&before));
        }
        Ok(problems.into_result(())?)
    }

    /// Locks the workflow first, as a change of the workflow does.
    async fn hold_documents(
        connection: &mut Connection,
        id: i64,
        _: Option<(&Self, &WorkflowActionInput)>,
    ) -> Result<(), Error> {
        hold_workflow_of(connection, Self::KIND, id).await
    }

    async fn save_parts(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        if old.is_none_or(|old| old.passwords != self.passwords) {
            self.write_passwords(change, id).await?;
        }
        if old.is_none_or(|old| old.references != self.references) {
            let connection = &mut *change.connection;
            let written = self
                .references
                .write(connection, OBJECTS, id, &Self::REFERENCES);
            written.await?;
        }
        if let Some(email) = &self.email
            && old.and_then(|old| old.email.as_ref()) != Some(email)
        {
            let connection = &mut *change.connection;
            write_row(connection, EMAILS, email.id, email.values(id)).await?;
        }
        if let Some(webhook) = &self.webhook
            && old.and_then(|old| old.webhook.as_ref()) != Some(webhook)
        {
            let connection = &mut *change.connection;
            let id = write_row(connection, WEBHOOKS, webhook.id, webhook.values(id)).await?;
            webhook.write_headers(change, id).await?;
        }
        Ok(())
    }
}

impl WorkflowActionInput {
    /// Notes which secrets are the ones that this client has received. `shown` are these.
    pub(super) fn note_stored(&mut self, shown: &ActionSecrets, old: &WorkflowAction) {
        if let Some(passwords) = &mut self.passwords {
            passwords.is_stored = passwords.value == shown.passwords;
        }
        let url = old.webhook.as_ref().map(|webhook| &webhook.url);
        if let Some(webhook) = &mut self.webhook
            && url == Some(&webhook.url)
        {
            webhook.headers.is_stored = webhook.headers.value == shown.headers;
        }
    }

    /// A title that differs from the one before, and so needs a check.
    pub(super) fn new_title(&self, old: Option<&WorkflowAction>) -> Option<&str> {
        let model = match &self.model {
            Model::Like(model) => Some(&**model),
            Model::Open => None,
        };
        let before = old.or(model).and_then(|old| old.assign_title.as_deref());
        let title = self.assign_title.as_ref()?.as_deref()?;
        (!title.trim().is_empty() && Some(title) != before).then_some(title)
    }
}
