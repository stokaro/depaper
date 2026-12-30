//! No transaction, file lock or import permit spans an external call. The
//! program can read the stored version and update the document through HTTP.

use std::ffi::OsString;

use depaper_database::FromRow;
use depaper_database::sea_query::{Alias, ExprTrait, Order, Query};
use depaper_storage::Folder;
use depaper_tasks::{Failure, Outcome, Running};
use time::OffsetDateTime;
use time::macros::format_description;

use super::super::{ImportStep, Imports, Stop, blocking, failure, file_name, progress};
use super::Job;
use crate::access::column;
use crate::document::parts::{FILES, TAGS};
use crate::{Actor, Error, Location, StoredVersion};

const AFTER: &str = "PAPERLESS_POST_CONSUME_SCRIPT";
type Variables = Vec<(&'static str, OsString)>;

impl Imports {
    pub(in crate::import::work) fn has_after_script(&self) -> bool {
        self.0
            .settings
            .scripts
            .as_ref()
            .is_some_and(|s| s.after.is_some())
    }

    pub(in crate::import::work) async fn after_script(
        &self,
        task: &Running,
        id: i64,
        stop: &Stop,
    ) -> Result<Outcome, Failure> {
        let name = file_name(task);
        let failed = |reason: &str| {
            failure(
                "ConsumerError",
                &name,
                format!("The document was saved. {AFTER}: {reason}"),
            )
            .with("stored", true)
            .with("document_id", id)
        };
        let (step, end) = match self.run_after(task, id, stop).await {
            Ok(outcome) => (ImportStep::Finished, Ok(outcome)),
            Err((step, reason)) => (step, Err(failed(&reason))),
        };
        // A retry can repeat only the write. A timeout or the loss of this
        // worker leaves the committed document in place.
        let saved = self
            .persist(task, &name, || async {
                let mut transaction = self.0.archive.database().begin().await?;
                if !task.hold_for_step(&mut transaction).await? {
                    return Ok(false);
                }
                let people = progress::people(&mut transaction, task).await?;
                let written = match &end {
                    Ok(outcome) => task.succeed(&mut transaction, outcome).await,
                    Err(problem) => task.fail(&mut transaction, problem).await,
                };
                match written {
                    Err(depaper_tasks::Error::Lost) => return Ok(false),
                    Err(depaper_tasks::Error::Database(error)) => return Err(error.into()),
                    Ok(()) => {}
                }
                progress::end(&mut transaction, task, people, step, Some(id)).await?;
                transaction.commit().await?;
                self.0.archive.ring();
                Ok(true)
            })
            .await;
        if !matches!(saved, Ok(true)) {
            return Err(failed("the script result could not be confirmed"));
        }
        end
    }

    async fn run_after(
        &self,
        task: &Running,
        id: i64,
        stop: &Stop,
    ) -> Result<Outcome, (ImportStep, String)> {
        let missing = |message: &str| (ImportStep::PostConsumeScriptNotFound, message.to_owned());
        let problem = |message: &str| (ImportStep::PostConsumeScriptError, message.to_owned());
        let scripts = self
            .0
            .settings
            .scripts
            .as_ref()
            .ok_or_else(|| missing("not enabled"))?;
        let path = scripts
            .after
            .clone()
            .ok_or_else(|| missing("not set"))?
            .map_err(missing)?;
        let archive = &self.0.archive;
        if let Some(index) = archive.search_index()
            && !matches!(index.ready_for_script(archive).await, Ok(true))
        {
            return Err(problem("the search index is not ready"));
        }
        let variables = self
            .variables(id, &scripts.base)
            .await
            .map_err(|_| problem("cannot read the saved version"))?;
        let pending = async {
            let mut connection = archive.database().connection().await?;
            if !task.is_ours(&mut connection).await? || stop.is_stopped() {
                return Ok(None);
            }
            task.committed_import(&mut connection).await
        }
        .await;
        let outcome = pending
            .ok()
            .flatten()
            .ok_or_else(|| problem("the task was interrupted"))?;
        let Some((mut values, file)) = variables else {
            tracing::info!(
                document = id,
                "skipping the post-import script for a document in the trash"
            );
            return Ok(outcome);
        };
        let scripts = scripts.clone();
        let task_id = task.task_id.clone();
        let cancel = stop.clone();
        let media = self.0.media.clone();
        blocking(move || {
            let folder = depaper_processing::PrivateFolder::create(&scripts.scratch)
                .map_err(|_| "cannot prepare a working folder".to_owned())?;
            copies(&media, &file, folder.path(), &mut values, &cancel)?;
            let job = Job {
                setting: AFTER,
                path: &path,
                scripts: &scripts,
                task: &task_id,
                folder: folder.path(),
            };
            job.run(values, &cancel)
        })
        .await
        .map_err(|reason| problem(&reason))?;
        Ok(outcome)
    }

    async fn variables(
        &self,
        id: i64,
        base: &str,
    ) -> Result<Option<(Variables, StoredVersion)>, Error> {
        let archive = &self.0.archive;
        let file = archive
            .stored_version(&Actor::system(), id, Some(id))
            .await?;
        let mut connection = archive.database().connection().await?;
        let details = Details::read(&mut connection, &file).await?;
        // A workflow can put a new document directly in the trash. The
        // import succeeded, but the file is no longer for distribution.
        if details.deleted_at.is_some() {
            return Ok(None);
        }
        let tags = tags(&mut connection, file.document_id).await?;
        drop(connection);
        let url = format!("{base}/api/documents/{id}");
        let fields = vec![
            ("DOCUMENT_ID", id.to_string().into()),
            ("DOCUMENT_FILE_NAME", file.name_of(Folder::Originals).into()),
            (
                "DOCUMENT_ORIGINAL_FILENAME",
                optional(details.original_name),
            ),
            ("DOCUMENT_CREATED", details.created.to_string().into()),
            ("DOCUMENT_MODIFIED", timestamp(file.modified_at)?),
            ("DOCUMENT_ADDED", timestamp(details.added_at)?),
            ("DOCUMENT_TYPE", optional(details.kind)),
            ("DOCUMENT_CORRESPONDENT", optional(details.correspondent)),
            ("DOCUMENT_TAGS", tags.into()),
            (
                "DOCUMENT_OWNER",
                details.username.unwrap_or_default().into(),
            ),
            ("DOCUMENT_DOWNLOAD_URL", format!("{url}/download/").into()),
            ("DOCUMENT_THUMBNAIL_URL", format!("{url}/thumb/").into()),
        ];
        Ok(Some((fields, file)))
    }
}

/// A script may write to any path that it receives. Give it a snapshot
/// of each file. Keep the final name and a separate directory for each kind.
fn copies(
    media: &depaper_storage::MediaStore,
    file: &StoredVersion,
    folder: &std::path::Path,
    fields: &mut Variables,
    stop: &Stop,
) -> Result<(), String> {
    let unavailable = "cannot verify the stored file";
    let copy = |location, checksum: Option<&str>| -> Result<OsString, String> {
        let Location::At(kind, name) = location else {
            return Err(unavailable.into());
        };
        let input = media.open_file(kind, &name).map_err(|_| unavailable)?;
        let leaf = std::path::Path::new(&name).file_name().ok_or(unavailable)?;
        let directory = folder.join(kind.path());
        std::fs::create_dir_all(&directory).map_err(super::cannot_copy)?;
        let path = directory.join(leaf);
        super::copy_checked(input, &path, checksum.ok_or(unavailable)?, stop)
            .map_err(super::cannot_copy)?;
        Ok(path.into_os_string())
    };
    fields.push((
        "DOCUMENT_SOURCE_PATH",
        copy(file.original(), Some(&file.checksum))?,
    ));
    fields.push((
        "DOCUMENT_THUMBNAIL_PATH",
        copy(file.thumbnail(), file.thumbnail_checksum())?,
    ));
    let archive = match file.archive() {
        Some(location) => copy(location, file.archive_checksum.as_deref())?,
        None => "None".into(),
    };
    fields.push(("DOCUMENT_ARCHIVE_PATH", archive));
    Ok(())
}

fn optional(value: Option<String>) -> OsString {
    value.map_or_else(|| "None".into(), OsString::from)
}

fn timestamp(micros: i64) -> Result<OsString, Error> {
    let time = OffsetDateTime::from_unix_timestamp_nanos(i128::from(micros) * 1000)
        .map_err(|_| Error::NotFound)?;
    let format = format_description!(
        "[year]-[month]-[day] [hour]:[minute]:[second].[subsecond digits:6]+00:00"
    );
    time.format(format)
        .map(OsString::from)
        .map_err(|_| Error::NotFound)
}

#[derive(FromRow)]
struct Details {
    created: crate::Date,
    added_at: i64,
    deleted_at: Option<i64>,
    original_name: Option<String>,
    username: Option<String>,
    correspondent: Option<String>,
    kind: Option<String>,
}

impl Details {
    async fn read(
        connection: &mut depaper_database::Connection,
        file: &StoredVersion,
    ) -> Result<Self, Error> {
        const DOCS: &str = "depaper_documents";
        let mut query = Query::select()
            .from(Alias::new(DOCS))
            .exprs(["created", "added_at", "deleted_at"].map(|key| column(DOCS, key)))
            .inner_join(
                Alias::new(FILES),
                column(DOCS, "id").equals((Alias::new(FILES), Alias::new("document_id"))),
            )
            .expr(column(FILES, "original_name"))
            .and_where(column(FILES, "id").eq(file.id))
            .and_where(column(DOCS, "id").eq(file.document_id))
            .and_where(column(DOCS, "modified_at").eq(file.modified_at))
            .and_where(column(FILES, "deleted_at").is_null())
            .take();
        for (key, table, field, name) in [
            ("owner_id", "depaper_users", "username", "username"),
            (
                "correspondent_id",
                "depaper_correspondents",
                "name",
                "correspondent",
            ),
            ("document_type_id", "depaper_document_types", "name", "kind"),
        ] {
            query
                .left_join(
                    Alias::new(table),
                    column(DOCS, key).equals((Alias::new(table), Alias::new("id"))),
                )
                .expr_as(column(table, field), Alias::new(name));
        }
        Ok(connection.fetch_one(&query).await?)
    }
}

async fn tags(
    connection: &mut depaper_database::Connection,
    document: i64,
) -> Result<String, Error> {
    const LABELS: &str = "depaper_tags";
    let query = Query::select()
        .from(Alias::new(TAGS))
        .inner_join(
            Alias::new(LABELS),
            column(TAGS, "tag_id").equals((Alias::new(LABELS), Alias::new("id"))),
        )
        .expr(column(LABELS, "name"))
        .and_where(column(TAGS, "document_id").eq(document))
        .order_by_expr(column(LABELS, "name_sort"), Order::Asc)
        .order_by_expr(column(LABELS, "id"), Order::Asc)
        .take();
    let rows: Vec<(String,)> = connection.fetch_all(&query).await?;
    Ok(rows
        .into_iter()
        .map(|(name,)| name)
        .collect::<Vec<_>>()
        .join(","))
}
