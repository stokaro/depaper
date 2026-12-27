//! An archive in a new database, on each supported system.

#![allow(dead_code, reason = "not every test file needs everything")]

pub mod app;
#[path = "../../../database/tests/common/mod.rs"]
mod database;
pub mod documents;
pub mod live;

use std::num::NonZeroU32;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use depaper_core::{
    Actor, Archive, DocumentType, Editable, Found, Grants, GrantsInput, GroupInput, Holders,
    HoldersInput, LabelInput, NewPassword, Object, Page, PasswordCheck, Selection, SharingDetails,
    SharingInput, Tag, TagInput, User, UserInput,
};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_database::{Database, DatabaseSettings, FromRow, System};
use ring::pbkdf2;
use tokio::time::sleep;

#[allow(
    unused_imports,
    reason = "only a test that starts the program needs it"
)]
pub use database::ptah_program;
pub use database::{TestDatabase, ptah, random_password};
#[allow(unused_imports, reason = "only the tests of imports need them")]
pub use database::{check_lengths, check_path_keys};
#[allow(unused_imports, reason = "not every test file needs both")]
pub use documents::{NewDocument, NewFile};

#[derive(Debug, FromRow)]
pub struct HistoryEntry {
    pub object_id: i64,
    pub action: String,
    pub actor_id: Option<i64>,
    pub remote_address: Option<String>,
    changes: String,
}

impl HistoryEntry {
    /// The entry in the form of the API, so without the IDs of tags and fields.
    /// `tests/history.rs` tests what the IDs are for.
    pub fn changes(&self) -> serde_json::Value {
        let mut changes: serde_json::Value = serde_json::from_str(&self.changes).unwrap();
        for name in ["tags", "custom_fields"] {
            if let Some(change) = changes
                .get_mut(name)
                .and_then(|change| change.as_object_mut())
            {
                assert!(change.remove("ids").is_some(), "{change:?}");
            }
        }
        changes
    }
}

/// The archive, and an administrator for the preparation of a test.
pub struct Test {
    pub archive: Archive,
    pub system: Actor,
    pub database: Database,
    raw: TestDatabase,
}

impl Test {
    pub async fn new(raw: TestDatabase) -> Self {
        let database = database::prepare(&raw.settings, &ptah().await, "0")
            .await
            .unwrap();
        Self {
            archive: Archive::new(database.clone()),
            system: Actor::system(),
            database,
            raw,
        }
    }

    pub async fn sql(&self, statement: &str) {
        self.raw.run_sql(statement).await;
    }

    /// For somebody who opens the database again.
    pub fn settings(&self) -> &DatabaseSettings {
        &self.raw.settings
    }

    /// From now on, the database refuses this change, for example `UPDATE`, for
    /// each row that fits, with an error that never passes.
    pub async fn refuse(&self, change: &str, table: &str, rows: &str) {
        let sql = match self.database.system() {
            System::Sqlite => format!(
                "CREATE TRIGGER refused BEFORE {change} ON {table} WHEN {rows}
                 BEGIN SELECT RAISE(ABORT, 'refused'); END"
            ),
            System::Postgres => format!(
                "CREATE OR REPLACE FUNCTION refuse() RETURNS trigger LANGUAGE plpgsql
                 AS $$ BEGIN RAISE EXCEPTION 'refused'; END $$;
                 CREATE TRIGGER refused BEFORE {change} ON {table} FOR EACH ROW
                 WHEN ({rows}) EXECUTE FUNCTION refuse()"
            ),
            System::MariaDb => format!(
                "CREATE TRIGGER refused BEFORE {change} ON {table} FOR EACH ROW
                 IF {rows} THEN SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'refused'; END IF"
            ),
        };
        self.sql(&sql).await;
    }

    /// Takes back what [`Self::refuse`] did for this table.
    pub async fn refuse_nothing(&self, table: &str) {
        let table = match self.database.system() {
            System::Postgres => format!(" ON {table}"),
            System::Sqlite | System::MariaDb => String::new(),
        };
        self.sql(&format!("DROP TRIGGER refused{table}")).await;
    }

    /// The owners of all rows of a table.
    pub async fn owners(&self, table: &str) -> Vec<Option<i64>> {
        let mut connection = self.database.connection().await.unwrap();
        let owners = Query::select()
            .column(Alias::new("owner_id"))
            .from(Alias::new(table))
            .take();
        let owners: Vec<(Option<i64>,)> = connection.fetch_all(&owners).await.unwrap();
        owners.into_iter().map(|(owner,)| owner).collect()
    }

    /// A user with these permissions, and a password that the test can use.
    pub async fn user(&self, name: &str, permissions: &[&str]) -> (i64, String) {
        let password = random_password();
        let input = UserInput {
            username: Some(name.into()),
            permissions: Some(permissions.iter().map(ToString::to_string).collect()),
            password: Some(NewPassword::new(password.clone())),
            ..Default::default()
        };
        let user = self.create::<User>(input).await;
        (user.object.id, password)
    }

    /// The user as after a sign-in, with the rights of this moment.
    pub async fn actor(&self, user: i64) -> Actor {
        let token = self.archive.token_of(user).await.unwrap();
        self.archive.by_token(&token).await.unwrap().unwrap()
    }

    pub async fn create<T: Editable>(&self, input: T::Input) -> Found<T> {
        let sharing = SharingInput {
            owner: Some(None),
            grants: None,
        };
        let written = self.archive.create(&self.system, input, sharing).await;
        written.unwrap().shown().unwrap()
    }

    pub async fn group(&self, name: &str, permissions: &[&str]) -> i64 {
        let input = GroupInput {
            name: Some(name.into()),
            permissions: Some(permissions.iter().map(ToString::to_string).collect()),
        };
        self.create::<depaper_core::Group>(input).await.object.id
    }

    /// Puts a user into groups, and removes the user from all others.
    pub async fn join(&self, user: i64, groups: &[i64]) {
        let input = UserInput {
            groups: Some(groups.into()),
            ..Default::default()
        };
        self.change::<User>(user, input).await;
    }

    pub async fn change<T: Editable>(&self, id: i64, input: T::Input) -> Found<T> {
        let object = self.archive.open::<T>(&self.system, id).await.unwrap();
        let saved = object
            .save(input, SharingInput::default(), SharingDetails::default())
            .await;
        saved.unwrap().shown().unwrap()
    }

    pub async fn document_type(&self, name: &str, sharing: SharingInput) -> i64 {
        let written = self
            .archive
            .create::<DocumentType>(&self.system, named(name), sharing);
        written.await.unwrap().shown().unwrap().object.label.id
    }

    /// A tag without an owner, perhaps below another one.
    pub async fn tag(&self, name: &str, parent: Option<i64>) -> i64 {
        let input = TagInput {
            label: named(name),
            parent_id: Some(parent),
            ..Default::default()
        };
        self.create::<Tag>(input).await.object.label.id
    }

    /// The documents with a new state for the search index since the last call.
    pub async fn search_updates(&self) -> Vec<i64> {
        let table = Alias::new("depaper_search_stamps");
        let read = Query::select()
            .column(Alias::new("document_id"))
            .from(table.clone())
            .order_by(Alias::new("document_id"), Order::Asc)
            .take();
        let mut connection = self.database.connection().await.unwrap();
        let rows: Vec<(i64,)> = connection.fetch_all(&read).await.unwrap();
        let delete = Query::delete().from_table(table).take();
        connection.execute(&delete).await.unwrap();
        rows.into_iter().map(|(id,)| id).collect()
    }

    /// The history of a document, the oldest entry first.
    pub async fn history(&self, document: i64) -> Vec<HistoryEntry> {
        let read = Query::select()
            .columns(
                [
                    "object_id",
                    "action",
                    "actor_id",
                    "remote_address",
                    "changes",
                ]
                .map(Alias::new),
            )
            .from(Alias::new("depaper_history_entries"))
            .and_where(Expr::col(Alias::new("object_kind")).eq("document"))
            .and_where(Expr::col(Alias::new("document_id")).eq(document))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let mut connection = self.database.connection().await.unwrap();
        connection.fetch_all(&read).await.unwrap()
    }

    /// Waits until PostgreSQL shows so many rows, for example of locks.
    pub async fn wait_for(&self, count: i64, rows: &str) {
        let rows = Expr::cust(format!("(SELECT COUNT(*) FROM {rows})"));
        let rows = Query::select().expr(rows).take();
        let mut connection = self.database.connection().await.unwrap();
        let start = Instant::now();
        while connection.fetch_one::<(i64,)>(&rows).await.unwrap() != (count,) {
            assert!(start.elapsed() < Duration::from_secs(30), "{rows:?}");
            sleep(Duration::from_millis(20)).await;
        }
    }

    /// Waits until so many connections wait for a lock. With MariaDB, only an
    /// administrator sees the locks. No statement of these tests takes so long
    /// without one.
    pub async fn wait_for_locks(&self, count: i64) {
        let waiting = match self.database.system() {
            System::Postgres => {
                "pg_stat_activity WHERE datname = current_database() \
                 AND wait_event_type = 'Lock'"
            }
            System::MariaDb => {
                "information_schema.processlist WHERE db = DATABASE() \
                 AND command <> 'Sleep' AND id <> CONNECTION_ID() AND time_ms > 300"
            }
            System::Sqlite => panic!("SQLite has no locks of rows"),
        };
        self.wait_for(count, waiting).await;
    }

    /// The stored form of a password.
    pub async fn password_hash(&self, user: i64) -> String {
        let hash = Query::select()
            .column(Alias::new("password_hash"))
            .from(Alias::new("depaper_users"))
            .and_where(Expr::col(Alias::new("id")).eq(user))
            .take();
        let mut connection = self.database.connection().await.unwrap();
        let (hash,) = connection.fetch_one(&hash).await.unwrap();
        hash
    }

    /// Stores a password as an old installation has it, and nothing else changes.
    pub async fn make_old(&self, user: i64, password: &str) -> String {
        let hash = old_hash(password);
        let update = format!("UPDATE depaper_users SET password_hash = '{hash}' WHERE id = {user}");
        self.sql(&update).await;
        hash
    }

    pub async fn password_is_right(&self, name: &str, password: &str) -> bool {
        let check = self.archive.check_password(name, password, None);
        let check = check.await.unwrap();
        matches!(check, PasswordCheck::Right(_))
    }
}

/// A password in the form of the reference. It has few rounds, so that the tests
/// are fast.
pub fn old_hash(password: &str) -> String {
    let rounds = NonZeroU32::new(1000).unwrap();
    let salt = &random_password()[..32];
    let mut hash = [0; 32];
    let algorithm = pbkdf2::PBKDF2_HMAC_SHA256;
    let (salt_bytes, password) = (salt.as_bytes(), password.as_bytes());
    pbkdf2::derive(algorithm, rounds, salt_bytes, password, &mut hash);
    format!("pbkdf2_sha256${rounds}${salt}${}", STANDARD.encode(hash))
}

pub fn named(name: &str) -> LabelInput {
    LabelInput {
        name: Some(name.into()),
        ..Default::default()
    }
}

pub fn owned_by(owner: Option<i64>) -> SharingInput {
    SharingInput {
        owner: Some(owner),
        grants: None,
    }
}

pub fn everything<T: Object>() -> Selection<T> {
    Selection {
        filters: Vec::new(),
        order: Vec::new(),
        page: Page::Number(1),
        page_size: 1000,
        with_all_ids: true,
        is_top: false,
        sharing: SharingDetails {
            grants: true,
            access: true,
        },
        details: Default::default(),
    }
}

pub fn holders(users: &[i64], groups: &[i64]) -> Holders {
    Holders {
        users: users.into(),
        groups: groups.into(),
    }
}

/// Input that replaces both lists.
pub fn all_of(holders: &Holders) -> HoldersInput {
    HoldersInput {
        users: Some(holders.users.clone()),
        groups: Some(holders.groups.clone()),
    }
}

pub fn grants(view: Holders, change: Holders) -> Grants {
    Grants { view, change }
}

pub fn input(grants: &Grants) -> GrantsInput {
    GrantsInput {
        view: all_of(&grants.view),
        change: all_of(&grants.change),
    }
}
