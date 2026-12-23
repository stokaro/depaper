//! Creates synthetic data whose endpoint Depaper does not have yet. It writes
//! rows into the database, so the cases about documents run before there is an
//! import. It uses the inside of Depaper, unlike the rest of the suite.
//!
//! The data case of a missing endpoint still fails. When the endpoint exists,
//! nobody calls the code here any more: remove the function with the task that
//! its description names, and this file with the last one.

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use depaper_core::{Date, Month};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, Database, DatabaseSettings, folded, sort_key};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tokio::runtime::{Builder, Runtime};
use uuid::Uuid;

use crate::run::Missing;

#[path = "../../crates/core/tests/common/documents.rs"]
#[allow(dead_code, reason = "the tests of Depaper use the rest")]
mod documents;

use documents::{NewDocument, NewFile, insert};

pub struct StandIn {
    file: PathBuf,
    runtime: Runtime,
    /// Opened with the first use, when the server has created it.
    database: OnceCell<Database>,
    /// The document of each task.
    imported: RefCell<BTreeMap<String, i64>>,
}

impl StandIn {
    pub fn new(file: PathBuf) -> Result<Self> {
        Ok(Self {
            file,
            runtime: Builder::new_current_thread().enable_all().build()?,
            database: OnceCell::new(),
            imported: RefCell::default(),
        })
    }

    pub fn answer(&self, request: &Missing<'_>) -> Result<Option<Value>> {
        let (path, query) = request
            .address
            .split_once('?')
            .unwrap_or((request.address, ""));
        let path: Vec<_> = path.split('/').filter(|part| !part.is_empty()).collect();
        let answer = match (request.method, &path[..]) {
            ("POST", ["api", "storage_paths"]) => self.run(storage_path(self.database()?, request)),
            ("POST", ["api", "custom_fields"]) => self.run(custom_field(self.database()?, request)),
            ("POST", ["api", "documents", "post_document"]) => {
                let document = self.runtime.block_on(document(self.database()?, request))?;
                let task = Uuid::new_v4().to_string();
                self.imported.borrow_mut().insert(task.clone(), document);
                Ok(task.into())
            }
            ("GET", ["api", "tasks"]) => {
                let task = query.trim_start_matches("task_id=");
                let documents = self.imported.borrow();
                let document = documents.get(task).context("this is another task")?;
                Ok(json!({ "results": [{ "related_document_ids": [document] }] }))
            }
            ("POST", ["api", "documents", document, "notes"]) => {
                self.run(note(self.database()?, request, document.parse()?))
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

/// Until #35. Like an import, it adds the inbox tags.
async fn document(database: &Database, request: &Missing<'_>) -> Result<i64> {
    let body = &request.body;
    let file = text(&body["document"])?.trim_start_matches('@');
    let file = request.suite.documents.get(file).context("no such file")?;
    let mut connection = database.connection().await?;
    let inbox = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_tags"))
        .and_where(Expr::col(Alias::new("is_inbox_tag")).eq(true))
        .take();
    let inbox: Vec<(i64,)> = connection.fetch_all(&inbox).await?;
    let mut tags: Vec<_> = inbox.into_iter().map(|(id,)| id).collect();
    tags.extend(
        body["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64),
    );
    tags.sort_unstable();
    tags.dedup();
    let serial_number = body["archive_serial_number"].as_str();
    let checksum = Sha256::digest(&file.content);
    let checksum = checksum.iter().map(|byte| format!("{byte:02x}")).collect();
    let document = NewDocument {
        title: text(&body["title"])?.into(),
        created: date(text(&body["created"])?)?,
        added_at: now()?,
        owner: Some(user(&mut connection, request.user).await?),
        correspondent: body["correspondent"].as_i64(),
        document_type: body["document_type"].as_i64(),
        storage_path: body["storage_path"].as_i64(),
        tags,
        archive_serial_number: serial_number.map(str::parse).transpose()?,
        file: NewFile {
            text: file.text.clone(),
            checksum: Some(checksum),
            mime_type: match file.file.rsplit('.').next() {
                Some("pdf") => "application/pdf",
                Some("csv") => "text/csv",
                _ => "text/plain",
            }
            .into(),
            original_name: Some(file.file.clone()),
            has_archive_file: false,
            page_count: file.page_count.map(i32::try_from).transpose()?,
            label: None,
        },
    };
    drop(connection);
    let document = document.insert(database).await;
    let mut connection = database.connection().await?;
    let fields: Map<_, _> = match body["custom_fields"].as_str() {
        Some(fields) => serde_json::from_str(fields)?,
        None => Map::new(),
    };
    for (field, value) in &fields {
        value_of_field(&mut connection, document, field.parse()?, value).await?;
    }
    Ok(document)
}

async fn value_of_field(
    connection: &mut Connection,
    document: i64,
    field: i64,
    value: &Value,
) -> Result<()> {
    let data_type = Query::select()
        .column(Alias::new("data_type"))
        .from(Alias::new("depaper_custom_fields"))
        .and_where(Expr::col(Alias::new("id")).eq(field))
        .take();
    let (data_type,): (String,) = connection.fetch_one(&data_type).await?;
    let mut values = vec![
        ("document_id", document.into()),
        ("field_id", field.into()),
        // The fields follow their IDs.
        ("added_at", field.into()),
        ("is_empty", false.into()),
    ];
    let mut linked = Vec::new();
    match &*data_type {
        "documentlink" => linked.extend(value.as_array().into_iter().flatten()),
        "date" => values.push(("date_value", date(text(value)?)?.into())),
        "boolean" => values.push(("boolean_value", value.as_bool().into())),
        "integer" | "float" => values.push(("number_value", value.as_f64().into())),
        _ => {
            let value = text(value)?;
            values.push(("text_value", value.into()));
            values.push(("text_fold", folded(value).into()));
            values.push(("text_sort", sort_key(value).into()));
        }
    }
    insert(connection, "depaper_custom_field_values", values).await;
    for (position, other) in linked.into_iter().enumerate() {
        let other: i64 = text(other)?.parse()?;
        let values = [
            ("document_id", document.into()),
            ("field_id", field.into()),
            ("linked_document_id", other.into()),
            ("position", i32::try_from(position)?.into()),
        ];
        insert(connection, "depaper_document_links", values).await;
    }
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
    Ok(json!([{ "id": newest(&mut connection, "depaper_notes").await? }]))
}

fn text(value: &Value) -> Result<&str> {
    value.as_str().context("this must be a text")
}

fn date(text: &str) -> Result<Date> {
    let mut parts = text.split('-').map(str::parse::<u16>);
    let mut next = || {
        parts
            .next()
            .context("this must be a date")?
            .map_err(anyhow::Error::from)
    };
    let (year, month, day) = (next()?, u8::try_from(next()?)?, u8::try_from(next()?)?);
    let month = Month::try_from(month)?;
    Ok(Date::from_calendar_date(year.into(), month, day)?)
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
