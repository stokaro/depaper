//! Two worlds that must look the same to one user. They have the same visible
//! objects and different hidden ones, in all tables. The rows come from the
//! layout of the database, so a new table or column has them without any work.

use depaper_core::{Action, Kind, Right};
use depaper_database::{DatabaseSettings, System};
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection};
use sqlx::{AssertSqlSafe, Connection};

use super::{Server, TestDatabase, User};

/// Objects of the reader. The first one refers to `REFERRED` wherever it can,
/// and the second one to the first one.
pub const VISIBLE: [i64; 2] = [1, 2];

/// Objects of somebody else that refer to the second visible one. Only the
/// first world has them.
pub const HIDDEN: [i64; 2] = [501, 502];

/// An object of somebody else in both worlds, with other values in each.
pub const REFERRED: i64 = 601;

/// Tables without objects that somebody can hide. The accounts come from the
/// server itself.
const SKIPPED: [&str; 17] = [
    "depaper_api_tokens",
    "depaper_configuration",
    "depaper_group_permissions",
    "depaper_groups",
    "depaper_installation",
    "depaper_object_group_grants",
    "depaper_object_user_grants",
    "depaper_second_factors",
    "depaper_sessions",
    "depaper_social_accounts",
    "depaper_user_email_addresses",
    "depaper_user_groups",
    "depaper_user_permissions",
    "depaper_user_preferences",
    "depaper_users",
    "depaper_workflow_action_objects",
    "depaper_workflow_trigger_objects",
];

/// Tables with objects that everybody with the global permission can see. They
/// have only visible rows.
const FOR_EVERYBODY: [&str; 6] = [
    "depaper_custom_fields",
    "depaper_workflow_actions",
    "depaper_workflow_emails",
    "depaper_workflow_triggers",
    "depaper_workflow_webhooks",
    "depaper_workflows",
];

/// Columns that need a certain form. Add yours if the server cannot read the
/// row otherwise.
const VALUES: [(&str, &str); 7] = [
    ("changes", "'{}'"),
    ("data_type", "'string'"),
    ("file_version", "'original'"),
    ("format", "'plain'"),
    ("input", "'{}'"),
    ("object_kind", "'document'"),
    ("sources", "'[]'"),
];

pub struct World {
    pub server: Server,
    connection: SqliteConnection,
    tables: Vec<Table>,
}

impl World {
    /// `word` is in all texts of the hidden objects.
    pub async fn new(word: &str, has_all: bool) -> Self {
        let database = TestDatabase::create(System::Sqlite).await;
        let DatabaseSettings::Sqlite { file, .. } = &database.settings else {
            unreachable!("the database is SQLite");
        };
        let options = SqliteConnectOptions::new()
            .filename(file)
            .foreign_keys(false);
        let server = Server::new(database).await;
        let mut connection = SqliteConnection::connect_with(&options).await.unwrap();
        let mut ids = VISIBLE.to_vec();
        if has_all {
            ids.extend(HIDDEN);
        }
        ids.push(REFERRED);
        let tables = tables(&mut connection).await;
        for table in &tables {
            for id in &ids {
                if let Some(insert) = table.insert(*id, word) {
                    sqlx::raw_sql(AssertSqlSafe(insert.as_str()))
                        .execute(&mut connection)
                        .await
                        .unwrap_or_else(|error| panic!("{insert}: {error}"));
                }
            }
        }
        let last = format!("UPDATE depaper_installation SET last_document_id = {REFERRED}");
        server.test.sql(&last).await;
        Self {
            server,
            connection,
            tables,
        }
    }

    /// The content of all rows of hidden objects, and of the grants for them.
    pub async fn hidden_rows(&mut self) -> Vec<String> {
        let ids = format!("{}, {}, {REFERRED}", HIDDEN[0], HIDDEN[1]);
        let mut questions: Vec<_> = self.tables.iter().map(|table| table.rows(&ids)).collect();
        for table in ["depaper_object_user_grants", "depaper_object_group_grants"] {
            questions.push(format!(
                "SELECT '{table} ' || object_id FROM {table} WHERE object_id IN ({ids})"
            ));
        }
        let mut rows = Vec::new();
        for question in questions {
            let found = sqlx::query_as(AssertSqlSafe(question));
            let found: Vec<(String,)> = found.fetch_all(&mut self.connection).await.unwrap();
            rows.extend(found.into_iter().map(|(row,)| row));
        }
        rows
    }

    /// The user who owns the visible objects, with all global permissions, and
    /// the one who owns the others. Both have the same ID in each world.
    pub async fn accounts(&self) -> (User<'_>, User<'_>) {
        let rights = Kind::ALL.iter();
        let rights = rights.flat_map(|kind| Action::ALL.map(|action| Right::To(action, *kind)));
        let codes: Vec<_> = rights
            .chain([Right::ViewGlobalStatistics, Right::ViewSystemMonitoring])
            .map(Right::code)
            .collect();
        let codes: Vec<_> = codes.iter().map(String::as_str).collect();
        let reader = self.server.user("reader", &codes).await;
        let other = self.server.superuser("other").await;
        assert_eq!((reader.id, other.id), (READER, OTHER));
        // An answer must not depend on the time of the test.
        let joined = "UPDATE depaper_users SET joined_at = 0";
        self.server.test.sql(joined).await;
        self.server.test.group("group", &[]).await;
        (reader, other)
    }
}

const READER: i64 = 1;
const OTHER: i64 = 2;

struct Table {
    name: String,
    columns: Vec<Column>,
}

#[derive(sqlx::FromRow)]
struct Column {
    name: String,
    kind: String,
    is_required: bool,
    /// The table that a foreign key names.
    target: Option<String>,
}

async fn tables(connection: &mut SqliteConnection) -> Vec<Table> {
    // Ptah has tables of its own.
    let names = "SELECT name FROM sqlite_schema WHERE type = 'table' AND name LIKE 'depaper_%' \
                 AND name NOT LIKE 'depaper_schema_migrations%'";
    let names: Vec<(String,)> = sqlx::query_as(names)
        .fetch_all(&mut *connection)
        .await
        .unwrap();
    let mut tables = Vec::new();
    for (name,) in names {
        if SKIPPED.contains(&name.as_str()) {
            continue;
        }
        let columns = "SELECT c.name, c.type AS kind, c.\"notnull\" OR c.pk > 0 AS is_required, \
                       f.\"table\" AS target FROM pragma_table_info(?1) c \
                       LEFT JOIN pragma_foreign_key_list(?1) f ON f.\"from\" = c.name";
        let columns = sqlx::query_as(columns).bind(&name);
        let columns = columns.fetch_all(&mut *connection).await.unwrap();
        tables.push(Table { name, columns });
    }
    tables
}

impl Table {
    fn has(&self, column: &str) -> bool {
        self.columns.iter().any(|known| known.name == column)
    }

    /// A question for the rows of these objects, each one as a text.
    fn rows(&self, ids: &str) -> String {
        let of_object = if self.has("id") {
            "id"
        } else {
            &self.columns[0].name
        };
        let values = self
            .columns
            .iter()
            .map(|column| format!("quote({})", column.name));
        format!(
            "SELECT '{} ' || {} FROM {} WHERE {of_object} IN ({ids})",
            self.name,
            values.collect::<Vec<_>>().join(" || ', ' || "),
            self.name
        )
    }

    fn insert(&self, id: i64, word: &str) -> Option<String> {
        if FOR_EVERYBODY.contains(&self.name.as_str()) && !VISIBLE.contains(&id) {
            return None;
        }
        let columns: Vec<_> = self.columns.iter().map(|column| &*column.name).collect();
        let values = self
            .columns
            .iter()
            .map(|column| self.value(column, id, word));
        Some(format!(
            "INSERT INTO {} ({}) VALUES ({})",
            self.name,
            columns.join(", "),
            values.collect::<Vec<_>>().join(", ")
        ))
    }

    /// The SQL for the value of a column in the row with this ID.
    fn value(&self, column: &Column, id: i64, word: &str) -> String {
        let is_visible = VISIBLE.contains(&id);
        let name = column.name.as_str();
        if let Some((_, value)) = VALUES.iter().find(|(known, _)| *known == name) {
            return (*value).into();
        }
        match (name, column.target.as_deref()) {
            // The first file of a document has its number.
            ("id" | "current_file_id" | "object_id", _) => return id.to_string(),
            (_, Some("depaper_users")) => {
                return if is_visible { READER } else { OTHER }.to_string();
            }
            (_, Some(target)) => return self.reference(column, target, id),
            ("document_id" | "duplicate_of_id", None) => {
                return self.reference(column, "depaper_documents", id);
            }
            _ => {}
        }
        if !column.is_required {
            return "NULL".into();
        }
        match column.kind.as_str() {
            "TEXT" if is_visible => format!("'middle {id}'"),
            "TEXT" => format!("'{word} {id}'"),
            "DATE" => "'2024-01-02'".into(),
            _ if name.starts_with("is_") => "0".into(),
            _ => "1".into(),
        }
    }

    fn reference(&self, column: &Column, target: &str, id: i64) -> String {
        if FOR_EVERYBODY.contains(&target) {
            let is_visible = VISIBLE.contains(&id);
            return if is_visible { id } else { VISIBLE[0] }.to_string();
        }
        // A part belongs to one object, for example a file to a document. In
        // a table that connects two kinds, this is the first one.
        let is_first = !self.has("id") && self.columns[0].name == column.name;
        let is_part = self.has("id") && column.is_required;
        // Somebody else can share a document of the reader.
        let is_shared = self.name == "depaper_share_links" && HIDDEN.contains(&id);
        if (is_first || is_part) && !is_shared {
            return id.to_string();
        }
        let target = match id {
            1 => REFERRED,
            2 => VISIBLE[0],
            REFERRED if column.is_required => REFERRED,
            REFERRED => return "NULL".into(),
            _ => VISIBLE[1],
        };
        target.to_string()
    }
}
