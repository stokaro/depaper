//! A process can fill the tables from another source, and only one does it.

mod common;

use std::time::Duration;

use common::{TestDatabase, prepare, ptah};
use depaper_database::sea_query::{Alias, Asterisk, Expr, Func, Query};
use depaper_database::{
    Attempt, Connection, Database, Error, Snapshot, System, Takeover, installation, register,
};

/// Adds a field, and gives it a number if `id` is empty.
async fn add_field(connection: &mut Connection, id: Option<i64>, name: &str) -> i64 {
    let mut statement = Query::insert();
    statement.into_table(Alias::new("depaper_custom_fields"));
    let mut columns = vec!["name", "name_sort", "name_fold", "data_type", "created_at"];
    let mut values = vec![
        name.into(),
        name.into(),
        name.into(),
        "string".into(),
        0_i64.into(),
    ];
    if let Some(id) = id {
        columns.push("id");
        values.push(id.into());
    }
    statement
        .columns(columns.into_iter().map(Alias::new))
        .values_panic(values);
    match id {
        Some(id) => {
            connection.execute(&statement).await.unwrap();
            id
        }
        None => connection.insert(&statement).await.unwrap(),
    }
}

async fn count(database: &Database, table: &'static str) -> i64 {
    let statement = Query::select()
        .expr(Func::count(Expr::col(Asterisk)))
        .from(Alias::new(table))
        .take();
    let mut connection = database.connection().await.unwrap();
    connection.fetch_one::<(i64,)>(&statement).await.unwrap().0
}

on_every_system! {
    async fn a_counter_continues_above_the_highest_old_number(test: TestDatabase) {
        let database = prepare(&test.settings, &ptah().await, "1.0.0").await.unwrap();
        let mut connection = database.connection().await.unwrap();
        // The old database gave 70 to a field that is gone.
        add_field(&mut connection, Some(41), "a").await;
        connection.raise_counter("depaper_custom_fields", 70).await.unwrap();
        assert_eq!(add_field(&mut connection, None, "b").await, 71);
        // A table without rows works too.
        connection.raise_counter("depaper_notes", 5).await.unwrap();
        connection.raise_counter("depaper_tasks", 0).await.unwrap();
    }

    async fn emptying_leaves_the_installation_and_foreign_tables(test: TestDatabase) {
        let database = prepare(&test.settings, &ptah().await, "1.0.0").await.unwrap();
        test.run_sql(
            "CREATE TABLE documents_tag (id INTEGER); INSERT INTO documents_tag VALUES (1);
             INSERT INTO depaper_users VALUES (1, 'a', 'a', 'a', '', '', '', '', TRUE, TRUE, TRUE, FALSE, 0, NULL);
             INSERT INTO depaper_custom_fields VALUES (1, 'a', 'a', 'a', 'string', NULL, 0);
             INSERT INTO depaper_documents VALUES (1, 'a', 'a', 'a', '2020-01-01', 0, 0, NULL, NULL, NULL, NULL, 1, NULL, 1, 0, NULL, NULL);
             INSERT INTO depaper_document_files (id, document_id, version_number, added_at, mime_type, checksum) VALUES (1, 1, 0, 0, 'a', 'a');
             INSERT INTO depaper_tags (id, name, name_sort, name_fold, color, is_inbox_tag, parent_id, match_text, match_algorithm, match_ignores_case, owner_id)
             VALUES (1, 'a', 'a', 'a', '', FALSE, NULL, '', 0, TRUE, 1), (2, 'b', 'b', 'b', '', FALSE, 1, '', 0, TRUE, 1)",
        )
        .await;
        if database.system() == System::Postgres {
            test.run_sql("GRANT SELECT ON documents_tag TO PUBLIC").await;
        }
        let mut transaction = database.begin().await.unwrap();
        transaction.empty_all_tables().await.unwrap();
        transaction.commit().await.unwrap();
        for table in ["depaper_users", "depaper_custom_fields", "depaper_documents", "depaper_document_files", "depaper_tags"] {
            assert_eq!(count(&database, table).await, 0, "{table}");
        }
        assert_eq!(count(&database, "documents_tag").await, 1);
        assert_eq!(count(&database, "depaper_installation").await, 1);
        database.close().await;
        // The migrations are still known.
        prepare(&test.settings, &ptah().await, "1.0.0").await.unwrap();
    }

    async fn only_the_newest_attempt_can_write(test: TestDatabase) {
        let database = prepare(&test.settings, &ptah().await, "1.0.0").await.unwrap();
        let mark = async || installation(&database).await.unwrap().unwrap().takeover;
        assert_eq!(mark().await, Takeover::None);
        let mut connection = database.connection().await.unwrap();
        let first = Attempt::begin(&mut connection).await.unwrap();
        assert_eq!(mark().await, Takeover::Started);
        first.hold(&mut connection).await.unwrap();

        // The new attempt waits for the portion that the old one is writing.
        let mut portion = database.begin().await.unwrap();
        first.hold(&mut portion).await.unwrap();
        let other = database.clone();
        let second = tokio::spawn(async move {
            Attempt::begin(&mut other.connection().await.unwrap()).await.unwrap()
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!second.is_finished());
        portion.commit().await.unwrap();
        let second = second.await.unwrap();

        assert!(matches!(first.hold(&mut connection).await, Err(Error::AttemptLost)));
        assert!(matches!(first.finish(&mut connection).await, Err(Error::AttemptLost)));
        assert_eq!(mark().await, Takeover::Started);
        second.hold(&mut connection).await.unwrap();
        second.clone().finish(&mut connection).await.unwrap();
        assert_eq!(mark().await, Takeover::Finished);
        assert!(matches!(second.hold(&mut connection).await, Err(Error::AttemptLost)));

        Takeover::decline(&mut connection).await.unwrap();
        assert_eq!(mark().await, Takeover::Declined);
        register(&mut connection, "2.0.0").await.unwrap();
        assert_eq!(mark().await, Takeover::Declined);
    }

    async fn a_snapshot_does_not_see_later_changes(test: TestDatabase) {
        let database = prepare(&test.settings, &ptah().await, "1.0.0").await.unwrap();
        let mut connection = database.connection().await.unwrap();
        for number in 0..200 {
            add_field(&mut connection, Some(number + 1), &format!("field {number}")).await;
        }
        connection.raise_counter("depaper_custom_fields", 200).await.unwrap();
        let mut snapshot = Snapshot::open(&test.settings).await.unwrap();
        let columns = snapshot.columns().await.unwrap();
        assert!(columns.contains(&("depaper_custom_fields".into(), "extra_data".into())), "{columns:?}");
        let query = "SELECT id, name FROM depaper_custom_fields ORDER BY id";
        assert_eq!(snapshot.all::<(i64, String)>(query.into()).await.unwrap().len(), 200);
        add_field(&mut connection, None, "later").await;
        assert_eq!(snapshot.all::<(i64, String)>(query.into()).await.unwrap().len(), 200);
        let write = "INSERT INTO depaper_group_permissions VALUES (1, 'a')";
        assert!(snapshot.all::<(i64,)>(write.into()).await.is_err());
        drop(snapshot);
        assert_eq!(count(&database, "depaper_custom_fields").await, 201);
    }
}

/// A server can have another level for new connections. The takeover reads the old
/// tables one after the other, and all of them must be from the same moment.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_snapshot_of_mariadb_has_one_state() {
    let test = TestDatabase::create(System::MariaDb).await;
    // Every connection of Depaper sets the level itself, so the other tests do
    // not notice this.
    let level = "SET GLOBAL TRANSACTION ISOLATION LEVEL";
    test.run_sql(&format!(
        "CREATE TABLE one (id INT); CREATE TABLE two (id INT);
         INSERT INTO one VALUES (1); INSERT INTO two VALUES (1); {level} READ COMMITTED"
    ))
    .await;
    let mut snapshot = Snapshot::open(&test.settings).await.unwrap();
    test.run_sql(&format!("{level} REPEATABLE READ")).await;
    let mut read = async |table| {
        let sql = format!("SELECT count(*) FROM {table}");
        snapshot.all::<(i64,)>(sql).await.unwrap()[0].0
    };
    assert_eq!(read("one").await, 1);
    test.run_sql("INSERT INTO one VALUES (2); INSERT INTO two VALUES (2)")
        .await;
    assert_eq!((read("one").await, read("two").await), (1, 1));
}
