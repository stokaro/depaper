//! The history, the tasks and the saved settings of an old installation.

mod common;

use common::{Installation, Log, random_password};
use depaper_database::System;
use serde_json::{Value, json};

on_every_old_system! {
    async fn the_history_keeps_its_entries(old: Installation) {
        // One field has " : " in its name, another one has a new name, and one
        // value and one document are gone.
        old.run_old("
            UPDATE documents_customfield SET name = 'A : b' WHERE id = 1;
            UPDATE auditlog_logentry SET object_repr = 'A : b : c : d'
                WHERE object_pk = '3' AND object_repr LIKE 'A string : %';
            UPDATE documents_customfield SET name = 'New name' WHERE id = 6;
            DELETE FROM documents_customfieldinstance WHERE id = 5;
            UPDATE auditlog_logentry SET object_pk = '70' WHERE id = (SELECT max(auditlog_logentry.id)
                FROM auditlog_logentry JOIN django_content_type ON content_type_id = django_content_type.id
                WHERE model = 'document');
            UPDATE auditlog_logentry SET remote_addr = '192.0.2.7' WHERE object_pk = '3';
            UPDATE auditlog_logentry SET changes = '{\"tags\": {\"type\": \"m2m\", \"operation\": \"delete\",
                \"objects\": [\"bank\", \"Gone\", \"Inbox\"]}}' WHERE id = 45",
        ).await;
        old.start().await.unwrap();
        // The second one calculates with whole numbers.
        let (time, over) = match old.places.database.system() {
            System::Sqlite => ("CAST(strftime('%s',timestamp) AS INTEGER)", "/"),
            System::Postgres => ("floor(extract(epoch FROM timestamp))", "/"),
            System::MariaDb => ("TIMESTAMPDIFF(SECOND,'1970-01-01',timestamp)", "DIV"),
        };
        let same = old.old_rows(
            "id, CASE action WHEN 0 THEN 'create' WHEN 1 THEN 'update' ELSE 'delete' END, \
             actor_id, object_pk",
            "auditlog_logentry ORDER BY id",
        ).await;
        let entries = "depaper_history_entries ORDER BY id";
        assert_eq!(old.rows("id, action, actor_id, object_id", entries).await, same);
        assert!(same.len() > 50);
        assert_eq!(
            old.rows(&format!("id, recorded_at {over} 1000000"), entries).await,
            old.old_rows(&format!("id, {time}"), "auditlog_logentry ORDER BY id").await
        );

        let changes = "depaper_history_entries WHERE object_kind = 'document' ORDER BY id";
        let same = "auditlog_logentry JOIN django_content_type AS type \
                    ON type.id = content_type_id WHERE model = 'document' ORDER BY auditlog_logentry.id";
        let (new, before) = (old.rows("changes", changes).await, old.old_rows("changes", same).await);
        let mut ids = Vec::new();
        assert_eq!(new.len(), before.len());
        for (new, before) in new.iter().zip(&before) {
            if !before.contains("m2m") {
                assert_eq!(new, before);
                continue;
            }
            // The entries about tags have their IDs too.
            let read = |text: &str| serde_json::from_str::<Value>(text).unwrap();
            let (mut new, before) = (read(new), read(before));
            let of_tags = new["tags"].as_object_mut().unwrap();
            ids.push((of_tags["objects"].to_string(), of_tags.remove("ids").unwrap()));
            assert_eq!(new, before);
        }
        // Two tags have the name "Bank", and another one "bank". No tag has the
        // name "Gone".
        for (names, expected) in [
            (r#"["Inbox"]"#, json!([1])),
            (r#"["Konto 😀"]"#, json!([4])),
            (r#"["Bank"]"#, json!([null])),
            (r#"["bank","Gone","Inbox"]"#, json!([3, null, 1])),
        ] {
            let mut found = ids.iter().filter(|(text, _)| text == names).peekable();
            assert!(found.peek().is_some(), "{names} is not in {ids:?}");
            assert!(found.all(|(_, ids)| *ids == expected), "{names}: {ids:?}");
        }
        // The entries about a version belong to the document.
        let version = "depaper_history_entries WHERE object_kind = 'document' AND object_id = 9";
        assert_eq!(old.rows("document_id, action", version).await[0], "1|create");
        let gone = "depaper_history_entries WHERE object_kind = 'document' AND object_id = 70";
        assert_eq!(old.rows("document_id, action", gone).await[0], "70|update");

        let value = async |id: i64| {
            let rest = format!("depaper_history_entries WHERE object_kind = 'custom_field_value' \
                                AND object_id = {id} AND action = 'create'");
            let rows = old.rows("changes, document_id, field_id, remote_address", &rest).await;
            let (changes, rest) = rows[0].split_once("}}|").unwrap();
            let changes: Value = serde_json::from_str(&format!("{changes}}}}}")).unwrap();
            let change = &changes["custom_fields"];
            assert_eq!(change["type"], "custom_field");
            (change["field"].clone(), change["value"].clone(), rest.to_owned())
        };
        assert_eq!(value(3).await, (json!("A : b"), json!("c : d"), "1|1|192.0.2.7".into()));
        assert_eq!(value(2).await, (json!("A integer"), json!("7"), "5|6|-".into()));
        // The value is gone, so nobody knows its document.
        assert_eq!(
            value(5).await,
            (json!("A url"), json!("https://example.test/a?b=c"), "-|-|-".into())
        );
    }

    async fn tasks_keep_the_reason_and_not_the_trace(old: Installation) {
        // The reference stores parts of its program with a failed task. This
        // text stands for them.
        let trace = random_password().replace(['\'', '"', '\\'], "");
        let result = json!({
            "error_type": "Broken",
            "error_message": "Größe.pdf: the file is broken",
            "traceback": trace,
            "nested": { "traceback": trace },
        });
        old.run_old(&format!("
            UPDATE documents_paperlesstask SET status = 'failure', result_data = '{result}' WHERE id = 1;
            UPDATE documents_paperlesstask SET status = 'started', result_data = NULL, date_done = NULL WHERE id = 2;
            UPDATE documents_paperlesstask SET status = 'pending', result_data = 'null', date_done = NULL WHERE id = 3;
            UPDATE documents_paperlesstask SET status = 'failure',
                result_data = '{{\"duplicate_of\": 1, \"duplicate_in_trash\": false}}' WHERE id = 4")).await;
        old.start().await.unwrap();
        let columns = "id, task_id, kind, trigger_source, is_acknowledged, owner_id, input";
        let same = "id, task_id, task_type, trigger_source, acknowledged, owner_id, input_data";
        assert_eq!(
            old.rows(columns, "depaper_tasks ORDER BY id").await,
            old.old_rows(same, "documents_paperlesstask ORDER BY id").await
        );
        assert!(!old.content().await.iter().any(|row| row.contains(&trace)));
        let task = "status, file_name_fold, message_fold, document_id, duplicate_of_id, finished_at IS NULL";
        let tasks = old.rows(task, "depaper_tasks ORDER BY id").await;
        let ended = "the task did not end before the change to depaper.";
        assert_eq!(tasks[0], "failure|kontoauszug märz.pdf|größe.pdf: the file is broken|-|-|0");
        assert_eq!(tasks[1], format!("failure|photo.png|{ended}|-|-|1"));
        assert_eq!(tasks[2], format!("failure|note.txt|{ended}|-|-|1"));
        assert_eq!(tasks[3], "failure|copy.pdf|-|-|1|0");
        assert_eq!(tasks[4], "success|for the workflow.txt|-|5|-|0");
        let result = old.rows("result", "depaper_tasks WHERE id = 1").await;
        let result: Value = serde_json::from_str(&result[0]).unwrap();
        assert_eq!(result, json!({
            "error_type": "Broken",
            "error_message": "Größe.pdf: the file is broken",
        }));
    }

    async fn the_result_of_a_bulk_change_stays(old: Installation) {
        old.run_old("UPDATE documents_paperlesstask SET task_type = 'bulk_update',
            result_data = '{\"operation\": \"add_tag\", \"document_count\": 1}' WHERE id = 1").await;
        old.start().await.unwrap();
        assert_eq!(
            old.rows("result, attempt", "depaper_tasks WHERE id = 1").await,
            old.old_rows("result_data, 1", "documents_paperlesstask WHERE id = 1").await
        );
    }

    /// The first expression that matches a barcode decides (#195).
    async fn a_json_setting_keeps_its_order_and_spelling(old: Installation) {
        old.run_old("UPDATE paperless_applicationconfiguration SET
            barcode_tag_mapping = '{\"z.*\": \"1\",  \"a.*\": \"\\u00fc\"}',
            user_args = '{\"z\": 1.50, \"a\": 1e3, \"b\": \"\"}'").await;
        old.start().await.unwrap();
        let columns = "barcode_tag_mapping, user_args";
        let same = old.old_rows(columns, "paperless_applicationconfiguration").await;
        let settings = "depaper_configuration WHERE name IN ('barcode_tag_mapping', 'user_args') ORDER BY name";
        assert_eq!(old.rows("value", settings).await.join("|"), same[0]);
    }

    /// SQLite accepts any text here, and only a program could write it.
    async fn a_broken_setting_is_reported(old: Installation) {
        if old.places.database.system() == System::Postgres {
            old.run_old("ALTER TABLE paperless_applicationconfiguration ALTER user_args TYPE text").await;
        }
        let without_checks = match old.places.database.system() {
            System::Sqlite => "PRAGMA ignore_check_constraints = ON;",
            System::Postgres => "",
            System::MariaDb => "SET check_constraint_checks = 0;",
        };
        old.run_old(&format!(
            "{without_checks} UPDATE paperless_applicationconfiguration SET user_args = '{{broken'"
        )).await;
        let log = Log::start();
        old.start().await.unwrap();
        assert_eq!(log.lines("setting"), ["not taken over: the setting user_args, which is not JSON"]);
        let rows = old.rows("name", "depaper_configuration WHERE name = 'user_args'").await;
        assert_eq!(rows, [""; 0]);
    }

    async fn saved_settings_stay(old: Installation) {
        old.start().await.unwrap();
        let settings = old.rows("name, value", "depaper_configuration ORDER BY name").await;
        let expected = [
            ("app_logo", json!("logo/logo.png")),
            ("app_title", json!("Archive of the test")),
            ("barcode_tag_mapping", json!({ "TAG:(.*)": "\\g<1>" })),
            ("deskew", json!(false)),
            ("llm_api_key", json!("removed")),
            ("llm_embedding_api_key", json!("removed")),
            ("output_type", json!("pdfa-2")),
            ("pages", json!(3)),
            ("remote_ocr_api_key", json!("removed")),
            ("remote_ocr_mode", json!("workflow_only")),
            ("rotate_pages_threshold", json!(11.5)),
            ("user_args", json!({ "optimize": 1 })),
        ];
        assert_eq!(settings.len(), expected.len(), "{settings:?}");
        for (row, (name, value)) in settings.iter().zip(expected) {
            let (found, text) = row.split_once('|').unwrap();
            assert_eq!(found, name);
            // The helper of the test shows a truth value of PostgreSQL as 0.
            let text = if name == "deskew" { text.replace('0', "false") } else { text.into() };
            assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), value, "{name}");
        }
    }
}
