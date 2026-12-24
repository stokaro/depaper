//! The fields that users add to documents. The values are a part of the
//! documents, see `document/custom_field.rs`.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query, SelectStatement};
use depaper_database::{Connection, FromRow, folded, sort_key};
use serde_json::Value;

use crate::document::parts::VALUES;
use crate::document::touch;
use crate::label::{self, documents_with, lock_documents};
use crate::object::Change;
use crate::random::random_word;
use crate::{
    Actor, Archive, Column, Editable, Error, Filter, Kind, Object, Order, Problems, TextMatch,
    history, now, search, workflow,
};

/// The key of `extra_data` with the choices of a field.
const CHOICES: &str = "select_options";
/// The key of `extra_data` with the currency of an amount.
const CURRENCY: &str = "default_currency";

const LENGTH_OF_CHOICE_ID: usize = 16;

/// What the values of a field are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataType {
    String,
    LongText,
    Url,
    Date,
    Boolean,
    Integer,
    Float,
    Monetary,
    DocumentLink,
    Select,
}

impl DataType {
    /// All types with their names in the API.
    pub const NAMES: [(&'static str, Self); 10] = [
        ("string", Self::String),
        ("longtext", Self::LongText),
        ("url", Self::Url),
        ("date", Self::Date),
        ("boolean", Self::Boolean),
        ("integer", Self::Integer),
        ("float", Self::Float),
        ("monetary", Self::Monetary),
        ("documentlink", Self::DocumentLink),
        ("select", Self::Select),
    ];

    pub fn name(self) -> &'static str {
        let mut names = Self::NAMES.iter();
        let found = names.find(|(_, data_type)| *data_type == self);
        found.map_or("", |(name, _)| name)
    }

    pub(crate) fn of(name: &str) -> Option<Self> {
        let mut names = Self::NAMES.iter();
        let found = names.find(|(known, _)| *known == name);
        found.map(|(_, data_type)| *data_type)
    }
}

/// A field that documents can have. It belongs to nobody.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct CustomField {
    pub id: i64,
    pub name: String,
    /// A name from [`DataType::NAMES`], unless an old installation has
    /// something else.
    pub data_type: String,
    extra_data: Option<String>,
    created_at: i64,
    /// The documents with this field that the reader can see.
    pub document_count: i64,
}

/// A change of a field. A value with `None` stays as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomFieldInput {
    pub name: Option<String>,
    pub data_type: Option<DataType>,
    /// All settings in the form of the API. A choice without an ID is new.
    pub extra_data: Option<Value>,
}

impl CustomField {
    pub const BY_ID: Order<Self> = Order::by("id");
    pub const BY_NAME: Order<Self> = Order::by("name_sort");
    pub const BY_DATA_TYPE: Order<Self> = Order::by("data_type");
    pub const BY_DOCUMENT_COUNT: Order<Self> = Order::by("document_count");

    pub const LONGEST_NAME: usize = 128;

    pub fn with_name(name: TextMatch) -> Filter<Self> {
        Filter::text("name_fold", name)
    }

    /// The settings in the form of the API: the choices of a `select` field,
    /// and the usual currency of a `monetary` field.
    pub fn extra_data(&self) -> Value {
        let data = self.extra_data.as_deref();
        data.and_then(|data| serde_json::from_str(data).ok())
            .unwrap_or_default()
    }

    fn is_select(&self) -> bool {
        self.data_type == DataType::Select.name()
    }

    /// The position of the choice that has an empty ID already. An old
    /// installation can have one, and documents with it. A client also sends an
    /// empty ID with a new choice, so the one with the known name goes first.
    fn choice_without_id(&self, new: &[Value]) -> Option<usize> {
        let old = choices(self.extra_data.as_deref()).into_iter();
        let (_, label) = old
            .filter(|_| self.is_select())
            .find(|(id, _)| id.is_empty())?;
        let is_empty = |choice: &Value| choice["id"] == "";
        let same = new
            .iter()
            .position(|choice| is_empty(choice) && choice["label"] == *label);
        same.or_else(|| new.iter().position(is_empty))
    }
}

/// The IDs and the names of the choices in the settings of a field.
pub(crate) fn choices(extra_data: Option<&str>) -> Vec<(String, String)> {
    let data: Value = extra_data
        .and_then(|data| serde_json::from_str(data).ok())
        .unwrap_or_default();
    let choices = data[CHOICES].as_array().into_iter().flatten();
    let choices = choices.filter_map(|choice| {
        let [id, label] = ["id", "label"].map(|key| choice[key].as_str());
        Some((id?.to_owned(), label?.to_owned()))
    });
    choices.collect()
}

impl Object for CustomField {
    const KIND: Kind = Kind::CustomField;
    type Details = ();

    fn columns(reader: &Actor) -> Vec<Column> {
        let documents = label::documents_of_row(reader, Self::KIND)
            .expr(Kind::Document.column("id").count())
            .take();
        let mut columns: Vec<_> = ["id", "name", "data_type", "extra_data", "created_at"]
            .map(|name| Column::stored(Self::KIND, name))
            .into();
        columns.push(Column::computed("document_count", documents.into()));
        columns
    }

    fn id(&self) -> i64 {
        self.id
    }
}

impl Editable for CustomField {
    const TAKEN: (&'static str, &'static str) = ("name", "Another custom field has this name.");
    type Input = CustomFieldInput;

    fn changed(old: Option<&Self>, input: CustomFieldInput) -> Result<Self, Problems> {
        let mut problems = Problems::default();
        let name = input.name.or(old.map(|old| old.name.clone()));
        if name.is_none() {
            problems.add("name", "This field is required.");
        }
        let data_type = input.data_type.map(|data_type| data_type.name().to_owned());
        let data_type = data_type.or(old.map(|old| old.data_type.clone()));
        if data_type.is_none() {
            problems.add("data_type", "This field is required.");
        }
        let has_new_type = old.map(|old| &old.data_type) != data_type.as_ref();
        let field = Self {
            id: old.map_or(0, |old| old.id),
            name: name.unwrap_or_default(),
            // An old installation can have settings that break the rules. They
            // must not get in the way of a new name.
            extra_data: match &input.extra_data {
                Some(data) => {
                    check_settings(&mut problems, data_type.as_deref(), data);
                    (!data.is_null()).then(|| data.to_string())
                }
                None => {
                    let data = old.map(Self::extra_data).unwrap_or_default();
                    if has_new_type {
                        check_settings(&mut problems, data_type.as_deref(), &data);
                    }
                    old.and_then(|old| old.extra_data.clone())
                }
            },
            data_type: data_type.unwrap_or_default(),
            created_at: old.map_or_else(now, |old| old.created_at),
            document_count: old.map_or(0, |old| old.document_count),
        };
        problems.into_result(field)
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        vec![
            ("name", self.name.as_str().into()),
            ("name_sort", sort_key(&self.name).into()),
            ("name_fold", folded(&self.name).into()),
            ("data_type", self.data_type.as_str().into()),
            ("extra_data", self.extra_data.as_deref().into()),
            ("created_at", self.created_at.into()),
        ]
    }

    /// Gives each new choice an ID. Settings that did not change are always
    /// right, like values: an old installation can have ones that break the
    /// rules, and clients send back what they received.
    async fn prepare(
        _: &Archive,
        old: Option<&Self>,
        input: &mut CustomFieldInput,
    ) -> Result<(), Error> {
        if old.is_some_and(|old| input.extra_data == Some(old.extra_data())) {
            input.extra_data = None;
        }
        let is_select = match input.data_type {
            Some(data_type) => data_type == DataType::Select,
            None => old.is_some_and(Self::is_select),
        };
        let data = input.extra_data.as_mut();
        let choices = data.and_then(|data| data.get_mut(CHOICES));
        let choices = choices.and_then(Value::as_array_mut);
        let Some(choices) = choices.filter(|_| is_select) else {
            return Ok(());
        };
        let kept = old.and_then(|old| old.choice_without_id(choices));
        for (position, choice) in choices.iter_mut().enumerate() {
            let Some(choice) = choice.as_object_mut() else {
                continue;
            };
            let id = choice.get("id").unwrap_or(&Value::Null);
            if (id.is_null() || id == "") && kept != Some(position) {
                choice.insert("id".into(), random_word(LENGTH_OF_CHOICE_ID)?.into());
            }
        }
        Ok(())
    }

    /// The old values would not fit a new type, and nobody could see them.
    async fn check(
        connection: &mut Connection,
        _: &Actor,
        old: Option<&Self>,
        new: Option<&Self>,
    ) -> Result<(), Error> {
        let Some((old, new)) = old.zip(new) else {
            return Ok(());
        };
        if old.data_type == new.data_type {
            return Ok(());
        }
        let value = Query::select()
            .column(Alias::new("document_id"))
            .from(Alias::new(VALUES))
            .and_where(Expr::col(Alias::new("field_id")).eq(old.id))
            .and_where(Expr::col(Alias::new("is_empty")).eq(false))
            .limit(1)
            .take();
        let value: Option<(i64,)> = connection.fetch_optional(&value).await?;
        match value {
            None => Ok(()),
            Some(_) => {
                let problem = "Documents have values of this field, also ones in the trash. So \
                               its type cannot change. Create a new field.";
                Err(Problems::one("data_type", problem).into())
            }
        }
    }

    async fn save_parts(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        let Some(old) = old.filter(|old| old.is_select() && self.is_select()) else {
            return Ok(());
        };
        let new: BTreeMap<_, _> = choices(self.extra_data.as_deref()).into_iter().collect();
        let (mut removed, mut renamed) = (BTreeSet::new(), BTreeSet::new());
        for (choice, label) in choices(old.extra_data.as_deref()) {
            match new.get(&choice) {
                None => removed.insert(choice),
                Some(new) if *new != label => renamed.insert(choice),
                Some(_) => continue,
            };
        }
        // The index has the names of the choices.
        if !renamed.is_empty() {
            let documents = documents_with_choices(change.connection, id, &renamed).await?;
            search::update_later(change.connection, documents).await?;
        }
        match removed.is_empty() {
            true => Ok(()),
            false => remove_choices(change, &self.name, id, &removed).await,
        }
    }

    async fn before_deletion(&self, change: &mut Change<'_>) -> Result<(), Error> {
        let documents = documents_with(change.connection.system(), Self::KIND, &[self.id]);
        lock_documents(change.connection, documents.clone()).await?;
        lose_value(change, &self.name, documents).await?;
        forget_in_views(change.connection, self.id).await?;
        workflow::before_deletion(change, Self::KIND, vec![self.id]).await
    }
}

/// Finds what is wrong with the settings of a field.
fn check_settings(problems: &mut Problems, data_type: Option<&str>, data: &Value) {
    if !data.is_null() && !data.is_object() {
        problems.add("extra_data", "This must be an object.");
        return;
    }
    let setting = |key| data.get(key).unwrap_or(&Value::Null);
    let problem = match data_type.and_then(DataType::of) {
        Some(DataType::Select) => problem_of_choices(setting(CHOICES)),
        Some(DataType::Monetary) => match setting(CURRENCY) {
            Value::Null => None,
            Value::String(currency) if [0, 3].contains(&currency.chars().count()) => None,
            _ => Some(format!(
                "The currency in `{CURRENCY}` must have 3 characters."
            )),
        },
        _ => None,
    };
    if let Some(problem) = problem {
        problems.add("extra_data", problem);
    }
}

fn problem_of_choices(choices: &Value) -> Option<String> {
    let choices = choices.as_array().filter(|choices| !choices.is_empty());
    let Some(choices) = choices else {
        return Some(format!(
            "This type needs a list of choices in `{CHOICES}`, with at least one choice."
        ));
    };
    let mut ids = BTreeSet::new();
    for choice in choices {
        let label = choice["label"].as_str();
        if label.is_none_or(|label| label.trim().is_empty()) {
            return Some("Each choice needs a text in `label`.".into());
        }
        // PostgreSQL cannot store the character 0.
        let id = choice["id"].as_str().filter(|id| !id.contains('\0'));
        let Some(id) = id else {
            return Some("The `id` of a choice must be a text.".into());
        };
        if !ids.insert(id) {
            return Some(format!("Two choices have the ID {id}."));
        }
    }
    None
}

/// The documents whose value is one of these choices, also ones in the trash.
async fn documents_with_choices(
    connection: &mut Connection,
    field: i64,
    choices: &BTreeSet<String>,
) -> Result<SelectStatement, Error> {
    let of_field = || Expr::col(Alias::new("field_id")).eq(field);
    let values = Query::select()
        .columns(["document_id", "text_value"].map(Alias::new))
        .from(Alias::new(VALUES))
        .and_where(of_field())
        .and_where(Expr::col(Alias::new("text_value")).is_not_null())
        .take();
    let values: Vec<(i64, String)> = connection.fetch_all(&values).await?;
    let found = values.iter().filter(|(_, choice)| choices.contains(choice));
    let found: Vec<_> = found.map(|(document, _)| *document).collect();
    let document = Expr::col(Alias::new("document_id"));
    let these = connection.system().id_in_set(document.clone(), &found);
    Ok(Query::select()
        .expr_as(document, Alias::new("id"))
        .from(Alias::new(VALUES))
        .and_where(of_field())
        .and_where(these)
        .take())
}

/// The documents with these choices keep the field, but without a value.
async fn remove_choices(
    change: &mut Change<'_>,
    name: &str,
    field: i64,
    choices: &BTreeSet<String>,
) -> Result<(), Error> {
    // The lock of the field keeps documents from getting the choice, or another
    // one. This one is for all other changes: everybody locks documents in the
    // order of their IDs, and the updates below have no order.
    let documents = documents_with_choices(change.connection, field, choices).await?;
    lock_documents(change.connection, documents).await?;
    // Some of them can have another value since the first look.
    let documents = documents_with_choices(change.connection, field, choices).await?;
    lose_value(change, name, documents.clone()).await?;
    let documents: Vec<(i64,)> = change.connection.fetch_all(&documents).await?;
    let documents: Vec<_> = documents.into_iter().map(|(id,)| id).collect();
    let system = change.connection.system();
    let update = Query::update()
        .table(Alias::new(VALUES))
        .value(Alias::new("is_empty"), true)
        .value(Alias::new("text_value"), Option::<String>::None)
        .and_where(Expr::col(Alias::new("field_id")).eq(field))
        .and_where(system.id_in_set(Expr::col(Alias::new("document_id")), &documents))
        .take();
    change.connection.execute(&update).await?;
    Ok(())
}

/// Everything about a lost value except the value itself. The caller has locked
/// the documents.
async fn lose_value(
    change: &mut Change<'_>,
    name: &str,
    documents: SelectStatement,
) -> Result<(), Error> {
    let changes = history::custom_field(name, history::NOTHING);
    history::record_for_all(change, documents.clone(), &changes).await?;
    touch(change.connection, documents.clone()).await?;
    search::update_later(change.connection, documents).await
}

/// Saved views lose the column of a field. A view that is sorted by the field is
/// sorted by the date of the documents then. The filter rules stay, because a
/// view without its rule would show more documents than before.
async fn forget_in_views(connection: &mut Connection, field: i64) -> Result<(), Error> {
    let views = || Alias::new("depaper_saved_views");
    let (sort_field, display_fields) = (Alias::new("sort_field"), Alias::new("display_fields"));
    let name = format!("custom_field_{field}");
    let sort = Query::update()
        .table(views())
        .value(sort_field.clone(), "created")
        .and_where(Expr::col(sort_field).eq(name.as_str()))
        .take();
    connection.execute(&sort).await?;
    let with_columns = Query::select()
        .columns([Alias::new("id"), display_fields.clone()])
        .from(views())
        .and_where(Expr::col(display_fields.clone()).like(format!("%\"{name}\"%")))
        .take();
    let with_columns: Vec<(i64, String)> = connection.fetch_all(&with_columns).await?;
    for (view, columns) in with_columns {
        let Ok(mut columns) = serde_json::from_str::<Vec<Value>>(&columns) else {
            continue;
        };
        columns.retain(|column| *column != name.as_str());
        let update = Query::update()
            .table(views())
            .value(display_fields.clone(), Value::from(columns).to_string())
            .and_where(Expr::col(Alias::new("id")).eq(view))
            .take();
        connection.execute(&update).await?;
    }
    Ok(())
}
