//! Gives a version the result of a new reading: another text, another archive file
//! and another thumbnail. Everything else of the document stays, also the time of
//! its last change.

use depaper_database::sea_query::{Alias, Expr, ExprTrait, OnConflict, Query, Value as Column};
use depaper_database::{Connection, FromRow, PathColumn};
use depaper_storage::Folder;
use depaper_tasks::{Outcome, Running};
use serde_json::{Map, Value};

use super::change::{these, write_text};
use super::parts::{self, FILES};
use super::stored::{IDENTITIES, without_lost};
use crate::access::column;
use crate::history::{self, UPDATE};
use crate::label::lock_these;
use crate::live::Event;
use crate::object::Change;
use crate::trash::{NewFile, ReturnedName, coming_thumbnail, give_new_files};
use crate::{Error, Kind, Text, moves, search};

/// What a reading has found. The files are at their places already, apart from the
/// thumbnail, see [`give_new_files`].
#[derive(Debug)]
pub(crate) struct Renewed {
    pub document: i64,
    pub version: i64,
    /// Nothing if nobody has read the text.
    pub text: Option<String>,
    pub barcodes: Option<Vec<depaper_processing::PageCode>>,
    /// The one of the document when the reading began, if it was read.
    pub old_text: Option<String>,
    /// Nothing if nobody can tell.
    pub page_count: Option<i32>,
    pub archive: Option<NewFile>,
    pub thumbnail: Option<NewFile>,
}

/// What a try to write it did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Written {
    Done,
    /// The version is not the newest one of a document that is not in the trash. So
    /// nothing is written.
    NotCurrent,
    /// Somebody has written another text since the reading began. That one is newer, so
    /// nothing is written.
    Corrected,
    /// Somebody else has the task now.
    Lost,
}

/// The file that everybody gets for a document, unless the document is in the trash
/// or gone.
pub(crate) async fn current_version(
    connection: &mut Connection,
    document: i64,
) -> Result<Option<i64>, Error> {
    let current = Query::select()
        .expr(Kind::Document.column("current_file_id"))
        .from(Alias::new(Kind::Document.place().table))
        .and_where(Kind::Document.column("id").eq(document))
        .cond_where(Kind::Document.exists())
        .take();
    let current: Option<(i64,)> = connection.fetch_optional(&current).await?;
    Ok(current.map(|(id,)| id))
}

/// The text of a version, if it has one.
pub(crate) async fn text_of(
    connection: &mut Connection,
    version: i64,
) -> Result<Option<String>, Error> {
    let texts = parts::texts(connection, Text::All, &[version]).await?;
    Ok(texts.into_values().next())
}

#[derive(FromRow)]
struct Row {
    page_count: Option<i32>,
    archive_path: Option<String>,
    archive_checksum: Option<String>,
    lost_files: Option<String>,
}

impl Renewed {
    fn files(&self) -> Vec<NewFile> {
        let files = [&self.archive, &self.thumbnail];
        files.into_iter().flatten().cloned().collect()
    }

    /// Whether an earlier transaction has written these files, although its answer
    /// was lost.
    pub async fn is_written(&self, connection: &mut Connection) -> Result<bool, Error> {
        if let Some(new) = &self.archive {
            let row = row(connection, self.version).await?;
            return Ok(row.is_some_and(|row| row.archive_path.as_ref() == Some(&new.path)));
        }
        let Some(new) = &self.thumbnail else {
            return Ok(false);
        };
        let coming = coming_thumbnail(connection, self.version).await?;
        Ok(coming.is_some_and(|coming| coming.identity == new.identity.as_str()))
    }

    /// Writes everything in the transaction of the caller, together with the end of
    /// the task. The caller has the lock of the media folder.
    pub async fn write(
        &self,
        change: &mut Change<'_>,
        task: Option<(&Running, &Outcome)>,
    ) -> Result<Written, Error> {
        let Self {
            document, version, ..
        } = *self;
        lock_these(change.connection, &[document]).await?;
        if current_version(change.connection, document).await? != Some(version) {
            return Ok(Written::NotCurrent);
        }
        let old = match self.text {
            Some(_) => text_of(change.connection, version).await?,
            None => None,
        };
        if old != self.old_text {
            return Ok(Written::Corrected);
        }
        let row = row(change.connection, version).await?;
        let row = row.ok_or(Error::NotFound)?;
        let row_page_count = row.page_count;
        let more_names = match &self.archive {
            Some(_) => moves::give_up_archive(change.connection, document, version).await?,
            None => Vec::new(),
        };
        // The new file cannot have the name of the old one yet. If it does not get it
        // back in the end, the mark says that somebody has to look at the name.
        let returned = match (&self.archive, &row.archive_path) {
            (Some(new), Some(name)) => Some(ReturnedName {
                name: name.clone(),
                from: new.path.clone(),
                mark: moves::mark_first(change.connection, document).await?,
            }),
            _ => None,
        };
        let files = self.files();
        give_new_files(change.connection, version, &files, &more_names, returned).await?;

        let mut changes = Map::new();
        let mut has_new_text = false;
        if let Some(text) = &self.text
            && old.as_ref() != Some(text)
        {
            write_text(
                change.connection,
                version,
                old.is_some(),
                text.as_str().into(),
            )
            .await?;
            changes.insert("content".into(), pair(old.unwrap_or_default(), text));
            has_new_text = true;
        }
        if let Some(new) = &self.archive {
            self.write_archive(change.connection, &row, new).await?;
            if row.archive_checksum.as_ref() != Some(&new.checksum) {
                let old = row.archive_checksum.unwrap_or_else(|| "None".into());
                // Not its name: that can contain names which not every reader may see.
                changes.insert("archive_checksum".into(), pair(old, &new.checksum));
            }
        }
        if let Some(codes) = &self.barcodes {
            let delete = Query::delete()
                .from_table(Alias::new("depaper_document_barcodes"))
                .and_where(Expr::col(Alias::new("file_id")).eq(version))
                .take();
            change.connection.execute(&delete).await?;
            super::creation::write_barcodes(change.connection, version, codes).await?;
        }
        if let Some(count) = self.page_count {
            let update = Query::update()
                .table(Alias::new(FILES))
                .value(Alias::new("page_count"), count)
                .and_where(Expr::col(Alias::new("id")).eq(version))
                .take();
            change.connection.execute(&update).await?;
        }
        if !changes.is_empty() {
            history::record(change, UPDATE, document, version, &changes.into()).await?;
        }
        // The index also holds the barcodes of the current file.
        let has_new_count = self.page_count.is_some() && self.page_count != row_page_count;
        if has_new_text || has_new_count || self.barcodes.is_some() {
            let this = these(change.connection.system(), &[document]);
            search::update_later(change.connection, this).await?;
        }
        Event::documents_changed(change.connection, &[document]).await?;
        let Some((task, outcome)) = task else {
            return Ok(Written::Done);
        };
        match task.succeed(change.connection, outcome).await {
            Ok(()) => Ok(Written::Done),
            Err(depaper_tasks::Error::Lost) => Ok(Written::Lost),
            Err(depaper_tasks::Error::Database(error)) => Err(error.into()),
        }
    }

    async fn write_archive(
        &self,
        connection: &mut Connection,
        row: &Row,
        new: &NewFile,
    ) -> Result<(), Error> {
        let lost = without_lost(row.lost_files.as_deref(), Folder::ArchiveFiles);
        let paths = PathColumn::Archive.values(Some(&new.path));
        let others: [(&str, Column); 2] = [
            ("archive_checksum", new.checksum.as_str().into()),
            ("lost_files", lost.into()),
        ];
        let values = paths.into_iter().chain(others);
        let update = Query::update()
            .table(Alias::new(FILES))
            .values(values.map(|(name, value)| (Alias::new(name), Expr::val(value))))
            .and_where(Expr::col(Alias::new("id")).eq(self.version))
            .take();
        connection.execute(&update).await?;
        // The place in the old data was the one of the old file.
        let columns = ["file_id", "archive", "old_archive_path"].map(Alias::new);
        let again = OnConflict::column(columns[0].clone())
            .update_columns(columns[1..].iter().cloned())
            .to_owned();
        let known = Query::insert()
            .into_table(Alias::new(IDENTITIES))
            .columns(columns)
            .values_panic([
                self.version.into(),
                new.identity.as_str().into(),
                Option::<String>::None.into(),
            ])
            .on_conflict(again)
            .take();
        connection.execute(&known).await?;
        Ok(())
    }
}

/// The old and the new value in the form of the API.
fn pair(old: String, new: &str) -> Value {
    Value::Array(vec![old.into(), new.into()])
}

async fn row(connection: &mut Connection, version: i64) -> Result<Option<Row>, Error> {
    let columns = [
        "page_count",
        "archive_path",
        "archive_checksum",
        "lost_files",
    ];
    let row = Query::select()
        .exprs(columns.map(|name| column(FILES, name)))
        .from(Alias::new(FILES))
        .and_where(column(FILES, "id").eq(version))
        .take();
    Ok(connection.fetch_optional(&row).await?)
}
