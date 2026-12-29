//! The access layer behaves the same on every system.

mod common;

use std::future::poll_fn;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::{Duration, Instant};

use common::{TestDatabase, random_password, reveals};
use depaper_database::sea_query::{
    Alias, Expr, ExprTrait, Iden, InsertStatement, LockType, OnConflict, Order, Query,
    SelectStatement,
};
use depaper_database::{
    Changes, Connections, Database, DatabaseSettings, Encryption, Error, FromRow, System, Trouble,
    go_first,
};
use time::{Date, Month};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

#[derive(Clone, Copy, Iden)]
enum ModelDocuments {
    Table,
    Id,
    Title,
    Created,
    AddedAt,
    OwnerId,
    MimeType,
}

#[derive(Clone, Copy, Iden)]
enum ModelCorrespondents {
    Table,
    Id,
    Name,
    NameSort,
}

#[derive(Clone, Copy, Iden)]
enum ModelTags {
    Table,
    Id,
    Name,
    OwnerId,
    OwnerKey,
}

#[derive(Debug, PartialEq, FromRow)]
struct Document {
    id: i64,
    title: String,
    created: Date,
    added_at: i64,
    owner_id: Option<i64>,
}

/// A query that needs about this time. Its result has no meaning.
fn slow(system: System, seconds: u64) -> SelectStatement {
    let query = match system {
        System::Sqlite => format!(
            "(WITH RECURSIVE numbers (number) AS (SELECT 1 UNION ALL \
             SELECT number + 1 FROM numbers WHERE number < {seconds} * 2000000) \
             SELECT COUNT(*) FROM numbers)"
        ),
        System::Postgres => format!("(SELECT CAST(1 AS BIGINT) FROM pg_sleep({seconds}))"),
        System::MariaDb => format!("CAST(SLEEP({seconds}) AS SIGNED)"),
    };
    Query::select().expr(Expr::cust(query)).take()
}

fn new_document(title: &str) -> InsertStatement {
    Query::insert()
        .into_table(ModelDocuments::Table)
        .columns([
            ModelDocuments::Title,
            ModelDocuments::Created,
            ModelDocuments::AddedAt,
            ModelDocuments::OwnerId,
            ModelDocuments::MimeType,
        ])
        .values_panic(document_values(title))
        .take()
}

fn document_values(title: &str) -> [Expr; 5] {
    let created = Date::from_calendar_date(1969, Month::February, 28).unwrap();
    [
        title.into(),
        created.into(),
        1_797_967_301_123_456_i64.into(),
        None::<i64>.into(),
        "application/pdf".into(),
    ]
}

fn new_tag(name: &str, owner_id: Option<i64>) -> InsertStatement {
    Query::insert()
        .into_table(ModelTags::Table)
        .columns([ModelTags::Name, ModelTags::OwnerId])
        .values_panic([name.into(), owner_id.into()])
        .take()
}

fn select_document(id: i64) -> SelectStatement {
    Query::select()
        .columns([
            ModelDocuments::Id,
            ModelDocuments::Title,
            ModelDocuments::Created,
            ModelDocuments::AddedAt,
            ModelDocuments::OwnerId,
        ])
        .from(ModelDocuments::Table)
        .and_where(Expr::col(ModelDocuments::Id).eq(id))
        .take()
}

async fn count(database: &Database, table: impl Iden + 'static) -> i64 {
    let statement = Query::select()
        .expr(Expr::cust("COUNT(*)"))
        .from(Alias::new(table.to_string()))
        .take();
    let (count,): (i64,) = database
        .connection()
        .await
        .unwrap()
        .fetch_one(&statement)
        .await
        .unwrap();
    count
}

on_every_system! {
    async fn a_statement_of_a_reader_ends_at_its_limit(test: TestDatabase) {
        let database = Database::connect(&test.settings).await.unwrap();
        let limit = Duration::from_millis(100);

        let mut reader = database.reader(limit).await.unwrap();
        let start = Instant::now();
        let result = reader.fetch_one::<(i64,)>(&slow(database.system(), 600)).await;
        assert!(result.unwrap_err().is_out_of_time());
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
        drop(reader);

        // The same when nobody waits for the result.
        let connections = 0..database.most_connections();
        for _ in connections.clone() {
            let mut reader = database.reader(limit).await.unwrap();
            let slow = slow(database.system(), 600);
            let result = tokio::time::timeout(limit / 10, reader.fetch_one::<(i64,)>(&slow));
            assert!(result.await.is_err());
        }
        let connections = connections.map(|_| database.connection());
        let connections = futures_util::future::try_join_all(connections);
        // The next use of a connection has no limit.
        for mut connection in connections.await.unwrap() {
            let slow = slow(database.system(), 1);
            connection.fetch_one::<(i64,)>(&slow).await.unwrap();
        }
    }

    async fn stored_values_come_back_unchanged(test: TestDatabase) {
        let database = test.with_model().await;
        let mut connection = database.connection().await.unwrap();
        let title = "Straße 📄 'a' \"b\" \\ % _ ?1 $1";
        let id = connection.insert(&new_document(title)).await.unwrap();
        let next = connection.insert(&new_document("next")).await.unwrap();
        assert!(next > id && id > 0, "{id} and {next}");
        let document: Document = connection.fetch_one(&select_document(id)).await.unwrap();
        let created = Date::from_calendar_date(1969, Month::February, 28).unwrap();
        let expected =
            Document { id, title: title.into(), created, added_at: 1_797_967_301_123_456, owner_id: None };
        assert_eq!(document, expected);
        assert_eq!(connection.fetch_optional::<Document>(&select_document(-1)).await.unwrap(), None);
        assert!(connection.fetch_all::<Document>(&select_document(-1)).await.unwrap().is_empty());
    }

    async fn names_are_equal_only_when_all_their_characters_are(test: TestDatabase) {
        let database = test.with_model().await;
        let mut connection = database.connection().await.unwrap();
        for name in ["a", "A", "ä", "a "] {
            connection.insert(&new_tag(name, None)).await.unwrap();
        }
        let statement = Query::select()
            .column(ModelTags::Name)
            .from(ModelTags::Table)
            .and_where(Expr::col(ModelTags::Name).eq("a"))
            .take();
        let found: Vec<(String,)> = connection.fetch_all(&statement).await.unwrap();
        assert_eq!(found, [("a".to_owned(),)]);
    }

    /// Each system has its own order for the names themselves.
    async fn a_column_with_folded_names_has_the_same_order_everywhere(test: TestDatabase) {
        let database = test.with_model().await;
        let mut connection = database.connection().await.unwrap();
        let names = ["b", "_x", "é", "a b", "B", "ab", "A", "a", "f"];
        for (name, folded) in names.into_iter().zip(["b", "_x", "e", "a b", "b", "ab", "a", "a", "f"]) {
            let statement = Query::insert()
                .into_table(ModelCorrespondents::Table)
                .columns([ModelCorrespondents::Name, ModelCorrespondents::NameSort])
                .values_panic([name.into(), folded.into()])
                .take();
            connection.insert(&statement).await.unwrap();
        }
        let statement = Query::select()
            .column(ModelCorrespondents::Name)
            .from(ModelCorrespondents::Table)
            .order_by(ModelCorrespondents::NameSort, Order::Asc)
            .order_by(ModelCorrespondents::Id, Order::Asc)
            .take();
        let found: Vec<(String,)> = connection.fetch_all(&statement).await.unwrap();
        let found: Vec<_> = found.iter().map(|(name,)| name.as_str()).collect();
        assert_eq!(found, ["_x", "A", "a", "a b", "ab", "b", "B", "é", "f"]);
    }

    async fn a_value_that_is_too_long_is_refused_or_kept_whole(test: TestDatabase) {
        let database = test.with_model().await;
        let mut connection = database.connection().await.unwrap();
        let name = "x".repeat(129);
        if connection.insert(&new_tag(&name, None)).await.is_ok() {
            let statement = Query::select().column(ModelTags::Name).from(ModelTags::Table).take();
            assert_eq!(connection.fetch_one::<(String,)>(&statement).await.unwrap(), (name,));
        }
    }

    /// An error gets into a log, and others read it.
    async fn a_refused_value_is_in_no_text_of_the_error(test: TestDatabase) {
        let database = test.with_model().await;
        let mut connection = database.connection().await.unwrap();
        let name = "O'Brien and \"sons\" for key 'x'";
        connection.insert(&new_tag(name, None)).await.unwrap();
        let taken = connection.insert(&new_tag(name, None)).await.unwrap_err();
        assert!(taken.is_unique_violation());
        // A text in the place of a number.
        let wrong = Query::insert()
            .into_table(ModelTags::Table)
            .columns([ModelTags::Name, ModelTags::OwnerKey, ModelTags::Id])
            .values_panic([format!("{name} 2").into(), 1.into(), "O'Brien".into()])
            .take();
        let wrong = connection.insert(&wrong).await.unwrap_err();
        for error in [taken, wrong] {
            let mut texts = vec![format!("{error:?}"), format!("{error:#?}")];
            let mut next: Option<&dyn std::error::Error> = Some(&error);
            while let Some(error) = next {
                texts.push(error.to_string());
                next = error.source();
            }
            for text in texts {
                assert!(!text.contains("Brien") && !text.contains("sons"), "{text}");
            }
        }
    }

    async fn an_insert_that_a_conflict_skips_returns_no_number(test: TestDatabase) {
        let database = test.with_model().await;
        let mut connection = database.connection().await.unwrap();
        let mut statement = new_tag("invoice", None);
        statement.on_conflict(
            OnConflict::columns([ModelTags::Name, ModelTags::OwnerKey])
                .do_nothing_on([ModelTags::Id])
                .to_owned(),
        );
        assert!(connection.insert(&statement).await.unwrap() > 0);
        let error = connection.insert(&statement).await.unwrap_err();
        assert!(format!("{error:?}").contains("no rows"), "{error:?}");
        assert_eq!(count(&database, ModelTags::Table).await, 1);
    }

    /// `insert` does not support this, see its documentation.
    async fn an_upsert_works_with_execute(test: TestDatabase) {
        let database = test.with_model().await;
        let mut connection = database.connection().await.unwrap();
        let id = connection.insert(&new_tag("invoice", None)).await.unwrap();
        let mut statement = new_tag("invoice", None);
        statement.on_conflict(
            OnConflict::columns([ModelTags::Name, ModelTags::OwnerKey])
                .update_column(ModelTags::Name)
                .to_owned(),
        );
        connection.execute(&statement).await.unwrap();
        let select = Query::select()
            .column(ModelTags::Id)
            .from(ModelTags::Table)
            .and_where(Expr::col(ModelTags::Name).eq("invoice"))
            .take();
        let found: Vec<(i64,)> = connection.fetch_all(&select).await.unwrap();
        assert_eq!(found, [(id,)]);
    }

    async fn a_set_of_100_000_ids_fits_in_one_condition(test: TestDatabase) {
        let database = test.with_model().await;
        let mut connection = database.connection().await.unwrap();
        let mut ids = Vec::new();
        for title in ["a", "b", "c"] {
            ids.push(connection.insert(&new_document(title)).await.unwrap());
        }
        // Two of the three documents, and numbers that no document has.
        let set: Vec<i64> = ids[..2].iter().copied().chain(1_000_000..1_099_998).collect();
        assert_eq!(set.len(), 100_000);
        let system = connection.system();
        let id = || Expr::col((ModelDocuments::Table, ModelDocuments::Id));
        for (condition, expected) in [
            (system.id_in_set(id(), &set), &ids[..2]),
            (system.id_in_set(id(), &set).not(), &ids[2..]),
            (system.id_in_set(id(), &set[..2]), &ids[..2]),
            (system.id_in_set(id(), &set[1..500]).not(), &[ids[0], ids[2]]),
            (system.id_in_set(id(), &[]), &[]),
            (system.id_in_set(id(), &[]).not(), &ids[..]),
        ] {
            let statement = Query::select()
                .column(ModelDocuments::Id)
                .from(ModelDocuments::Table)
                .and_where(condition)
                .and_where(Expr::col(ModelDocuments::MimeType).eq("application/pdf"))
                .order_by(ModelDocuments::Id, Order::Asc)
                .take();
            let found: Vec<(i64,)> = connection.fetch_all(&statement).await.unwrap();
            assert_eq!(found.into_iter().map(|(id,)| id).collect::<Vec<_>>(), expected);
        }
    }

    /// A database that reads the set again for each row needs minutes here.
    async fn a_large_set_of_ids_changes_and_deletes_rows_quickly(test: TestDatabase) {
        const DOCUMENTS: i64 = 20_000;
        let database = test.with_model().await;
        let mut transaction = database.begin().await.unwrap();
        for _ in 0..DOCUMENTS / 1000 {
            let mut statement = new_document("old");
            for _ in 1..1000 {
                statement.values_panic(document_values("old"));
            }
            transaction.execute(&statement).await.unwrap();
        }
        transaction.commit().await.unwrap();
        let mut connection = database.connection().await.unwrap();
        let every_second: Vec<i64> = (2..=DOCUMENTS).step_by(2).collect();
        let chosen = || {
            let id = Expr::col((ModelDocuments::Table, ModelDocuments::Id));
            database.system().id_in_set(id, &every_second)
        };
        let update = Query::update()
            .table(ModelDocuments::Table)
            .value(ModelDocuments::Title, "new")
            .and_where(chosen())
            .take();
        let delete = Query::delete().from_table(ModelDocuments::Table).and_where(chosen()).take();
        let limit = Duration::from_secs(10);
        let changed = tokio::time::timeout(limit, connection.execute(&update));
        assert_eq!(changed.await.expect("the update is slow").unwrap(), 10_000);
        let deleted = tokio::time::timeout(limit, connection.execute(&delete));
        assert_eq!(deleted.await.expect("the deletion is slow").unwrap(), 10_000);
        let left = Query::select().column(ModelDocuments::Title).distinct().from(ModelDocuments::Table).take();
        assert_eq!(connection.fetch_all::<(String,)>(&left).await.unwrap(), [("old".to_owned(),)]);
    }

    async fn one_of_twenty_simultaneous_inserts_of_a_name_wins(test: TestDatabase) {
        let database = test.with_model().await;
        let inserts: Vec<_> = (0..20)
            .map(|_| {
                let database = database.clone();
                tokio::spawn(async move {
                    database.connection().await?.insert(&new_tag("invoice", None)).await
                })
            })
            .collect();
        let mut created = 0;
        for insert in inserts {
            match insert.await.unwrap() {
                Ok(_) => created += 1,
                Err(error) => assert!(error.is_unique_violation(), "{error:?}"),
            }
        }
        assert_eq!((created, count(&database, ModelTags::Table).await), (1, 1));
    }

    async fn one_of_twenty_workers_gets_a_task(test: TestDatabase) {
        let database = test.with_model().await;
        let id = database.connection().await.unwrap().insert(&new_document("waiting")).await.unwrap();
        let claims: Vec<_> = (0..20)
            .map(|_| {
                let database = database.clone();
                tokio::spawn(async move {
                    let claim = Query::update()
                        .table(ModelDocuments::Table)
                        .value(ModelDocuments::Title, "running")
                        .and_where(Expr::col(ModelDocuments::Id).eq(id))
                        .and_where(Expr::col(ModelDocuments::Title).eq("waiting"))
                        .take();
                    database.connection().await?.execute(&claim).await
                })
            })
            .collect();
        let mut changed = 0;
        for claim in claims {
            changed += claim.await.unwrap().unwrap();
        }
        assert_eq!(changed, 1);
    }

    async fn an_update_counts_rows_that_had_the_value_before(test: TestDatabase) {
        let database = test.with_model().await;
        let mut connection = database.connection().await.unwrap();
        connection.insert(&new_document("same")).await.unwrap();
        let update =
            Query::update().table(ModelDocuments::Table).value(ModelDocuments::Title, "same").take();
        assert_eq!(connection.execute(&update).await.unwrap(), 1);
    }

    async fn each_connection_has_the_settings_of_depaper(test: TestDatabase) {
        let database = test.with_model().await;
        let mut connection = database.connection().await.unwrap();
        let (setting, expected) = match connection.system() {
            System::Sqlite => ("(SELECT CAST(foreign_keys AS TEXT) FROM pragma_foreign_keys)", "1"),
            System::Postgres => ("current_setting('jit')", "off"),
            System::MariaDb => ("@@SESSION.tx_isolation", "READ-COMMITTED"),
        };
        let setting = Query::select().expr(Expr::cust(setting)).take();
        assert_eq!(connection.fetch_one::<(String,)>(&setting).await.unwrap().0, expected);
    }

    async fn a_transaction_without_commit_changes_nothing(test: TestDatabase) {
        let database = test.with_model().await;
        let mut transaction = database.begin().await.unwrap();
        transaction.insert(&new_document("lost")).await.unwrap();
        drop(transaction);
        let mut transaction = database.begin().await.unwrap();
        transaction.insert(&new_document("kept")).await.unwrap();
        transaction.commit().await.unwrap();
        assert_eq!(count(&database, ModelDocuments::Table).await, 1);
    }

    async fn a_row_that_changes_while_a_statement_waits_for_it_is_a_conflict(test: TestDatabase) {
        let database = test.with_model().await;
        let mut connection = database.connection().await.unwrap();
        let id = connection.insert(&new_document("old")).await.unwrap();
        assert_eq!(connection.insert(&new_tag("one", None)).await.unwrap(), id);
        // MariaDB remembers the moment of the subquery for the whole statement.
        let first_tag =
            Query::select().expr(Expr::col(ModelTags::Id).min()).from(ModelTags::Table).take();
        let rename = |title: &str| {
            Query::update()
                .table(ModelDocuments::Table)
                .value(ModelDocuments::Title, title)
                .and_where(Expr::col(ModelDocuments::Id).eq(first_tag.clone()))
                .take()
        };
        let mut first = database.begin().await.unwrap();
        first.execute(&rename("first")).await.unwrap();
        let to_second = rename("second");
        let (second, ()) = tokio::join!(connection.execute(&to_second), async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            first.commit().await.unwrap();
        });
        // Otherwise the system has used the new row.
        if let Err(error) = second {
            assert!(error.is_conflict(), "{error:?}");
            connection.execute(&to_second).await.unwrap();
        }
        let document: Document = connection.fetch_one(&select_document(id)).await.unwrap();
        assert_eq!(document.title, "second");
    }

    async fn simultaneous_transactions_that_read_first_all_succeed(test: TestDatabase) {
        let database = test.with_model().await;
        let id = database.connection().await.unwrap().insert(&new_document("counter")).await.unwrap();
        let changes: Vec<_> = (0..20)
            .map(|_| {
                let database = database.clone();
                tokio::spawn(async move {
                    let mut transaction = database.begin().await?;
                    transaction.fetch_one::<Document>(&select_document(id)).await?;
                    let update = Query::update()
                        .table(ModelDocuments::Table)
                        .value(ModelDocuments::AddedAt, Expr::col(ModelDocuments::AddedAt).add(1))
                        .and_where(Expr::col(ModelDocuments::Id).eq(id))
                        .take();
                    transaction.execute(&update).await?;
                    transaction.commit().await
                })
            })
            .collect();
        for change in changes {
            change.await.unwrap().unwrap();
        }
        let document: Document =
            database.connection().await.unwrap().fetch_one(&select_document(id)).await.unwrap();
        assert_eq!(document.added_at, 1_797_967_301_123_456 + 20);
    }

    async fn an_unknown_password_or_file_names_the_database_and_not_the_password(test: TestDatabase) {
        use depaper_database::{DatabaseSettings, Password};
        let wrong = random_password();
        let mut settings = test.settings.clone();
        match &mut settings {
            DatabaseSettings::Sqlite { file, .. } => *file = file.join("missing/depaper.sqlite3"),
            DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server) => {
                server.password = Password::new(&wrong);
            }
        }
        let error = Database::connect(&settings).await.unwrap_err();
        match &settings {
            DatabaseSettings::Sqlite { .. } => {
                assert!(matches!(error, Error::Connect { .. }), "{error:?}");
            }
            _ => assert!(matches!(error, Error::SignIn { .. }), "{error:?}"),
        }
        assert!(error.to_string().contains("depaper"), "{error}");
        assert!(!reveals(&format!("{error:?}"), &wrong));
    }
}

#[tokio::test]
async fn a_sqlite_file_that_was_removed_or_replaced_does_not_answer() {
    use depaper_database::DatabaseSettings;
    let test = TestDatabase::create(depaper_database::System::Sqlite).await;
    let DatabaseSettings::Sqlite { file, .. } = &test.settings else {
        unreachable!()
    };
    let database = test.with_model().await;
    database.ping().await.unwrap();
    let copy = test.directory.path().join("copy");
    std::fs::copy(file, &copy).unwrap();
    std::fs::remove_file(file).unwrap();
    let error = database.ping().await.unwrap_err();
    assert!(error.to_string().contains("depaper.sqlite3"), "{error}");
    std::fs::rename(&copy, file).unwrap();
    assert!(database.ping().await.is_err());
}

#[tokio::test]
async fn a_query_does_not_create_a_sqlite_file_that_was_removed() {
    let test = TestDatabase::create(depaper_database::System::Sqlite).await;
    let depaper_database::DatabaseSettings::Sqlite { file, .. } = &test.settings else {
        unreachable!()
    };
    // The pool has no open connection yet.
    let database = Database::connect(&test.settings).await.unwrap();
    std::fs::remove_file(file).unwrap();
    assert!(database.connection().await.is_err());
    assert!(!file.exists());
}

/// The setting for the time applies to every connection. Ptah is not in this
/// list for MariaDB: it has a limit of its own there, ten seconds.
#[tokio::test]
async fn a_server_that_does_not_answer_is_given_up_in_time() {
    use depaper_database::{DatabaseSettings, Password, ServerSettings, SetupLock};
    // The system accepts connections for this program, and nobody answers.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port();
    let password = Password::new(random_password());
    let mut server = ServerSettings::new("127.0.0.1", port, "depaper", "depaper", password);
    server.connect_timeout = Duration::from_secs(1);
    let postgres = DatabaseSettings::Postgres(server.clone());
    let mariadb = DatabaseSettings::MariaDb(server);
    let start = std::time::Instant::now();
    let limit = Duration::from_secs(5);
    let ptah = common::ptah().await;
    let layout = common::layout("tests/model", depaper_database::System::Postgres);
    let results = tokio::time::timeout(limit, async {
        tokio::join!(
            async { Database::connect(&postgres).await.map(drop) },
            async { Database::connect(&mariadb).await.map(drop) },
            async { SetupLock::acquire(&postgres).await.map(drop) },
            async { SetupLock::acquire(&mariadb).await.map(drop) },
            async { ptah.migrate(&postgres, &layout).await.map(drop) },
        )
    });
    let (a, b, c, d, e) = results.await.expect("a connection waits longer");
    for result in [a, b, c, d, e] {
        assert!(result.is_err());
    }
    assert!(start.elapsed() >= Duration::from_secs(1));
}

/// Polls a future a few times and drops it, like a caller that goes away. The
/// answers of the database arrive between two polls.
async fn abandon(work: impl Future, polls: usize) {
    let mut work = pin!(work);
    for _ in 0..polls {
        let poll = poll_fn(|context| Poll::Ready(work.as_mut().poll(context)));
        if poll.await.is_ready() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

on_every_system! {
    /// Until then, the caller can drop the work.
    async fn a_change_is_noticed_when_it_begins(test: TestDatabase) {
        let database = test.with_model().await;
        let changes = Changes::default();
        let work = async {
            let mut transaction = database.begin().await.unwrap();
            let ids = Query::select()
                .column(ModelDocuments::Id)
                .from(ModelDocuments::Table)
                .lock(LockType::Update)
                .take();
            assert_eq!(transaction.fetch_all::<(i64,)>(&ids).await.unwrap(), []);
            assert!(!changes.have_begun());
            transaction.insert(&new_document("a")).await.unwrap();
            assert!(changes.have_begun());
            transaction.commit().await.unwrap();
        };
        changes.watch(work).await;
        let changes = Changes::default();
        let update = Query::update()
            .table(ModelDocuments::Table)
            .value(ModelDocuments::Title, "b")
            .take();
        let work = async { database.connection().await.unwrap().execute(&update).await };
        assert_eq!(changes.watch(work).await.unwrap(), 1);
        assert!(changes.have_begun());
    }

    /// Until then, an error means that nothing has changed.
    async fn a_change_is_final_after_its_commit(test: TestDatabase) {
        let database = test.with_model().await;
        let work = async {
            let mut transaction = database.begin().await.unwrap();
            transaction.insert(&new_document("a")).await.unwrap();
            drop(transaction);
            assert!(!Changes::are_final(), "the transaction has no commit");
            let transaction = database.begin().await.unwrap();
            transaction.commit().await.unwrap();
        };
        Changes::default().watch(work).await;
        let reading = async {
            database.begin().await.unwrap().commit().await.unwrap();
            assert!(!Changes::are_final(), "the transaction has changed nothing");
        };
        Changes::default().watch(reading).await;
        let in_transaction = async {
            let mut transaction = database.begin().await.unwrap();
            transaction.insert(&new_document("b")).await.unwrap();
            transaction.commit().await.unwrap();
            assert!(Changes::are_final());
        };
        Changes::default().watch(in_transaction).await;
        let alone = async {
            let mut writer = database.writer().await.unwrap();
            writer.insert(&new_document("c")).await.unwrap();
            assert!(Changes::are_final());
        };
        Changes::default().watch(alone).await;
    }

    /// The database has undone it, so the client can send the request again.
    async fn a_refused_change_is_not_final(test: TestDatabase) {
        let database = test.with_model().await;
        let mut writer = database.writer().await.unwrap();
        let first = writer.insert(&new_document("a")).await.unwrap();
        let second = writer.insert(&new_document("b")).await.unwrap();
        drop(writer);
        let same_id = Query::update()
            .table(ModelDocuments::Table)
            .value(ModelDocuments::Id, first)
            .and_where(Expr::col(ModelDocuments::Id).eq(second))
            .take();
        let alone = async {
            database.writer().await.unwrap().execute(&same_id).await.unwrap_err();
            assert!(!Changes::are_final());
        };
        Changes::default().watch(alone).await;
        let with_limit = async {
            let limit = Duration::from_secs(5);
            database.execute_within(limit, &same_id).await.unwrap_err();
            assert!(!Changes::are_final());
        };
        Changes::default().watch(with_limit).await;
    }

    async fn a_request_that_has_begun_goes_before_a_new_one(test: TestDatabase) {
        let database = test.with_model().await;
        let begun = Changes::default();
        begun.watch(async { drop(database.connection().await.unwrap()) }).await;
        let mut in_use = Vec::new();
        for _ in 0..database.most_connections() {
            in_use.push(database.connection().await.unwrap());
        }
        let done = Mutex::new(Vec::new());
        let request = async |name, wait| {
            tokio::time::sleep(Duration::from_millis(wait)).await;
            let _connection = database.connection().await.unwrap();
            done.lock().unwrap().push(name);
        };
        let end = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            in_use.pop();
        };
        let new = Changes::default().watch(request("new", 0));
        tokio::join!(new, begun.watch(request("begun", 50)), end);
        assert_eq!(*done.lock().unwrap(), ["begun", "new"]);
    }

    /// The health check has only two seconds, and a request that waits already
    /// can stand in a long line.
    async fn the_health_check_goes_before_waiting_requests(test: TestDatabase) {
        let database = test.with_model().await;
        let mut in_use = Vec::new();
        for _ in 0..database.most_connections() {
            in_use.push(database.connection().await.unwrap());
        }
        let done = Mutex::new(Vec::new());
        let request = async {
            let _connection = database.connection().await.unwrap();
            done.lock().unwrap().push("request");
        };
        let health = async {
            database.ping().await.unwrap();
            done.lock().unwrap().push("health check");
        };
        let end = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            in_use.pop();
        };
        let (request, health) = (Changes::default().watch(request), Changes::default().watch(health));
        tokio::join!(request, health, end);
        assert_eq!(*done.lock().unwrap(), ["health check", "request"]);
    }

    /// Many requests can wait for one lock, and the server is healthy meanwhile.
    async fn work_leaves_a_connection_for_the_health_check(test: TestDatabase) {
        let database = test.with_model().await;
        let mut in_use = Vec::new();
        let limit = Duration::from_millis(200);
        let next = || Changes::default().watch(database.connection());
        while let Ok(connection) = tokio::time::timeout(limit, next()).await {
            in_use.push(connection.unwrap());
        }
        assert_eq!(in_use.len(), database.most_connections() as usize);
        database.ping().await.unwrap();
    }

    /// All other changes wait for the one that has the turn to write.
    async fn a_change_with_its_turn_gets_the_next_connection(test: TestDatabase) {
        let database = test.with_model().await;
        let mut in_use = Vec::new();
        for _ in 0..database.most_connections() {
            in_use.push(database.connection().await.unwrap());
        }
        let done = Mutex::new(Vec::new());
        let reader = async {
            go_first();
            let _connection = database.connection().await.unwrap();
            done.lock().unwrap().push("reader");
        };
        let writer = async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let _connection = database.writer().await.unwrap();
            done.lock().unwrap().push("writer");
        };
        let end = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            in_use.pop();
        };
        let (reader, writer) = (Changes::default().watch(reader), Changes::default().watch(writer));
        tokio::join!(reader, writer, end);
        assert_eq!(*done.lock().unwrap(), ["writer", "reader"]);
    }

    /// Otherwise they would wait for each other inside of the database, and
    /// nobody could read meanwhile.
    async fn writers_leave_connections_for_readers(test: TestDatabase) {
        let database = test.with_model().await;
        let mut writers = Vec::new();
        let limit = Duration::from_millis(200);
        while let Ok(writer) = tokio::time::timeout(limit, database.writer()).await {
            writers.push(writer.unwrap());
        }
        match database.system() {
            System::Sqlite => assert_eq!(writers.len(), 1),
            _ => assert!((2..database.most_connections() as usize).contains(&writers.len())),
        }
        let mut connection = database.connection().await.unwrap();
        connection.fetch_all::<(i64,)>(&select_document(1)).await.unwrap();
    }

    /// Whoever needs a change only sometimes does not wait for a lock.
    async fn a_change_with_a_limit_does_not_wait_for_a_lock(test: TestDatabase) {
        let database = test.with_model().await;
        let mut connection = database.connection().await.unwrap();
        let id = connection.insert(&new_document("a")).await.unwrap();
        drop(connection);
        let rename = |title: &str| {
            Query::update()
                .table(ModelDocuments::Table)
                .value(ModelDocuments::Title, title)
                .and_where(Expr::col(ModelDocuments::Id).eq(id))
                .take()
        };
        let mut other = database.begin().await.unwrap();
        other.execute(&rename("other")).await.unwrap();
        for limit in [0, 300] {
            let start = Instant::now();
            let limit = Duration::from_millis(limit);
            let result = database.execute_within(limit, &rename("late")).await;
            let error = result.unwrap_err();
            if database.system() == System::Sqlite {
                // It has waited in the line, and not for the lock in the file.
                assert_eq!(error.trouble(), Some(Trouble::Crowd), "{error}");
            }
            let time = start.elapsed();
            assert!(time >= limit && time < Duration::from_secs(5), "{time:?}");
        }
        other.commit().await.unwrap();

        let limit = Duration::from_secs(5);
        assert_eq!(database.execute_within(limit, &rename("late")).await.unwrap(), 1);
        let title = Query::select()
            .column(ModelDocuments::Title)
            .from(ModelDocuments::Table)
            .and_where(Expr::col(ModelDocuments::Id).eq(id))
            .take();
        let mut connection = database.connection().await.unwrap();
        let (title,): (String,) = connection.fetch_one(&title).await.unwrap();
        assert_eq!(title, "late");
    }

    /// A statement can be dropped at every moment of its way: when a request
    /// loses its client, or when a time limit is around it.
    async fn dropped_statements_cost_no_connection(test: TestDatabase) {
        test.with_model().await.close().await;
        let mut settings = test.settings.clone();
        if let DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server) = &mut settings {
            server.connections = Connections { min: 0, max: 1 };
        }
        let database = Database::connect(&settings).await.unwrap();
        for polls in 1..=12 {
            let title = format!("document {polls}");
            let mut connection = database.connection().await.unwrap();
            let id = connection.insert(&new_document(&title)).await.unwrap();
            drop(connection);
            // A new name makes it a statement that the connection has not
            // prepared yet.
            let find = |what: &str| {
                Query::select()
                    .expr_as(
                        Expr::col(ModelDocuments::Id),
                        Alias::new(format!("{what}_{polls}")),
                    )
                    .from(ModelDocuments::Table)
                    .and_where(Expr::col(ModelDocuments::Title).eq(title.as_str()))
                    .and_where(Expr::col(ModelDocuments::MimeType).eq("application/pdf"))
                    .take()
            };
            let next_caller = async |after: &str| {
                let mut connection = database.connection().await.unwrap();
                let found = connection.fetch_all::<(i64,)>(&find(after)).await;
                assert_eq!(found.unwrap(), [(id,)], "{after}, dropped after {polls} polls");
            };
            let in_transaction = async {
                let mut transaction = database.begin().await.unwrap();
                transaction.fetch_all::<(i64,)>(&find("first")).await.unwrap();
                transaction.fetch_all::<(i64,)>(&find("second")).await.unwrap();
                transaction.commit().await.unwrap();
            };
            abandon(in_transaction, polls).await;
            next_caller("transaction").await;
            let alone = async {
                let mut connection = database.connection().await.unwrap();
                connection.fetch_all::<(i64,)>(&find("alone")).await.unwrap();
            };
            abandon(alone, polls).await;
            next_caller("statement").await;
            abandon(database.ping(), polls).await;
            next_caller("ping").await;
        }
    }
}

/// The same physical connection goes from a request to an import. Neither a
/// stand-alone write nor a transaction may leave its limit behind.
async fn request_limit(system: System) {
    let test = TestDatabase::create(system).await;
    let settings = test.with_server(|server| server.connections = Connections { min: 0, max: 1 });
    let database = Database::connect(&settings).await.unwrap();
    let (query, short) = match system {
        System::MariaDb => (
            "CAST(CONNECTION_ID() AS SIGNED), CAST(@@innodb_lock_wait_timeout AS CHAR)",
            "5",
        ),
        System::Postgres => (
            "pg_backend_pid()::bigint, current_setting('lock_timeout')",
            "5s",
        ),
        System::Sqlite => unreachable!(),
    };
    let query = Query::select().expr(Expr::cust(query)).take();
    let read = async |connection: &mut depaper_database::Connection| {
        connection.fetch_one::<(i64, String)>(&query).await.unwrap()
    };
    let original = read(&mut database.writer().await.unwrap()).await;
    for in_transaction in [false, true] {
        let request = async {
            if in_transaction {
                let mut transaction = database.begin().await.unwrap();
                read(&mut transaction).await
            } else {
                read(&mut database.writer().await.unwrap()).await
            }
        };
        assert_eq!(
            Changes::default().watch(request).await,
            (original.0, short.to_owned())
        );
        assert_eq!(read(&mut database.writer().await.unwrap()).await, original);
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn request_limit_ends_on_postgres() {
    request_limit(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn request_limit_ends_on_mariadb() {
    request_limit(System::MariaDb).await;
}

/// PostgreSQL would keep the plan for the small table, and read all of the large
/// one with each statement.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_transaction_on_postgres_that_fills_a_table_keeps_no_plan() {
    let test = TestDatabase::create(System::Postgres).await;
    let database = test.with_model().await;
    // A statement without parameters has only one plan.
    let plans = Query::select()
        .expr(Expr::cust(
            "CAST(SUM(generic_plans) AS BIGINT), current_setting('plan_cache_mode') \
             FROM pg_prepared_statements WHERE cardinality(parameter_types) > 0",
        ))
        .take();
    for keeps_plans in [false, true] {
        let mut transaction = database.begin().await.unwrap();
        if !keeps_plans {
            transaction.expect_growing_tables().await.unwrap();
        }
        for id in 0..20 {
            let document = select_document(id);
            let found = transaction.fetch_optional::<Document>(&document).await;
            assert_eq!(found.unwrap(), None);
        }
        let (plans, mode): (i64, String) = transaction.fetch_one(&plans).await.unwrap();
        // The setting is gone with its transaction, also for the same connection.
        assert_eq!(
            (plans > 0, mode == "auto"),
            (keeps_plans, keeps_plans),
            "{plans}, {mode}"
        );
        transaction.commit().await.unwrap();
    }
}

/// Nearly all work of the server has this future inside of its own ones. If it is large, the
/// stack of a thread with several works overflows, and the server is gone.
#[tokio::test]
async fn the_wait_for_a_connection_needs_little_of_the_stack() {
    let test = TestDatabase::create(System::Sqlite).await;
    let database = Database::connect(&test.settings).await.unwrap();
    let reader = database.reader(Duration::from_secs(1));
    let sizes = [
        size_of_val(&database.connection()),
        size_of_val(&database.begin()),
        size_of_val(&reader),
    ];
    assert!(sizes.iter().all(|size| *size < 6 * 1024), "{sizes:?}");
}

/// Stands between Depaper and the server, and can lose what Depaper says. The connection
/// stays open then, and nobody gets an answer.
#[derive(Clone, Default)]
struct Relay {
    opened: Arc<AtomicUsize>,
    /// So many of the connections are lost, beginning with the first one.
    lost: Arc<AtomicUsize>,
    /// Whether every new connection is lost.
    loses_new: Arc<AtomicBool>,
    /// Whether each `BEGIN` is lost, and its connection with it.
    loses_begin: Arc<AtomicBool>,
}

impl Relay {
    async fn before(test: &TestDatabase) -> (Self, Database) {
        let relay = Self::default();
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = test.server();
        let server = format!("{}:{}", server.host, server.port);
        let own = relay.clone();
        tokio::spawn(async move {
            loop {
                let (client, _) = listener.accept().await.unwrap();
                tokio::spawn(own.clone().carry(client, server.clone()));
            }
        });
        let settings = test.with_server(|server| {
            server.host = "127.0.0.1".into();
            server.port = port;
            // Otherwise the relay does not see a `BEGIN`.
            server.encryption = Encryption::Off;
            // One of them is for the presence.
            server.connections.max = 4;
        });
        (relay, Database::connect(&settings).await.unwrap())
    }

    async fn carry(self, client: TcpStream, server: String) {
        let number = self.opened.fetch_add(1, Ordering::Relaxed);
        if self.loses_new.load(Ordering::Relaxed) {
            std::future::pending::<()>().await;
        }
        let server = TcpStream::connect(server).await.unwrap();
        let (mut from_client, mut to_client) = client.into_split();
        let (mut from_server, mut to_server) = server.into_split();
        let questions = async {
            let mut part = vec![0; 1 << 16];
            loop {
                let count = from_client.read(&mut part).await.unwrap_or(0);
                let mut words = part[..count].windows(5);
                let is_lost = number < self.lost.load(Ordering::Relaxed)
                    || self.loses_begin.load(Ordering::Relaxed)
                        && words.any(|word| word == b"BEGIN");
                if is_lost && count > 0 {
                    std::future::pending::<()>().await;
                }
                if count == 0 || to_server.write_all(&part[..count]).await.is_err() {
                    return;
                }
            }
        };
        tokio::select! {
            () = questions => {}
            _ = tokio::io::copy(&mut from_server, &mut to_client) => {}
        }
    }
}

/// The sign-in at the server can take longer than a request may wait.
async fn a_connection_that_comes_back_is_taken(system: System) {
    let test = TestDatabase::create(system).await;
    let (relay, database) = Relay::before(&test).await;
    let mut used = vec![database.connection().await.unwrap()];
    relay.loses_new.store(true, Ordering::Relaxed);

    let second = Duration::from_secs(1);
    while let Ok(connection) = tokio::time::timeout(second, database.connection()).await {
        used.push(connection.unwrap());
    }
    // More of them than the pool has places, and without a pause, as from a web page that
    // loads its lists. Nobody may stand behind the others all the time.
    let mut visitors = tokio::task::JoinSet::new();
    let start = Instant::now();
    for number in 0..8 {
        let database = database.clone();
        visitors.spawn(async move {
            let mut longest = Duration::ZERO;
            while start.elapsed() < Duration::from_secs(6) {
                let begin = Instant::now();
                let connection = match number % 2 {
                    0 => database.connection().await.map(drop),
                    _ => database.begin().await.map(drop),
                };
                connection.unwrap();
                longest = longest.max(begin.elapsed());
            }
            longest
        });
    }
    tokio::time::sleep(second).await;
    used.pop().unwrap();
    let longest = visitors.join_all().await.into_iter().max().unwrap();
    assert!(longest < Duration::from_secs(4), "{longest:?}");

    // Nobody has one now, and nobody gives one back.
    while let Ok(connection) = tokio::time::timeout(second, database.connection()).await {
        used.push(connection.unwrap());
    }
    let error = database.connection().await.map(drop).unwrap_err();
    assert!(matches!(error, Error::NoConnection { .. }), "{error}");
}

/// A firewall can forget a connection that says nothing for long.
async fn a_forgotten_connection_keeps_no_place(system: System) {
    let test = TestDatabase::create(system).await;
    let (relay, database) = Relay::before(&test).await;
    let three = async || {
        let mut used = Vec::new();
        for _ in 0..3 {
            used.push(database.connection().await.unwrap());
        }
        used
    };
    drop(three().await);
    tokio::time::sleep(Duration::from_secs(1)).await;
    let opened = relay.opened.load(Ordering::Relaxed);
    relay.lost.store(opened, Ordering::Relaxed);
    // Nobody can see that they are lost, so the first ones wait for nothing.
    let connections = [(); 3].map(|()| database.connection());
    let [one, two, last] = connections;
    let (one, two, last) = tokio::join!(one, two, last);
    for connection in [one, two, last] {
        let error = connection.map(drop).unwrap_err();
        assert!(matches!(error, Error::NoConnection { .. }), "{error}");
    }
    let used = tokio::time::timeout(Duration::from_secs(8), three()).await;
    assert_eq!(used.unwrap().len(), 3);
}

async fn lost_busy_connections_give_back_all_places(system: System) {
    let test = TestDatabase::create(system).await;
    let (relay, database) = Relay::before(&test).await;
    let three = async || {
        let mut used = Vec::new();
        for _ in 0..3 {
            used.push(database.connection().await.unwrap());
        }
        used
    };
    let mut used = three().await;
    relay
        .lost
        .store(relay.opened.load(Ordering::Relaxed), Ordering::Relaxed);
    let query = Query::select().expr(Expr::val(1_i32)).take();
    for connection in &mut used {
        let read = connection.fetch_one::<(i32,)>(&query);
        assert!(
            tokio::time::timeout(Duration::from_millis(300), read)
                .await
                .is_err()
        );
    }
    drop(used);
    let back = tokio::time::timeout(Duration::from_secs(5), three())
        .await
        .unwrap();
    assert_eq!(back.len(), 3);
}

async fn a_begin_without_an_answer_holds_nobody_up(system: System) {
    let test = TestDatabase::create(system).await;
    let (relay, database) = Relay::before(&test).await;
    let _used = database.connection().await.unwrap();
    relay.loses_begin.store(true, Ordering::Relaxed);
    let begin = tokio::time::timeout(Duration::from_secs(1), database.begin());
    assert!(begin.await.is_err());
    relay.loses_begin.store(false, Ordering::Relaxed);
    let next = tokio::time::timeout(Duration::from_secs(5), database.begin());
    next.await.unwrap().unwrap();
}

macro_rules! with_a_server {
    ($($name:ident: $postgres:ident, $mariadb:ident;)*) => {$(
        #[tokio::test]
        #[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
        async fn $postgres() {
            $name(System::Postgres).await;
        }

        #[tokio::test]
        #[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
        async fn $mariadb() {
            $name(System::MariaDb).await;
        }
    )*};
}

with_a_server! {
    a_connection_that_comes_back_is_taken:
        a_connection_that_comes_back_is_taken_on_postgres,
        a_connection_that_comes_back_is_taken_on_mariadb;
    lost_busy_connections_give_back_all_places:
        lost_busy_connections_give_back_all_places_on_postgres,
        lost_busy_connections_give_back_all_places_on_mariadb;
    a_forgotten_connection_keeps_no_place:
        a_forgotten_connection_keeps_no_place_on_postgres,
        a_forgotten_connection_keeps_no_place_on_mariadb;
    a_begin_without_an_answer_holds_nobody_up:
        a_begin_without_an_answer_holds_nobody_up_on_postgres,
        a_begin_without_an_answer_holds_nobody_up_on_mariadb;
}

/// A computer without power does not close its connection.
async fn a_silent_transaction_ends(system: System) {
    let test = TestDatabase::create(system).await;
    test.with_model().await.close().await;
    let database = Database::connect(&test.settings).await.unwrap();
    let mut connection = database.connection().await.unwrap();
    let id = connection.insert(&new_document("a")).await.unwrap();
    drop(connection);
    let rename = |title: &str| {
        Query::update()
            .table(ModelDocuments::Table)
            .value(ModelDocuments::Title, title)
            .and_where(Expr::col(ModelDocuments::Id).eq(id))
            .take()
    };
    let mut silent = database.begin().await.unwrap();
    silent.execute(&rename("silent")).await.unwrap();
    let start = Instant::now();
    // MariaDB ends the wait for a lock after 50 seconds, and not the
    // transaction that has it.
    let next = async {
        let mut connection = database.connection().await.unwrap();
        while let Err(error) = connection.execute(&rename("next")).await {
            let error = format!("{error:?}");
            assert!(error.contains("Lock wait timeout"), "{error}");
        }
    };
    let next = tokio::time::timeout(Duration::from_secs(120), next);
    next.await.expect("the lock stays");
    assert!(
        start.elapsed() > Duration::from_secs(50),
        "{:?}",
        start.elapsed()
    );
    silent.execute(&rename("late")).await.unwrap_err();
    silent.commit().await.unwrap_err();
    database.ping().await.unwrap();
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_silent_transaction_ends_on_postgres() {
    a_silent_transaction_ends(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_silent_transaction_ends_on_mariadb() {
    a_silent_transaction_ends(System::MariaDb).await;
}

/// The change can be there when the answer to its commit is lost. So this error
/// must not become a 503, which says that nothing has changed.
async fn a_change_without_an_answer_counts_as_final(system: System) {
    let test = TestDatabase::create(system).await;
    let database = test.with_model().await;
    let commit = async {
        let mut transaction = database.begin().await.unwrap();
        transaction.insert(&new_document("a")).await.unwrap();
        test.end_connections().await;
        let error = transaction.commit().await.unwrap_err();
        assert!(Changes::are_final(), "{error:?}");
    };
    Changes::default().watch(commit).await;
    let alone = async {
        let mut writer = database.writer().await.unwrap();
        test.end_connections().await;
        let error = writer.insert(&new_document("b")).await.unwrap_err();
        assert!(Changes::are_final(), "{error:?}");
    };
    Changes::default().watch(alone).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_change_without_an_answer_counts_as_final_on_postgres() {
    a_change_without_an_answer_counts_as_final(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_change_without_an_answer_counts_as_final_on_mariadb() {
    a_change_without_an_answer_counts_as_final(System::MariaDb).await;
}

/// PostgreSQL accepts connections before it answers queries, for example while
/// it repairs its files after a power failure.
#[tokio::test]
async fn a_server_that_starts_is_not_ready() {
    use depaper_database::{DatabaseSettings, Password, ServerSettings, is_starting};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let codes = ["57P03", "57P03", "28P01"];
    let server = tokio::spawn(async move {
        let mut codes = codes.iter();
        while !codes.as_slice().is_empty() {
            let (mut client, _) = listener.accept().await.unwrap();
            let mut request = vec![0; 1024];
            let length = client.read(&mut request).await.unwrap();
            // The wish for encryption always has these eight bytes.
            if length == 8 && request.starts_with(&[0, 0, 0, 8, 4, 210, 22, 47]) {
                client.write_all(b"N").await.unwrap();
                continue;
            }
            let code = codes.next().unwrap();
            let fields = format!("SFATAL\0VFATAL\0C{code}\0Mthe reason\0\0");
            let length = u32::try_from(fields.len() + 4).unwrap().to_be_bytes();
            let answer = [b"E", &length[..], fields.as_bytes()].concat();
            client.write_all(&answer).await.unwrap();
        }
    });
    let password = Password::new(random_password());
    let server_settings = ServerSettings::new("127.0.0.1", port, "depaper", "depaper", password);
    let settings = DatabaseSettings::Postgres(server_settings);
    for _ in 0..2 {
        let reason = is_starting(&settings)
            .await
            .expect("the server is not ready");
        assert!(reason.contains("the reason"), "{reason}");
    }
    // The start goes on, and the first connection says what is wrong.
    assert_eq!(is_starting(&settings).await, None);
    server.await.unwrap();
    // Nobody listens on the port anymore.
    assert!(is_starting(&settings).await.is_some());
    assert_eq!(is_starting(&DatabaseSettings::sqlite("/none")).await, None);
}

/// MariaDB closes the connection after a statement above its limit. If another
/// program passes the bytes on, `sqlx` can then loop for ever.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_statement_that_is_too_large_for_mariadb_is_never_sent() {
    let test = TestDatabase::create(System::MariaDb).await;
    let database = test.with_model().await;
    let number = |text: &str| Query::select().expr(Expr::cust(text.to_owned())).take();
    let limit = number("CAST(@@max_allowed_packet AS SIGNED)");
    let connection_id = number("CAST(CONNECTION_ID() AS SIGNED)");
    let mut transaction = database.begin().await.unwrap();
    let (limit,): (i64,) = transaction.fetch_one(&limit).await.unwrap();
    let limit = usize::try_from(limit).unwrap();
    let (id,): (i64,) = transaction.fetch_one(&connection_id).await.unwrap();
    assert!(matches!(
        transaction.check_write_size(limit).await,
        Err(Error::StatementTooLarge { .. })
    ));
    transaction.check_write_size(limit - 1).await.unwrap();
    for (bytes, is_sent) in [(limit - 200, true), (limit, false), (limit * 2, false)] {
        let text = "x".repeat(bytes);
        let length = Expr::cust_with_values("CAST(LENGTH(?) AS SIGNED)", [text.as_str()]);
        let length = Query::select().expr(length).take();
        match transaction.fetch_one::<(i64,)>(&length).await {
            Ok((length,)) => assert!(is_sent && length == bytes.cast_signed() as i64),
            Err(Error::StatementTooLarge { limit: found, .. }) => {
                assert!(!is_sent && found == limit as u64, "{bytes}");
            }
            Err(error) => panic!("{bytes}: {error:?}"),
        }
        let title = Query::update()
            .table(ModelDocuments::Table)
            .value(ModelDocuments::Title, text.as_str())
            .and_where(Expr::col(ModelDocuments::Id).eq(0))
            .take();
        assert_eq!(
            transaction.execute(&title).await.is_ok(),
            is_sent,
            "{bytes}"
        );
        let insert = transaction.insert(&new_document(&text)).await.unwrap_err();
        let is_refused = matches!(insert, Error::StatementTooLarge { .. });
        assert_eq!(is_refused, !is_sent, "{bytes}: {insert:?}");
    }
    // The same connection goes on.
    let (same,): (i64,) = transaction.fetch_one(&connection_id).await.unwrap();
    assert_eq!(same, id);
    drop(transaction);

    let work = async {
        let mut writer = database.writer().await.unwrap();
        let document = new_document(&"x".repeat(limit));
        writer.insert(&document).await.unwrap_err();
        assert!(!Changes::are_final());
    };
    Changes::default().watch(work).await;
}
