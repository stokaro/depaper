//! Measures the takeover of a large installation.
//!
//! ```sh
//! cargo build --release -p depaper-takeover --example measure_takeover
//! /usr/bin/time target/release/examples/measure_takeover sqlite 100000
//! ```
//!
//! The first argument is `sqlite`, `postgres` or `mariadb`, and the second one is
//! the number of documents. The servers are the ones of the tests, see
//! `dev/compose.yaml`. The data is the same in every run: each document has
//! 3,000 characters of text, three tags, two field values, five history entries
//! and a task, and each fifth one has a note.

#[path = "../tests/common/mod.rs"]
mod common;

use std::time::Instant;

use common::Installation;
use depaper_database::System;

/// The words {text}, {sum} and {hash} have a form for each system.
const ROWS: &[&str] = &[
    "INSERT INTO documents_tag (id, name, \"match\", is_insensitive, color, is_inbox_tag,
        matching_algorithm)
     SELECT 1000 + i, 'Large tag ' || i, '', true, '#a6cee3', false, 1 FROM n WHERE i <= 300",
    "INSERT INTO documents_correspondent (id, name, \"match\", is_insensitive, matching_algorithm)
     SELECT 1000 + i, 'Large correspondent ' || i, '', true, 1 FROM n WHERE i <= 1000",
    "INSERT INTO documents_document (id, title, content, mime_type, checksum, page_count, created,
        modified, added, filename, archive_filename, original_filename, archive_checksum,
        correspondent_id, owner_id)
     SELECT 1000 + i, 'Invoice of the month ' || i, {text}, 'application/pdf', {hash}, 3,
        '2025-03-04', '2026-05-06 07:08:09.123456+00:00', '2026-05-06 07:08:09.123456+00:00',
        '2025/' || i || '.pdf', '2025/' || i || '.pdf', 'scan ' || i || '.pdf', {hash},
        1001 + i % 1000, (SELECT min(id) FROM auth_user WHERE is_superuser) FROM n",
    "INSERT INTO documents_document_tags (document_id, tag_id)
     SELECT 1000 + i, 1001 + (i + number * 7) % 300 FROM n
     CROSS JOIN (SELECT 1 AS number UNION SELECT 2 UNION SELECT 3) AS numbers",
    "INSERT INTO documents_customfieldinstance (document_id, field_id, created, value_text)
     SELECT 1000 + i, (SELECT min(id) FROM documents_customfield WHERE data_type = 'string'),
        '2026-05-06 07:08:09+00:00', 'Order ' || i FROM n",
    "INSERT INTO documents_customfieldinstance (document_id, field_id, created, value_int)
     SELECT 1000 + i, (SELECT min(id) FROM documents_customfield WHERE data_type = 'integer'),
        '2026-05-06 07:08:09+00:00', i FROM n",
    "INSERT INTO documents_note (document_id, note, created, format)
     SELECT 1000 + i, 'Paid with transfer ' || i, '2026-05-06 07:08:09+00:00', 'plain' FROM n
     WHERE i % 5 = 0",
    "INSERT INTO auditlog_logentry (object_pk, object_id, object_repr, action, timestamp,
        content_type_id, changes_text, changes)
     SELECT CAST(1000 + i AS TEXT), 1000 + i, 'Invoice ' || i, 1, '2026-05-06 07:08:09+00:00',
        (SELECT id FROM django_content_type WHERE app_label = 'documents' AND model = 'document'),
        '', '{\"title\": [\"scan\", \"Invoice of the month\"], \"correspondent\": [\"None\", \"7\"]}'
     FROM n CROSS JOIN (SELECT 1 AS number UNION SELECT 2 UNION SELECT 3 UNION SELECT 4
        UNION SELECT 5) AS numbers",
    "INSERT INTO documents_paperlesstask (task_id, task_type, trigger_source, status, date_created,
        date_done, input_data, result_data, acknowledged)
     SELECT 'large-' || i, 'consume_file', 'web_ui', 'success', '2026-05-06 07:08:09+00:00',
        '2026-05-06 07:08:19+00:00', '{\"filename\": \"scan.pdf\"}', '{\"document_id\": 7}', true
     FROM n",
];

async fn add_documents(old: &Installation, count: u32) {
    let (text, hash) = match old.places.database.system() {
        System::Sqlite => (
            "replace(hex(zeroblob(150)), '00', 'invoice ' || i || ' of may ')",
            "substr(replace(hex(zeroblob(8)), '00', printf('%08x', i)), 1, 64)",
        ),
        System::Postgres => (
            "repeat('invoice ' || i || ' of may ', 150)",
            "repeat(lpad(to_hex(i), 8, '0'), 8)",
        ),
        System::MariaDb => (
            "repeat('invoice ' || i || ' of may ', 150)",
            "repeat(lpad(hex(i), 8, '0'), 8)",
        ),
    };
    // MariaDB makes only 1000 steps by default.
    let numbers = format!(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {count}) SELECT"
    );
    let is_mariadb = old.places.database.system() == System::MariaDb;
    for rows in ROWS {
        let sql = rows
            .replace("{text}", text)
            .replace("{hash}", hash)
            .replacen("SELECT", &numbers, 1);
        let sql = match is_mariadb {
            true => format!("SET max_recursive_iterations = {count}; {sql}").replace("+00:00", ""),
            false => sql,
        };
        old.run_old(&sql).await;
    }
}

#[tokio::main]
async fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [system, count] = arguments.as_slice() else {
        panic!("use: measure sqlite|postgres|mariadb <number of documents>");
    };
    let system = match system.as_str() {
        "sqlite" => System::Sqlite,
        "postgres" => System::Postgres,
        "mariadb" => System::MariaDb,
        other => panic!("{other} is not sqlite, postgres or mariadb"),
    };
    let old = Installation::old(system).await;
    add_documents(&old, count.parse().unwrap()).await;

    let start = Instant::now();
    let database = old.start().await.unwrap();
    println!("takeover: {:.1} s", start.elapsed().as_secs_f64());
    let start = Instant::now();
    old.start().await.unwrap().close().await;
    println!("second start: {:.2} s", start.elapsed().as_secs_f64());
    database.close().await;

    let documents = old.rows("count(*)", "depaper_documents").await;
    println!("documents: {}", documents[0]);
    match system {
        System::Sqlite => {
            let size = |file: &str| {
                let file = old.places.data_directory.join(file);
                std::fs::metadata(file).unwrap().len() >> 20
            };
            println!(
                "size: {} MB old, {} MB new",
                size("db.sqlite3"),
                size("depaper.sqlite3")
            );
        }
        System::MariaDb => {
            let size = "round(sum(data_length + index_length) / 1048576)";
            let tables = "information_schema.tables WHERE table_schema = DATABASE() AND table_name";
            let part = async |like: &str| old.rows(size, &format!("{tables} {like}")).await;
            println!(
                "size: {:?} MB old, {:?} MB new",
                part("NOT LIKE 'depaper_%'").await,
                part("LIKE 'depaper_%'").await
            );
        }
        System::Postgres => {
            let size = "sum(pg_total_relation_size(c.oid)) / 1048576";
            let tables = "pg_class c WHERE relkind = 'r' AND relnamespace = 'public'::regnamespace
                AND relname";
            let part = async |like: &str| old.rows(size, &format!("{tables} {like}")).await;
            println!(
                "size: {:?} MB old, {:?} MB new",
                part("NOT LIKE 'depaper_%'").await,
                part("LIKE 'depaper_%'").await
            );
        }
    }
}
