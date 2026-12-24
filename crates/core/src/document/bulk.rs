//! One change of the tags and custom fields of many documents.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::Connection;
use serde_json::Value;

use super::change::{change_tags, these};
use super::custom_field::{self, Definition, Linked, OtherEnds, Values, hold};
use super::{CustomValue, Document, FieldValue, touch};
use crate::label::lock_these;
use crate::object::{Change, repeated, to_change};
use crate::{Access, Actor, Archive, Error, Kind, Problems, search};

/// What to change in each of the documents. First things go away, and then the
/// new ones come.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BulkInput {
    pub remove_tags: Vec<i64>,
    pub add_tags: Vec<i64>,
    pub remove_custom_fields: Vec<i64>,
    /// The IDs of the fields, and their values in the form of the API. With
    /// `None`, a document that has the field keeps its value.
    pub add_custom_fields: Vec<(i64, Option<Value>)>,
}

impl Archive {
    /// Changes all of these documents, or none of them if there is a problem
    /// with one.
    pub async fn change_documents(
        &self,
        actor: &Actor,
        documents: &[i64],
        input: &BulkInput,
    ) -> Result<(), Error> {
        let documents: BTreeSet<_> = documents.iter().copied().collect();
        let documents: Vec<_> = documents.into_iter().collect();
        let list = input.add_custom_fields.iter();
        let list = list.filter_map(|(field, value)| Some((*field, value.as_ref()?)));
        let linked = Linked::in_values(list);
        repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let mut change = self.change(&mut transaction, actor);
            change_all(&mut change, &documents, input, &linked).await?;
            Ok::<_, Error>(transaction.commit().await?)
        })
        .await?;
        self.ring();
        Ok(())
    }
}

/// A field that the documents get, and its value. Without a value to set, a
/// document keeps the one that it has.
type Added<'a> = (&'a Definition, Option<Option<CustomValue>>);

async fn change_all(
    change: &mut Change<'_>,
    documents: &[i64],
    input: &BulkInput,
    linked: &Linked,
) -> Result<(), Error> {
    let actor = change.actor;
    let list = input.add_custom_fields.iter();
    let list: Vec<_> = list.map(|(field, _)| *field).collect();
    let changes_fields = !list.is_empty() || !input.remove_custom_fields.is_empty();
    let fields = match changes_fields {
        true => hold(change.connection, documents, &list, linked).await?,
        false => {
            lock_these(change.connection, documents).await?;
            BTreeMap::new()
        }
    };
    actor
        .require_all(change.connection, Access::Change, Kind::Document, documents)
        .await?;
    let added = check(change.connection, actor, input, &fields).await?;
    let mut ends = OtherEnds::default();
    for id in documents {
        let old = to_change::<Document>(change.connection, actor, *id).await?;
        let old = old.object;
        if !input.remove_tags.is_empty() || !input.add_tags.is_empty() {
            change_tags(change, &old, |tags| {
                tags.without_and_with(&input.remove_tags, &input.add_tags)
            })
            .await?;
        }
        if changes_fields {
            let new = new_values(
                &old,
                documents,
                &input.remove_custom_fields,
                &added,
                &fields,
            );
            custom_field::check_new_links(change.connection, actor, &old, &new).await?;
            let old = &old.custom_fields;
            custom_field::write(change, *id, old, &new, &fields, &mut ends).await?;
        }
    }
    ends.finish(change).await?;
    let documents = these(change.connection.system(), documents);
    touch(change.connection, documents.clone()).await?;
    search::update_later(change.connection, documents).await
}

/// Checks the input once for all documents.
async fn check<'a>(
    connection: &mut Connection,
    actor: &Actor,
    input: &BulkInput,
    fields: &'a BTreeMap<i64, Definition>,
) -> Result<Vec<Added<'a>>, Error> {
    const ADDED: &str = "add_custom_fields";
    let mut problems = Problems::default();
    let added: Vec<_> = input.add_custom_fields.iter().map(|(id, _)| *id).collect();
    for (name, kind, ids) in [
        ("remove_tags", Kind::Tag, &input.remove_tags),
        ("add_tags", Kind::Tag, &input.add_tags),
        (
            "remove_custom_fields",
            Kind::CustomField,
            &input.remove_custom_fields,
        ),
        (ADDED, Kind::CustomField, &added),
    ] {
        let missing = actor.check_references(connection, name, kind, &[], ids);
        problems.extend(missing.await?);
    }
    let mut added = Vec::new();
    for (id, value) in &input.add_custom_fields {
        let Some(field) = fields.get(id) else {
            continue;
        };
        let value = match value.as_ref().map(|value| field.read(value)).transpose() {
            Ok(value) => value,
            Err(problem) => {
                problems.add(ADDED, problem);
                continue;
            }
        };
        if let Some(Some(CustomValue::Documents(linked))) = &value {
            let missing = actor.check_references(connection, ADDED, Kind::Document, &[], linked);
            problems.extend(missing.await?);
        }
        added.push((field, value));
    }
    Ok(problems.into_result(added)?)
}

/// The values of one document. A document has no link to itself: if it is in the
/// list of links, then it gets links to all other changed documents, because
/// each of them has a link to it.
fn new_values<'a>(
    document: &Document,
    all: &[i64],
    removed: &[i64],
    added: &[Added<'a>],
    fields: &'a BTreeMap<i64, Definition>,
) -> Values<'a> {
    let kept = document.custom_fields.iter();
    let kept = kept.filter(|FieldValue { field_id, .. }| !removed.contains(field_id));
    let kept = kept.filter_map(|FieldValue { field_id, value }| {
        let field = fields.get(field_id)?;
        Some((field, value.clone()))
    });
    let mut values: Values<'a> = kept.collect();
    for (field, value) in added {
        let mut value = value.clone();
        if let Some(Some(CustomValue::Documents(linked))) = &mut value
            && linked.contains(&document.id)
        {
            let known: BTreeSet<_> = linked.iter().copied().collect();
            linked.extend(all.iter().filter(|other| !known.contains(other)));
            linked.retain(|other| *other != document.id);
        }
        let current = values.iter_mut().find(|(known, _)| known.id == field.id);
        match (current, value) {
            (Some(_), None) => {}
            (Some((_, current)), Some(value)) => *current = value,
            (None, value) => values.push((field, value.flatten())),
        }
    }
    values
}
