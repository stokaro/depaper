//! Creates synthetic data whose endpoint Depaper does not have yet. It writes
//! rows into the database, so the cases that need these objects can run. It uses
//! the inside of Depaper, unlike the rest of the suite.
//!
//! The data case of a missing endpoint still fails. When the endpoint exists,
//! nobody calls the code here any more: remove the function with the task that
//! its description names, and this file with the last one.

use std::cell::OnceCell;
use std::path::PathBuf;

use anyhow::{Context, Result};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, Database, DatabaseSettings, folded, sort_key};
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};
use uuid::Uuid;

use crate::run::Missing;

#[path = "../../crates/core/tests/common/documents.rs"]
#[allow(dead_code, reason = "the tests of Depaper use the rest")]
mod documents;

use documents::insert;

pub struct StandIn {
    file: PathBuf,
    runtime: Runtime,
    /// Opened with the first use, when the server has created it.
    database: OnceCell<Database>,
}

impl StandIn {
    pub fn new(file: PathBuf) -> Result<Self> {
        Ok(Self {
            file,
            runtime: Builder::new_current_thread().enable_all().build()?,
            database: OnceCell::new(),
        })
    }

    pub fn answer(&self, request: &Missing<'_>) -> Result<Option<Value>> {
        let path: Vec<_> = request
            .address
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        let answer = match (request.method, &path[..]) {
            ("POST", ["api", "storage_paths"]) => self.run(storage_path(self.database()?, request)),
            ("POST", ["api", "custom_fields"]) => self.run(custom_field(self.database()?, request)),
            ("POST", ["api", "documents", document, "notes"]) => {
                self.run(note(self.database()?, request, document.parse()?))
            }
            ("POST", ["api", "trash"]) if request.body["action"] == "empty" => {
                self.run(empty_trash(self.database()?, request))
            }
            _ => return Ok(None),
        };
        answer.map(Some)
    }

    fn run(&self, work: impl Future<Output = Result<Value>>) -> Result<Value> {
        self.runtime.block_on(work)
    }

    fn database(&self) -> Result<&Database> {
        if let Some(database) = self.database.get() {
            return Ok(database);
        }
        let settings = DatabaseSettings::sqlite(&self.file);
        let database = self.runtime.block_on(Database::connect(&settings))?;
        Ok(self.database.get_or_init(|| database))
    }
}

/// Until #98.
async fn storage_path(database: &Database, request: &Missing<'_>) -> Result<Value> {
    let mut connection = database.connection().await?;
    let name = text(&request.body["name"])?;
    let owner = match request.body["owner"].as_i64() {
        Some(owner) => owner,
        None => user(&mut connection, request.user).await?,
    };
    let values = [
        ("name", name.into()),
        ("name_sort", sort_key(name).into()),
        ("name_fold", folded(name).into()),
        ("path", text(&request.body["path"])?.into()),
        ("match_text", "".into()),
        ("match_algorithm", 1.into()),
        ("match_ignores_case", true.into()),
        ("owner_id", owner.into()),
    ];
    insert(&mut connection, "depaper_storage_paths", values).await;
    Ok(json!({ "id": newest(&mut connection, "depaper_storage_paths").await? }))
}

/// Until #99.
async fn custom_field(database: &Database, request: &Missing<'_>) -> Result<Value> {
    let mut connection = database.connection().await?;
    let name = text(&request.body["name"])?;
    let mut extra = request.body["extra_data"].clone();
    for option in extra["select_options"].as_array_mut().into_iter().flatten() {
        option["id"] = Uuid::new_v4().simple().to_string()[..16].into();
    }
    let extra_text = request.body.get("extra_data").map(|_| extra.to_string());
    let values = [
        ("name", name.into()),
        ("name_sort", sort_key(name).into()),
        ("name_fold", folded(name).into()),
        ("data_type", text(&request.body["data_type"])?.into()),
        ("extra_data", extra_text.into()),
        ("created_at", 0.into()),
    ];
    insert(&mut connection, "depaper_custom_fields", values).await;
    let id = newest(&mut connection, "depaper_custom_fields").await?;
    Ok(json!({ "id": id, "extra_data": extra }))
}

/// Tells the search index about a change, like each function of Depaper.
async fn mark(connection: &mut Connection, document: i64) -> Result<()> {
    const STAMPS: &str = "depaper_search_stamps";
    let old = Query::delete()
        .from_table(Alias::new(STAMPS))
        .and_where(Expr::col(Alias::new("document_id")).eq(document))
        .take();
    connection.execute(&old).await?;
    let stamp = [("document_id", document.into()), ("stamp", now()?.into())];
    insert(connection, STAMPS, stamp).await;
    Ok(())
}

/// Until #88.
async fn note(database: &Database, request: &Missing<'_>, document: i64) -> Result<Value> {
    let mut connection = database.connection().await?;
    let author = user(&mut connection, request.user).await?;
    let values = [
        ("document_id", document.into()),
        ("author_id", author.into()),
        ("created_at", now()?.into()),
        (
            "format",
            request.body["format"].as_str().unwrap_or("plain").into(),
        ),
        ("content", text(&request.body["note"])?.into()),
    ];
    insert(&mut connection, "depaper_notes", values).await;
    mark(&mut connection, document).await?;
    Ok(json!([{ "id": newest(&mut connection, "depaper_notes").await? }]))
}

/// Until #86. The files of the documents stay.
async fn empty_trash(database: &Database, request: &Missing<'_>) -> Result<Value> {
    let documents = request.body["documents"].as_array();
    let documents = documents.context("this needs a list of documents")?;
    let ids: Vec<_> = documents.iter().filter_map(Value::as_i64).collect();
    let delete = Query::delete()
        .from_table(Alias::new("depaper_documents"))
        .and_where(Expr::col(Alias::new("id")).is_in(ids))
        .and_where(Expr::col(Alias::new("deleted_at")).is_not_null())
        .take();
    database.connection().await?.execute(&delete).await?;
    Ok(json!({}))
}

fn text(value: &Value) -> Result<&str> {
    value.as_str().context("this must be a text")
}

fn now() -> Result<i64> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    Ok(i64::try_from(now.as_micros())?)
}

async fn user(connection: &mut Connection, name: &str) -> Result<i64> {
    let user = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_users"))
        .and_where(Expr::col(Alias::new("username")).eq(name))
        .take();
    Ok(connection.fetch_one::<(i64,)>(&user).await?.0)
}

/// The last ID of a table. Nobody else writes at this time.
async fn newest(connection: &mut Connection, table: &'static str) -> Result<i64> {
    let newest = Query::select()
        .expr(Expr::col(Alias::new("id")).max())
        .from(Alias::new(table))
        .take();
    Ok(connection.fetch_one::<(i64,)>(&newest).await?.0)
}
