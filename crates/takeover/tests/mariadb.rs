//! What an old installation on MariaDB can have, and the other systems cannot.
//! The tests in the other files run on MariaDB too.

mod common;

use common::{Installation, Log};
use depaper_database::System;
use depaper_takeover::check;

/// The tables of the reference with the number of an action that deleted something.
const WITH_ACTION: [&str; 5] = [
    "documents_customfieldinstance",
    "documents_document",
    "documents_note",
    "documents_sharelink",
    "documents_workflowrun",
];

async fn old() -> Installation {
    Installation::old(System::MariaDb).await
}

/// All new tables with their rows. The notes about the files have times of the
/// file system.
async fn content(old: &Installation) -> Vec<String> {
    old.start().await.unwrap();
    let mut content = old.content().await;
    content.retain(|row| !row.starts_with("depaper_file_identities"));
    content
}

/// The content after a takeover from the same data in another form.
async fn content_after(change: &str) -> Vec<String> {
    let old = old().await;
    old.run_old(change).await;
    content(&old).await
}

/// Databases from before MariaDB 10.7 have a text of 32 characters, and newer ones
/// the type UUID. The command `convert_mariadb_uuid` of the reference changes the
/// documents only, so both can be there.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn both_forms_of_a_uuid_are_read_on_mariadb() {
    // The note went a moment before its document, by the same action.
    let of_one_action = "
        UPDATE documents_note SET deleted_at = '2026-01-01 00:00:00',
            transaction_id = '0a1b2c3d-0000-4000-8000-00000000000a' WHERE document_id = 6;
        UPDATE documents_document SET deleted_at = '2026-01-01 00:00:01',
            transaction_id = '0a1b2c3d-0000-4000-8000-00000000000a' WHERE id = 6;";
    let expected = content_after(of_one_action).await;
    let note = "On a deleted document";
    assert!(expected.iter().any(|row| row.contains(note)));
    let as_text = |table: &str| {
        format!(
            "ALTER TABLE {table} MODIFY transaction_id CHAR(36);
             UPDATE {table} SET transaction_id = REPLACE(transaction_id, '-', '');
             ALTER TABLE {table} MODIFY transaction_id CHAR(32);"
        )
    };
    let all: String = WITH_ACTION.into_iter().map(as_text).collect();
    for changes in [
        all,
        as_text("documents_document"),
        as_text("documents_note"),
    ] {
        let found = content_after(&format!("{of_one_action}{changes}")).await;
        assert!(found == expected, "{changes}");
    }
}

/// A server gives each new table its own default at that moment.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn tables_can_have_different_collations_and_character_sets_on_mariadb() {
    let expected = content(&old().await).await;
    let found = content_after(
        "ALTER TABLE auth_permission CONVERT TO CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci;
         ALTER TABLE django_content_type CONVERT TO CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;
         ALTER TABLE documents_correspondent CONVERT TO CHARACTER SET utf8mb3 COLLATE utf8mb3_general_ci;
         ALTER TABLE documents_customfield CONVERT TO CHARACTER SET latin1;
         ALTER TABLE auth_user CONVERT TO CHARACTER SET utf8mb4 COLLATE utf8mb4_bin;
         ALTER TABLE guardian_userobjectpermission CONVERT TO CHARACTER SET utf8mb3",
    )
    .await;
    assert!(found == expected);
    let grants = "depaper_object_user_grants: ";
    assert!(expected.iter().any(|row| row.starts_with(grants)));
}

/// The reference has a rule for the names of objects without an owner that
/// MariaDB does not know. We saw two such objects after somebody had deleted a
/// user.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn two_objects_without_an_owner_can_have_one_name_on_mariadb() {
    let old = old().await;
    let tables = [
        ("documents_tag", "depaper_tags", "tag"),
        (
            "documents_correspondent",
            "depaper_correspondents",
            "correspondent",
        ),
        (
            "documents_documenttype",
            "depaper_document_types",
            "document type",
        ),
        (
            "documents_storagepath",
            "depaper_storage_paths",
            "storage path",
        ),
        (
            "documents_ocrtemplate",
            "depaper_ocr_templates",
            "OCR template",
        ),
        ("paperless_mail_mailrule", "depaper_mail_rules", "mail rule"),
    ];
    let long = "ä".repeat(128);
    for (table, ..) in tables {
        // The second one has another number, and so has every row that comes from it.
        for (id, name) in [
            (50, "Same"),
            (51, "Same"),
            (52, "Same"),
            (53, "Same (51)"),
            (54, &long),
            (55, &long),
        ] {
            old.run_old(&format!(
                "CREATE TEMPORARY TABLE one AS SELECT * FROM {table} ORDER BY id LIMIT 1;
                 UPDATE one SET id = {id}, name = '{name}', owner_id = NULL;
                 INSERT INTO {table} SELECT * FROM one"
            ))
            .await;
        }
        // With an owner, the same name is no problem.
        old.run_old(&format!(
            "CREATE TEMPORARY TABLE one AS SELECT * FROM {table} ORDER BY id LIMIT 1;
             UPDATE one SET id = 56, name = 'Same', owner_id = 2;
             INSERT INTO {table} SELECT * FROM one"
        ))
        .await;
    }
    old.run_old("UPDATE documents_document SET storage_path_id = 51 WHERE id = 3")
        .await;
    old.run_old("INSERT INTO documents_document_tags (document_id, tag_id) VALUES (3, 51)")
        .await;
    let log = Log::start();
    old.start().await.unwrap();
    let start = "ä".repeat(123);
    for (_, table, kind) in tables {
        let names = old
            .rows("id, name", &format!("{table} WHERE id >= 50 ORDER BY id"))
            .await;
        let last = match kind {
            // This table has room for more.
            "mail rule" => format!("55|{long} (55)"),
            _ => format!("55|{start} (55)"),
        };
        let expected = [
            "50|Same",
            "51|Same (51-2)",
            "52|Same (52)",
            "53|Same (51)",
            &format!("54|{long}"),
            &last,
            "56|Same",
        ];
        assert_eq!(names, expected, "{kind}");
        let lines = log.lines(&format!("so the {kind} 51 \"Same\" is \"Same (51-2)\" now"));
        assert_eq!(lines.len(), 1, "{kind}");
    }
    let names = old
        .rows("name_fold, name_sort", "depaper_tags WHERE id = 52")
        .await;
    assert_eq!(names, ["same (52)|same (52)"]);
    // The numbers are the same, so everything that has one of them keeps it.
    assert_eq!(
        old.rows("storage_path_id", "depaper_documents WHERE id = 3")
            .await,
        ["51"]
    );
    let tags = old
        .rows("document_id", "depaper_document_tags WHERE tag_id = 51")
        .await;
    assert_eq!(tags, ["3"]);
    // No file moves because of the new name.
    let marks = old.rows("count(*)", "depaper_unfinished_moves").await;
    assert_eq!(marks, ["0"]);
}

/// Depaper stores a text twice, so it needs more than the reference at once.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_text_that_is_too_large_for_the_server_is_named_on_mariadb() {
    let old = old().await;
    let limit = old.old_rows("@@max_allowed_packet", "DUAL").await[0]
        .parse::<usize>()
        .unwrap();
    // Each text fits alone, and none of the large ones fits together with the one of
    // document 2.
    old.run_old(&format!(
        "UPDATE documents_document SET content = REPEAT('ä', {}) WHERE id IN (1, 3, 4);
         UPDATE documents_document SET content = REPEAT('ä', {}) WHERE id = 2",
        limit / 5,
        limit / 17
    ))
    .await;
    check(&old.places).await.unwrap();
    old.run_old(&format!(
        "UPDATE documents_document SET content = REPEAT('Ä', {}) WHERE id IN (3, 8)",
        limit / 4
    ))
    .await;
    let before = old.old_content().await;
    old.start_fails(&[
        "documents and versions with the IDs 3, 8 in",
        "max_allowed_packet",
        &format!("takes less than {limit}"),
        "--max-allowed-packet=32M",
        "Depaper has changed nothing",
    ])
    .await;
    assert!(old.old_content().await == before);

    // A custom field is stored twice too.
    old.run_old(&format!(
        "UPDATE documents_document SET content = 'short' WHERE id IN (3, 8);
         UPDATE documents_customfield SET name = 'A long story' WHERE id = 2;
         UPDATE documents_customfieldinstance SET value_long_text = REPEAT('Ä', {})
             WHERE field_id = 2 AND document_id = 1",
        limit / 4
    ))
    .await;
    old.start_fails(&[
        "the text of the custom field \"A long story\" of the document 1 in",
        "--max-allowed-packet=32M",
        "Depaper has changed nothing",
    ])
    .await;
    old.run_old(
        "UPDATE documents_customfieldinstance SET value_long_text = NULL WHERE field_id = 2",
    )
    .await;
    old.start().await.unwrap();
    let sizes = "depaper_document_texts WHERE OCTET_LENGTH(content) > 1000000 ORDER BY file_id";
    let sizes = old
        .rows(
            "file_id, OCTET_LENGTH(content), OCTET_LENGTH(content_fold)",
            sizes,
        )
        .await;
    let expected = [(1, limit / 5), (2, limit / 17), (4, limit / 5)];
    let expected = expected.map(|(id, letters)| format!("{id}|{0}|{0}", letters * 2));
    assert_eq!(sizes, expected);
}

/// The tables and the connection have four bytes for a character.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_title_keeps_every_character_on_mariadb() {
    let old = old().await;
    let title = "Rechnung 😀 𝔄 ﬁ é e\u{301}";
    old.run_old(&format!(
        "UPDATE documents_document SET title = '{title}' WHERE id = 3"
    ))
    .await;
    old.start().await.unwrap();
    assert_eq!(
        old.rows("title", "depaper_documents WHERE id = 3").await,
        [title]
    );
}

/// Many old columns have no sign there, so they take twice the largest number of
/// Depaper.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_number_above_31_bits_becomes_the_largest_one_on_mariadb() {
    const COLUMNS: [(&str, &str, &str, &str); 13] = [
        (
            "paperless_mail_mailaccount",
            "imap_port",
            "depaper_mail_accounts",
            "imap_port",
        ),
        (
            "documents_savedview",
            "page_size",
            "depaper_saved_views",
            "page_size",
        ),
        (
            "documents_workflowtrigger",
            "schedule_recurring_interval_days",
            "depaper_workflow_triggers",
            "schedule_interval_days",
        ),
        (
            "documents_workflowaction",
            "order",
            "depaper_workflow_actions",
            "position",
        ),
        (
            "documents_ocrtemplate",
            "source_width",
            "depaper_ocr_templates",
            "source_width",
        ),
        (
            "documents_ocrtemplate",
            "source_height",
            "depaper_ocr_templates",
            "source_height",
        ),
        ("documents_ocrtemplatezone", "x", "depaper_ocr_zones", "x"),
        ("documents_ocrtemplatezone", "y", "depaper_ocr_zones", "y"),
        (
            "documents_ocrtemplatezone",
            "width",
            "depaper_ocr_zones",
            "width",
        ),
        (
            "documents_ocrtemplatezone",
            "height",
            "depaper_ocr_zones",
            "height",
        ),
        (
            "documents_ocrtemplatezone",
            "zone_source_width",
            "depaper_ocr_zones",
            "source_width",
        ),
        (
            "documents_ocrtemplatezone",
            "zone_source_height",
            "depaper_ocr_zones",
            "source_height",
        ),
        (
            "documents_ocrtemplatezone",
            "order",
            "depaper_ocr_zones",
            "position",
        ),
    ];
    for large in ["2147483648", "4294967295"] {
        let old = old().await;
        for (table, column, ..) in COLUMNS {
            old.run_old(&format!("UPDATE {table} SET \"{column}\" = {large}"))
                .await;
        }
        let log = Log::start();
        old.start().await.unwrap();
        for (.., table, column) in COLUMNS {
            let numbers = old.rows(column, table).await;
            assert!(!numbers.is_empty(), "{table}.{column}");
            assert!(
                numbers.iter().all(|number| number == "2147483647"),
                "{table}.{column}: {numbers:?}"
            );
        }
        let lines = log.lines("changed by the takeover").join("\n");
        for kind in ["mail accounts", "workflows", "OCR templates"] {
            assert!(
                lines.contains(&format!("numbers of {kind} that do not fit")),
                "{lines}"
            );
        }
    }
}

/// Another program can write such a time, if the server allows it.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_time_without_a_day_is_named_on_mariadb() {
    let old = old().await;
    check(&old.places).await.unwrap();
    for (table, column, row, real) in [
        ("documents_document", "added", "id 3", "2024-01-01"),
        ("documents_document", "created", "id 3", "2024-01-01"),
        // Without this check, the document would be out of the trash.
        ("documents_document", "deleted_at", "id 3", ""),
        ("authtoken_token", "created", "user_id 2", "2024-01-01"),
        ("auditlog_logentry", "timestamp", "id 1", "2024-01-01"),
    ] {
        let place = row.replace(' ', " = ");
        let change = |value: &str| {
            format!(
                "SET SESSION sql_mode = 'ANSI_QUOTES';
                 UPDATE {table} SET \"{column}\" = {value} WHERE {place}"
            )
        };
        old.run_old(&change("'0000-00-00'")).await;
        let place = format!("in the column {column} of the table {table}, where {row} is");
        old.start_fails(&[
            "a time without a day",
            &place,
            "Depaper has changed nothing",
        ])
        .await;
        let real = match real {
            "" => "NULL".to_owned(),
            real => format!("'{real}'"),
        };
        old.run_old(&change(&real)).await;
        check(&old.places).await.unwrap();
    }
}
