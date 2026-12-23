//! Finds cases that do not undo what they changed. The next cases would see
//! other data, so the answer of the reference would depend on the cases that run
//! before. `record --changed` runs only a few of them.

use std::collections::BTreeMap;

use anyhow::{Result, ensure};
use serde_json::{Map, Value};

use crate::client::Client;
use crate::compare;
use crate::names::Names;
use crate::path::Path;
use crate::rules::plain;

/// All kinds of objects that a case can change.
const KINDS: [&str; 19] = [
    "config",
    "correspondents",
    "custom_fields",
    "document_types",
    "documents",
    "groups",
    "mail_accounts",
    "mail_rules",
    "ocr_templates",
    "saved_views",
    "share_link_bundles",
    "share_links",
    "storage_paths",
    "tags",
    "trash",
    "ui_settings",
    "users",
    "workflow_actions",
    "workflow_triggers",
];

/// Times that a change sets. Nobody can set them back.
const TIMES: [&str; 4] = ["modified", "updated", "deleted_at", "last_login"];

/// The objects of a server, as the administrator sees them.
pub struct Objects(Value);

impl Objects {
    pub fn of(client: &Client, names: &Names) -> Result<Self> {
        let accept = "application/json; version=10".to_owned();
        let headers = BTreeMap::from([
            ("Accept".to_owned(), accept),
            ("Authorization".into(), names.fill("Basic {basic.admin}")?),
        ]);
        let mut all = Map::new();
        for kind in KINDS {
            let address = format!("/api/{kind}/?page_size=100000&full_perms=true");
            let answer = client.send("GET", &address, &headers, None)?;
            ensure!(answer.status == 200, "{address}: {}", answer.status);
            let mut body = answer.json().unwrap_or_default();
            if let Some(Value::Array(objects)) = body.get_mut("results").map(Value::take) {
                let objects = objects.into_iter().map(|mut object| {
                    if let Some(fields) = object.as_object_mut() {
                        fields.retain(|field, _| !TIMES.contains(&field.as_str()));
                    }
                    (plain(&object["id"]), object)
                });
                body = Value::Object(objects.collect());
            }
            all.insert(kind.into(), body);
        }
        Ok(Self(all.into()))
    }

    /// What is different now.
    pub fn changes(&self, now: &Self) -> Vec<String> {
        let mut all = Vec::new();
        compare::compare("", &Path::default(), Some(&self.0), Some(&now.0), &mut all);
        let changes = all.iter().map(|change| {
            let before = compare::show(change.reference.as_ref());
            let after = compare::show(change.found.as_ref());
            format!("{} was {before} and is {after}", change.field)
        });
        changes.collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_change_of_an_object_is_named() {
        let objects = |tag: Value| Objects(json!({ "tags": tag }));
        let before = objects(json!({"1": {"name": "a"}}));
        assert!(before.changes(&before).is_empty());
        let changes = before.changes(&objects(json!({"1": {"name": "b"}, "2": {"name": "c"}})));
        let expected = [
            r#"tags.1.name was "a" and is "b""#,
            r#"tags.2 was nothing and is {"name":"c"}"#,
        ];
        assert_eq!(changes, expected);
    }
}
