//! Writes documents into the tables without an import. There are no files on
//! the disk. Another crate can use this file with `#[path]`.

use std::time::{SystemTime, UNIX_EPOCH};

use depaper_core::Date;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, Database, PathColumn, folded, sort_key};

/// A file and its document. The default is a PDF without anything else.
#[derive(Clone, Debug)]
pub struct NewDocument {
    pub title: String,
    pub created: Date,
    /// Microseconds since 1970.
    pub added_at: i64,
    pub owner: Option<i64>,
    pub correspondent: Option<i64>,
    pub document_type: Option<i64>,
    pub storage_path: Option<i64>,
    pub tags: Vec<i64>,
    pub archive_serial_number: Option<i64>,
    pub file: NewFile,
}

#[derive(Clone, Debug)]
pub struct NewFile {
    pub text: String,
    /// Without one, no other file has the same.
    pub checksum: Option<String>,
    pub mime_type: String,
    pub original_name: Option<String>,
    pub has_archive_file: bool,
    pub page_count: Option<i32>,
    /// Only for a version.
    pub label: Option<String>,
}

impl Default for NewDocument {
    fn default() -> Self {
        Self {
            title: "Letter".into(),
            created: Date::from_calendar_date(2024, depaper_core::Month::March, 31).unwrap(),
            added_at: 1_700_000_000_000_000,
            owner: None,
            correspondent: None,
            document_type: None,
            storage_path: None,
            tags: Vec::new(),
            archive_serial_number: None,
            file: NewFile::default(),
        }
    }
}

impl Default for NewFile {
    fn default() -> Self {
        Self {
            text: "Text of the letter".into(),
            checksum: None,
            mime_type: "application/pdf".into(),
            original_name: Some("scan.pdf".into()),
            has_archive_file: false,
            page_count: Some(1),
            label: None,
        }
    }
}

impl NewDocument {
    pub fn titled(title: &str) -> Self {
        Self {
            title: title.into(),
            ..Default::default()
        }
    }

    /// Returns the ID.
    pub async fn insert(&self, database: &Database) -> i64 {
        let mut transaction = database.begin().await.unwrap();
        let id = self.write(&mut transaction).await;
        transaction.commit().await.unwrap();
        id
    }

    /// Like `insert`, in the transaction of the caller.
    pub async fn write(&self, connection: &mut Connection) -> i64 {
        let id = next_id(connection).await;
        self.write_reserved(connection, id).await;
        id
    }

    /// Like the last transaction of an import, after reserving the number.
    pub async fn write_reserved(&self, connection: &mut Connection, id: i64) {
        let values = [
            ("id", id.into()),
            ("title", self.title.as_str().into()),
            ("title_fold", folded(&self.title).into()),
            ("title_sort", sort_key(&self.title).into()),
            ("created", self.created.into()),
            ("added_at", self.added_at.into()),
            ("modified_at", self.added_at.into()),
            ("owner_id", self.owner.into()),
            ("correspondent_id", self.correspondent.into()),
            ("document_type_id", self.document_type.into()),
            ("storage_path_id", self.storage_path.into()),
            ("archive_serial_number", self.archive_serial_number.into()),
            ("current_file_id", id.into()),
            ("last_version_number", 0.into()),
        ];
        insert(connection, "depaper_documents", values).await;
        self.file.insert(connection, id, id, 0, self.added_at).await;
        for tag in &self.tags {
            let values = [("document_id", id.into()), ("tag_id", (*tag).into())];
            insert(connection, "depaper_document_tags", values).await;
        }
        mark(connection, id).await;
    }
}

impl NewFile {
    /// Adds the file as the newest version of a document, and returns its ID.
    pub async fn insert_version(&self, database: &Database, document: i64) -> i64 {
        let mut transaction = database.begin().await.unwrap();
        let id = self.write_version(&mut transaction, document).await;
        transaction.commit().await.unwrap();
        id
    }

    /// Like `insert_version`, in the transaction of the caller.
    pub async fn write_version(&self, connection: &mut Connection, document: i64) -> i64 {
        let id = next_id(connection).await;
        let is_document = || Expr::col(Alias::new("id")).eq(document);
        let update = Query::update()
            .table(Alias::new("depaper_documents"))
            .value(Alias::new("current_file_id"), id)
            .value(
                Alias::new("last_version_number"),
                Expr::col(Alias::new("last_version_number")).add(1),
            )
            .and_where(is_document())
            .take();
        connection.execute(&update).await.unwrap();
        let number = Query::select()
            .column(Alias::new("last_version_number"))
            .from(Alias::new("depaper_documents"))
            .and_where(is_document())
            .take();
        let (number,): (i32,) = connection.fetch_one(&number).await.unwrap();
        let added_at = 1_700_000_000_000_000 + i64::from(number);
        self.insert(connection, document, id, number, added_at)
            .await;
        mark(connection, document).await;
        id
    }

    async fn insert(
        &self,
        connection: &mut Connection,
        document: i64,
        id: i64,
        number: i32,
        added_at: i64,
    ) {
        let checksum = self.checksum.clone();
        let checksum = checksum.unwrap_or_else(|| format!("{id:064x}"));
        let original_name = self.original_name.as_deref();
        let archive_path = self.has_archive_file.then(|| format!("{id:07}.pdf"));
        let values = [
            ("id", id.into()),
            ("document_id", document.into()),
            ("version_number", number.into()),
            ("version_label", self.label.clone().into()),
            ("added_at", added_at.into()),
            ("mime_type", self.mime_type.as_str().into()),
            ("checksum", checksum.into()),
            ("page_count", self.page_count.into()),
            ("original_name", original_name.into()),
            ("original_name_fold", original_name.map(folded).into()),
            ("character_count", (self.text.chars().count() as i64).into()),
        ];
        let paths = [
            PathColumn::Original.values(None),
            PathColumn::Archive.values(archive_path.as_deref()),
        ];
        let paths = paths.into_iter().flatten();
        let paths = paths.map(|(column, value)| (column, value.into()));
        let values = values.into_iter().chain(paths);
        insert(connection, "depaper_document_files", values).await;
        let values = [
            ("file_id", id.into()),
            ("content", self.text.as_str().into()),
            ("content_fold", folded(&self.text).into()),
        ];
        insert(connection, "depaper_document_texts", values).await;
    }
}

/// Tells the search index about a change, like each function of Depaper.
pub async fn mark(connection: &mut Connection, document: i64) {
    let table = Alias::new("depaper_search_stamps");
    let old = Query::delete()
        .from_table(table)
        .and_where(Expr::col(Alias::new("document_id")).eq(document))
        .take();
    connection.execute(&old).await.unwrap();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let stamp = i64::try_from(now.as_micros()).unwrap();
    let values = [("document_id", document.into()), ("stamp", stamp.into())];
    insert(connection, "depaper_search_stamps", values).await;
}

/// Documents and versions share their numbers.
pub async fn next_id(connection: &mut Connection) -> i64 {
    let last = Alias::new("last_document_id");
    let table = Alias::new("depaper_installation");
    let update = Query::update()
        .table(table.clone())
        .value(last.clone(), Expr::col(last.clone()).add(1))
        .take();
    connection.execute(&update).await.unwrap();
    let read = Query::select().column(last).from(table).take();
    connection.fetch_one::<(i64,)>(&read).await.unwrap().0
}

/// Adds a row to any table.
pub async fn insert(
    connection: &mut Connection,
    table: &'static str,
    values: impl IntoIterator<Item = (&'static str, Expr)>,
) {
    let (columns, values): (Vec<_>, Vec<_>) = values.into_iter().unzip();
    let insert = Query::insert()
        .into_table(Alias::new(table))
        .columns(columns.into_iter().map(Alias::new))
        .values_panic(values)
        .take();
    connection.execute(&insert).await.unwrap();
}
