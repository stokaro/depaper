//! Compares the tables after the takeover with what the API of the old
//! installation answered. `data/answers.json` and `data/sqlite.sql` come from
//! the same installation, see `reference/README.md`.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{Installation, sorted};
use depaper_database::System;
use serde_json::Value;

const ANSWERS: &str = include_str!("data/answers.json");

type Answers = BTreeMap<String, Value>;

/// The part of the path in the API, the table, and the kind of the grants.
const RESOURCES: [(&str, &str, &str); 14] = [
    ("correspondents", "depaper_correspondents", "correspondent"),
    ("custom_fields", "depaper_custom_fields", ""),
    ("document_types", "depaper_document_types", "document_type"),
    (
        "documents",
        "depaper_documents WHERE deleted_at IS NULL",
        "document",
    ),
    ("groups", "depaper_groups", ""),
    ("mail_accounts", "depaper_mail_accounts", "mail_account"),
    ("mail_rules", "depaper_mail_rules", "mail_rule"),
    ("ocr_templates", "depaper_ocr_templates", "ocr_template"),
    ("saved_views", "depaper_saved_views", "saved_view"),
    (
        "share_link_bundles",
        "depaper_share_link_bundles",
        "share_link_bundle",
    ),
    ("storage_paths", "depaper_storage_paths", "storage_path"),
    ("tags", "depaper_tags", "tag"),
    ("tasks", "depaper_tasks", ""),
    ("workflows", "depaper_workflows", ""),
];

/// The numbers of the objects that a user got one by one, or `None` if the user
/// may not see the list.
fn seen(answers: &Answers, user: &str, resource: &str) -> Option<BTreeSet<String>> {
    let list = format!("{user} /api/{resource}/?page_size=1000");
    let list = answers.keys().find(|key| key.starts_with(&list)).unwrap();
    if answers[list]["status"] != 200 {
        return None;
    }
    let one = format!("{user} /api/{resource}/");
    let numbers = answers
        .keys()
        .filter_map(|key| key.strip_prefix(&one)?.strip_suffix('/'));
    Some(
        numbers
            .filter(|number| number.parse::<i64>().is_ok())
            .map(str::to_owned)
            .collect(),
    )
}

#[tokio::test]
async fn each_user_sees_the_same_objects() {
    let answers: Answers = serde_json::from_str(ANSWERS).unwrap();
    let old = Installation::old(System::Sqlite).await;
    old.start().await.unwrap().close().await;

    let mut compared = 0;
    for (resource, table, kind) in RESOURCES {
        let all: BTreeSet<_> = old.rows("id", table).await.into_iter().collect();
        assert_eq!(
            seen(&answers, "admin", resource),
            Some(all.clone()),
            "{resource}"
        );
        for user in ["anna", "bert"] {
            let Some(expected) = seen(&answers, user, resource) else {
                continue;
            };
            let own = if kind.is_empty() {
                all.clone()
            } else {
                let filter = if table.contains("WHERE") {
                    "AND"
                } else {
                    "WHERE"
                };
                let id = format!("(SELECT id FROM depaper_users WHERE username = '{user}')");
                let grant = |table: &str, who: &str| {
                    format!(
                        "id IN (SELECT object_id FROM {table} WHERE object_kind = '{kind}' \
                         AND can_view AND {who})"
                    )
                };
                let of_user = grant("depaper_object_user_grants", &format!("user_id = {id}"));
                let groups = format!(
                    "group_id IN (SELECT group_id FROM depaper_user_groups WHERE user_id = {id})"
                );
                let of_group = grant("depaper_object_group_grants", &groups);
                let visible = format!(
                    "{table} {filter} (owner_id IS NULL OR owner_id = {id} OR {of_user} \
                     OR {of_group})"
                );
                old.rows("id", &visible).await.into_iter().collect()
            };
            assert_eq!(expected, own, "{user} {resource}");
            compared += 1;
        }
    }
    assert!(compared >= 14, "{compared}");
}

#[tokio::test]
async fn the_documents_have_the_same_fields() {
    let answers: Answers = serde_json::from_str(ANSWERS).unwrap();
    let old = Installation::old(System::Sqlite).await;
    old.start().await.unwrap().close().await;

    let text = |value: &Value| match value {
        Value::Null => "-".to_owned(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    for id in seen(&answers, "admin", "documents").unwrap() {
        // The file name is the one of the first file. The text and the pages are
        // those of the newest file.
        let document = &answers[&format!("admin /api/documents/{id}/")]["body"];
        let fields = [
            "title",
            "created",
            "correspondent",
            "document_type",
            "storage_path",
            "owner",
            "archive_serial_number",
            "page_count",
            "mime_type",
            "original_file_name",
            "content",
        ];
        let expected: Vec<_> = fields.iter().map(|field| text(&document[field])).collect();
        let row = old
            .rows(
                "d.title, d.created, correspondent_id, document_type_id, storage_path_id, \
                 owner_id, archive_serial_number, f.page_count, f.mime_type, first.original_name, content",
                &format!(
                    "depaper_documents d JOIN depaper_document_files f ON f.id = current_file_id \
                     JOIN depaper_document_texts t ON t.file_id = f.id \
                     JOIN depaper_document_files first ON first.id = d.id WHERE d.id = {id}"
                ),
            )
            .await;
        assert_eq!(row, [expected.join("|")], "document {id}");

        let list = |value: &Value, field: Option<&str>| {
            let items = value.as_array().unwrap().iter();
            sorted(
                items
                    .map(|item| text(field.map_or(item, |field| &item[field])))
                    .collect(),
            )
        };
        let tags = format!("depaper_document_tags WHERE document_id = {id}");
        assert_eq!(
            sorted(old.rows("tag_id", &tags).await),
            list(&document["tags"], None)
        );
        let notes = format!("depaper_notes WHERE document_id = {id}");
        assert_eq!(
            sorted(old.rows("content", &notes).await),
            list(&document["notes"], Some("note"))
        );
        let files =
            format!("depaper_document_files WHERE document_id = {id} AND deleted_at IS NULL");
        assert_eq!(
            sorted(old.rows("id", &files).await),
            list(&document["versions"], Some("id")),
            "document {id}"
        );
        let values = format!("depaper_custom_field_values WHERE document_id = {id}");
        assert_eq!(
            sorted(old.rows("field_id", &values).await),
            list(&document["custom_fields"], Some("field"))
        );
    }
}
