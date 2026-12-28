//! The takeover brings every object of an old installation into the tables of
//! Depaper. tests/reference/fill.py shows what the installation has.

mod common;

use common::{Installation, Log, sorted};
use depaper_database::System;

/// A real ZIP, made entirely from synthetic files. The first document has
/// an older version in the trash. The second is active.
async fn legacy_zip(old: &Installation, contents: &[&str]) -> std::path::PathBuf {
    use depaper_archive::{FileToPack, Job, Zip};
    use std::fs::{self, File};
    let root = old
        .places
        .media_directory
        .join("documents/share_link_bundles");
    fs::create_dir_all(&root).unwrap();
    let path = root.join("snapshot.zip");
    let mut zip = Zip::bundle(File::create(&path).unwrap(), &Job::new()).unwrap();
    for (number, text) in contents.iter().enumerate() {
        let input = old.places.data_directory.join("input");
        fs::write(&input, text).unwrap();
        zip.add(FileToPack {
            name: format!("{number}.txt"),
            plain_name: format!("{number}.txt"),
            file: File::open(&input).unwrap(),
            modified: None,
            size: text.len() as u64,
        })
        .unwrap();
    }
    let (_, size) = zip.finish().unwrap();
    old.run_old("UPDATE documents_document SET checksum = 'a7937b64b8caa58f03721bb6bacf5c78cb235febe0e70b1b84cd99541461a08e' WHERE id = 1").await;
    old.run_old("UPDATE documents_document SET checksum = '79f076abdd19a752db7267bfff2f9022161d120dea919fdaca2ffdfc24ca8c96' WHERE id = 2").await;
    old.run_old(&format!(
        "UPDATE documents_sharelinkbundle SET file_path = 'snapshot.zip', size_bytes = {size}"
    ))
    .await;
    path
}

fn quarantined(old: &Installation) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(&old.places.data_directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("depaper-quarantine-bundle-1-")
        })
        .collect()
}

/// PostgreSQL refuses such numbers in the old database, and SQLite takes them.
/// MariaDB takes some of them, see `mariadb.rs`.
#[tokio::test]
async fn numbers_that_do_not_fit_become_the_nearest_ones() {
    const COLUMNS: [(&str, &str, &str); 17] = [
        (
            "paperless_mail_mailaccount",
            "imap_port",
            "depaper_mail_accounts.imap_port",
        ),
        (
            "paperless_mail_mailrule",
            "\"order\"",
            "depaper_mail_rules.position",
        ),
        (
            "paperless_mail_mailrule",
            "maximum_age",
            "depaper_mail_rules.maximum_age_days",
        ),
        (
            "documents_workflow",
            "\"order\"",
            "depaper_workflows.position",
        ),
        (
            "documents_workflowtrigger",
            "schedule_offset_days",
            "depaper_workflow_triggers.schedule_offset_days",
        ),
        (
            "documents_workflowtrigger",
            "schedule_recurring_interval_days",
            "depaper_workflow_triggers.schedule_interval_days",
        ),
        (
            "documents_workflowaction",
            "\"order\"",
            "depaper_workflow_actions.position",
        ),
        (
            "documents_ocrtemplate",
            "source_width",
            "depaper_ocr_templates.source_width",
        ),
        (
            "documents_ocrtemplate",
            "source_height",
            "depaper_ocr_templates.source_height",
        ),
        (
            "documents_ocrtemplatezone",
            "page",
            "depaper_ocr_zones.page",
        ),
        ("documents_ocrtemplatezone", "x", "depaper_ocr_zones.x"),
        ("documents_ocrtemplatezone", "y", "depaper_ocr_zones.y"),
        (
            "documents_ocrtemplatezone",
            "width",
            "depaper_ocr_zones.width",
        ),
        (
            "documents_ocrtemplatezone",
            "height",
            "depaper_ocr_zones.height",
        ),
        (
            "documents_ocrtemplatezone",
            "zone_source_width",
            "depaper_ocr_zones.source_width",
        ),
        (
            "documents_ocrtemplatezone",
            "zone_source_height",
            "depaper_ocr_zones.source_height",
        ),
        (
            "documents_ocrtemplatezone",
            "\"order\"",
            "depaper_ocr_zones.position",
        ),
    ];
    for (large, fits) in [("2147483648", "2147483647"), ("-2147483649", "-2147483648")] {
        let old = Installation::old(System::Sqlite).await;
        // The old tables have rules for some of these numbers, for example that a
        // width is not negative. An older version may not have had them.
        let updates =
            COLUMNS.map(|(table, column, _)| format!("UPDATE {table} SET {column} = {large}"));
        let updates = format!(
            "PRAGMA ignore_check_constraints = ON; {}",
            updates.join("; ")
        );
        old.run_old(&updates).await;
        let log = Log::start();
        old.start().await.unwrap();
        for (_, _, place) in COLUMNS {
            let (table, column) = place.split_once('.').unwrap();
            let numbers = old.rows(column, table).await;
            assert!(!numbers.is_empty(), "{place}");
            assert!(
                numbers.iter().all(|number| number == fits),
                "{place}: {numbers:?}"
            );
        }
        let lines = log.lines("changed by the takeover").join("\n");
        for kind in ["mail accounts", "mail rules", "workflows", "OCR templates"] {
            assert!(
                lines.contains(&format!("numbers of {kind} that do not fit")),
                "{lines}"
            );
        }
    }
}

/// The rules stay as they are. Somebody has to know which ones find nothing now.
#[tokio::test]
async fn labels_whose_expression_cannot_be_used_are_named() {
    let old = Installation::old(System::Sqlite).await;
    old.run_old(
        r"UPDATE documents_correspondent SET matching_algorithm = 4, match = 'INV-\d+' WHERE id = 1;
          UPDATE documents_correspondent SET matching_algorithm = 4, match = '(rent){e<=1}' WHERE id = 2;
          UPDATE documents_tag SET matching_algorithm = 4, match = '(a\1)' WHERE id = 1",
    )
    .await;
    let log = Log::start();
    old.start().await.unwrap();
    let rules = old.rows(
        "match_algorithm, match_text",
        "depaper_correspondents ORDER BY id",
    );
    assert_eq!(rules.await[..2], [r"4|INV-\d+", "4|(rent){e<=1}"]);
    let lines = log.lines("rules that find nothing now").join("\n");
    for what in [
        "(2): ",
        "the tag \"Inbox\" (the group \"1\" is still open",
        "the correspondent \"City Hall\" (\"{e<=1}\" is not supported)",
    ] {
        assert!(lines.contains(what), "\"{what}\" is not in: {lines}");
    }
}

#[tokio::test]
async fn a_page_size_that_is_too_large_becomes_the_largest_one() {
    let old = Installation::old(System::Sqlite).await;
    old.run_old(
        "UPDATE documents_savedview SET page_size = 2147483648 WHERE id = 1;
         UPDATE documents_savedview SET page_size = 2147483647 WHERE id = 2",
    )
    .await;
    let log = Log::start();
    old.start().await.unwrap();
    let sizes = old.rows("id, page_size", "depaper_saved_views ORDER BY id");
    assert_eq!(sizes.await, ["1|2147483647", "2|2147483647"]);
    let lines = log.lines("changed by the takeover").join("\n");
    let what = "(1): saved views with a very large page size";
    assert!(lines.contains(what), "{lines}");
}

on_every_old_system! {
    async fn documents_keep_their_numbers_and_data(old: Installation) {
        old.start().await.unwrap();
        let columns = "id, title, title_fold, title_sort, created, archive_serial_number, \
                       correspondent_id, document_type_id, storage_path_id, owner_id";
        let documents = old.rows(columns, "depaper_documents ORDER BY id").await;
        // Without a date in the text, a document has the day of its import.
        let day = &old.old_rows("created", "documents_document WHERE id = 5").await[0];
        assert_eq!(documents, [
            "1|Kontoauszug März 2024|kontoauszug märz 2024|kontoauszug marz 2024|2024-03-31|41|1|2|-|2",
            "2|Picture|picture|picture|2023-05-05|-|-|-|1|3",
            "3|A text|a text|a text|1999-12-31|-|-|-|-|3",
            "4|Kontoauszug März|kontoauszug märz|kontoauszug marz|2024-04-30|-|-|-|-|2",
            &format!("5| by workflow| by workflow| by workflow|{day}|-|1|1|1|3"),
            &format!("6|In the trash|in the trash|in the trash|{day}|77|-|-|-|2"),
            &format!("11|Invoice 1|invoice 1|invoice 1|{day}|-|2|2|-|2"),
        ]);
        let columns = "id, document_id, version_number, version_label, mime_type, original_name, \
                       original_name_fold, original_path, archive_path";
        let files = old.rows(columns, "depaper_document_files ORDER BY id").await;
        assert_eq!(files[..2], [
            "1|1|0|-|application/pdf|Kontoauszug März.pdf|kontoauszug märz.pdf\
             |2024/Kontoauszug März 2024.pdf|2024/Kontoauszug März 2024.pdf",
            "2|2|0|-|image/png|photo.png|photo.png|archive/none/Picture.png|archive/none/Picture.pdf",
        ]);
        // Every value that the two tables have in common.
        let new = "file.id, checksum, archive_checksum, page_count, original_path, content";
        let new = old.rows(new, "depaper_document_files AS file \
            JOIN depaper_document_texts AS text ON file_id = file.id ORDER BY file.id").await;
        let same = "id, checksum, archive_checksum, page_count, filename, content";
        assert_eq!(new, old.old_rows(same, "documents_document ORDER BY id").await);
        // The server does not have to count the texts later.
        let uncounted = "depaper_document_files WHERE character_count IS NULL";
        assert_eq!(old.rows("COUNT(*)", uncounted).await, ["0"]);
        // The old database also has tags for later versions, and shows them
        // nowhere.
        let same = "documents_document_tags WHERE document_id NOT IN (8, 9, 10) ORDER BY id";
        assert_eq!(
            sorted(old.rows("document_id, tag_id", "depaper_document_tags").await),
            sorted(old.old_rows("document_id, tag_id", same).await)
        );
        assert_eq!(
            old.rows("file_id, position, page, value, format", "depaper_document_barcodes ORDER BY 1").await,
            ["1|0|1|PAPER12|Code39", "4|0|1|PAPER12|Code39"]
        );
    }

    async fn versions_keep_their_order_and_the_trash_its_state(old: Installation) {
        // Later versions of the reference give each version a number. Rows of an
        // older one have none.
        old.run_old("UPDATE documents_document SET version_index = NULL WHERE id IN (8, 9);
                     UPDATE documents_document SET version_index = 1 WHERE id = 10").await;
        old.start().await.unwrap();
        let columns = "id, version_number, CASE WHEN deleted_at IS NULL THEN 0 ELSE 1 END";
        let files = old.rows(columns, "depaper_document_files WHERE document_id = 1 ORDER BY version_number").await;
        assert_eq!(files, ["1|0|0", "10|1|0", "8|2|0", "9|3|1"]);
        let documents = old.rows(
            "id, current_file_id, last_version_number, CASE WHEN deleted_at IS NULL THEN 0 ELSE 1 END",
            "depaper_documents WHERE id IN (1, 6) ORDER BY id",
        ).await;
        assert_eq!(documents, ["1|8|3|0", "6|6|0|1"]);
    }

    async fn parts_of_a_deleted_document_come_back_with_it(old: Installation) {
        // Document 6 is in the trash with a note, a value and two versions. One
        // version, the other note and a link were deleted before, alone.
        old.run_old("
            INSERT INTO documents_document (id, title, content, mime_type, checksum, created, modified,
                added, owner_id, root_document_id, version_index, deleted_at, transaction_id)
            SELECT 100, title, content, mime_type, checksum, created, modified, added, owner_id, 6, 1,
                deleted_at, transaction_id FROM documents_document WHERE id = 6;
            INSERT INTO documents_document (id, title, content, mime_type, checksum, created, modified,
                added, owner_id, root_document_id, version_index, deleted_at, transaction_id)
            SELECT 101, title, content, mime_type, checksum, created, modified, added, owner_id, 6, 2,
                '2001-01-01 00:00:00', NULL FROM documents_document WHERE id = 6;
            INSERT INTO documents_note (id, note, created, document_id, user_id, format, deleted_at)
            SELECT 100, 'deleted alone', created, document_id, user_id, format, '2001-01-01 00:00:00'
                FROM documents_note WHERE id = 3;
            UPDATE documents_sharelink SET deleted_at = '2001-01-01 00:00:00' WHERE id = 1;
            UPDATE documents_customfieldinstance SET deleted_at = '2001-01-01 00:00:00' WHERE id = 4",
        ).await;
        old.start().await.unwrap();
        let columns = "id, version_number, CASE WHEN deleted_at IS NULL THEN 0 ELSE 1 END";
        let files = old.rows(columns, "depaper_document_files WHERE document_id = 6 ORDER BY id").await;
        assert_eq!(files, ["6|0|0", "100|1|0", "101|2|1"]);
        let current = old.rows("current_file_id, last_version_number", "depaper_documents WHERE id = 6").await;
        assert_eq!(current, ["100|2"]);
        assert_eq!(old.rows("id", "depaper_notes ORDER BY id").await, ["1", "2", "3"]);
        assert_eq!(old.rows("id", "depaper_share_links ORDER BY id").await, ["2", "3"]);
        let values = "depaper_custom_field_values WHERE document_id = 1 AND field_id = 2";
        assert_eq!(old.rows("field_id", values).await, [""; 0]);
    }

    async fn a_custom_field_value_has_the_type_of_its_field(old: Installation) {
        // The value has a rest from the time when the field had another type.
        old.run_old("UPDATE documents_customfieldinstance SET value_int = 8 WHERE id = 3;
                     UPDATE documents_customfieldinstance SET value_document_ids = '[2, 99, 2, 3]' WHERE id = 12;
                     UPDATE documents_customfieldinstance SET value_document_ids = '[]' WHERE id = 10").await;
        old.start().await.unwrap();
        let columns = "field_id, is_empty, text_value, text_fold, text_sort, date_value, boolean_value";
        let values = old.rows(columns, "depaper_custom_field_values WHERE document_id = 1 ORDER BY 1").await;
        let values: Vec<_> = values.iter().filter(|row| !row.starts_with("10|")).collect();
        assert_eq!(values, [
            "1|0|Text ü|text ü|text u|-|-",
            "2|0|Line 1\nLine 2|line 1\nline 2|line 1\nline 2|-|-",
            "3|0|https://example.test/a?b=c|https://example.test/a?b=c|https://example.test/a?b=c|-|-",
            "4|0|-|-|-|2024-02-29|-",
            "5|0|-|-|-|-|0",
            "6|0|-|-|-|-|-",
            "7|0|-|-|-|-|-",
            "8|0|-|-|-|-|-",
            "9|0|USD-12.50|-|-|-|-",
        ]);
        let numbers = "depaper_custom_field_values WHERE number_value IS NOT NULL AND document_id = 1 ORDER BY 1";
        let numbers = old.rows("field_id, CAST(number_value * 10 AS INTEGER)", numbers).await;
        assert_eq!(numbers, ["6|-50", "7|15", "9|-125"]);
        let choice = "depaper_custom_field_values WHERE document_id = 1 AND field_id = 10";
        assert_eq!(
            old.rows("text_value", choice).await,
            old.old_rows("value_select", "documents_customfieldinstance WHERE id = 14").await
        );
        // The field is there and has no value.
        let empty = "depaper_custom_field_values WHERE document_id = 4 AND is_empty = CAST(1 AS ";
        let empty = match old.places.database.system() {
            depaper_database::System::Postgres => format!("{empty}BOOLEAN)"),
            _ => format!("{empty}INTEGER)"),
        };
        assert_eq!(old.rows("field_id", &empty).await.len(), 9);
        let links = "depaper_document_links ORDER BY document_id, position";
        assert_eq!(
            old.rows("document_id, field_id, linked_document_id, position", links).await,
            ["1|8|2|0", "1|8|3|1", "3|8|1|0"]
        );
        let list = "depaper_custom_field_values WHERE document_id = 2 AND field_id = 8";
        assert_eq!(old.rows("is_empty", list).await, ["0"], "an empty list is a value");
    }

    async fn labels_keep_their_owners_and_rules(old: Installation) {
        // A child can have a lower number than its parent.
        old.run_old("UPDATE documents_tag SET tn_parent_id = 4 WHERE id = 1").await;
        old.start().await.unwrap();
        for (new, table, columns, names) in [
            ("depaper_correspondents", "documents_correspondent", "", ""),
            ("depaper_document_types", "documents_documenttype", "", ""),
            ("depaper_storage_paths", "documents_storagepath", ", path", ", path"),
            ("depaper_tags", "documents_tag", ", color, is_inbox_tag, parent_id",
             ", color, is_inbox_tag, tn_parent_id"),
        ] {
            let new = old.rows(
                &format!("id, name, match_text, match_algorithm, match_ignores_case, owner_id{columns}"),
                &format!("{new} ORDER BY id"),
            ).await;
            let same = old.old_rows(
                &format!("id, name, \"match\", matching_algorithm, is_insensitive, owner_id{names}"),
                &format!("{table} ORDER BY id"),
            ).await;
            assert!(new.len() > 1);
            assert_eq!(new, same);
        }
        let sorted = old.rows("name, name_sort", "depaper_correspondents WHERE id = 1").await;
        assert_eq!(sorted, ["Äcme & Söhne|acme & sohne"]);
    }

    async fn saved_views_with_one_name_stay_apart(old: Installation) {
        old.run_old("INSERT INTO documents_savedview (id, name, icon, sort_reverse, owner_id)
                     SELECT id + 100, name, icon, sort_reverse, owner_id FROM documents_savedview").await;
        old.start().await.unwrap();
        let views = old.rows("id, name, name_copy, owner_id", "depaper_saved_views ORDER BY id").await;
        assert_eq!(views, ["1|All rules|0|2", "2|Plain|0|3", "101|All rules|1|2", "102|Plain|1|3"]);
        let rules = old.rows("rule_type, value", "depaper_saved_view_rules ORDER BY position").await;
        let same = "documents_savedviewfilterrule ORDER BY id";
        assert_eq!(rules, old.old_rows("rule_type, value", same).await);
    }

    async fn mail_settings_and_records_stay(old: Installation) {
        old.start().await.unwrap();
        // Without the records, the next check would import old mails again.
        for (new, table, columns, names) in [
            (
                "depaper_processed_mails",
                "paperless_mail_processedmail",
                "id, rule_id, folder, uid, uid_validity, subject, status, error, owner_id",
                "id, rule_id, folder, uid, uid_validity, subject, status, error, owner_id",
            ),
            (
                "depaper_mail_accounts",
                "paperless_mail_mailaccount",
                "id, name, imap_server, imap_port, imap_security, username, is_token, \
                 character_set, account_type, owner_id",
                "id, name, imap_server, imap_port, imap_security, username, is_token, \
                 character_set, account_type, owner_id",
            ),
            (
                "depaper_mail_rules",
                "paperless_mail_mailrule",
                "id, account_id, name, position, is_enabled, folder, filter_from, filter_to, \
                 filter_subject, filter_body, filter_attachment_filename_include, \
                 filter_attachment_filename_exclude, maximum_age_days, attachment_type, \
                 consumption_scope, pdf_layout, action, action_parameter, assign_title_from, \
                 assign_correspondent_from, assign_correspondent_id, assign_document_type_id, \
                 assign_owner_from_rule, stop_processing, owner_id",
                "id, account_id, name, \"order\", enabled, folder, filter_from, filter_to, \
                 filter_subject, filter_body, filter_attachment_filename_include, \
                 filter_attachment_filename_exclude, maximum_age, attachment_type, \
                 consumption_scope, pdf_layout, action, action_parameter, assign_title_from, \
                 assign_correspondent_from, assign_correspondent_id, assign_document_type_id, \
                 assign_owner_from_rule, stop_processing, owner_id",
            ),
        ] {
            let new = old.rows(columns, &format!("{new} ORDER BY id")).await;
            assert!(new.len() > 1);
            assert_eq!(new, old.old_rows(names, &format!("{table} ORDER BY id")).await);
        }
        assert_eq!(old.rows("rule_id, tag_id", "depaper_mail_rule_tags").await, ["1|2"]);
    }

    async fn workflows_keep_their_triggers_and_actions(old: Installation) {
        old.start().await.unwrap();
        let workflows = old.rows("id, name, position, is_enabled", "depaper_workflows ORDER BY id").await;
        assert_eq!(workflows, ["1|New documents|1|1", "2|Everything|-1|0"]);
        let columns = "id, workflow_id, position, kind, sources, filter_path, filter_filename, \
                       match_text, match_algorithm, match_ignores_case, filter_custom_field_query, \
                       schedule_offset_days, schedule_is_recurring, schedule_interval_days, \
                       schedule_date_field";
        let triggers = old.rows(columns, "depaper_workflow_triggers ORDER BY id").await;
        assert_eq!(triggers, [
            "1|1|0|2|1,2,3|-|*workflow*||0|1|-|0|0|1|added",
            "2|2|0|1|1,3|*/in/*|*.pdf||0|1|-|0|0|1|added",
            "3|2|1|3|1,2,3|-|-|a.c|4|0|[6, \"gt\", 5]|0|0|1|added",
            "4|2|2|4|1,2,3|-|-||0|1|-|-7|1|30|custom_field",
            "5|2|3|5|1,2,3|-|-||0|1|-|0|0|1|added",
        ]);
        let objects = "depaper_workflow_trigger_objects WHERE trigger_id = 4";
        let objects = old.rows("role, object_kind, object_id", objects).await;
        assert_eq!(objects, ["schedule_date_custom_field|custom_field|4"]);
        let objects = "depaper_workflow_trigger_objects WHERE trigger_id = 3 AND role LIKE '%_tags' ORDER BY 1";
        let objects = old.rows("role, object_kind, object_id", objects).await;
        assert_eq!(objects, [
            "filter_has_all_tags|tag|2", "filter_has_not_tags|tag|1",
            "filter_has_tags|tag|2", "filter_has_tags|tag|4",
        ]);
        let actions = old.rows("id, workflow_id, position, kind", "depaper_workflow_actions ORDER BY id").await;
        assert_eq!(actions[..4], ["1|1|0|1", "2|1|1|2", "3|2|0|3", "4|2|1|4"]);
        let objects = "depaper_workflow_action_objects WHERE action_id = 1 ORDER BY 1";
        let objects = old.rows("role, object_kind, object_id", objects).await;
        assert_eq!(objects, [
            "assign_change_groups|group|2", "assign_change_users|user|4",
            "assign_correspondent|correspondent|1", "assign_custom_fields|custom_field|1",
            "assign_custom_fields|custom_field|6", "assign_document_type|document_type|1",
            "assign_owner|user|3", "assign_storage_path|storage_path|1", "assign_tags|tag|2",
            "assign_view_groups|group|1", "assign_view_users|user|4",
        ]);
        let emails = "action_id, subject, body, recipients, include_document";
        assert_eq!(
            old.rows(emails, "depaper_workflow_emails").await,
            ["3|New: {{ doc_title }}|Hello|a@example.test,b@example.test|1"]
        );
        let webhooks = "action_id, url, use_params, as_json, body, include_document";
        assert_eq!(
            old.rows(webhooks, "depaper_workflow_webhooks").await,
            ["4|http://hook.example.test/|1|1|-|0"]
        );
        let runs = old.rows("id, workflow_id, document_id, trigger_kind", "depaper_workflow_runs").await;
        assert_eq!(runs, ["1|1|5|2"]);
    }

    async fn a_shared_trigger_and_action_become_one_for_each_workflow(old: Installation) {
        old.run_old("
            INSERT INTO documents_workflow_triggers (id, workflow_id, workflowtrigger_id) VALUES (100, 1, 3);
            INSERT INTO documents_workflow_actions (id, workflow_id, workflowaction_id) VALUES (100, 1, 3), (101, 1, 4);
            DELETE FROM documents_workflow_actions WHERE workflowaction_id = 6",
        ).await;
        let last = old.old_rows("max(id)", "documents_workflowaction").await[0].parse::<i64>().unwrap();
        old.start().await.unwrap();
        let triggers = "depaper_workflow_triggers WHERE kind = 3 ORDER BY id";
        let triggers = old.rows("id, workflow_id, position, match_text", triggers).await;
        assert_eq!(triggers, ["3|1|1|a.c", "6|2|1|a.c"]);
        let objects = async |id: i64| {
            let rest = format!("depaper_workflow_trigger_objects WHERE trigger_id = {id} ORDER BY 1");
            old.rows("role, object_id", &rest).await
        };
        assert!(!objects(3).await.is_empty());
        assert_eq!(objects(3).await, objects(6).await);
        let actions = "depaper_workflow_actions WHERE kind IN (3, 4, 6) ORDER BY id";
        let actions = old.rows("id, workflow_id, kind", actions).await;
        assert_eq!(actions, [
            "3|1|3".to_owned(), "4|1|4".into(),
            // No workflow uses this one.
            "6|-|6".into(),
            format!("{}|2|3", last + 1), format!("{}|2|4", last + 2),
        ]);
        let emails = old.rows("id, action_id", "depaper_workflow_emails ORDER BY id").await;
        assert_eq!(emails, ["1|3".to_owned(), format!("2|{}", last + 1)]);
        let webhooks = old.rows("id, action_id", "depaper_workflow_webhooks ORDER BY id").await;
        assert_eq!(webhooks, ["1|4".to_owned(), format!("2|{}", last + 2)]);
        // The next row must not get a number of a copy.
        old.check_counters().await;
    }

    async fn share_links_keep_their_addresses(old: Installation) {
        let path = legacy_zip(&old, &["first", "kept"]).await;
        let before = std::fs::read(&path).unwrap();
        old.start().await.unwrap();
        let new = "id, document_id, slug, file_version, owner_id";
        assert_eq!(
            old.rows(new, "depaper_share_links ORDER BY id").await,
            old.old_rows(new, "documents_sharelink ORDER BY id").await
        );
        let bundle = "id, slug, file_version, size_bytes, last_error, file_path, owner_id";
        assert_eq!(
            old.rows(bundle, "depaper_share_link_bundles").await,
            old.old_rows(bundle, "documents_sharelinkbundle").await
        );
        let documents = "depaper_share_link_bundle_documents ORDER BY position";
        assert_eq!(old.rows("bundle_id, document_id", documents).await, ["1|1", "1|2"]);
        let expired = old.rows("expires_at", "depaper_share_links ORDER BY id").await;
        assert_eq!(expired, ["-", "1893448800000000", "1577836800000000"]);
        let table = "depaper_share_link_bundles";
        assert_eq!(old.rows("status", table).await, ["ready"]);
        assert_eq!(old.rows("file_checksum", table).await[0].len(), 64);
        assert_eq!(before, std::fs::read(path).unwrap());
        assert!(quarantined(&old).is_empty());
    }

    async fn stale_bytes_stay_private_even_when_the_count_matches(old: Installation) {
        let path = legacy_zip(&old, &["deleted", "kept"]).await;
        let before = std::fs::read(&path).unwrap();
        old.start().await.unwrap().close().await;
        let table = "depaper_share_link_bundles";
        assert_eq!(old.rows("slug", table).await, old.old_rows("slug", "documents_sharelinkbundle").await);
        assert_eq!(old.rows("status, file_path, file_checksum, size_bytes, built_at", table).await, ["failed|-|-|-|-"]);
        assert!(old.rows("last_error", table).await[0].contains("QuarantinedBundle"));
        assert_eq!(before, std::fs::read(path).unwrap());
        // A restart after a crash between keeping the file and committing
        // the database must reuse the private copy.
        old.test.run_sql("UPDATE depaper_share_link_bundles SET status = 'ready', file_path = 'snapshot.zip', last_error = NULL;").await;
        old.start().await.unwrap();
        let held = quarantined(&old);
        assert_eq!(held.len(), 1);
        assert_eq!(before, std::fs::read(&held[0]).unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&held[0]).unwrap().permissions().mode() & 0o077, 0);
        }
    }

    async fn an_upgrade_with_no_members_does_not_publish_a_stale_zip(old: Installation) {
        legacy_zip(&old, &["kept"]).await;
        old.start().await.unwrap().close().await;
        old.test.run_sql("DELETE FROM depaper_share_link_bundle_documents; UPDATE depaper_share_link_bundles SET file_checksum = NULL;").await;
        old.start().await.unwrap();
        assert_eq!(old.rows("status, file_path", "depaper_share_link_bundles").await, ["failed|-"]);
        assert_eq!(quarantined(&old).len(), 1);
    }

    async fn interrupted_legacy_rebuilds_are_not_publication_orders(old: Installation) {
        legacy_zip(&old, &["kept"]).await;
        old.run_old("UPDATE documents_sharelinkbundle SET status = 'processing'").await;
        old.start().await.unwrap();
        assert_eq!(old.rows("status, file_path", "depaper_share_link_bundles").await, ["failed|-"]);
        assert_eq!(quarantined(&old).len(), 1);
    }

    async fn a_zip_with_an_unknown_member_must_be_rebuilt(old: Installation) {
        legacy_zip(&old, &["kept"]).await;
        old.drop_foreign_keys().await;
        old.run_old("UPDATE documents_sharelinkbundle_documents SET document_id = 999 WHERE document_id = 1").await;
        old.start().await.unwrap();
        assert_eq!(old.rows("document_id", "depaper_share_link_bundle_documents").await, ["2"]);
        assert_eq!(old.rows("status", "depaper_share_link_bundles").await, ["failed"]);
        assert_eq!(quarantined(&old).len(), 1);
    }

    async fn a_zip_file_without_anything_from_the_trash_stays(old: Installation) {
        legacy_zip(&old, &["kept"]).await;
        old.run_old("DELETE FROM documents_sharelinkbundle_documents WHERE document_id = 1").await;
        old.start().await.unwrap();
        assert_eq!(old.rows("status", "depaper_share_link_bundles").await, ["ready"]);
    }

    /// The old API takes the number of a version in place of a document. A link
    /// then sends exactly this file, and a note belongs to it alone.
    async fn links_and_notes_on_a_version_stay(old: Installation) {
        // Document 1 has the versions 8, 9 and 10. Version 9 is in the trash,
        // and its link and note went there with it.
        old.run_old("
            UPDATE documents_sharelink SET document_id = 8 WHERE id = 1;
            UPDATE documents_note SET document_id = 8 WHERE id = 2;
            INSERT INTO documents_sharelink (id, created, slug, file_version, document_id, owner_id)
                SELECT 100, created, 'to-the-first-file', file_version, 1, owner_id FROM documents_sharelink WHERE id = 1;
            INSERT INTO documents_sharelink (id, created, slug, file_version, document_id, owner_id, deleted_at, transaction_id)
                SELECT 101, added, 'to-version-2', 'original', id, owner_id, deleted_at, transaction_id
                FROM documents_document WHERE id = 9;
            INSERT INTO documents_sharelink (id, created, slug, file_version, document_id, owner_id, deleted_at)
                SELECT 102, added, 'deleted-alone', 'original', id, owner_id, '2001-01-01 00:00:00'
                FROM documents_document WHERE id = 9;
            INSERT INTO documents_note (id, created, note, format, document_id, user_id, deleted_at, transaction_id)
                SELECT 100, added, 'on version 2', 'plain', id, owner_id, deleted_at, transaction_id
                FROM documents_document WHERE id = 9;
            INSERT INTO documents_sharelinkbundle_documents (id, sharelinkbundle_id, document_id)
                VALUES (3, 1, 10), (4, 1, 8)",
        ).await;
        old.start().await.unwrap();
        let columns = "id, document_id, file_id";
        let links = old.rows(columns, "depaper_share_links ORDER BY id").await;
        assert_eq!(links, ["1|1|8", "2|2|-", "3|6|-", "100|1|-", "101|1|9"]);
        let notes = old.rows(columns, "depaper_notes ORDER BY id").await;
        assert_eq!(notes, ["1|1|-", "2|1|8", "3|6|-", "100|1|9"]);
        let bundle = old.rows("position, document_id, file_id",
            "depaper_share_link_bundle_documents ORDER BY position").await;
        assert_eq!(bundle, ["0|1|-", "1|2|-", "2|1|10", "3|1|8"]);
    }

    /// Depaper links documents with each other, and each side has a row.
    async fn a_link_to_a_version_becomes_one_to_its_document(old: Installation) {
        // The reference writes the other side to the version itself. Document 1
        // has links to the documents 2 and 3.
        old.run_old("
            INSERT INTO documents_customfieldinstance (id, created, document_id, field_id, value_document_ids)
                SELECT 100, created, 5, field_id, '[8, 1, 9]' FROM documents_customfieldinstance WHERE id = 12;
            INSERT INTO documents_customfieldinstance (id, created, document_id, field_id, value_document_ids)
                SELECT 101, created, 8, field_id, '[5, 4]' FROM documents_customfieldinstance WHERE id = 12;
            INSERT INTO documents_customfieldinstance (id, created, document_id, field_id, value_document_ids)
                SELECT 102, created, 4, field_id, '[8]' FROM documents_customfieldinstance WHERE id = 12",
        ).await;
        old.start().await.unwrap();
        let links = old.rows("document_id, linked_document_id, position",
            "depaper_document_links ORDER BY document_id, position").await;
        assert_eq!(links, ["1|2|0", "1|3|1", "1|5|2", "1|4|3", "2|1|0", "3|1|0", "4|1|0", "5|1|0"]);
        let values = old.rows("document_id, is_empty",
            "depaper_custom_field_values WHERE field_id = 8 ORDER BY document_id").await;
        assert_eq!(values, ["1|0", "2|0", "3|0", "4|0", "5|0"]);
    }

    async fn new_rows_get_numbers_that_were_never_used(old: Installation) {
        // Document 11 has the highest number of all, and more were deleted.
        old.run_old(match old.places.database.system() {
            depaper_database::System::Sqlite => {
                "UPDATE sqlite_sequence SET seq = 500 WHERE name IN ('documents_document', 'documents_tag')"
            }
            depaper_database::System::Postgres => {
                "SELECT setval('public.documents_document_id_seq', 500), \
                 setval('public.documents_tag_id_seq', 500)"
            }
            depaper_database::System::MariaDb => {
                "ALTER TABLE documents_document AUTO_INCREMENT = 501; \
                 ALTER TABLE documents_tag AUTO_INCREMENT = 501"
            }
        }).await;
        old.start().await.unwrap();
        assert_eq!(old.rows("last_document_id", "depaper_installation").await, ["500"]);
        assert_eq!(old.last_number("depaper_tags").await, 500);
        old.check_counters().await;
    }

    async fn times_are_exact(old: Installation) {
        old.run_old("UPDATE auth_user SET last_login = '1969-12-31 23:59:58.5', \
                     date_joined = '2001-02-03 04:05:06.000007' WHERE id = 2;
                     UPDATE auth_user SET last_login = '2026-12-22 16:43:00' WHERE id = 3").await;
        old.start().await.unwrap();
        let times = old.rows("joined_at, last_login_at", "depaper_users WHERE id IN (2, 3) ORDER BY id").await;
        assert_eq!(times[0], "981173106000007|-1500000");
        assert!(times[1].ends_with("|1797957780000000"), "{times:?}");
    }

    async fn rows_that_refer_to_nothing_do_not_stop_the_takeover(old: Installation) {
        // Old installations on SQLite can have such rows. PostgreSQL prevents
        // them, so the test removes its rules first.
        old.drop_foreign_keys().await;
        old.run_old("DELETE FROM documents_document WHERE id IN (1, 2);
                     DELETE FROM documents_correspondent WHERE id = 2;
                     DELETE FROM documents_customfield WHERE id = 8;
                     DELETE FROM paperless_mail_mailaccount WHERE id = 1;
                     DELETE FROM documents_workflow WHERE id = 2").await;
        old.start().await.unwrap();
        // The versions of document 1 are documents now, so that no file gets
        // lost.
        let documents = old.rows("id, owner_id, correspondent_id", "depaper_documents ORDER BY id").await;
        assert_eq!(documents, ["3|3|-", "4|2|-", "5|3|1", "6|2|-", "8|2|-", "9|2|-", "10|2|-", "11|2|-"]);
        let rules = old.rows("id", "depaper_mail_rules").await;
        assert_eq!(rules, [""; 0]);
    }

    /// Only the administration page of the reference can give this right, and
    /// nobody sees it in Depaper. So the log names each one.
    async fn a_right_to_delete_one_object_stays_and_is_in_the_log(old: Installation) {
        for (holder, id) in [("user", 4), ("group", 1)] {
            old.run_old(&format!(
                "INSERT INTO guardian_{holder}objectpermission \
                 (id, object_pk, content_type_id, permission_id, {holder}_id) \
                 SELECT 900, '2', content_type_id, id, {id} FROM auth_permission \
                 WHERE codename = 'delete_document'"
            )).await;
        }
        old.run_old(
            "INSERT INTO guardian_userobjectpermission \
             (id, object_pk, content_type_id, permission_id, user_id) \
             SELECT 901, '1', content_type_id, id, 4 FROM auth_permission \
             WHERE codename = 'delete_tag'"
        ).await;
        let log = Log::start();
        old.start().await.unwrap();
        // The third right has no effect, because this user cannot view the tag.
        let tags = old.rows("can_view", "depaper_object_user_grants WHERE object_kind = 'tag' \
                             AND object_id = 1 AND user_id = 4 AND can_delete = (1 = 1)").await;
        assert_eq!(tags, ["0"]);
        for (holder, expected) in [("user", "document|2|4|1|0"), ("group", "document|2|1|1|0")] {
            let columns = format!("object_kind, object_id, {holder}_id, can_view, can_change");
            let rest = format!(
                "depaper_object_{holder}_grants WHERE can_delete = (1 = 1) AND can_view = (1 = 1)"
            );
            assert_eq!(old.rows(&columns, &rest).await, [expected]);
        }
        let lines = log.lines("rights to delete one single object");
        let [line] = &lines[..] else { panic!("{lines:?}") };
        assert!(line.contains("(2): user 4 for document 2, group 1 for document 2."), "{line}");
    }

    async fn the_log_names_everything_that_is_left_out(old: Installation) {
        old.drop_foreign_keys().await;
        let log = Log::start();
        old.start().await.unwrap();
        // The reference gives the inbox tag also to each version.
        assert_eq!(
            log.lines("not taken over"),
            ["not taken over (3): tags of single versions, which paperless-ngx does not show"]
        );
        assert_eq!(log.lines("changed by the takeover"), [""; 0]);
        assert_eq!(log.lines("new with Depaper"), ["new with Depaper: the server can do more"]);

        let old = Installation::old(old.places.database.system()).await;
        old.drop_foreign_keys().await;
        old.run_old("
            INSERT INTO documents_document_tags (id, document_id, tag_id) VALUES (900, 8, 6), (901, 999, 1), (902, 3, 999);
            INSERT INTO documents_customfieldinstance (id, created, document_id, field_id, value_text)
                SELECT 900, created, 8, 1, 'x' FROM documents_customfieldinstance WHERE id = 3;
            INSERT INTO documents_documentbarcode (id, document_id, page, value, format)
                SELECT 900, 999, page, value, format FROM documents_documentbarcode LIMIT 1;
            INSERT INTO documents_sharelinkbundle_documents (id, sharelinkbundle_id, document_id) VALUES (900, 1, 999);
            INSERT INTO auth_user_groups (id, user_id, group_id) VALUES (900, 999, 1);
            INSERT INTO paperless_mail_mailrule_assign_tags (id, mailrule_id, tag_id) VALUES (900, 1, 999);
            UPDATE documents_uisettings SET settings = '[1]' WHERE user_id = 3;
            UPDATE authtoken_token SET user_id = 999 WHERE user_id = 3;
            UPDATE documents_savedviewfilterrule SET saved_view_id = 999 WHERE id = 1;
            UPDATE documents_ocrtemplatezone SET template_id = 999 WHERE id = 1;
            UPDATE documents_tag SET tn_parent_id = 5 WHERE id = 2;
            UPDATE documents_workflowaction SET email_id = 999 WHERE email_id IS NOT NULL;
            UPDATE auth_user_user_permissions SET permission_id = 999 WHERE user_id = 3 AND permission_id = 49;
            UPDATE auth_group_permissions SET permission_id = 999 WHERE group_id = 1 AND permission_id = 64;
            UPDATE guardian_userobjectpermission SET permission_id = 999 WHERE id = 4;
            UPDATE guardian_userobjectpermission SET content_type_id = 999 WHERE id = 9;
            INSERT INTO documents_workflow_triggers (id, workflow_id, workflowtrigger_id) VALUES (900, 1, 999), (901, 999, 1);
            INSERT INTO documents_workflow_actions (id, workflow_id, workflowaction_id) VALUES (900, 1, 999);
            INSERT INTO documents_workflowaction_assign_tags (id, workflowaction_id, tag_id) VALUES (900, 999, 1);
            UPDATE documents_ocrtemplate SET sample_document_id = 8;
            UPDATE documents_paperlesstask SET result_data = '{\"document_id\": 1, \"other\": 2}' WHERE id = 1",
        ).await;
        let log = Log::start();
        old.start().await.unwrap();
        let lines = log.lines("not taken over").join("\n");
        for what in [
            "(4): tags of single versions",
            "(2): tags of documents, where the document or the tag does not exist",
            "(1): custom field values of single versions",
            "(1): barcodes without a document",
            "(1): documents of share link bundles that do not exist",
            "(1): memberships",
            "(1): tags of mail rules",
            "(1): preferences of users that are not a JSON object",
            "(1): API tokens without a user",
            "(1): rules without a saved view",
            "(1): zones without an OCR template",
            "(1): mails of workflow actions",
            "(1): unknown fields in the results of tasks",
            "(2): users or groups with permissions that do not exist",
            "(1): permissions on objects, where the permission does not exist",
            "(1): permissions on objects that do not exist",
            "(3): triggers and actions of workflows, where the workflow or the other one does not exist",
            "(1): objects of triggers and actions that do not exist",
        ] {
            assert!(lines.contains(what), "\"{what}\" is not in:\n{lines}");
        }
        let lines = log.lines("changed by the takeover").join("\n");
        assert!(lines.contains("tags that were above each other in a circle"), "{lines}");
        assert!(lines.contains("(1): OCR templates with a version as their sample"), "{lines}");
        assert_eq!(old.rows("sample_document_id", "depaper_ocr_templates").await, ["1"]);
    }
}
