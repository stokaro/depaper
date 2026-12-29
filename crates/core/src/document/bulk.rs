//! One change of many documents. Each statement is for all of them, because
//! SQLite has one writer, and everybody else waits for this change.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, Query};
use depaper_texts::Text;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::change::{change_tags, id_in_words, these};
use super::custom_field::{
    self, Definition, Linked, NewValues, OtherEnds, Values, hold, read_fields,
};
use super::parts::{TAGS, custom_fields, tags};
use super::tags::{TagInput, named_changes};
use super::{CustomValue, Document, FieldValue, touch};
use crate::history::{self, Entry, UPDATE};
use crate::label::lock_these;
use crate::object::{Change, existing, plain, read_rows, visible};
use crate::sharing::present;
use crate::tree::Tree;
use crate::workflow::run::start_later;
use crate::{
    Access, Actor, Error, Found, Kind, Problems, SharingInput, SharingWay, search, sharing,
};

/// What to change in each of the documents. A field with `None` keeps its
/// value. Tags and custom fields first go away, and then the new ones come.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BulkInput {
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub correspondent_id: Option<Option<i64>>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub document_type_id: Option<Option<i64>>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub storage_path_id: Option<Option<i64>>,
    pub remove_tags: Vec<i64>,
    /// Every tag the client allows the task to remove, including descendants.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_removed_tags: Option<BTreeSet<i64>>,
    pub add_tags: Vec<i64>,
    pub remove_custom_fields: Vec<i64>,
    /// The IDs of the fields, and their values in the form of the API. With
    /// `None`, a document that has the field keeps its value.
    #[serde(with = "values")]
    pub add_custom_fields: Vec<(i64, Option<Value>)>,
    pub sharing: SharingInput,
    pub way: SharingWay,
}

impl BulkInput {
    /// The right that the actor needs for each of the documents.
    pub(super) fn access(&self) -> Access {
        match self.sharing == SharingInput::default() {
            true => Access::Change,
            false => Access::Share,
        }
    }

    fn changes_fields(&self) -> bool {
        !self.add_custom_fields.is_empty() || !self.remove_custom_fields.is_empty()
    }

    /// The objects that a document has only one of.
    fn references(&self) -> [Reference; 3] {
        [
            Reference {
                kind: Kind::Correspondent,
                name: "correspondent",
                column: "correspondent_id",
                old: |document| document.correspondent_id,
                new: self.correspondent_id,
            },
            Reference {
                kind: Kind::DocumentType,
                name: "document_type",
                column: "document_type_id",
                old: |document| document.document_type_id,
                new: self.document_type_id,
            },
            Reference {
                kind: Kind::StoragePath,
                name: "storage_path",
                column: "storage_path_id",
                old: |document| document.storage_path_id,
                new: self.storage_path_id,
            },
        ]
    }
}

struct Reference {
    kind: Kind,
    /// The name in the history.
    name: &'static str,
    column: &'static str,
    old: fn(&Document) -> Option<i64>,
    /// `None` keeps the old one.
    new: Option<Option<i64>>,
}

/// The links in the values of a change. A client can send a very long list, so
/// do this before the transaction.
pub(super) fn linked_in(input: &BulkInput) -> Linked {
    let list = input.add_custom_fields.iter();
    let list = list.filter_map(|(field, value)| Some((*field, value.as_ref()?)));
    Linked::in_values(list)
}

/// The values of custom fields in the record of a task. `[5, []]` keeps a value,
/// and `[5, [null]]` takes it away.
mod values {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use serde_json::Value;

    pub fn serialize<S: Serializer>(
        fields: &[(i64, Option<Value>)],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let fields = fields.iter().map(|(id, value)| (id, value.as_slice()));
        fields.collect::<Vec<_>>().serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<(i64, Option<Value>)>, D::Error> {
        let fields = Vec::<(i64, Vec<Value>)>::deserialize(deserializer)?;
        let fields = fields.into_iter().map(|(id, mut value)| (id, value.pop()));
        Ok(fields.collect())
    }
}

/// How many documents one statement reads, without the values of their fields.
const DOCUMENTS_AT_ONCE: usize = 1000;

/// How many documents get their new values at once. A value can be a long text,
/// and the old ones are in memory too.
const VALUES_AT_ONCE: usize = 100;

/// How many rows one change can write: the ones between the documents and their
/// tags, custom fields, users and groups, and two for each link, because it
/// appears in both documents. Nobody else can write into SQLite meanwhile, and
/// the history has the name of every tag and the number of every link again.
const MOST_ROWS: usize = 100_000;

/// So many for each document are always possible: a field with one link, a tag,
/// or a user who may see and change. Somebody who does one simple thing for a
/// whole archive has no smaller request.
const FEW_ROWS: usize = 3;

/// How many bytes the new values can have in all documents together. The
/// database has a text three times: as it is, in a form for the search, and in
/// the history.
const MOST_BYTES: usize = 32 << 20;

/// The same as `FEW_ROWS`. It is more than the longest value of a field that is
/// not a long text or a link to a page.
const FEW_BYTES: usize = 1 << 10;

/// What is wrong with a change that would take too long, or too much space. A
/// few long lists in a small request can stand for many millions of rows.
fn too_large(documents: usize, input: &BulkInput, linked: &Linked) -> Option<Text> {
    let holders = input.sharing.grants.as_ref().map_or(0, |grants| {
        let lists = [&grants.view, &grants.change];
        let lists = lists
            .into_iter()
            .flat_map(|list| [&list.users, &list.groups]);
        lists.flatten().map(Vec::len).sum()
    });
    let rows = input.add_tags.len() + input.add_custom_fields.len() + holders + 2 * linked.len();
    if rows > FEW_ROWS.max(MOST_ROWS / documents.max(1)) {
        return Some(Text::TooManyRows {
            count: rows.saturating_mul(documents),
            most: MOST_ROWS,
        });
    }
    let values = input.add_custom_fields.iter();
    let texts = values.filter_map(|(_, value)| Some(value.as_ref()?.as_str()?.len()));
    let bytes: usize = texts.sum();
    (bytes > FEW_BYTES.max(MOST_BYTES / documents.max(1))).then(|| Text::TooLongForAll {
        size: bytes.saturating_mul(documents).div_ceil(1 << 20),
        most: MOST_BYTES >> 20,
    })
}

/// Call this before anything makes the new values.
fn check_size(documents: usize, input: &BulkInput, linked: &Linked) -> Result<(), Error> {
    match too_large(documents, input, linked) {
        Some(problem) => Err(Problems::one(GENERAL, problem).into()),
        None => Ok(()),
    }
}

/// Checks everything before a task does the change later. It locks nothing, so
/// the change checks it again.
pub(super) async fn check_all(
    connection: &mut Connection,
    actor: &Actor,
    documents: &[i64],
    input: &BulkInput,
    linked: &Linked,
) -> Result<(), Error> {
    check_size(documents.len(), input, linked)?;
    actor
        .require_all(connection, input.access(), Kind::Document, documents)
        .await?;
    let new: Vec<_> = input.add_custom_fields.iter().map(|(id, _)| *id).collect();
    let fields = read_fields(connection, &new).await?;
    let added = check(connection, actor, input, &fields).await?;
    if let Some(expected) = &input.expected_removed_tags
        && !input.remove_tags.is_empty()
    {
        let tree = Tree::read(connection, existing::<crate::Tag>(), Kind::Tag).await?;
        let (removed, _) = named_changes(&tree, &input.remove_tags, &input.add_tags);
        let extra: Vec<_> = removed.difference(expected).copied().collect();
        if !extra.is_empty() {
            // A moved tag only matters if a selected document would lose it.
            let system = connection.system();
            let affected = Query::select()
                .column(Alias::new("tag_id"))
                .from(Alias::new(TAGS))
                .and_where(system.id_in_set(Expr::col(Alias::new("document_id")), documents))
                .and_where(system.id_in_set(Expr::col(Alias::new("tag_id")), &extra))
                .limit(1)
                .take();
            if connection
                .fetch_optional::<(i64,)>(&affected)
                .await?
                .is_some()
            {
                return Err(Error::ChangedMeanwhile);
            }
        }
    }
    if linked.by(&fields).is_empty() {
        return Ok(());
    }
    // A link needs the right for its other end, unless it is there already.
    for part in documents.chunks(VALUES_AT_ONCE) {
        let old = custom_fields(connection, part).await?;
        let values = new_values(part, &old, documents, input, &added, &fields);
        custom_field::check_new_links(connection, actor, &values).await?;
    }
    Ok(())
}

/// Reads the documents that the actor can see. They come without the values of
/// their fields and other parts that can be long.
async fn read_all(
    connection: &mut Connection,
    actor: &Actor,
    documents: &[i64],
    has_tags: bool,
) -> Result<Vec<Found<Document>>, Error> {
    let mut found = Vec::with_capacity(documents.len());
    for documents in documents.chunks(DOCUMENTS_AT_ONCE) {
        let id = Kind::Document.column("id");
        let of_these = connection.system().id_in_set(id, documents);
        let rows = visible::<Document>(actor).and_where(of_these).take();
        let mut part = read_rows(connection, &plain::<Document>(actor), rows).await?;
        if has_tags {
            let mut tags = tags(connection, documents).await?;
            for found in &mut part {
                found.object.tags = tags.remove(&found.object.id).unwrap_or_default();
            }
        }
        found.extend(part);
    }
    Ok(found)
}

/// Changes the documents in the transaction of the caller, with all rules. The
/// time of a change is for the documents that really have something else now. A
/// change of the grants is one for all of them.
pub(super) async fn change_all(
    change: &mut Change<'_>,
    documents: &[i64],
    input: &BulkInput,
    linked: &Linked,
) -> Result<(), Error> {
    let all: BTreeSet<_> = documents.iter().copied().collect();
    let documents: Vec<_> = all.iter().copied().collect();
    check_size(documents.len(), input, linked)?;
    change.connection.expect_growing_tables().await?;
    let actor = change.actor;
    let fields = match input.changes_fields() {
        true => {
            let new = input.add_custom_fields.iter().map(|(field, _)| *field);
            let new: Vec<_> = new.collect();
            hold(change.connection, &documents, &new, linked).await?
        }
        false => {
            lock_these(change.connection, &documents).await?;
            BTreeMap::new()
        }
    };
    actor
        .require_all(
            change.connection,
            input.access(),
            Kind::Document,
            &documents,
        )
        .await?;
    let added = check(change.connection, actor, input, &fields).await?;
    let has_tags = !input.remove_tags.is_empty() || !input.add_tags.is_empty();
    let found = read_all(change.connection, actor, &documents, has_tags).await?;
    let mut changed = change_columns(change, &found, input).await?;
    if has_tags {
        let old: Vec<_> = found.iter().map(|found| &found.object).collect();
        let named = TagInput::Named(&input.remove_tags, &input.add_tags);
        changed
            .extend(change_tags(change, &old, named, input.expected_removed_tags.as_ref()).await?);
    }
    if input.changes_fields() {
        let mut ends = OtherEnds::default();
        for part in documents.chunks(VALUES_AT_ONCE) {
            let old = custom_fields(change.connection, part).await?;
            let values = new_values(part, &old, &documents, input, &added, &fields);
            custom_field::check_new_links(change.connection, actor, &values).await?;
            let others = custom_field::write_part(change, &values, &fields, &all, &mut ends);
            changed.extend(others.await?);
        }
        ends.write(change).await?;
    }
    if let Some(grants) = &input.sharing.grants {
        let kind = Kind::Document;
        sharing::write_all(change.connection, kind, &documents, grants, input.way).await?;
        changed = all;
    }
    if changed.is_empty() {
        return Ok(());
    }
    let changed: Vec<_> = changed.into_iter().collect();
    let changed = these(change.connection.system(), &changed);
    touch(change.connection, changed.clone()).await?;
    start_later(change.connection, changed.clone()).await?;
    search::update_later(change.connection, changed).await
}

/// Writes the owner and the objects that a document has only one of. It returns
/// the documents that had something else.
async fn change_columns(
    change: &mut Change<'_>,
    documents: &[Found<Document>],
    input: &BulkInput,
) -> Result<BTreeSet<i64>, Error> {
    let mut columns = Vec::new();
    for Reference {
        name,
        column,
        old,
        new,
        ..
    } in input.references()
    {
        let old = documents
            .iter()
            .map(|found| (found.object.id, old(&found.object)));
        columns.extend(new.map(|new| (name, column, new, old.collect::<Vec<_>>())));
    }
    if let Some(owner) = input.sharing.owner {
        let old = documents.iter().map(|found| {
            let sharing = found.sharing.as_ref();
            (found.object.id, sharing.and_then(|sharing| sharing.owner))
        });
        // Whoever only adds rights takes no document away from its owner.
        let old = old.filter(|(_, owner)| input.way == SharingWay::Replace || owner.is_none());
        columns.push(("owner", "owner_id", owner, old.collect()));
    }
    let mut changes: BTreeMap<i64, Map<String, Value>> = BTreeMap::new();
    for (name, column, new, mut old) in columns {
        old.retain(|(_, old)| *old != new);
        if old.is_empty() {
            continue;
        }
        let ids: Vec<_> = old.iter().map(|(id, _)| *id).collect();
        let of_these = change
            .connection
            .system()
            .id_in_set(Expr::col(Alias::new("id")), &ids);
        let update = Query::update()
            .table(Alias::new(Kind::Document.place().table))
            .value(Alias::new(column), new)
            .and_where(of_these)
            .take();
        change.connection.execute(&update).await?;
        for (id, old) in old {
            let both = [old, new].map(|id| Value::from(id_in_words(id)));
            changes
                .entry(id)
                .or_default()
                .insert(name.into(), both.to_vec().into());
        }
    }
    let changed = changes.keys().copied().collect();
    let entries = changes.into_iter().map(|(document, changes)| Entry {
        action: UPDATE,
        document,
        changes: changes.into(),
    });
    history::record_all(change, entries).await?;
    Ok(changed)
}

/// A field that the documents get, and its value. Without a value to set, a
/// document keeps the one that it has.
type Added<'a> = (&'a Definition, Option<Option<CustomValue>>);

/// The name for all problems of the input. They name the object themselves, and
/// the parameters of the API have several names for the same one.
const GENERAL: &str = "non_field_errors";

/// Checks the input once for all documents.
pub(super) async fn check<'a>(
    connection: &mut Connection,
    actor: &Actor,
    input: &BulkInput,
    fields: &'a BTreeMap<i64, Definition>,
) -> Result<Vec<Added<'a>>, Error> {
    let mut problems = sharing::check(connection, &input.sharing, [GENERAL; 2]).await?;
    let new = input.references();
    let new = new.map(|Reference { kind, new, .. }| (kind, Vec::from_iter(new.flatten())));
    let added = input.add_custom_fields.iter().map(|(id, _)| *id);
    let others = [
        (Kind::Tag, input.remove_tags.clone()),
        (Kind::Tag, input.add_tags.clone()),
        (Kind::CustomField, input.remove_custom_fields.clone()),
        (Kind::CustomField, added.collect()),
    ];
    for (kind, ids) in new.iter().chain(&others) {
        let missing = actor.check_references(connection, GENERAL, *kind, &[], ids);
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
                problems.add(GENERAL, problem);
                continue;
            }
        };
        if let Some(Some(CustomValue::Documents(linked))) = &value {
            let missing = actor.check_references(connection, GENERAL, Kind::Document, &[], linked);
            problems.extend(missing.await?);
        }
        added.push((field, value));
    }
    Ok(problems.into_result(added)?)
}

/// The new values of these documents, which are a part of `all` that change. A
/// document has no link to itself: if it is in the list of links, then it gets
/// links to all other changed documents, because each of them has a link to it.
fn new_values<'a, 'v>(
    documents: &[i64],
    old: &'v BTreeMap<i64, Vec<FieldValue>>,
    all: &[i64],
    input: &BulkInput,
    added: &'v [Added<'a>],
    fields: &'a BTreeMap<i64, Definition>,
) -> Vec<NewValues<'a, 'v>> {
    let values = documents.iter().map(|&document| {
        let old = old.get(&document).map_or(&[][..], Vec::as_slice);
        let kept = old.iter();
        let kept = kept
            .filter(|FieldValue { field_id, .. }| !input.remove_custom_fields.contains(field_id));
        let kept = kept.filter_map(|FieldValue { field_id, value }| {
            let field = fields.get(field_id)?;
            Some((field, value.as_ref().map(Cow::Borrowed)))
        });
        let mut new: Values<'a, 'v> = kept.collect();
        // A field in both lists goes away, as in the reference.
        let added = added
            .iter()
            .filter(|(field, _)| !input.remove_custom_fields.contains(&field.id));
        for (field, value) in added {
            let value = value.as_ref().map(|value| match value {
                Some(CustomValue::Documents(linked)) if linked.contains(&document) => {
                    let known: BTreeSet<_> = linked.iter().copied().collect();
                    let mut linked = linked.clone();
                    linked.extend(all.iter().filter(|other| !known.contains(other)));
                    linked.retain(|other| *other != document);
                    Some(Cow::Owned(CustomValue::Documents(linked)))
                }
                value => value.as_ref().map(Cow::Borrowed),
            });
            let current = new.iter_mut().find(|(known, _)| known.id == field.id);
            match (current, value) {
                (Some(_), None) => {}
                (Some((_, current)), Some(value)) => *current = value,
                (None, value) => new.push((field, value.flatten())),
            }
        }
        NewValues { document, old, new }
    });
    values.collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{GrantsInput, HoldersInput};

    /// What is wrong with this change of so many documents.
    fn problem(documents: usize, input: &BulkInput) -> Option<Text> {
        too_large(documents, input, &linked_in(input))
    }

    fn value(value: Value) -> BulkInput {
        BulkInput {
            add_custom_fields: vec![(1, Some(value))],
            ..Default::default()
        }
    }

    #[test]
    fn a_change_can_write_so_many_rows() {
        let ids = |count: i64| (1..=count).collect::<Vec<_>>();
        let tags = |count| BulkInput {
            add_tags: ids(count),
            ..Default::default()
        };
        let users = |count| BulkInput {
            sharing: SharingInput {
                owner: None,
                grants: Some(GrantsInput {
                    view: HoldersInput {
                        users: Some(ids(count)),
                        groups: Some(vec![1]),
                    },
                    change: HoldersInput::default(),
                }),
            },
            ..Default::default()
        };
        let links = |count| value(json!(ids(count)));
        for (documents, right, wrong) in [
            (10_000, tags(10), tags(11)),
            (10_000, users(9), users(10)),
            // The field is one row, and each link is two.
            (10_000, links(4), links(5)),
            (3000, links(16), links(17)),
            (1, links(40_000), links(50_000)),
            // One thing for each document is always possible.
            (1_000_000, links(1), links(2)),
            (1_000_000, tags(3), tags(4)),
        ] {
            assert_eq!(problem(documents, &right), None, "{documents}");
            let problem = problem(documents, &wrong);
            let problem = problem.expect("this is too much");
            let Text::TooManyRows { count, most } = problem else {
                panic!("{problem}");
            };
            assert!(count > most, "{count}");
        }
        let nothing = BulkInput {
            remove_tags: ids(5000),
            ..Default::default()
        };
        assert_eq!(problem(10_000, &nothing), None);
    }

    #[test]
    fn long_texts_have_a_limit_for_all_documents_together() {
        let text = |length: usize| value(json!("x".repeat(length)));
        let most = 32 << 20;
        for (documents, length) in [(1, most), (100, most / 100), (1_000_000, 1024)] {
            assert_eq!(problem(documents, &text(length)), None, "{documents}");
            let problem = problem(documents, &text(length + 1));
            assert!(
                matches!(problem, Some(Text::TooLongForAll { size, most: 32 }) if size > 32),
                "{documents}"
            );
        }
    }
}
