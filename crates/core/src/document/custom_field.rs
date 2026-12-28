//! The values of custom fields: which ones a type allows, and how the tables
//! have them.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ptr;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_database::{Connection, System, folded_value};
use depaper_texts::Text;
use serde_json::{Value, json};

use super::change::these;
use super::parts::VALUES;
use super::{CustomValue, Document, FieldValue, touch};
use crate::custom_field::{DataType, choices};
use crate::history::{CREATE, Entry, NOTHING, UPDATE};
use crate::label::lock_these;
use crate::object::{Change, lock_rows};
use crate::{
    Access, Action, Actor, Date, Error, Kind, Month, Problems, Right, access, history, now, search,
};

pub(super) const LINKS: &str = "depaper_document_links";

const LONGEST_TEXT: usize = 128;

/// The name of the list in the API, also for problems.
const LIST: &str = "custom_fields";

/// What the check of a value needs from its field.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Definition {
    pub id: i64,
    pub name: String,
    pub(super) data_type: Option<DataType>,
    /// The IDs and the names of the choices.
    pub(super) choices: Vec<(String, String)>,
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
    let mut rows = Query::select()
        .columns(["id", "name", "data_type", "extra_data"].map(Alias::new))
        .from(Alias::new(Kind::CustomField.place().table))
        .take();
    let rows: Vec<(i64, String, String, Option<String>)> = match is_change {
        true => lock_rows(connection, &rows, ids).await?,
        false => {
            let id = Expr::col(Alias::new("id"));
            rows.and_where(connection.system().id_in_set(id, ids));
            connection.fetch_all(&rows).await?
        }
    };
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
    #[cfg(test)]
    pub fn new(id: i64, data_type: DataType) -> Self {
        Self {
            id,
            name: format!("Field {id}"),
            data_type: Some(data_type),
            choices: Vec::new(),
        }
    }

    /// Reads a value in the form of the API. Null means that the field has no
    /// value, and every type allows it. The error is a sentence for the user.
    /// Whether linked documents exist is the business of the caller.
    pub fn read(&self, value: &Value) -> Result<Option<CustomValue>, Text> {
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
        read.map(Some).ok_or_else(|| Text::CustomFieldValue {
            kind: self.kind(),
            id: self.id,
        })
    }

    fn has_links(&self) -> bool {
        self.data_type == Some(DataType::DocumentLink)
    }

    /// The name of the type in the API.
    pub fn kind(&self) -> &'static str {
        self.data_type.map_or("other", DataType::name)
    }

    pub(super) fn choice(&self, id: &str) -> Option<&str> {
        let choice = self.choices.iter().find(|(known, _)| known == id);
        choice.map(|(_, label)| &**label)
    }

    /// The ID of the choice with this ID or, if the reader knows the names, with this name.
    pub(super) fn choice_named(&self, text: &str, knows_names: bool) -> Option<&str> {
        self.choices
            .iter()
            .find(|(id, _)| id == text)
            .or_else(|| {
                self.choices
                    .iter()
                    .find(|(_, name)| knows_names && name == text)
            })
            .map(|(id, _)| id.as_str())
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
    /// The value in the form of the API. [`Definition::read`] reads it again.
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

/// The number of an amount. One with a currency has digits before the point, and
/// one or two behind it. A plain one is a decimal number with at most ten digits
/// before the point and two behind it, and can have spaces around it.
fn amount_in(text: &str) -> Option<f64> {
    let has_currency = text.len() > 3 && text.bytes().take(3).all(|sign| sign.is_ascii_uppercase());
    let number = if has_currency {
        &text[3..]
    } else {
        text.trim()
    };
    let digits = match has_currency {
        true => number.strip_prefix('-'),
        false => number.strip_prefix(['-', '+']),
    };
    let digits = digits.unwrap_or(number);
    let (whole, cents) = digits.split_once('.').unwrap_or((digits, ""));
    let is_right = match has_currency {
        true => !whole.is_empty() && !cents.is_empty(),
        false => !(whole.is_empty() && cents.is_empty()) && whole.len() <= 10,
    };
    let is_number = |part: &str| part.bytes().all(|sign| sign.is_ascii_digit());
    let is_right = is_right && cents.len() <= 2 && is_number(whole) && is_number(cents);
    is_right.then(|| number.parse().ok())?
}

/// The IDs can be texts, because forms have them as texts.
fn documents(value: &Value) -> Option<Vec<i64>> {
    let (mut ids, mut known) = (Vec::new(), BTreeSet::new());
    for id in value.as_array()? {
        let id = id.as_i64().or_else(|| id.as_str()?.parse().ok())?;
        if !known.insert(id) {
            return None;
        }
        ids.push(id);
    }
    Some(ids)
}

/// The documents in the lists of a request, with the field of each list. Nobody
/// has checked yet whether the fields have links.
#[derive(Default)]
pub(super) struct Linked(Vec<(i64, Vec<i64>)>);

impl Linked {
    /// Reads the lists. A client can send a very long one, so do this before
    /// the transaction.
    pub fn in_values<'v>(values: impl Iterator<Item = (i64, &'v Value)>) -> Self {
        let linked = values.filter_map(|(field, value)| Some((field, documents(value)?)));
        Self(linked.collect())
    }

    /// How many documents the lists have.
    pub fn len(&self) -> usize {
        self.0.iter().map(|(_, ids)| ids.len()).sum()
    }

    /// The documents of the fields that have links.
    pub fn by(&self, fields: &BTreeMap<i64, Definition>) -> BTreeSet<i64> {
        let has_links = |field| fields.get(field).is_some_and(Definition::has_links);
        let linked = self.0.iter().filter(|(field, _)| has_links(field));
        linked.flat_map(|(_, ids)| ids).copied().collect()
    }
}

/// The values of a document, with their fields. Many documents can get the same
/// value, and it can be a long text, so they share it.
pub(super) type Values<'a, 'v> = Vec<(&'a Definition, Option<Cow<'v, CustomValue>>)>;

/// A document that gets new values in place of its old ones.
pub(super) struct NewValues<'a, 'v> {
    pub document: i64,
    pub old: &'v [FieldValue],
    pub new: Values<'a, 'v>,
}

/// Locks everything that a change of the values of these documents needs: first
/// the custom fields, then the documents and the ones at the other end of a
/// link, each in the order of their IDs. `new_fields` and `linked` are about the
/// values that the documents get. The result has these fields and the ones of
/// the documents.
///
/// The lock of a field keeps two changes of its links apart. The locks of the
/// documents at the other end are for all other changes: between the check of a
/// link and its row, nobody can take away the right for such a document, move it
/// to the trash or delete it for good.
pub(super) async fn hold(
    connection: &mut Connection,
    documents: &[i64],
    new_fields: &[i64],
    linked: &Linked,
) -> Result<BTreeMap<i64, Definition>, Error> {
    let mut fields = BTreeMap::new();
    let (mut known, mut held) = (BTreeSet::new(), BTreeSet::new());
    // Until the documents are locked, they can get other fields and links. Then
    // the next round locks a field after documents, and two changes can wait
    // for each other. The database stops one of them, and it runs again.
    loop {
        let mut needed: BTreeSet<_> = new_fields.iter().copied().collect();
        needed.extend(ids_of(connection, FIELDS_OF, documents).await?);
        let needed: Vec<_> = needed.difference(&known).copied().collect();
        fields.extend(hold_fields(connection, &needed).await?);
        known.extend(needed);

        let mut needed: BTreeSet<_> = documents.iter().copied().collect();
        needed.extend(ids_of(connection, LINKED_BY, documents).await?);
        needed.extend(linked.by(&fields));
        let needed: Vec<_> = needed.difference(&held).copied().collect();
        if needed.is_empty() {
            return Ok(fields);
        }
        lock_these(connection, &needed).await?;
        held.extend(needed);
    }
}

/// Like [`hold`], for documents that go for good. It also locks the documents
/// that link to them: an old installation can have a link with one end only. The
/// result has all fields with such a link.
pub(crate) async fn hold_all_ends(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<BTreeMap<i64, Definition>, Error> {
    let mut fields = BTreeMap::new();
    let (mut known, mut held) = (BTreeSet::new(), BTreeSet::new());
    loop {
        let mut needed: BTreeSet<_> = ids_of(connection, FIELDS_OF, documents).await?;
        needed.extend(ids_of(connection, FIELDS_LINKING_TO, documents).await?);
        let needed: Vec<_> = needed.difference(&known).copied().collect();
        fields.extend(hold_fields(connection, &needed).await?);
        known.extend(needed);

        let mut needed: BTreeSet<_> = documents.iter().copied().collect();
        needed.extend(ids_of(connection, LINKED_BY, documents).await?);
        needed.extend(ids_of(connection, LINKING_TO, documents).await?);
        let needed: Vec<_> = needed.difference(&held).copied().collect();
        if needed.is_empty() {
            return Ok(fields);
        }
        lock_these(connection, &needed).await?;
        held.extend(needed);
    }
}

/// The other documents lose their links to these ones, which go for good.
/// Everybody can see that they changed. The caller has locked all of them, see
/// [`hold_all_ends`].
pub(crate) async fn remove_links_to(
    change: &mut Change<'_>,
    documents: &[i64],
    fields: &BTreeMap<i64, Definition>,
) -> Result<(), Error> {
    let system = change.connection.system();
    let column = |name| Expr::col(Alias::new(name));
    let links = Query::select()
        .columns(["document_id", "field_id", "linked_document_id"].map(Alias::new))
        .from(Alias::new(LINKS))
        .and_where(system.id_in_set(column("linked_document_id"), documents))
        .and_where(system.id_in_set(column("document_id"), documents).not())
        .take();
    let links: Vec<(i64, i64, i64)> = change.connection.fetch_all(&links).await?;
    let mut ends = OtherEnds::default();
    for (document, field, linked) in links {
        // The caller has read the fields behind the same locks.
        if let Some(field) = fields.get(&field) {
            ends.of(document, field).lost.push(linked);
        }
    }
    ends.write(change).await
}

/// The table, the wanted column and the column with the documents, for
/// [`ids_of`].
type Ids = [&'static str; 3];
const FIELDS_OF: Ids = [VALUES, "field_id", "document_id"];
const FIELDS_LINKING_TO: Ids = [LINKS, "field_id", "linked_document_id"];
const LINKED_BY: Ids = [LINKS, "linked_document_id", "document_id"];
const LINKING_TO: Ids = [LINKS, "document_id", "linked_document_id"];

/// The IDs in a column of the rows that belong to these documents.
async fn ids_of(
    connection: &mut Connection,
    [table, column, of]: Ids,
    documents: &[i64],
) -> Result<BTreeSet<i64>, Error> {
    let of_documents = Expr::col(Alias::new(of));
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
    (list, linked): (&[(i64, Value)], &Linked),
    fields: &'a BTreeMap<i64, Definition>,
    recognized: Option<&crate::OcrValues>,
    problems: &mut Problems,
) -> Result<Values<'a, 'static>, Error> {
    let sees_fields = actor.may(Right::To(Action::View, Kind::CustomField));
    // One question for all links, also the ones that the document has already.
    let unknown = actor.unknown(connection, Kind::Document, linked.by(fields));
    let unknown = unknown.await?;
    let mut values = Values::new();
    for (position, (id, value)) in list.iter().enumerate() {
        let current = old.custom_fields.iter().find(|field| field.field_id == *id);
        let field = fields.get(id);
        let from_form = recognized
            .and_then(|values| values.fields.get(id))
            .is_some_and(|read| read.json() == *value);
        let Some(field) = field.filter(|_| sees_fields || current.is_some() || from_form) else {
            let problem = access::unknown(Kind::CustomField, *id);
            problems.add_in_list(LIST, position, "field", problem);
            continue;
        };
        let current = current.and_then(|current| current.value.as_ref());
        let read = match current {
            // The API shows an infinite number of an old installation as null.
            // A client that sends the list back does not know that there is a
            // value, so null does not remove it.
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
        for id in new_links(current, read.as_ref()) {
            let problem = match id == old.id {
                true => Text::LinkToItself,
                false if unknown.contains(&id) => access::unknown(Kind::Document, id),
                false => continue,
            };
            problems.add_in_list(LIST, position, Problems::WHOLE, problem);
        }
        values.retain(|(other, _)| other.id != *id);
        values.push((field, read.map(Cow::Owned)));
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

/// The links that a value has and the current one does not.
fn new_links(current: Option<&CustomValue>, new: Option<&CustomValue>) -> Vec<i64> {
    let current: BTreeSet<_> = links_in(current).iter().collect();
    let new = links_in(new).iter().filter(|id| !current.contains(id));
    new.copied().collect()
}

/// A link appears in both documents. So the actor must have the right to change
/// each document that gets a new one.
pub(super) async fn check_new_links(
    connection: &mut Connection,
    actor: &Actor,
    documents: &[NewValues<'_, '_>],
) -> Result<(), Error> {
    let mut added = BTreeSet::new();
    for NewValues { old, new, .. } in documents {
        for (field, value) in new {
            let current = value_of(old, field.id).flatten();
            added.extend(new_links(current, value.as_deref()));
        }
    }
    let added: Vec<_> = added.into_iter().collect();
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

/// The documents at the other end of links that changed, by their ID and the one
/// of the field. Many changed documents can link to the same one. It gets all of
/// them at once, and one entry in the history with its complete list.
#[derive(Default)]
pub(super) struct OtherEnds<'a>(BTreeMap<(i64, i64), OtherEnd<'a>>);

struct OtherEnd<'a> {
    field: &'a Definition,
    /// The documents whose links to this one are gone, and the ones with a new
    /// link.
    lost: Vec<i64>,
    new: Vec<i64>,
}

impl<'a> OtherEnds<'a> {
    fn of(&mut self, document: i64, field: &'a Definition) -> &mut OtherEnd<'a> {
        let end = self.0.entry((document, field.id));
        end.or_insert(OtherEnd {
            field,
            lost: Vec::new(),
            new: Vec::new(),
        })
    }

    /// Writes the links of these documents, and everybody can see that they
    /// changed. Call this after the changed documents have their links.
    pub(super) async fn write(self, change: &mut Change<'_>) -> Result<(), Error> {
        let connection = &mut *change.connection;
        let mut changed = Vec::new();
        for ((document, _), OtherEnd { field, lost, new }) in self.0 {
            let has_lost = !lost.is_empty()
                && remove_other_ends(connection, field.id, document, &lost).await?;
            let added = match new.is_empty() {
                true => None,
                false => add_other_ends(connection, field, document, &new).await?,
            };
            // The document had the field if it lost a link.
            let action = if has_lost { Some(UPDATE) } else { added };
            changed.extend(action.map(|action| (document, field, action)));
        }
        if changed.is_empty() {
            return Ok(());
        }
        let documents: BTreeSet<_> = changed.iter().map(|(document, ..)| *document).collect();
        let documents: Vec<_> = documents.into_iter().collect();
        let documents = these(change.connection.system(), &documents);
        touch(change.connection, documents.clone()).await?;
        search::update_later(change.connection, documents).await?;
        let mut history = history::Entries::default();
        for (document, field, action) in changed {
            let list = links(change.connection, document, field.id).await?;
            let list = CustomValue::Documents(list);
            let entry = entry(document, action, field, Some(&list));
            history.add(change, entry).await?;
        }
        history.finish(change).await
    }
}

/// The documents that get the same row in the table of values.
struct Rows<'v> {
    field: &'v Definition,
    /// The table has nothing of a list of links, so all lists are the same here.
    value: Option<&'v CustomValue>,
    /// The place of a new field in the list of the document. A field that is
    /// there already keeps its place.
    place: Option<i64>,
    documents: Vec<i64>,
}

impl Rows<'_> {
    fn has(&self, field: &Definition, value: Option<&CustomValue>, place: Option<i64>) -> bool {
        let is_same_value = match (self.value, value) {
            (Some(CustomValue::Documents(_)), Some(CustomValue::Documents(_))) => true,
            // A comparison of long texts takes its time.
            (Some(one), Some(other)) => ptr::eq(one, other) || one == other,
            (one, other) => one.is_none() && other.is_none(),
        };
        self.field.id == field.id && self.place == place && is_same_value
    }
}

/// The links of one document in one field, before and after a change.
struct NewLinks<'v> {
    document: i64,
    old: &'v [i64],
    new: &'v [i64],
}

/// Gives documents their new values in place of the old ones, with the other
/// ends of all links. The caller has locked the documents, see [`hold`].
/// `fields` has at least the fields that the documents lose.
pub(super) async fn write<'a>(
    change: &mut Change<'_>,
    documents: &[NewValues<'a, '_>],
    fields: &'a BTreeMap<i64, Definition>,
) -> Result<(), Error> {
    let all = documents.iter().map(|new| new.document).collect();
    let mut ends = OtherEnds::default();
    write_part(change, documents, fields, &all, &mut ends).await?;
    ends.write(change).await
}

/// The same for a part of the changed documents, so that not all values are in
/// memory at once. It returns the documents that got something else than they
/// had. The caller writes the other ends after the last part.
///
/// A document at the other end can be one of `all` the changed ones. Then its
/// new values have its links already, because each link has two ends.
pub(super) async fn write_part<'a>(
    change: &mut Change<'_>,
    documents: &[NewValues<'a, '_>],
    fields: &'a BTreeMap<i64, Definition>,
    all: &BTreeSet<i64>,
    ends: &mut OtherEnds<'a>,
) -> Result<BTreeSet<i64>, Error> {
    let mut lost: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    let mut rows: Vec<Rows<'_>> = Vec::new();
    let mut links: BTreeMap<i64, (&'a Definition, Vec<NewLinks<'_>>)> = BTreeMap::new();
    let mut entries = Vec::new();
    for NewValues { document, old, new } in documents {
        let gone = old
            .iter()
            .filter(|old| new.iter().all(|(field, _)| field.id != old.field_id));
        for FieldValue { field_id, value } in gone {
            let Some(field) = fields.get(field_id) else {
                continue;
            };
            lost.entry(field.id).or_default().push(*document);
            let (_, links) = links.entry(field.id).or_insert((field, Vec::new()));
            links.push(NewLinks {
                document: *document,
                old: links_in(value.as_ref()),
                new: &[],
            });
            entries.push((*document, UPDATE, field, None));
        }
        for (place, (field, value)) in (0..).zip(new) {
            let current = value_of(old, field.id);
            let value = value.as_deref();
            let (place, action) = match current {
                Some(current) if current == value => continue,
                Some(_) => (None, UPDATE),
                None => (Some(place), CREATE),
            };
            match rows.iter_mut().find(|rows| rows.has(field, value, place)) {
                Some(rows) => rows.documents.push(*document),
                None => rows.push(Rows {
                    field,
                    value,
                    place,
                    documents: vec![*document],
                }),
            }
            let (_, links) = links.entry(field.id).or_insert((field, Vec::new()));
            links.push(NewLinks {
                document: *document,
                old: links_in(current.flatten()),
                new: links_in(value),
            });
            entries.push((*document, action, field, value));
        }
    }

    for (field, documents) in lost {
        let delete = Query::delete()
            .from_table(Alias::new(VALUES))
            .and_where(of_documents(change.connection.system(), &documents, field))
            .take();
        change.connection.execute(&delete).await?;
    }
    let added_at = now();
    for Rows {
        field,
        value,
        place,
        documents,
    } in rows
    {
        match place {
            // The time keeps the order of the fields.
            Some(place) => {
                let added_at = added_at + place;
                add_rows(change.connection, &documents, field, value, added_at).await?;
            }
            None => {
                let of_documents = of_documents(change.connection.system(), &documents, field.id);
                let update = Query::update()
                    .table(Alias::new(VALUES))
                    .values(
                        columns(Some(field), value).map(|(name, value)| (Alias::new(name), value)),
                    )
                    .and_where(of_documents)
                    .take();
                change.connection.execute(&update).await?;
            }
        }
    }
    for (field, mut links) in links.into_values() {
        links.retain(|links| links.old != links.new);
        if !links.is_empty() {
            write_links(change.connection, field, &links, all, ends).await?;
        }
    }
    let mut changed = BTreeSet::new();
    let mut history = history::Entries::default();
    for (document, action, field, value) in entries {
        // It has the whole value once more.
        let entry = entry(document, action, field, value);
        history.add(change, entry).await?;
        changed.insert(document);
    }
    history.finish(change).await?;
    Ok(changed)
}

/// The rows of these documents for one field.
fn of_documents(system: System, documents: &[i64], field: i64) -> Expr {
    let of_field = Expr::col(Alias::new("field_id")).eq(field);
    system
        .id_in_set(Expr::col(Alias::new("document_id")), documents)
        .and(of_field)
}

fn of_document(document: i64, field: i64) -> Expr {
    let of_field = Expr::col(Alias::new("field_id")).eq(field);
    Expr::col(Alias::new("document_id"))
        .eq(document)
        .and(of_field)
}

/// The columns for a value. A link has a table of its own.
pub(super) fn columns(
    field: Option<&Definition>,
    value: Option<&CustomValue>,
) -> [(&'static str, Expr); 7] {
    let data_type = field.and_then(|field| field.data_type);
    let (mut text, mut forms) = (None, None);
    let (mut number, mut date, mut boolean) = (None, None, None);
    match value {
        None | Some(CustomValue::Documents(_)) => {}
        Some(CustomValue::Text(value)) => {
            text = Some(value.as_str());
            forms = data_type.and_then(|data_type| folded_value(data_type.name(), value));
            if data_type == Some(DataType::Monetary) {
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

/// Gives documents a field that they do not have, with the same value.
async fn add_rows(
    connection: &mut Connection,
    documents: &[i64],
    field: &Definition,
    value: Option<&CustomValue>,
    added_at: i64,
) -> Result<(), Error> {
    let (names, values): (Vec<_>, Vec<_>) = columns(Some(field), value).into_iter().unzip();
    let names = ["document_id", "field_id", "added_at"]
        .into_iter()
        .chain(names);
    let rows = these(connection.system(), documents)
        .exprs([Expr::val(field.id), added_at.into()])
        .exprs(values)
        .take();
    let insert = Query::insert()
        .into_table(Alias::new(VALUES))
        .columns(names.map(Alias::new))
        .select_from(rows)
        .expect("the query has all columns")
        .take();
    connection.execute(&insert).await?;
    Ok(())
}

/// Replaces the links of documents in one field, and notes the documents at the
/// other end. An old installation can have a link of a document to itself, which
/// is both ends at once.
async fn write_links<'a>(
    connection: &mut Connection,
    field: &'a Definition,
    documents: &[NewLinks<'_>],
    changed: &BTreeSet<i64>,
    ends: &mut OtherEnds<'a>,
) -> Result<(), Error> {
    let ids: Vec<_> = documents.iter().map(|links| links.document).collect();
    let delete = Query::delete()
        .from_table(Alias::new(LINKS))
        .and_where(of_documents(connection.system(), &ids, field.id))
        .take();
    connection.execute(&delete).await?;
    let mut rows = Vec::new();
    for links in documents {
        rows.extend(
            (0..)
                .zip(links.new)
                .map(|(place, other)| (links.document, *other, place)),
        );
        let [before, after] = [links.old, links.new].map(BTreeSet::from_iter);
        for end in before
            .difference(&after)
            .filter(|end| !changed.contains(**end))
        {
            ends.of(**end, field).lost.push(links.document);
        }
        for end in after
            .difference(&before)
            .filter(|end| !changed.contains(**end))
        {
            ends.of(**end, field).new.push(links.document);
        }
    }
    add_links(connection, field.id, &rows).await
}

/// How many links one statement writes.
const LINKS_AT_ONCE: usize = 2500;

/// Each link has its document, the linked one, and the place in the list.
async fn add_links(
    connection: &mut Connection,
    field: i64,
    links: &[(i64, i64, i32)],
) -> Result<(), Error> {
    for links in links.chunks(LINKS_AT_ONCE) {
        let mut insert = Query::insert()
            .into_table(Alias::new(LINKS))
            .columns(["document_id", "field_id", "linked_document_id", "position"].map(Alias::new))
            .take();
        for (document, linked, position) in links {
            insert.values_panic([
                (*document).into(),
                field.into(),
                (*linked).into(),
                (*position).into(),
            ]);
        }
        connection.execute(&insert).await?;
    }
    Ok(())
}

/// The links of a document in one field, in their order.
async fn links(connection: &mut Connection, document: i64, field: i64) -> Result<Vec<i64>, Error> {
    let links = Query::select()
        .column(Alias::new("linked_document_id"))
        .from(Alias::new(LINKS))
        .and_where(of_document(document, field))
        .order_by(Alias::new("position"), Order::Asc)
        .take();
    let links: Vec<(i64,)> = connection.fetch_all(&links).await?;
    Ok(links.into_iter().map(|(id,)| id).collect())
}

/// The document gets the field if it does not have it, and its list keeps the
/// links that it has. Without a change, there is no action for the history. The
/// list can be long, so this does not read all of it.
async fn add_other_ends(
    connection: &mut Connection,
    field: &Definition,
    document: i64,
    linked: &[i64],
) -> Result<Option<&'static str>, Error> {
    let system = connection.system();
    let of_list = |name| {
        Query::select()
            .column(Alias::new(name))
            .from(Alias::new(LINKS))
            .and_where(of_document(document, field.id))
            .take()
    };
    let known = of_list("linked_document_id")
        .and_where(system.id_in_set(Expr::col(Alias::new("linked_document_id")), linked))
        .take();
    let known: Vec<(i64,)> = connection.fetch_all(&known).await?;
    let known: BTreeSet<_> = known.into_iter().map(|(id,)| id).collect();
    let mut missing = linked.to_vec();
    missing.retain(|id| !known.contains(id));
    if missing.is_empty() {
        return Ok(None);
    }
    let last = of_list("position")
        .order_by(Alias::new("position"), Order::Desc)
        .limit(1)
        .take();
    let last: Option<(i32,)> = connection.fetch_optional(&last).await?;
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
            add_rows(connection, &[document], field, Some(&value), now()).await?;
            CREATE
        }
    };
    let first = last.map_or(0, |(position,)| position + 1);
    let links = (first..).zip(missing);
    let links: Vec<_> = links.map(|(place, id)| (document, id, place)).collect();
    add_links(connection, field.id, &links).await?;
    Ok(Some(action))
}

/// The document keeps the field, perhaps with an empty list. The result says
/// whether a link was there: an old installation can have a link with one end
/// only.
async fn remove_other_ends(
    connection: &mut Connection,
    field: i64,
    document: i64,
    linked: &[i64],
) -> Result<bool, Error> {
    let linked = connection
        .system()
        .id_in_set(Expr::col(Alias::new("linked_document_id")), linked);
    let delete = Query::delete()
        .from_table(Alias::new(LINKS))
        .and_where(of_document(document, field))
        .and_where(linked)
        .take();
    Ok(connection.execute(&delete).await? > 0)
}

/// The entry of the history for a new value.
fn entry(
    document: i64,
    action: &'static str,
    field: &Definition,
    value: Option<&CustomValue>,
) -> Entry {
    Entry {
        action,
        document,
        changes: history::custom_field(field.id, &field.name, &field.in_words(value)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(data_type: &str, value: Value) -> Result<Option<Value>, Text> {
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
            ("monetary", json!(".5"), json!(".5")),
            ("monetary", json!("5."), json!("5.")),
            ("monetary", json!("+5"), json!("+5")),
            ("monetary", json!(" -5.25 "), json!(" -5.25 ")),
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

    /// A search and an order use the number of an amount.
    #[test]
    fn an_amount_has_a_number() {
        for (text, number) in [
            ("EUR11.10", 11.1),
            ("USD-12.5", -12.5),
            (".5", 0.5),
            ("5.", 5.0),
            ("+5", 5.0),
            (" -5.25 ", -5.25),
        ] {
            let found = amount_in(text).map(|found| found.total_cmp(&number));
            assert_eq!(found, Some(std::cmp::Ordering::Equal), "{text}");
        }
        assert_eq!(amount_in(""), None);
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
            ("monetary", json!("EUR.5")),
            ("monetary", json!("EUR5.")),
            ("monetary", json!("EUR+5.00")),
            ("monetary", json!(" EUR5.00")),
            ("monetary", json!(" ")),
            ("monetary", json!(".")),
            ("monetary", json!("+")),
            ("monetary", json!("+-5")),
            ("monetary", json!("1e2")),
            ("monetary", json!("5 0")),
            ("monetary", json!(true)),
            ("select", json!("open")),
            ("select", json!("")),
            ("documentlink", json!("1")),
            ("documentlink", json!([1, 1])),
            ("documentlink", json!(["1", 1])),
            ("documentlink", json!(["x"])),
            ("unheard-of", json!("1")),
        ] {
            let problem = read(data_type, value.clone()).unwrap_err().to_string();
            assert!(
                problem.starts_with("The field 3 needs "),
                "{data_type} {value}: {problem}"
            );
        }
    }
}
