//! The values of custom fields: which ones a type allows, and how the tables
//! have them.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Order, Query};
use depaper_database::{Connection, folded_value};
use serde_json::{Value, json};

use super::parts::VALUES;
use super::{CustomValue, Document, FieldValue, touch};
use crate::custom_field::{DataType, choices};
use crate::history::{CREATE, NOTHING, UPDATE};
use crate::label::lock_these;
use crate::object::Change;
use crate::{
    Access, Action, Actor, Date, Error, Kind, Month, Problems, Right, history, now, search,
};

const LINKS: &str = "depaper_document_links";

const LONGEST_TEXT: usize = 128;

/// The name of the list in the API, also for problems.
const LIST: &str = "custom_fields";

/// What the check of a value needs from its field.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Definition {
    pub id: i64,
    pub name: String,
    data_type: Option<DataType>,
    /// The IDs and the names of the choices.
    choices: Vec<(String, String)>,
}

/// Reads the fields with these IDs. A field that does not exist is missing in
/// the result.
pub(crate) async fn read_fields(
    connection: &mut Connection,
    ids: &[i64],
) -> Result<BTreeMap<i64, Definition>, Error> {
    definitions(connection, ids, false).await
}

/// Reads the fields, and keeps everybody from changing or deleting them until
/// the end of the transaction. Two changes of documents with the same field wait
/// for each other here.
pub(crate) async fn hold_fields(
    connection: &mut Connection,
    ids: &[i64],
) -> Result<BTreeMap<i64, Definition>, Error> {
    definitions(connection, ids, true).await
}

async fn definitions(
    connection: &mut Connection,
    ids: &[i64],
    is_change: bool,
) -> Result<BTreeMap<i64, Definition>, Error> {
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let id = || Expr::col(Alias::new("id"));
    let mut rows = Query::select()
        .columns(["id", "name", "data_type", "extra_data"].map(Alias::new))
        .from(Alias::new(Kind::CustomField.place().table))
        .and_where(connection.system().id_in_set(id(), ids))
        .order_by_expr(id(), Order::Asc)
        .take();
    if is_change {
        rows.lock(LockType::Update);
    }
    let rows: Vec<(i64, String, String, Option<String>)> = connection.fetch_all(&rows).await?;
    let fields = rows.into_iter().map(|(id, name, data_type, extra)| {
        let field = Definition {
            id,
            name,
            data_type: DataType::of(&data_type),
            choices: choices(extra.as_deref()),
        };
        (id, field)
    });
    Ok(fields.collect())
}

impl Definition {
    /// Reads a value in the form of the API. Null means that the field has no
    /// value, and every type allows it. The error is a sentence for the user.
    /// Whether linked documents exist is the business of the caller.
    pub fn read(&self, value: &Value) -> Result<Option<CustomValue>, String> {
        if value.is_null() {
            return Ok(None);
        }
        // PostgreSQL cannot store the character 0.
        let as_text = || value.as_str().filter(|text| !text.contains('\0'));
        let read = self.data_type.and_then(|data_type| match data_type {
            DataType::String => as_text()
                .filter(|text| text.chars().count() <= LONGEST_TEXT)
                .map(text),
            DataType::LongText => as_text().map(text),
            DataType::Url => as_text().filter(|link| is_link(link)).map(text),
            DataType::Date => value.as_str().and_then(date).map(CustomValue::Date),
            DataType::Boolean => boolean(value).map(CustomValue::Boolean),
            DataType::Integer => integer(value).map(CustomValue::Integer),
            DataType::Float => number(value).map(CustomValue::Number),
            DataType::Monetary => amount(value).map(CustomValue::Text),
            DataType::Select => as_text().filter(|id| self.choice(id).is_some()).map(text),
            DataType::DocumentLink => documents(value).map(CustomValue::Documents),
        });
        read.map(Some).ok_or_else(|| {
            let expected = match self.data_type {
                Some(DataType::String) => "a text with at most 128 characters",
                Some(DataType::LongText) => "a text",
                Some(DataType::Url) => "a link with a scheme, such as https://example.test/",
                Some(DataType::Date) => "a date in the form YYYY-MM-DD",
                Some(DataType::Boolean) => "true or false",
                Some(DataType::Integer) => "a whole number from -2147483648 to 2147483647",
                Some(DataType::Float) => "a number",
                Some(DataType::Monetary) => "an amount such as 11.10 or EUR11.10",
                Some(DataType::Select) => "the ID of one of its choices",
                Some(DataType::DocumentLink) => "a list of different document IDs",
                None => "a value of another type",
            };
            format!("The field {} needs {expected}.", self.id)
        })
    }

    /// The new linked documents in a value that nobody has checked yet.
    pub fn linked(&self, value: &Value) -> Vec<i64> {
        match self.data_type {
            Some(DataType::DocumentLink) => documents(value).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    fn choice(&self, id: &str) -> Option<&str> {
        let choice = self.choices.iter().find(|(known, _)| known == id);
        choice.map(|(_, label)| &**label)
    }

    /// The value in the history, which shows the name of a choice.
    fn in_words(&self, value: Option<&CustomValue>) -> String {
        match value {
            None => NOTHING.into(),
            Some(CustomValue::Text(id)) if self.data_type == Some(DataType::Select) => {
                self.choice(id).unwrap_or(id).into()
            }
            Some(CustomValue::Text(text)) => text.clone(),
            Some(CustomValue::Date(date)) => date.to_string(),
            Some(CustomValue::Boolean(true)) => "True".into(),
            Some(CustomValue::Boolean(false)) => "False".into(),
            Some(CustomValue::Integer(number)) => number.to_string(),
            Some(CustomValue::Number(number)) => number.to_string(),
            Some(CustomValue::Documents(ids)) => json!(ids).to_string(),
        }
    }
}

impl CustomValue {
    /// The value in the form of the API. [`CustomField::read`] reads it again.
    pub fn json(&self) -> Value {
        match self {
            Self::Text(text) => text.as_str().into(),
            Self::Date(date) => date.to_string().into(),
            Self::Boolean(value) => (*value).into(),
            Self::Integer(number) => (*number).into(),
            Self::Number(number) => (*number).into(),
            Self::Documents(ids) => ids.as_slice().into(),
        }
    }
}

fn text(text: &str) -> CustomValue {
    CustomValue::Text(text.into())
}

/// A link has a scheme, and a host or a path behind it. No text at all is
/// possible too.
fn is_link(text: &str) -> bool {
    if text.is_empty() {
        return true;
    }
    let Some((scheme, rest)) = text.split_once(':') else {
        return false;
    };
    let is_scheme = scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|sign| sign.is_ascii_alphanumeric() || b"+-.".contains(&sign));
    let rest = rest.strip_prefix("//").unwrap_or(rest);
    is_scheme && !rest.is_empty() && !text.contains(|sign: char| sign.is_control())
}

/// The day and the month can have one digit.
pub(crate) fn date(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let mut next = |lengths: std::ops::RangeInclusive<usize>| {
        let part = parts.next()?;
        let is_number = part.bytes().all(|digit| digit.is_ascii_digit());
        (is_number && lengths.contains(&part.len()))
            .then(|| part.parse::<u16>().ok())
            .flatten()
    };
    let (year, month, day) = (next(4..=4)?, next(1..=2)?, next(1..=2)?);
    if parts.next().is_some() || year == 0 {
        return None;
    }
    let month = Month::try_from(u8::try_from(month).ok()?).ok()?;
    Date::from_calendar_date(year.into(), month, u8::try_from(day).ok()?).ok()
}

fn boolean(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(value) => Some(*value),
        Value::String(text) => match &**text {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn integer(value: &Value) -> Option<i64> {
    let number = match value {
        Value::String(text) => text.trim().parse().ok(),
        // A client can write 3 as 3.0.
        Value::Number(number) => number.as_i64().or_else(|| {
            let number = number.as_f64().filter(|number| number.fract() == 0.0)?;
            #[expect(clippy::cast_possible_truncation, reason = "the check follows")]
            let whole = number as i64;
            Some(whole)
        }),
        _ => None,
    };
    number.filter(|number| i32::try_from(*number).is_ok())
}

fn number(value: &Value) -> Option<f64> {
    let number = match value {
        Value::String(text) => text.trim().parse().ok(),
        value => value.as_f64(),
    };
    number.filter(|number: &f64| number.is_finite())
}

/// The amount as the client wrote it, with a currency or without one.
fn amount(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) if text.is_empty() => return Some(String::new()),
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    amount_in(&text)?;
    Some(text)
}

/// The number of an amount. A plain one has at most ten digits before the
/// point, and one with a currency has always one or two behind it.
fn amount_in(text: &str) -> Option<f64> {
    let has_currency = text.len() > 3 && text.bytes().take(3).all(|sign| sign.is_ascii_uppercase());
    let number = if has_currency { &text[3..] } else { text };
    let digits = number.strip_prefix('-').unwrap_or(number);
    let (whole, cents) = match digits.split_once('.') {
        Some((whole, cents)) => (whole, Some(cents)),
        None => (digits, None),
    };
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|sign| sign.is_ascii_digit());
    let has_right_cents = match cents {
        Some(cents) => is_number(cents) && cents.len() <= 2,
        None => !has_currency,
    };
    let is_short = has_currency || whole.len() <= 10;
    (is_number(whole) && has_right_cents && is_short).then(|| number.parse().ok())?
}

/// The IDs can be texts, because forms have them as texts.
fn documents(value: &Value) -> Option<Vec<i64>> {
    let mut ids = Vec::new();
    for id in value.as_array()? {
        let id = id.as_i64().or_else(|| id.as_str()?.parse().ok())?;
        if ids.contains(&id) {
            return None;
        }
        ids.push(id);
    }
    Some(ids)
}

/// The values of a document, with their fields.
pub(super) type Values<'a> = Vec<(&'a Definition, Option<CustomValue>)>;

/// Locks everything that a change of the values of these documents needs: first
/// the custom fields, then the documents and the ones at the other end of a
/// link, each in the order of their IDs. `list` has the values that the
/// documents get. The result has the fields of the list and of the documents.
pub(super) async fn hold(
    connection: &mut Connection,
    documents: &[i64],
    list: &[(i64, Value)],
) -> Result<BTreeMap<i64, Definition>, Error> {
    let mut fields = BTreeMap::new();
    let (mut known, mut held) = (BTreeSet::new(), BTreeSet::new());
    // Until the documents are locked, they can get other fields and links.
    loop {
        let mut needed: BTreeSet<_> = list.iter().map(|(field, _)| *field).collect();
        needed.extend(ids_of(connection, (VALUES, "field_id"), documents).await?);
        let needed: Vec<_> = needed.difference(&known).copied().collect();
        fields.extend(hold_fields(connection, &needed).await?);
        known.extend(needed);

        let mut needed: BTreeSet<_> = documents.iter().copied().collect();
        needed.extend(ids_of(connection, (LINKS, "linked_document_id"), documents).await?);
        for (field, value) in list {
            let field = fields.get(field);
            needed.extend(field.map(|field| field.linked(value)).unwrap_or_default());
        }
        let needed: Vec<_> = needed.difference(&held).copied().collect();
        if needed.is_empty() {
            return Ok(fields);
        }
        lock_these(connection, &needed).await?;
        held.extend(needed);
    }
}

/// The IDs in a column of the rows that belong to these documents.
async fn ids_of(
    connection: &mut Connection,
    (table, column): (&'static str, &'static str),
    documents: &[i64],
) -> Result<Vec<i64>, Error> {
    let of_documents = Expr::col(Alias::new("document_id"));
    let ids = Query::select()
        .distinct()
        .column(Alias::new(column))
        .from(Alias::new(table))
        .and_where(connection.system().id_in_set(of_documents, documents))
        .take();
    let ids: Vec<(i64,)> = connection.fetch_all(&ids).await?;
    Ok(ids.into_iter().map(|(id,)| id).collect())
}

/// Reads the new list of a document. What the document has already is always
/// right, because an old installation can have values that break the rules. If
/// the list names a field twice, the last value counts.
pub(super) async fn read_list<'a>(
    connection: &mut Connection,
    actor: &Actor,
    old: &Document,
    list: &[(i64, Value)],
    fields: &'a BTreeMap<i64, Definition>,
    problems: &mut Problems,
) -> Result<Values<'a>, Error> {
    let sees_fields = actor.may(Right::To(Action::View, Kind::CustomField));
    let mut values = Values::new();
    for (position, (id, value)) in list.iter().enumerate() {
        let current = old.custom_fields.iter().find(|field| field.field_id == *id);
        let field = fields.get(id);
        let Some(field) = field.filter(|_| sees_fields || current.is_some()) else {
            let problem = format!("There is no custom field with the ID {id}.");
            problems.add_in_list(LIST, position, "field", problem);
            continue;
        };
        let current = current.and_then(|current| current.value.as_ref());
        let read = match current {
            Some(current) if is_same(&current.json(), value) => Ok(Some(current.clone())),
            _ => field.read(value),
        };
        let read = match read {
            Ok(read) => read,
            Err(problem) => {
                problems.add_in_list(LIST, position, Problems::WHOLE, problem);
                continue;
            }
        };
        let (known, linked) = (links_in(current), links_in(read.as_ref()));
        if linked.contains(&old.id) && !known.contains(&old.id) {
            let problem = "A document cannot have a link to itself.";
            problems.add_in_list(LIST, position, Problems::WHOLE, problem);
        }
        let missing = actor.check_references(connection, LIST, Kind::Document, known, linked);
        for problem in missing.await? {
            problems.add_in_list(LIST, position, Problems::WHOLE, problem.message);
        }
        values.retain(|(other, _)| other.id != *id);
        values.push((field, read));
    }
    Ok(values)
}

/// A client can write 3.0 as 3.
fn is_same(one: &Value, other: &Value) -> bool {
    match (one.as_f64(), other.as_f64()) {
        (Some(one), Some(other)) => one.total_cmp(&other).is_eq(),
        _ => one == other,
    }
}

fn links_in(value: Option<&CustomValue>) -> &[i64] {
    match value {
        Some(CustomValue::Documents(ids)) => ids,
        _ => &[],
    }
}

/// A link appears in both documents. So the actor must have the right to change
/// each document that gets a new one.
pub(super) async fn check_new_links(
    connection: &mut Connection,
    actor: &Actor,
    old: &Document,
    new: &Values<'_>,
) -> Result<(), Error> {
    let mut added = Vec::new();
    for (field, value) in new {
        let known = value_of(&old.custom_fields, field.id).flatten();
        let linked = links_in(value.as_ref()).iter();
        added.extend(linked.filter(|id| !links_in(known).contains(id)));
    }
    match added.is_empty() {
        true => Ok(()),
        false => {
            let access = Access::Change;
            actor
                .require_all(connection, access, Kind::Document, &added)
                .await
        }
    }
}

/// The value of a field, if the document has the field.
fn value_of(values: &[FieldValue], field: i64) -> Option<Option<&CustomValue>> {
    let found = values.iter().find(|value| value.field_id == field);
    found.map(|value| value.value.as_ref())
}

/// Gives a document its new values in place of the old ones, with the other ends
/// of all links. The caller has locked the documents, see [`hold`]. `fields` has
/// at least the fields that the document loses.
pub(super) async fn write(
    change: &mut Change<'_>,
    document: i64,
    old: &[FieldValue],
    new: &Values<'_>,
    fields: &BTreeMap<i64, Definition>,
) -> Result<(), Error> {
    let lost = old
        .iter()
        .filter(|old| new.iter().all(|(field, _)| field.id != old.field_id));
    for FieldValue { field_id, value } in lost {
        let Some(field) = fields.get(field_id) else {
            continue;
        };
        write_links(change, field, document, links_in(value.as_ref()), &[]).await?;
        let delete = Query::delete()
            .from_table(Alias::new(VALUES))
            .and_where(of_document(document, *field_id))
            .take();
        change.connection.execute(&delete).await?;
        record(change, document, UPDATE, field, None).await?;
    }
    for (position, (field, value)) in new.iter().enumerate() {
        let current = value_of(old, field.id);
        let value = value.as_ref();
        let action = match current {
            Some(current) if current == value => continue,
            Some(_) => {
                let update = Query::update()
                    .table(Alias::new(VALUES))
                    .values(columns(field, value).map(|(name, value)| (Alias::new(name), value)))
                    .and_where(of_document(document, field.id))
                    .take();
                change.connection.execute(&update).await?;
                UPDATE
            }
            None => {
                // The time keeps the order of the fields.
                let added_at = now() + i64::try_from(position).unwrap_or_default();
                add_row(change.connection, document, field, value, added_at).await?;
                CREATE
            }
        };
        let current = links_in(current.flatten());
        write_links(change, field, document, current, links_in(value)).await?;
        record(change, document, action, field, value).await?;
    }
    Ok(())
}

fn of_document(document: i64, field: i64) -> Expr {
    let of_field = Expr::col(Alias::new("field_id")).eq(field);
    Expr::col(Alias::new("document_id"))
        .eq(document)
        .and(of_field)
}

/// The columns for a value. A link has a table of its own.
fn columns(field: &Definition, value: Option<&CustomValue>) -> [(&'static str, Expr); 7] {
    let (mut text, mut forms) = (None, None);
    let (mut number, mut date, mut boolean) = (None, None, None);
    match value {
        None | Some(CustomValue::Documents(_)) => {}
        Some(CustomValue::Text(value)) => {
            text = Some(value.as_str());
            forms = field
                .data_type
                .and_then(|data_type| folded_value(data_type.name(), value));
            if field.data_type == Some(DataType::Monetary) {
                number = amount_in(value);
            }
        }
        Some(CustomValue::Date(value)) => date = Some(*value),
        Some(CustomValue::Boolean(value)) => boolean = Some(*value),
        #[expect(clippy::cast_precision_loss, reason = "the type has 32 bits")]
        Some(CustomValue::Integer(value)) => number = Some(*value as f64),
        Some(CustomValue::Number(value)) => number = Some(*value),
    }
    let (fold, sort) = forms.unzip();
    [
        ("is_empty", value.is_none().into()),
        ("text_value", text.into()),
        ("text_fold", fold.into()),
        ("text_sort", sort.into()),
        ("number_value", number.into()),
        ("date_value", date.into()),
        ("boolean_value", boolean.into()),
    ]
}

async fn add_row(
    connection: &mut Connection,
    document: i64,
    field: &Definition,
    value: Option<&CustomValue>,
    added_at: i64,
) -> Result<(), Error> {
    let row: [(&str, Expr); 3] = [
        ("document_id", document.into()),
        ("field_id", field.id.into()),
        ("added_at", added_at.into()),
    ];
    let row = row.into_iter().chain(columns(field, value));
    let (columns, values): (Vec<_>, Vec<_>) = row.unzip();
    let insert = Query::insert()
        .into_table(Alias::new(VALUES))
        .columns(columns.into_iter().map(Alias::new))
        .values_panic(values)
        .take();
    connection.execute(&insert).await?;
    Ok(())
}

/// Replaces the links of a document in one field, and changes the documents at
/// the other end. An old installation can have a link of a document to itself,
/// which is both ends at once.
async fn write_links(
    change: &mut Change<'_>,
    field: &Definition,
    document: i64,
    old: &[i64],
    new: &[i64],
) -> Result<(), Error> {
    if old == new {
        return Ok(());
    }
    let delete = Query::delete()
        .from_table(Alias::new(LINKS))
        .and_where(of_document(document, field.id))
        .take();
    change.connection.execute(&delete).await?;
    for (position, other) in (0..).zip(new) {
        add_link(change.connection, field.id, document, *other, position).await?;
    }
    for other in old.iter().filter(|other| !new.contains(other)) {
        remove_other_end(change, field, *other, document).await?;
    }
    for other in new.iter().filter(|other| !old.contains(other)) {
        add_other_end(change, field, *other, document).await?;
    }
    Ok(())
}

async fn add_link(
    connection: &mut Connection,
    field: i64,
    document: i64,
    linked: i64,
    position: i32,
) -> Result<(), Error> {
    let insert = Query::insert()
        .into_table(Alias::new(LINKS))
        .columns(["document_id", "field_id", "linked_document_id", "position"].map(Alias::new))
        .values_panic([
            document.into(),
            field.into(),
            linked.into(),
            position.into(),
        ])
        .take();
    connection.execute(&insert).await?;
    Ok(())
}

/// The links of a document in one field, with their positions.
async fn links(
    connection: &mut Connection,
    document: i64,
    field: i64,
) -> Result<Vec<(i64, i32)>, Error> {
    let links = Query::select()
        .columns(["linked_document_id", "position"].map(Alias::new))
        .from(Alias::new(LINKS))
        .and_where(of_document(document, field))
        .order_by(Alias::new("position"), Order::Asc)
        .take();
    Ok(connection.fetch_all(&links).await?)
}

/// The document gets the field if it does not have it, and its list keeps the
/// links that it has.
async fn add_other_end(
    change: &mut Change<'_>,
    field: &Definition,
    document: i64,
    linked: i64,
) -> Result<(), Error> {
    let connection = &mut *change.connection;
    let list = links(connection, document, field.id).await?;
    if list.iter().any(|(other, _)| *other == linked) {
        return Ok(());
    }
    let row = Query::select()
        .column(Alias::new("is_empty"))
        .from(Alias::new(VALUES))
        .and_where(of_document(document, field.id))
        .take();
    let action = match connection.fetch_optional::<(bool,)>(&row).await? {
        Some(_) => {
            let update = Query::update()
                .table(Alias::new(VALUES))
                .value(Alias::new("is_empty"), false)
                .and_where(of_document(document, field.id))
                .take();
            connection.execute(&update).await?;
            UPDATE
        }
        None => {
            let value = CustomValue::Documents(Vec::new());
            add_row(connection, document, field, Some(&value), now()).await?;
            CREATE
        }
    };
    let position = list.last().map_or(0, |(_, position)| position + 1);
    add_link(connection, field.id, document, linked, position).await?;
    other_end_changed(change, field, document, action).await
}

/// The document keeps the field, perhaps with an empty list.
async fn remove_other_end(
    change: &mut Change<'_>,
    field: &Definition,
    document: i64,
    linked: i64,
) -> Result<(), Error> {
    let delete = Query::delete()
        .from_table(Alias::new(LINKS))
        .and_where(of_document(document, field.id))
        .and_where(Expr::col(Alias::new("linked_document_id")).eq(linked))
        .take();
    // An old installation can have a link with one end only.
    match change.connection.execute(&delete).await? {
        0 => Ok(()),
        _ => other_end_changed(change, field, document, UPDATE).await,
    }
}

async fn other_end_changed(
    change: &mut Change<'_>,
    field: &Definition,
    document: i64,
    action: &'static str,
) -> Result<(), Error> {
    let list = links(change.connection, document, field.id).await?;
    let list = CustomValue::Documents(list.into_iter().map(|(id, _)| id).collect());
    let this = Query::select().expr(Expr::val(document)).take();
    touch(change.connection, this.clone()).await?;
    search::update_later(change.connection, this).await?;
    record(change, document, action, field, Some(&list)).await
}

async fn record(
    change: &mut Change<'_>,
    document: i64,
    action: &'static str,
    field: &Definition,
    value: Option<&CustomValue>,
) -> Result<(), Error> {
    let changes = history::custom_field(&field.name, &field.in_words(value));
    history::record(change, action, document, document, &changes).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(data_type: &str, value: Value) -> Result<Option<Value>, String> {
        let field = Definition {
            id: 3,
            name: "Field".into(),
            data_type: DataType::of(data_type),
            choices: vec![("a1".into(), "open".into())],
        };
        let read = field.read(&value)?;
        // What the server keeps for later gives the same value again.
        if let Some(value) = &read {
            assert_eq!(field.read(&value.json()).unwrap().as_ref(), Some(value));
        }
        Ok(read.map(|value| value.json()))
    }

    #[test]
    fn each_type_takes_its_values() {
        let long = "ä".repeat(128);
        for (data_type, value, expected) in [
            ("string", json!(long), json!(long)),
            ("string", json!(""), json!("")),
            ("longtext", json!("a\nb"), json!("a\nb")),
            (
                "url",
                json!("https://example.test/a"),
                json!("https://example.test/a"),
            ),
            ("url", json!("tel:+1234"), json!("tel:+1234")),
            ("url", json!("mailto:a@b.test"), json!("mailto:a@b.test")),
            ("url", json!(""), json!("")),
            ("date", json!("2024-02-29"), json!("2024-02-29")),
            ("date", json!("2024-2-9"), json!("2024-02-09")),
            ("boolean", json!(true), json!(true)),
            ("boolean", json!("false"), json!(false)),
            (
                "integer",
                json!(-2_147_483_648_i64),
                json!(-2_147_483_648_i64),
            ),
            ("integer", json!("42"), json!(42)),
            ("integer", json!(3.0), json!(3)),
            ("float", json!(1.5), json!(1.5)),
            ("float", json!("160.5"), json!(160.5)),
            ("monetary", json!("1234567890.12"), json!("1234567890.12")),
            ("monetary", json!(11.10), json!("11.1")),
            ("monetary", json!(7), json!("7")),
            ("monetary", json!("EUR11.10"), json!("EUR11.10")),
            ("monetary", json!("USD-12.5"), json!("USD-12.5")),
            (
                "monetary",
                json!("EUR123456789012.10"),
                json!("EUR123456789012.10"),
            ),
            ("monetary", json!(""), json!("")),
            ("select", json!("a1"), json!("a1")),
            ("documentlink", json!([3, 1]), json!([3, 1])),
            ("documentlink", json!(["3", 1]), json!([3, 1])),
            ("documentlink", json!([]), json!([])),
        ] {
            assert_eq!(
                read(data_type, value.clone()),
                Ok(Some(expected)),
                "{data_type} {value}"
            );
            assert_eq!(read(data_type, Value::Null), Ok(None));
        }
    }

    #[test]
    fn each_type_refuses_other_values() {
        for (data_type, value) in [
            ("string", json!("a".repeat(129))),
            ("string", json!(5)),
            ("longtext", json!([])),
            ("url", json!("example.test")),
            ("url", json!("//example.test")),
            ("url", json!("https://")),
            ("url", json!("tel:")),
            ("url", json!("1a:b")),
            ("date", json!("")),
            ("date", json!("2024-02-30")),
            ("date", json!("29.02.2024")),
            ("date", json!("2024-02-29T10:00:00Z")),
            ("date", json!("24-02-29")),
            ("date", json!("2024-+2-09")),
            ("boolean", json!("yes")),
            ("boolean", json!(1)),
            ("integer", json!("")),
            ("integer", json!(2_147_483_648_i64)),
            ("integer", json!(1.5)),
            ("integer", json!(1e300)),
            ("float", json!("abc")),
            ("float", json!("NaN")),
            ("monetary", json!("EUR11")),
            ("monetary", json!("eur11.10")),
            ("monetary", json!("EUR 11.10")),
            ("monetary", json!("€11.10")),
            ("monetary", json!("EUR1,000.00")),
            ("monetary", json!("EUR11.105")),
            ("monetary", json!("12345678901")),
            ("monetary", json!("11.105")),
            ("monetary", json!("EUR")),
            ("monetary", json!(true)),
            ("select", json!("open")),
            ("select", json!("")),
            ("documentlink", json!("1")),
            ("documentlink", json!([1, 1])),
            ("documentlink", json!(["1", 1])),
            ("documentlink", json!(["x"])),
            ("unheard-of", json!("1")),
        ] {
            let problem = read(data_type, value.clone()).unwrap_err();
            assert!(
                problem.starts_with("The field 3 needs "),
                "{data_type} {value}: {problem}"
            );
        }
    }
}
