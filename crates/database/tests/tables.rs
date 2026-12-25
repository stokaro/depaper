//! Rules of the tables that every way to add a document relies on.

mod common;

use common::{TestDatabase, check_path_keys, prepare, ptah};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query, Value};
use depaper_database::{Connection, Database, Error};
use time::{Date, Month};

async fn add(
    connection: &mut Connection,
    table: &'static str,
    row: Vec<(&'static str, Value)>,
) -> Result<(), Error> {
    let (columns, values): (Vec<_>, Vec<_>) = row.into_iter().unzip();
    let statement = Query::insert()
        .into_table(Alias::new(table))
        .columns(columns.into_iter().map(Alias::new))
        .values_panic(values.into_iter().map(Expr::val))
        .take();
    connection.execute(&statement).await.map(drop)
}

/// Adds a document with one file, as docs/database-tables.md describes it.
async fn import(database: Database, path: String) -> Result<i64, Error> {
    let mut transaction = database.begin().await?;
    let table = || Alias::new("depaper_installation");
    let last = || Expr::col(Alias::new("last_document_id"));
    let next = Query::update()
        .table(table())
        .value(Alias::new("last_document_id"), last().add(1))
        .take();
    transaction.execute(&next).await?;
    let read = Query::select().expr(last()).from(table()).take();
    let (id,): (i64,) = transaction.fetch_one(&read).await?;
    let title = vec![
        ("id", id.into()),
        ("title", "Letter".into()),
        ("title_fold", "letter".into()),
        ("title_sort", "letter".into()),
        (
            "created",
            Date::from_calendar_date(2026, Month::December, 22)
                .unwrap()
                .into(),
        ),
        ("added_at", 0_i64.into()),
        ("modified_at", 0_i64.into()),
        ("current_file_id", id.into()),
        ("last_version_number", 0_i64.into()),
    ];
    add(&mut transaction, "depaper_documents", title).await?;
    let file = vec![
        ("id", id.into()),
        ("document_id", id.into()),
        ("version_number", 0_i64.into()),
        ("added_at", 0_i64.into()),
        ("mime_type", "application/pdf".into()),
        ("checksum", "0".repeat(64).into()),
        ("original_path", path.into()),
    ];
    add(&mut transaction, "depaper_document_files", file).await?;
    transaction.commit().await?;
    Ok(id)
}

/// Longer than the texts that MariaDB can put into an index as they are.
fn path(name: &str) -> String {
    format!("{}/{name}.pdf", "ä".repeat(1000))
}

on_every_system! {
    async fn one_of_twenty_simultaneous_imports_gets_a_file_name(test: TestDatabase) {
        let database = prepare(&test.settings, &ptah().await, "1.0.0").await.unwrap();
        let imports: Vec<_> =
            (0..20).map(|_| tokio::spawn(import(database.clone(), path("a")))).collect();
        let mut imported = 0;
        for import in imports {
            match import.await.unwrap() {
                Ok(_) => imported += 1,
                Err(error) => assert!(error.is_unique_violation(), "{error:?}"),
            }
        }
        assert_eq!(imported, 1);
    }

    async fn simultaneous_imports_get_different_numbers(test: TestDatabase) {
        let database = prepare(&test.settings, &ptah().await, "1.0.0").await.unwrap();
        let imports: Vec<_> = (0..20)
            .map(|number| tokio::spawn(import(database.clone(), path(&number.to_string()))))
            .collect();
        let mut numbers = Vec::new();
        for import in imports {
            numbers.push(import.await.unwrap().unwrap());
        }
        numbers.sort_unstable();
        assert_eq!(numbers, (1..=20).collect::<Vec<i64>>());
    }

    /// An older version of Depaper has written rows without keys, also ones with
    /// the usual names.
    async fn the_start_gives_older_rows_their_keys(test: TestDatabase) {
        let database = prepare(&test.settings, &ptah().await, "1.0.0").await.unwrap();
        let document = import(database.clone(), path("a")).await.unwrap();
        let mut transaction = database.begin().await.unwrap();
        for number in 1..1200_i64 {
            let original = (number % 3 > 0).then(|| format!("Bank/RENT Ä {number}.pdf"));
            let archive = (number % 2 > 0).then(|| format!("Straße/{number}.pdf"));
            let version = vec![
                ("id", (document + number).into()),
                ("document_id", document.into()),
                ("version_number", number.into()),
                ("added_at", 0_i64.into()),
                ("mime_type", "application/pdf".into()),
                ("checksum", "0".repeat(64).into()),
                ("original_path", original.into()),
                ("archive_path", archive.into()),
            ];
            add(&mut transaction, "depaper_document_files", version).await.unwrap();
        }
        transaction.commit().await.unwrap();
        database.close().await;
        for _ in 0..2 {
            let database = prepare(&test.settings, &ptah().await, "1.0.0").await.unwrap();
            assert_eq!(check_path_keys(&database).await, 1200);
            database.close().await;
        }
    }

    async fn a_bundle_has_a_document_and_its_versions_once_each(test: TestDatabase) {
        let database = prepare(&test.settings, &ptah().await, "1.0.0").await.unwrap();
        let document = import(database.clone(), path("a")).await.unwrap();
        let mut connection = database.connection().await.unwrap();
        let version = vec![
            ("id", 100_i64.into()),
            ("document_id", document.into()),
            ("version_number", 1_i64.into()),
            ("added_at", 0_i64.into()),
            ("mime_type", "application/pdf".into()),
            ("checksum", "0".repeat(64).into()),
        ];
        add(&mut connection, "depaper_document_files", version).await.unwrap();
        let bundle = vec![
            ("id", 1_i64.into()),
            ("slug", "slug".into()),
            ("file_version", "archive".into()),
            ("created_at", 0_i64.into()),
            ("status", "ready".into()),
        ];
        add(&mut connection, "depaper_share_link_bundles", bundle).await.unwrap();
        let member = |position: i64, file: Option<i64>| {
            vec![
                ("bundle_id", 1_i64.into()),
                ("position", position.into()),
                ("document_id", document.into()),
                ("file_id", file.into()),
            ]
        };
        let table = "depaper_share_link_bundle_documents";
        add(&mut connection, table, member(0, None)).await.unwrap();
        add(&mut connection, table, member(1, Some(100))).await.unwrap();
        for file in [None, Some(100)] {
            let error = add(&mut connection, table, member(2, file)).await.unwrap_err();
            assert!(error.is_unique_violation(), "{error:?}");
        }
        // A version that is deleted for good leaves the bundle.
        let delete = Query::delete()
            .from_table(Alias::new("depaper_document_files"))
            .and_where(Expr::col(Alias::new("id")).eq(100_i64))
            .take();
        connection.execute(&delete).await.unwrap();
        let read = Query::select().column(Alias::new("position")).from(Alias::new(table)).take();
        let left: Vec<(i32,)> = connection.fetch_all(&read).await.unwrap();
        assert_eq!(left, [(0,)]);
    }
}
