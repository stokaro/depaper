//! Measures document lists with filters and permissions.
//!
//! ```sh
//! cargo run --release -p depaper-database --example measure -- sqlite 100000
//! ```
//!
//! The first argument is `sqlite`, `postgres` or `mariadb`, and the second one
//! is the number of documents. The servers are the ones of the tests, see
//! `dev/compose.yaml`. The data is the same in every run.

#[allow(dead_code)]
#[path = "../tests/common/mod.rs"]
mod common;

use std::time::{Duration, Instant};

use common::TestDatabase;
use depaper_database::sea_query::{
    Expr, ExprTrait, Func, Iden, MysqlQueryBuilder, Order, PostgresQueryBuilder, Query,
    SelectStatement, SimpleExpr, SqliteQueryBuilder, UnionType,
};
use depaper_database::{Connection, Database, System};
use time::{Date, Duration as Days, Month};

#[derive(Clone, Copy, Iden)]
enum ModelUsers {
    Table,
    Name,
}

#[derive(Clone, Copy, Iden)]
enum ModelGroups {
    Table,
    Name,
}

#[derive(Clone, Copy, Iden)]
enum ModelUserGroups {
    Table,
    UserId,
    GroupId,
}

#[derive(Clone, Copy, Iden)]
enum ModelCorrespondents {
    Table,
    Name,
    NameSort,
}

#[derive(Clone, Copy, Iden)]
enum ModelTags {
    Table,
    Name,
}

#[derive(Clone, Copy, Iden)]
enum ModelDocuments {
    Table,
    Id,
    Title,
    Created,
    AddedAt,
    CorrespondentId,
    OwnerId,
    MimeType,
    DeletedAt,
}

#[derive(Clone, Copy, Iden)]
enum ModelDocumentTexts {
    Table,
    DocumentId,
    Content,
}

#[derive(Clone, Copy, Iden)]
enum ModelDocumentTags {
    Table,
    DocumentId,
    TagId,
}

#[derive(Clone, Copy, Iden)]
enum ModelDocumentUserGrants {
    Table,
    DocumentId,
    UserId,
    CanChange,
}

#[derive(Clone, Copy, Iden)]
enum ModelDocumentGroupGrants {
    Table,
    DocumentId,
    GroupId,
    CanChange,
}

#[derive(Clone, Copy, Iden)]
enum ModelFieldValues {
    Table,
    DocumentId,
    FieldId,
    Amount,
}

const USERS: u64 = 50;
const GROUPS: u64 = 10;
const CORRESPONDENTS: u64 = 200;
const TAGS: u64 = 500;
const BATCH: usize = 500;
const REPETITIONS: usize = 30;

/// Sees ten documents through grants.
const USER_WITH_FEW: i64 = 1;
/// Is in the groups that see about half of all documents.
const USER_WITH_HALF: i64 = 2;

#[tokio::main]
async fn main() {
    let mut arguments = std::env::args().skip(1);
    let system = match arguments.next().as_deref() {
        Some("sqlite") => System::Sqlite,
        Some("postgres") => System::Postgres,
        Some("mariadb") => System::MariaDb,
        _ => panic!("the first argument must be sqlite, postgres or mariadb"),
    };
    let documents = arguments.next().map_or(100_000, |count| {
        count.parse().expect("a number of documents")
    });

    let test = TestDatabase::create(system).await;
    let database = test.with_model().await;
    let start = Instant::now();
    fill(&database, documents).await;
    println!(
        "{system}: wrote {documents} documents in {:.1} s",
        start.elapsed().as_secs_f64()
    );
    analyze(&test).await;

    let mut connection = database.connection().await.unwrap();
    println!(
        "| Query | User | Permission rule | Rows | Median | Slowest |\n| --- | --- | --- | --- | --- | --- |"
    );
    for (list, filters) in [("all documents", false), ("six filters", true)] {
        for (user, name) in [
            (None, "superuser"),
            (Some(USER_WITH_FEW), "sees 10"),
            (Some(USER_WITH_HALF), "sees half"),
        ] {
            for (rule_name, rule) in [("EXISTS", exists_rule as Rule), ("IN", in_rule as Rule)] {
                if user.is_none() && rule_name == "IN" {
                    continue;
                }
                let mut condition = Expr::col(ModelDocuments::DeletedAt).is_null();
                if let Some(user) = user {
                    condition = condition.and(rule(user));
                }
                if filters {
                    condition = condition.and(six_filters());
                }
                let rule_name = if user.is_some() { rule_name } else { "none" };
                for (part, statement) in list_queries(condition) {
                    let (rows, median, slowest) = measure(&mut connection, &statement).await;
                    println!(
                        "| {list}, {part} | {name} | {rule_name} | {rows} | {:.1} ms | {:.1} ms |",
                        milliseconds(median),
                        milliseconds(slowest),
                    );
                }
            }
        }
    }

    // A client can name every document in one request.
    let ids: Vec<i64> = (1..=documents).collect();
    let id = Expr::col((ModelDocuments::Table, ModelDocuments::Id));
    for (part, statement) in list_queries(system.id_in_set(id, &ids)) {
        let (rows, median, slowest) = measure(&mut connection, &statement).await;
        println!(
            "| set of {documents} IDs, {part} | superuser | none | {rows} | {:.1} ms | {:.1} ms |",
            milliseconds(median),
            milliseconds(slowest),
        );
    }

    let condition = Expr::col(ModelDocuments::DeletedAt)
        .is_null()
        .and(exists_rule(USER_WITH_HALF))
        .and(six_filters());
    let page = &list_queries(condition)[0].1;
    let sql = match system {
        System::Sqlite => page.to_string(SqliteQueryBuilder),
        System::Postgres => page.to_string(PostgresQueryBuilder),
        System::MariaDb => page.to_string(MysqlQueryBuilder),
    };
    println!("\n{sql}");
}

type Rule = fn(i64) -> SimpleExpr;

/// The three queries behind one page of a list.
fn list_queries(condition: SimpleExpr) -> [(&'static str, SelectStatement); 3] {
    let from = Query::select()
        .from(ModelDocuments::Table)
        .and_where(condition)
        .take();
    [
        (
            "first page",
            from.clone()
                .column(ModelDocuments::Id)
                .order_by(ModelDocuments::Created, Order::Desc)
                .order_by(ModelDocuments::Id, Order::Desc)
                .limit(25)
                .take(),
        ),
        (
            "count",
            from.clone()
                .expr(Func::count(Expr::col(ModelDocuments::Id)))
                .take(),
        ),
        ("all IDs", from.clone().column(ModelDocuments::Id).take()),
    ]
}

fn groups_of(user: i64) -> SelectStatement {
    Query::select()
        .column(ModelUserGroups::GroupId)
        .from(ModelUserGroups::Table)
        .and_where(Expr::col(ModelUserGroups::UserId).eq(user))
        .take()
}

fn owned_or_free(user: i64) -> SimpleExpr {
    let owner = || Expr::col((ModelDocuments::Table, ModelDocuments::OwnerId));
    owner().is_null().or(owner().eq(user))
}

/// Asks for each document whether a grant exists.
fn exists_rule(user: i64) -> SimpleExpr {
    let document = || Expr::col((ModelDocuments::Table, ModelDocuments::Id));
    let by_user = Query::select()
        .expr(Expr::val(1))
        .from(ModelDocumentUserGrants::Table)
        .and_where(Expr::col(ModelDocumentUserGrants::DocumentId).eq(document()))
        .and_where(Expr::col(ModelDocumentUserGrants::UserId).eq(user))
        .take();
    let by_group = Query::select()
        .expr(Expr::val(1))
        .from(ModelDocumentGroupGrants::Table)
        .and_where(Expr::col(ModelDocumentGroupGrants::DocumentId).eq(document()))
        .and_where(Expr::col(ModelDocumentGroupGrants::GroupId).in_subquery(groups_of(user)))
        .take();
    owned_or_free(user)
        .or(Expr::exists(by_user))
        .or(Expr::exists(by_group))
}

/// Collects the documents with a grant once.
fn in_rule(user: i64) -> SimpleExpr {
    let by_group = Query::select()
        .column(ModelDocumentGroupGrants::DocumentId)
        .from(ModelDocumentGroupGrants::Table)
        .and_where(Expr::col(ModelDocumentGroupGrants::GroupId).in_subquery(groups_of(user)))
        .take();
    let granted = Query::select()
        .column(ModelDocumentUserGrants::DocumentId)
        .from(ModelDocumentUserGrants::Table)
        .and_where(Expr::col(ModelDocumentUserGrants::UserId).eq(user))
        .union(UnionType::All, by_group)
        .take();
    owned_or_free(user)
        .or(Expr::col((ModelDocuments::Table, ModelDocuments::Id)).in_subquery(granted))
}

/// One tag that must be there, one that must not, three correspondents, a
/// period, a part of the title and the value of a custom field.
fn six_filters() -> SimpleExpr {
    let with_tag = |tag: i64| {
        Query::select()
            .column(ModelDocumentTags::DocumentId)
            .from(ModelDocumentTags::Table)
            .and_where(Expr::col(ModelDocumentTags::TagId).eq(tag))
            .take()
    };
    let expensive = Query::select()
        .column(ModelFieldValues::DocumentId)
        .from(ModelFieldValues::Table)
        .and_where(Expr::col(ModelFieldValues::FieldId).eq(1))
        .and_where(Expr::col(ModelFieldValues::Amount).gt(100.0))
        .take();
    let id = || Expr::col((ModelDocuments::Table, ModelDocuments::Id));
    id().in_subquery(with_tag(1))
        .and(id().not_in_subquery(with_tag(2)))
        .and(Expr::col(ModelDocuments::CorrespondentId).is_in([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]))
        .and(Expr::col(ModelDocuments::Created).gte(day(1000)))
        .and(Func::lower(Expr::col(ModelDocuments::Title)).like("%invoice%"))
        .and(id().in_subquery(expensive))
}

async fn measure(
    connection: &mut Connection,
    statement: &SelectStatement,
) -> (usize, Duration, Duration) {
    let mut times = Vec::new();
    let mut rows = 0;
    for _ in 0..REPETITIONS {
        let start = Instant::now();
        rows = connection
            .fetch_all::<(i64,)>(statement)
            .await
            .unwrap()
            .len();
        times.push(start.elapsed());
    }
    times.sort_unstable();
    (rows, times[REPETITIONS / 2], times[REPETITIONS - 1])
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn day(number: i64) -> Date {
    Date::from_calendar_date(2006, Month::January, 1).unwrap() + Days::days(number)
}

/// The generator "splitmix64". It gives the same numbers in every run.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: u64) -> i64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) % limit).cast_signed()
    }
}

async fn fill(database: &Database, documents: i64) {
    let mut numbers = Numbers(42);
    let named = |count: u64, prefix: &'static str| {
        (1..=count).map(move |number| vec![format!("{prefix} {number}").into()])
    };
    insert(
        database,
        ModelUsers::Table,
        [ModelUsers::Name],
        named(USERS, "user"),
    )
    .await;
    insert(
        database,
        ModelGroups::Table,
        [ModelGroups::Name],
        named(GROUPS, "group"),
    )
    .await;
    let correspondents = (1..=CORRESPONDENTS).map(|number| {
        vec![
            format!("Correspondent {number}").into(),
            format!("correspondent {number}").into(),
        ]
    });
    insert(
        database,
        ModelCorrespondents::Table,
        [ModelCorrespondents::Name, ModelCorrespondents::NameSort],
        correspondents,
    )
    .await;
    insert(
        database,
        ModelTags::Table,
        [ModelTags::Name],
        named(TAGS, "tag"),
    )
    .await;

    let mut members = vec![
        vec![USER_WITH_HALF.into(), 1.into()],
        vec![USER_WITH_HALF.into(), 2.into()],
    ];
    for user in 3..=USERS.cast_signed() {
        members.push(vec![user.into(), (numbers.below(GROUPS) + 1).into()]);
    }
    let columns = [ModelUserGroups::UserId, ModelUserGroups::GroupId];
    insert(database, ModelUserGroups::Table, columns, members).await;

    let words = [
        "Invoice",
        "Contract",
        "Letter",
        "Receipt",
        "Statement",
        "Policy",
        "Report",
        "Notice",
    ];
    let content =
        "The quick brown fox signs a contract about the delivery of one hundred boxes. ".repeat(13);
    let mut rows = Vec::new();
    let mut texts = Vec::new();
    let mut tags = Vec::new();
    let mut user_grants = Vec::new();
    let mut group_grants = Vec::new();
    let mut values = Vec::new();
    for document in 1..=documents {
        let word = words[numbers.below(8) as usize];
        rows.push(vec![
            format!("{word} {document}").into(),
            day(numbers.below(7300)).into(),
            (1_700_000_000_000_000 + document).into(),
            (numbers.below(CORRESPONDENTS) + 1).into(),
            // The two measured users own nothing.
            (numbers.below(USERS - 2) + 3).into(),
            "application/pdf".into(),
        ]);
        texts.push(vec![
            document.into(),
            format!("{document} {content}").into(),
        ]);
        // Low numbers are frequent, as in a real archive.
        let mut chosen: Vec<_> = (0..3)
            .map(|_| numbers.below(TAGS) * numbers.below(TAGS) / 500 + 1)
            .collect();
        chosen.sort_unstable();
        chosen.dedup();
        tags.extend(
            chosen
                .into_iter()
                .map(|tag| vec![document.into(), tag.into()]),
        );
        if document % Ord::max(documents / 10, 1) == 0 {
            user_grants.push(vec![document.into(), USER_WITH_FEW.into(), false.into()]);
        }
        // Each document belongs to three of ten groups, so two groups see
        // about half of all documents.
        let first = numbers.below(GROUPS);
        for step in [0, 3, 6] {
            let group = (first + step) % GROUPS.cast_signed() + 1;
            group_grants.push(vec![document.into(), group.into(), false.into()]);
        }
        values.push(vec![
            document.into(),
            1.into(),
            (numbers.below(100_000) as f64 / 100.0).into(),
        ]);
    }
    let columns = [
        ModelDocuments::Title,
        ModelDocuments::Created,
        ModelDocuments::AddedAt,
        ModelDocuments::CorrespondentId,
        ModelDocuments::OwnerId,
        ModelDocuments::MimeType,
    ];
    insert(database, ModelDocuments::Table, columns, rows).await;
    let columns = [ModelDocumentTexts::DocumentId, ModelDocumentTexts::Content];
    insert(database, ModelDocumentTexts::Table, columns, texts).await;
    let columns = [ModelDocumentTags::DocumentId, ModelDocumentTags::TagId];
    insert(database, ModelDocumentTags::Table, columns, tags).await;
    let columns = [
        ModelDocumentUserGrants::DocumentId,
        ModelDocumentUserGrants::UserId,
        ModelDocumentUserGrants::CanChange,
    ];
    insert(
        database,
        ModelDocumentUserGrants::Table,
        columns,
        user_grants,
    )
    .await;
    let columns = [
        ModelDocumentGroupGrants::DocumentId,
        ModelDocumentGroupGrants::GroupId,
        ModelDocumentGroupGrants::CanChange,
    ];
    insert(
        database,
        ModelDocumentGroupGrants::Table,
        columns,
        group_grants,
    )
    .await;
    let columns = [
        ModelFieldValues::DocumentId,
        ModelFieldValues::FieldId,
        ModelFieldValues::Amount,
    ];
    insert(database, ModelFieldValues::Table, columns, values).await;
}

async fn insert<C: Iden + Copy + 'static, const N: usize>(
    database: &Database,
    table: impl Iden + Copy + 'static,
    columns: [C; N],
    rows: impl IntoIterator<Item = Vec<SimpleExpr>>,
) {
    let mut rows = rows.into_iter().peekable();
    let mut transaction = database.begin().await.unwrap();
    while rows.peek().is_some() {
        let mut statement = Query::insert().into_table(table).columns(columns).take();
        for row in rows.by_ref().take(BATCH) {
            statement.values_panic(row);
        }
        transaction.execute(&statement).await.unwrap();
    }
    transaction.commit().await.unwrap();
}

/// Lets the database count its rows now. A server does this by itself after a
/// while.
async fn analyze(test: &TestDatabase) {
    let tables = "model_documents, model_document_texts, model_document_tags, model_document_user_grants, \
                  model_document_group_grants, model_field_values, model_user_groups";
    let statement = match test.settings.system() {
        System::MariaDb => format!("ANALYZE TABLE {tables}"),
        System::Sqlite | System::Postgres => "ANALYZE".into(),
    };
    test.run_sql(&statement).await;
}
