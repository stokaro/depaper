//! Two worlds that must look the same to some users. They have the same visible
//! objects and different hidden ones, in all tables. The rows come from the
//! layout of the database, so a new table or column has them without any work.

use std::time::{SystemTime, UNIX_EPOCH};
use std::{fs, iter};

use depaper_core::{Action, Kind, Right};
use depaper_database::{DatabaseSettings, System};
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection};
use sqlx::{AssertSqlSafe, Connection};

use super::{Server, TestDatabase, User};

/// Objects of the reader. The first one refers to `REFERRED` wherever it can,
/// and the second one to the first one.
pub const VISIBLE: [i64; 2] = [1, 2];

/// An object of somebody else that the readers can see, but not change. It
/// refers to `REFERRED`.
pub const VIEWED: i64 = 3;

/// Objects of somebody else. The first one refers to the second visible one,
/// and the second one to `VIEWED`. Only the first world has them.
pub const HIDDEN: [i64; 2] = [501, 502];

/// An object of somebody else in both worlds, with other values in each. No
/// other row has a higher number, so new objects get the same one in both.
pub const REFERRED: i64 = 601;

/// The objects of the first clerk. Those of the others have the next numbers.
/// Clerks have the permissions for one kind only, so all objects of other kinds
/// are hidden from them, also their own. These refer to the second visible
/// object, and only the first world has them.
const OF_CLERKS: i64 = 511;

/// Tables without objects that somebody can hide. The accounts come from the
/// server itself, and the notes about unfinished work are only for the server.
const SKIPPED: [&str; 23] = [
    "depaper_api_tokens",
    "depaper_configuration",
    "depaper_folder_files",
    "depaper_group_permissions",
    "depaper_groups",
    "depaper_installation",
    "depaper_object_group_grants",
    "depaper_object_user_grants",
    "depaper_provider_sign_ins",
    "depaper_second_factors",
    "depaper_sessions",
    "depaper_social_accounts",
    "depaper_unfinished_bundle_files",
    "depaper_unfinished_imports",
    "depaper_unfinished_moves",
    "depaper_unfinished_removals",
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
/// row otherwise. The name can have the table in front.
const VALUES: [(&str, &str); 9] = [
    ("data_type", "'string'"),
    ("file_version", "'original'"),
    ("format", "'plain'"),
    ("input", "'{}'"),
    ("object_kind", "'document'"),
    ("sources", "'[]'"),
    ("depaper_tasks.kind", "'consume_file'"),
    ("depaper_tasks.status", "'failure'"),
    ("depaper_tasks.trigger_source", "'api_upload'"),
];

pub struct World {
    pub server: Server,
    connection: SqliteConnection,
    tables: Vec<Table>,
}

/// Each account has the same ID in both worlds.
pub struct Accounts<'a> {
    /// The owner of the visible objects, with all global permissions that do not show
    /// anything about hidden ones.
    pub reader: User<'a>,
    /// The owner of the hidden objects.
    pub other: User<'a>,
    /// For each kind a user with the permissions for this kind and no others.
    pub clerks: Vec<User<'a>>,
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
        let mut ids = vec![VISIBLE[0], VISIBLE[1], VIEWED];
        if has_all {
            ids.extend(HIDDEN);
        }
        ids.push(REFERRED);
        if has_all {
            ids.extend(clerks().map(|(_, id)| OF_CLERKS + id - FIRST_CLERK));
        }
        let tables = tables(&mut connection).await;
        let rows = ids.iter().flat_map(|id| {
            let inserts = tables.iter().filter_map(|table| table.insert(*id, word));
            inserts.collect::<Vec<_>>()
        });
        let grants = tables.iter().flat_map(Table::grants);
        let inserts: Vec<_> = iter::once("BEGIN".to_owned())
            .chain(rows)
            .chain(grants)
            .chain(iter::once("COMMIT".into()))
            .collect();
        for insert in inserts {
            sqlx::raw_sql(AssertSqlSafe(insert.as_str()))
                .execute(&mut connection)
                .await
                .unwrap_or_else(|error| panic!("{insert}: {error}"));
        }
        let documents = server.folder.path().join("media/documents");
        for id in ids {
            for file in [
                documents.join("originals").join(path(id, word)),
                documents.join(format!("thumbnails/{id:07}.webp")),
            ] {
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, "content").unwrap();
            }
        }
        let last = format!("UPDATE depaper_installation SET last_document_id = {REFERRED}");
        server.test.sql(&last).await;
        // The rows have times long ago, and the search looks for new ones.
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let mark = format!(
            "UPDATE depaper_search_stamps SET stamp = {}",
            now.as_micros()
        );
        server.test.sql(&mark).await;
        Self {
            server,
            connection,
            tables,
        }
    }

    /// The content of all rows that nobody except the owner may change, and of
    /// the grants for them.
    pub async fn rows_of_others(&mut self) -> Vec<String> {
        let clerks = clerks().map(|(_, id)| OF_CLERKS + id - FIRST_CLERK);
        let ids = [VIEWED, HIDDEN[0], HIDDEN[1], REFERRED];
        let ids: Vec<_> = ids.into_iter().chain(clerks).collect();
        let ids: Vec<_> = ids.iter().map(ToString::to_string).collect();
        let ids = ids.join(", ");
        // Everybody with the permission can change the rows of the other tables. A new row
        // there can get one of these IDs.
        let has_owner = |table: &&Table| !FOR_EVERYBODY.contains(&table.name.as_str());
        let tables = self.tables.iter().filter(has_owner);
        let mut questions: Vec<_> = tables.map(|table| table.rows(&ids)).collect();
        for holder in ["user", "group"] {
            questions.push(format!(
                "SELECT '{holder} ' || {holder}_id || ' has a grant for ' || object_kind || ' ' || \
                 object_id || ' ' || can_view || can_change || can_delete \
                 FROM depaper_object_{holder}_grants WHERE object_id IN ({ids})"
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

    pub async fn accounts(&self) -> Accounts<'_> {
        let rights = Kind::ALL.iter();
        let rights = rights.flat_map(|kind| Action::ALL.map(|action| Right::To(action, *kind)));
        let codes: Vec<_> = rights
            // `ViewGlobalStatistics` shows the numbers of the whole archive on purpose, so
            // the reader does not have it.
            .chain([Right::ViewSystemMonitoring])
            .map(Right::code)
            .collect();
        let codes: Vec<_> = codes.iter().map(String::as_str).collect();
        let reader = self.server.user("reader", &codes).await;
        let other = self.server.superuser("other").await;
        assert_eq!((reader.id, other.id), (READER, OTHER));
        let mut accounts = Accounts {
            reader,
            other,
            clerks: Vec::new(),
        };
        for (kind, id) in clerks() {
            let name = format!("clerk-{}", kind.code());
            let clerk = self.server.clerk(&name, kind).await;
            assert_eq!(clerk.id, id);
            accounts.clerks.push(clerk);
        }
        // An answer must not depend on the time of the test.
        let joined = "UPDATE depaper_users SET joined_at = 0";
        self.server.test.sql(joined).await;
        self.server.test.group("group", &[]).await;
        accounts
    }
}

const READER: i64 = 1;
pub const OTHER: i64 = 2;
const FIRST_CLERK: i64 = 3;

/// The kind and the account of each clerk.
fn clerks() -> impl Iterator<Item = (Kind, i64)> {
    Kind::ALL.iter().copied().zip(FIRST_CLERK..)
}

/// The account that owns this object.
fn owner(id: i64) -> i64 {
    match id {
        id if VISIBLE.contains(&id) => READER,
        OF_CLERKS..REFERRED => FIRST_CLERK + id - OF_CLERKS,
        _ => OTHER,
    }
}

/// The place of a file in the media folder. It has the names of the labels, so
/// it has the word if one of them is hidden.
fn path(id: i64, word: &str) -> String {
    match id {
        2 => format!("middle/{id}.txt"),
        _ => format!("{word}/{id}.txt"),
    }
}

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

    /// Whether the objects of this kind are here.
    fn is_of(&self, kind: Kind) -> bool {
        match kind {
            Kind::HistoryEntry => self.name == "depaper_history_entries",
            Kind::Task => self.name == "depaper_tasks",
            _ => {
                let name = self.name.trim_start_matches("depaper_").replace('_', "");
                name.strip_suffix('s') == Some(kind.code())
            }
        }
    }

    /// The clerks may change the visible objects, and all readers may view the
    /// one of somebody else.
    fn grants(&self) -> Vec<String> {
        if !self.has("owner_id") {
            return Vec::new();
        }
        let kind = self.name.trim_start_matches("depaper_");
        let kind = kind.trim_end_matches('s');
        let grant = |user: i64, id: i64, may_change: bool| {
            format!(
                "INSERT INTO depaper_object_user_grants \
                 (object_kind, object_id, user_id, can_view, can_change, can_delete) \
                 VALUES ('{kind}', {id}, {user}, 1, {may_change}, {may_change})"
            )
        };
        let of_clerks = clerks().flat_map(|(_, clerk)| {
            [
                grant(clerk, VISIBLE[0], true),
                grant(clerk, VISIBLE[1], true),
                grant(clerk, VIEWED, false),
            ]
        });
        of_clerks.chain([grant(READER, VIEWED, false)]).collect()
    }

    fn insert(&self, id: i64, word: &str) -> Option<String> {
        if FOR_EVERYBODY.contains(&self.name.as_str()) && !VISIBLE.contains(&id) {
            return None;
        }
        // A clerk could see this one.
        if clerks().any(|(kind, clerk)| owner(id) == clerk && self.is_of(kind)) {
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
        let is_visible = VISIBLE.contains(&id) || id == VIEWED;
        let name = column.name.as_str();
        let text = match is_visible {
            true => format!("middle {id}"),
            false => format!("{word} {id}"),
        };
        // A scanner pass has a stable arrival number and a unique task.
        // They are equal until the task is retried.
        if self.name == "depaper_scan_sides" && matches!(name, "arrival" | "task_id") {
            return id.to_string();
        }
        if self.name == "depaper_tasks" {
            match name {
                "input" => return format!("'{{\"filename\": \"{text}\"}}'"),
                "result" => return format!("'{{\"error_message\": \"{text}\"}}'"),
                "file_name_fold" | "message_fold" => return format!("'{text}'"),
                // Nobody can share a task. This one belongs to nobody, so the
                // clerk for tasks sees it too.
                "owner_id" if id == VISIBLE[0] => return "NULL".into(),
                _ => {}
            }
        }
        // An entry of the history tells about one hidden tag that is in both worlds,
        // and about one that is gone in the second world.
        if self.name == "depaper_history_entries" {
            match name {
                "document_id" => return id.to_string(),
                "changes" => {
                    let [visible, gone, hidden] = [VISIBLE[0], HIDDEN[0], REFERRED];
                    return format!(
                        "'{{\"tags\": {{\"type\": \"m2m\", \"operation\": \"add\", \
                         \"objects\": [\"{word} {gone}\", \"{word} {hidden}\", \"middle {visible}\"], \
                         \"ids\": [{gone}, {hidden}, {visible}]}}, \
                         \"filename\": [\"None\", \"{word}/{id}.txt\"]}}'"
                    );
                }
                _ => {}
            }
        }
        let full = format!("{}.{name}", self.name);
        let mut values = VALUES.iter();
        if let Some((_, value)) = values.find(|(known, _)| *known == name || *known == full) {
            return (*value).into();
        }
        match (name, column.target.as_deref()) {
            // The first file of a document has its number. The serial number is
            // different for each document of all users.
            ("id" | "current_file_id" | "object_id" | "archive_serial_number", _) => {
                return id.to_string();
            }
            (_, Some("depaper_users")) => return owner(id).to_string(),
            (_, Some(target)) => return self.reference(column, target, id),
            ("document_id" | "duplicate_of_id", None) => {
                return self.reference(column, "depaper_documents", id);
            }
            _ => {}
        }
        if name == "original_path" {
            return format!("'{}'", path(id, word));
        }
        if !column.is_required {
            return "NULL".into();
        }
        match column.kind.as_str() {
            "TEXT" => format!("'{text}'"),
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
        // Somebody else can share a document that a reader sees. Only somebody who may
        // change the document learns about it.
        let is_shared = self.name == "depaper_share_links" && id == HIDDEN[1];
        if (is_first || is_part) && !is_shared {
            return id.to_string();
        }
        let target = match id {
            1 | VIEWED => REFERRED,
            2 => VISIBLE[0],
            REFERRED if column.is_required => REFERRED,
            REFERRED => return "NULL".into(),
            _ if id == HIDDEN[1] => VIEWED,
            _ => VISIBLE[1],
        };
        target.to_string()
    }
}
