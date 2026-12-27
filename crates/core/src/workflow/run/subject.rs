//! A document in memory, as the workflows of one event see and change it. Nothing here asks
//! the database, so an import can decide everything before the document is there.

use crate::document::custom_field::Definition;
use crate::tree::Tree;
use crate::workflow::WorkflowAction;
use crate::{CustomValue, Grants};

/// At the start of an import, nobody has a value yet, and this has only what the workflows
/// assign.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Subject {
    pub correspondent: Option<i64>,
    pub document_type: Option<i64>,
    pub storage_path: Option<i64>,
    pub tags: Vec<i64>,
    /// `None` is a field without a value.
    pub fields: Vec<(i64, Option<CustomValue>)>,
    pub owner: Option<i64>,
    pub grants: Grants,
}

impl Subject {
    /// Adds tags together with the ones above them, as every document has them.
    pub fn add_tags(&mut self, tree: &Tree, tags: &[i64]) {
        for tag in tags {
            add(
                &mut self.tags,
                [*tag].into_iter().chain(tree.ancestors(*tag)),
            );
        }
    }

    /// The assignments of an action, except for the title. What it does not name stays.
    /// `tags` has the tags with their parents, and `field` the custom fields.
    pub fn assign<'a>(
        &mut self,
        action: &WorkflowAction,
        tags: &Tree,
        field: impl Fn(i64) -> Option<&'a Definition>,
    ) {
        let (one, all) = (
            |name: &str| action.references.one(name),
            |name: &str| action.references.all(name),
        );
        self.correspondent = one("assign_correspondent").or(self.correspondent);
        self.document_type = one("assign_document_type").or(self.document_type);
        self.storage_path = one("assign_storage_path").or(self.storage_path);
        self.owner = one("assign_owner").or(self.owner);
        self.add_tags(tags, &all("assign_tags"));
        let Grants { view, change } = &mut self.grants;
        add(&mut view.users, all("assign_view_users"));
        add(&mut view.groups, all("assign_view_groups"));
        add(&mut change.users, all("assign_change_users"));
        add(&mut change.groups, all("assign_change_groups"));

        let values = action.custom_field_values();
        for id in all("assign_custom_fields") {
            // Somebody can have deleted the field, or a value can be from an old installation
            // and not fit. Then the field comes without a value.
            let Some(field) = field(id) else {
                continue;
            };
            let value = values.get(id.to_string());
            let value = value.filter(|value| **value != "");
            let value = value.and_then(|value| field.read(value).ok().flatten());
            match self.fields.iter_mut().find(|(known, _)| *known == id) {
                Some((_, old)) if value.is_some() => *old = value,
                Some(_) => {}
                None => self.fields.push((id, value)),
            }
        }
    }

    /// Takes everything of a kind away, or only what the action names.
    pub fn remove(&mut self, action: &WorkflowAction, tags: &Tree) {
        let all = |name: &str| action.references.all(name);
        if action.remove_all_tags {
            self.tags.clear();
        } else {
            for tag in all("remove_tags") {
                let below = tags.descendants(tag);
                self.tags
                    .retain(|known| *known != tag && !below.contains(known));
            }
        }
        for (value, takes_all, field) in [
            (
                &mut self.correspondent,
                action.remove_all_correspondents,
                "remove_correspondents",
            ),
            (
                &mut self.document_type,
                action.remove_all_document_types,
                "remove_document_types",
            ),
            (
                &mut self.storage_path,
                action.remove_all_storage_paths,
                "remove_storage_paths",
            ),
            (&mut self.owner, action.remove_all_owners, "remove_owners"),
        ] {
            let listed = all(field);
            if takes_all || value.is_some_and(|id| listed.contains(&id)) {
                *value = None;
            }
        }
        let fields = all("remove_custom_fields");
        let takes_all = action.remove_all_custom_fields;
        self.fields
            .retain(|(id, _)| !takes_all && !fields.contains(id));

        let Grants { view, change } = &mut self.grants;
        for (holders, field) in [
            (&mut view.users, "remove_view_users"),
            (&mut view.groups, "remove_view_groups"),
            (&mut change.users, "remove_change_users"),
            (&mut change.groups, "remove_change_groups"),
        ] {
            let listed = all(field);
            holders.retain(|id| !action.remove_all_permissions && !listed.contains(id));
        }
    }
}

fn add(list: &mut Vec<i64>, more: impl IntoIterator<Item = i64>) {
    for id in more {
        if !list.contains(&id) {
            list.push(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::custom_field::DataType;
    use crate::sharing::Holders;
    use crate::workflow::References;

    fn action(references: &[(&'static str, &[i64])], values: &str) -> WorkflowAction {
        let references = references.iter().map(|(name, ids)| (*name, ids.to_vec()));
        WorkflowAction::assigning(References::default().with(references.collect()), values)
    }

    /// 2 is below 1, and 3 below 2. 9 stands alone.
    fn tags() -> Tree {
        [(1, None), (2, Some(1)), (3, Some(2)), (9, None)]
            .into_iter()
            .collect()
    }

    fn number(id: i64) -> Definition {
        Definition::new(id, DataType::Integer)
    }

    #[test]
    fn an_assignment_adds_and_replaces() {
        let field = number(5);
        let known = |id| (id == 5).then_some(&field);
        let holders = |users: &[i64]| Holders {
            users: users.into(),
            groups: Vec::new(),
        };
        let mut subject = Subject {
            tags: vec![9],
            correspondent: Some(1),
            document_type: Some(2),
            fields: vec![(5, Some(CustomValue::Integer(5)))],
            owner: Some(1),
            grants: Grants {
                view: holders(&[4]),
                ..Grants::default()
            },
            ..Subject::default()
        };
        let assign = action(
            &[
                ("assign_tags", &[3]),
                ("assign_correspondent", &[7]),
                ("assign_custom_fields", &[5, 6]),
                ("assign_view_users", &[4, 8]),
                ("assign_change_users", &[8]),
            ],
            "{}",
        );
        subject.assign(&assign, &tags(), known);
        assert_eq!(subject.tags, [9, 3, 2, 1]);
        assert_eq!(
            (subject.correspondent, subject.document_type),
            (Some(7), Some(2))
        );
        assert_eq!(subject.owner, Some(1));
        assert_eq!(
            subject.grants,
            Grants {
                view: holders(&[4, 8]),
                change: holders(&[8])
            }
        );
        // Without a value in the action, the old one stays. The field 6 is gone.
        assert_eq!(subject.fields, [(5, Some(CustomValue::Integer(5)))]);
        for (values, expected) in [
            (r#"{"5": ""}"#, Some(CustomValue::Integer(5))),
            (r#"{"5": "no number"}"#, Some(CustomValue::Integer(5))),
            (r#"{"5": 6, "6": 1}"#, Some(CustomValue::Integer(6))),
        ] {
            subject.assign(
                &action(&[("assign_custom_fields", &[5])], values),
                &tags(),
                known,
            );
            assert_eq!(subject.fields, [(5, expected)], "{values}");
        }
        let mut empty = Subject::default();
        empty.assign(
            &action(&[("assign_custom_fields", &[5])], "{}"),
            &tags(),
            known,
        );
        assert_eq!(empty.fields, [(5, None)]);
    }

    #[test]
    fn a_removal_takes_only_what_it_names() {
        let holders = |users: &[i64]| Holders {
            users: users.into(),
            groups: vec![1],
        };
        let full = Subject {
            tags: vec![1, 2, 3, 9],
            correspondent: Some(5),
            storage_path: Some(7),
            fields: vec![(5, None), (6, None)],
            owner: Some(1),
            grants: Grants {
                view: holders(&[4, 8]),
                change: holders(&[8]),
            },
            ..Subject::default()
        };
        let mut subject = full.clone();
        let remove = action(
            &[
                ("remove_tags", &[2]),
                ("remove_correspondents", &[4]),
                ("remove_storage_paths", &[7]),
                ("remove_custom_fields", &[6]),
                ("remove_owners", &[2]),
                ("remove_change_users", &[8]),
            ],
            "{}",
        );
        subject.remove(&remove, &tags());
        // A tag goes with the ones below it.
        assert_eq!(subject.tags, [1, 9]);
        assert_eq!(
            (subject.correspondent, subject.storage_path),
            (Some(5), None)
        );
        assert_eq!(subject.fields, [(5, None)]);
        assert_eq!(subject.owner, Some(1));
        assert_eq!(
            subject.grants,
            Grants {
                view: holders(&[4, 8]),
                change: holders(&[])
            }
        );

        let mut subject = full.clone();
        let mut remove = action(&[], "{}");
        remove.remove_all_permissions = true;
        subject.remove(&remove, &tags());
        assert_eq!(
            subject,
            Subject {
                grants: Grants::default(),
                ..full
            }
        );
        for all in [
            &mut remove.remove_all_tags,
            &mut remove.remove_all_correspondents,
            &mut remove.remove_all_storage_paths,
            &mut remove.remove_all_custom_fields,
            &mut remove.remove_all_owners,
        ] {
            *all = true;
        }
        subject.remove(&remove, &tags());
        assert_eq!(subject, Subject::default());
    }
}
