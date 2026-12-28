//! The queue makes the ZIP file of a bundle.
//!
//! The content goes into a file with a temporary name, without the lock of the media
//! folder. Then, under the lock, a note about the new name comes first, the file gets
//! the name, and one transaction gives it to the bundle and takes the note away. So
//! after a crash at any moment, the file belongs to its bundle or has a note.

use std::cmp;
use std::io::{self, Write};
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use depaper_archive::{ErrorCode, FileToPack, Job as ZipJob, Zip};
use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Func, Order as Direction, Query};
use depaper_storage::{Draft, Folder, LOCK_LIMIT, MediaLock, MediaStore, extension, free_space};
use depaper_tasks::{
    ATTEMPTS, Cause, Failure, Kind as TaskKind, Outcome, Running, Status, Task, Unfinished,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    BUNDLES, BundleStatus, Held, Job, MEMBERS, UNFINISHED, documents_of, hold, shown_members,
};
use crate::access::column;
use crate::document::holders::old_data;
use crate::document::parts::FILES;
use crate::document::stored::one_stored;
use crate::import::{RESERVE, blocking};
use crate::persistence::{GaveUp, Tries, persist};
use crate::trash::remove_bundle_files;
use crate::{
    Action, Actor, Archive, Error, FileCheck, Imports, Kind, LinkedFile, NotOpened, OldFiles,
    Right, StoredVersion, now, reasons,
};

const TRIES: Tries = Tries {
    refusals: 3,
    conflicts: 50,
};

/// How many bytes are written between two looks at the free space.
const LOOK: u64 = 16 << 20;

/// The part of a task that no client sees.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Assignment {
    bundle: i64,
    packing: i64,
}

impl Job {
    pub(super) fn to_json(self) -> String {
        let Self { bundle, packing } = self;
        serde_json::to_string(&Assignment { bundle, packing }).expect("it is JSON")
    }

    fn read(text: &str) -> Option<Self> {
        let Assignment { bundle, packing } = serde_json::from_str(text).ok()?;
        Some(Self { bundle, packing })
    }

    fn of(task: &Task) -> Option<Self> {
        Self::read(task.private_input.as_deref()?)
    }
}

/// The orders that a task still has.
pub(super) async fn open_jobs(connection: &mut Connection) -> Result<Vec<Job>, Error> {
    let status = [Status::Pending, Status::Started].map(Status::name);
    let jobs = Query::select()
        .column(Alias::new("private_input"))
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("status")).is_in(status))
        .and_where(Expr::col(Alias::new("kind")).eq(TaskKind::BuildShareLink.name()))
        .and_where(Expr::col(Alias::new("private_input")).is_not_null())
        .take();
    let jobs: Vec<(String,)> = connection.fetch_all(&jobs).await?;
    Ok(jobs.iter().filter_map(|(job,)| Job::read(job)).collect())
}

/// Why there is no ZIP file.
enum Trouble {
    /// The server stops, or the time is over.
    Stopped,
    /// There is a newer order, or the bundle is gone, or another server has the task.
    Overtaken,
    Failed(Failure),
}

impl From<GaveUp> for Trouble {
    fn from(end: GaveUp) -> Self {
        let GaveUp::Failed(error) = end else {
            return Self::Stopped;
        };
        tracing::error!("cannot pack a bundle: {}", reasons(&error));
        Self::Failed(Failure::new(
            "DatabaseError",
            "Depaper cannot write to its database. The log of the server has the reason.",
        ))
    }
}

fn refused<T>(kind: &str, message: impl Into<String>) -> Result<T, Trouble> {
    Err(Trouble::Failed(Failure::new(kind, message)))
}

/// The words for a problem with the disk. The log gets the problem, without the path:
/// it can have the address of the link in it.
fn disk_failure(bundle: i64, error: &depaper_storage::Error) -> Trouble {
    if error.is_full() {
        return no_space();
    }
    let reason = error.without_path();
    tracing::error!("cannot store the ZIP file of the bundle {bundle}: {reason}");
    Trouble::Failed(Failure::new(
        "StorageError",
        "Depaper cannot store the ZIP file. The log of the server has the reason.",
    ))
}

fn no_documents() -> Trouble {
    Trouble::Failed(Failure::new(
        "NoDocuments",
        "All documents of this link are gone or in the trash.",
    ))
}

fn no_space() -> Trouble {
    Trouble::Failed(Failure::new(
        "StorageFull",
        "The disk of the server has no space for this ZIP file.",
    ))
}

/// Where the ZIP file grows. It leaves space for the uploads and for the database.
struct Target {
    draft: Draft,
    /// How many bytes follow before the next look at the free space.
    left: u64,
    writer: ZipJob,
    full: Arc<AtomicBool>,
}

impl Write for Target {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.writer.is_canceled() {
            return Err(io::Error::other("the server stops"));
        }
        let length = data.len() as u64;
        if self.left < length {
            self.left = cmp::max(LOOK, length);
            let free = free_space(self.draft.folder()).map_err(io::Error::other)?;
            if free < RESERVE.saturating_add(self.left) {
                self.full.store(true, Ordering::Relaxed);
                return Err(io::ErrorKind::StorageFull.into());
            }
        }
        let written = self.draft.write(data).inspect_err(|error| {
            if matches!(
                error.kind(),
                io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
            ) {
                self.full.store(true, Ordering::Relaxed);
            }
        })?;
        self.left = self.left.saturating_sub(written as u64);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.draft.flush()
    }
}

/// A document and the exact version chosen when the worker starts.
type Member = (i64, i64);

async fn creator_for(
    connection: &mut Connection,
    bundle: &Held,
    members: &[Member],
) -> Result<Result<Actor, Trouble>, Error> {
    let actor = match bundle.owner_id {
        Some(id) => Actor::of_user(connection, id).await?,
        None => None,
    };
    let Some(actor) = actor else {
        return Ok(refused(
            "PermissionDenied",
            "The user who made this link has no active account anymore. Make a new link.",
        ));
    };
    let files: Vec<_> = members.iter().map(|&(_, file)| file).collect();
    let visible = documents_of(connection, &actor, &files).await?;
    if !actor.may(Right::To(Action::View, Kind::Document))
        || members
            .iter()
            .any(|(doc, file)| visible.get(file) != Some(doc))
    {
        return Ok(refused(
            "PermissionDenied",
            "The user who made this link cannot see all of its documents anymore. Review the documents and rebuild the ZIP.",
        ));
    }
    Ok(Ok(actor))
}

/// What the packing needs to know at its begin.
struct Begun {
    bundle: Held,
    creator: Actor,
    members: Vec<Member>,
}

struct Packing<'a> {
    archive: &'a Archive,
    media: &'a MediaStore,
    old_files: Option<&'a OldFiles>,
    task: &'a Running,
    job: Job,
    writer: ZipJob,
    full: Arc<AtomicBool>,
}

/// Does the work of a task. The success is in the transaction with the new file.
pub(crate) async fn run(imports: &Imports, task: Running) -> Result<Outcome, Unfinished> {
    let Some(job) = Job::of(&task) else {
        return Err(Failure::new(
            "InvalidInput",
            "This version of Depaper cannot read the task, perhaps because another version has \
             written it. Pack the documents again.",
        )
        .into());
    };
    let writer = ZipJob::new();
    let old_files = imports.settings().old_files.clone();
    let (archive, media) = (imports.archive(), imports.media());
    let packing = Packing {
        archive,
        media,
        old_files: old_files.as_ref(),
        task: &task,
        job,
        writer: writer.clone(),
        full: Arc::default(),
    };
    let mut work = pin!(packing.run());
    let end = tokio::select! {
        end = &mut work => end,
        () = task.stopped() => {
            writer.cancel();
            work.await
        }
    };
    let end = match end {
        Ok(()) | Err(Trouble::Overtaken) => Ok(Outcome::default()),
        Err(Trouble::Stopped) => return Err(Unfinished::Waits),
        Err(Trouble::Failed(failure)) => {
            // Anyone with permission to view tasks can read this task. A
            // reason that names a document belongs only on the bundle.
            let public = Failure::new(
                "PackingError",
                "Cannot pack the ZIP file. The bundle shows the reason.",
            );
            packing.fail(&failure, &public).await;
            Err(public.into())
        }
    };
    // The file of an order that was overtaken, or the one before this.
    remove_bundle_files(archive, media, old_files.as_ref()).await;
    end
}

impl Packing<'_> {
    async fn run(&self) -> Result<(), Trouble> {
        let work = "the ZIP file of a bundle";
        let begun = persist(self.archive, self.task, work, TRIES, || self.begin()).await??;
        let zip = self.write(&begun).await?;
        let bundle = self.job.bundle;
        let written = blocking(move || zip.finish().map(|(target, _)| target.draft));
        let not_finished = |error| self.not_written("finish the ZIP file of", &error);
        let draft = written.await.map_err(not_finished)?;
        // This takes long for a large file, so it is not the business of the lock.
        let draft = blocking(move || draft.sync().map(|()| draft)).await;
        let draft = draft.map_err(|error| disk_failure(bundle, &error))?;

        let checksum = draft.checksum();
        let lock = self.lock().await?;
        let name = persist(self.archive, self.task, work, TRIES, || {
            self.note_name(&lock, &begun.bundle.slug, &checksum)
        });
        let name = name.await?.map_err(|error| disk_failure(bundle, &error))?;
        let size = {
            let (lock, name) = (Arc::clone(&lock), name.clone());
            let kept = blocking(move || draft.keep(&lock, &name)).await;
            kept.map_err(|error| disk_failure(bundle, &error))?
        };
        persist(self.archive, self.task, work, TRIES, || {
            self.publish(&name, size, &checksum, &begun.members)
        })
        .await?
    }

    async fn lock(&self) -> Result<Arc<MediaLock>, Trouble> {
        let media = self.media.clone();
        let lock = blocking(move || media.lock(LOCK_LIMIT)).await;
        let lock = lock.map_err(|error| disk_failure(self.job.bundle, &error))?;
        Ok(Arc::new(lock))
    }

    /// Reads what belongs into the file, with the rights that the creator has now.
    async fn begin(&self) -> Result<Result<Begun, Trouble>, Error> {
        let mut transaction = self.archive.database().begin().await?;
        let connection = &mut *transaction;
        if !self.task.is_ours(connection).await? {
            return Ok(Err(Trouble::Overtaken));
        }
        let held = hold(connection, &[self.job.bundle]).await?;
        let is_this = |bundle: &Held| {
            bundle.packing == self.job.packing
                && matches!(
                    bundle.status,
                    BundleStatus::Pending | BundleStatus::Processing
                )
        };
        let Some(bundle) = held.into_iter().find(is_this) else {
            return Ok(Err(Trouble::Overtaken));
        };
        let members = shown_members()
            .expr(column(MEMBERS, "document_id"))
            .expr(Func::coalesce([
                column(MEMBERS, "file_id"),
                Kind::Document.column("current_file_id"),
            ]))
            .and_where(column(MEMBERS, "bundle_id").eq(bundle.id))
            .order_by(
                (Alias::new(MEMBERS), Alias::new("position")),
                Direction::Asc,
            )
            .take();
        let members: Vec<Member> = connection.fetch_all(&members).await?;
        if members.is_empty() {
            return Ok(Err(no_documents()));
        }
        let creator = match creator_for(connection, &bundle, &members).await? {
            Ok(creator) => creator,
            Err(error) => return Ok(Err(error)),
        };
        let status = Query::update()
            .table(Alias::new(BUNDLES))
            .value(Alias::new("status"), BundleStatus::Processing.name())
            .and_where(Expr::col(Alias::new("id")).eq(bundle.id))
            .take();
        connection.execute(&status).await?;
        transaction.commit().await?;
        Ok(Ok(Begun {
            bundle,
            creator,
            members,
        }))
    }

    async fn write(&self, begun: &Begun) -> Result<Zip<Target>, Trouble> {
        let lock = self.lock().await?;
        let draft = blocking(move || lock.begin(Folder::ShareLinkBundles)).await;
        let draft = draft.map_err(|error| disk_failure(self.job.bundle, &error))?;
        let target = Target {
            draft,
            left: 0,
            writer: self.writer.clone(),
            full: Arc::clone(&self.full),
        };
        let writer = self.writer.clone();
        let zip = blocking(move || Zip::bundle(target, &writer)).await;
        let not_begun = |error| self.not_written("begin the ZIP file of", &error);
        let mut zip = zip.map_err(not_begun)?;
        let takes_archive = begun.bundle.file_version != LinkedFile::Original.name();
        for member in &begun.members {
            if self.writer.is_canceled() {
                return Err(Trouble::Stopped);
            }
            let work = "a document of a bundle";
            let step = || self.version(&begun.creator, *member);
            let version = persist(self.archive, self.task, work, TRIES, step).await?;
            let Some(version) = version else {
                return refused(
                    "PermissionDenied",
                    "A selected version is no longer available. Review the documents and rebuild the ZIP.",
                );
            };
            let folder = match takes_archive && version.archive().is_some() {
                true => Folder::ArchiveFiles,
                false => Folder::Originals,
            };
            let file = self.open(&begun.creator, version, folder).await?;
            let document = member.0;
            let added = blocking(move || zip.add(file).map(|()| zip)).await;
            zip = added.map_err(|error| {
                self.not_written(&format!("pack the document {document} for"), &error)
            })?;
        }
        Ok(zip)
    }

    /// `step` stands before the words "the bundle" in the log.
    fn not_written(&self, step: &str, error: &ErrorCode) -> Trouble {
        if self.writer.is_canceled() {
            return Trouble::Stopped;
        }
        tracing::error!("cannot {step} the bundle {}: {error:?}", self.job.bundle);
        if self.full.load(Ordering::Relaxed) || *error == ErrorCode::InsufficientSpace {
            return no_space();
        }
        Trouble::Failed(Failure::new(
            "PackingError",
            "Depaper cannot pack the documents. The log of the server has the reason.",
        ))
    }

    async fn version(
        &self,
        creator: &Actor,
        (document, version): Member,
    ) -> Result<Option<StoredVersion>, Error> {
        let mut connection = self.archive.database().connection().await?;
        let this = Kind::Document
            .column("id")
            .eq(document)
            .and(Kind::Document.column("deleted_at").is_null())
            .and(column(FILES, "deleted_at").is_null())
            .and(column(FILES, "id").eq(version));
        match one_stored(&mut connection, creator, this).await {
            Ok(version) => Ok(Some(version)),
            Err(Error::NotFound) => Ok(None),
            Err(error) => Err(error),
        }
    }

    async fn open(
        &self,
        creator: &Actor,
        mut version: StoredVersion,
        folder: Folder,
    ) -> Result<FileToPack, Trouble> {
        let document = version.document_id;
        let opened = self
            .archive
            .open_version(creator, self.media, &mut version, folder)
            .await;
        let reason = match opened {
            Ok(opened) => {
                if let Err(error) = self
                    .archive
                    .note_check(&version, folder, &opened.check)
                    .await
                {
                    tracing::warn!("cannot note what a look at a file found: {error}");
                }
                if opened.check != FileCheck::Other {
                    let extension = match folder {
                        Folder::ArchiveFiles => ".pdf".into(),
                        _ => extension(&version.mime_type, false),
                    };
                    return Ok(FileToPack {
                        name: version.name_of(folder),
                        plain_name: format!("document-{document}{extension}"),
                        modified: opened.metadata.modified().ok(),
                        size: opened.metadata.len(),
                        file: opened.file,
                    });
                }
                "another file is at its place".into()
            }
            Err(NotOpened::Lost) => "its file is lost".into(),
            Err(NotOpened::Storage(error)) => reasons(&error),
            Err(NotOpened::Archive(error)) => reasons(&error),
        };
        tracing::error!(
            "cannot pack the document {document} for the bundle {}: {reason}",
            self.job.bundle
        );
        refused(
            "FileMissing",
            format!(
                "The file of the document {document} is missing, or it is not the right one. The \
                 log of the server has the details."
            ),
        )
    }

    /// Chooses the name of the new file, and writes down that it has to go. Only the
    /// transaction with the bundle takes the note away.
    async fn note_name(
        &self,
        lock: &Arc<MediaLock>,
        slug: &str,
        checksum: &str,
    ) -> Result<Result<String, depaper_storage::Error>, Error> {
        let database = self.archive.database();
        let mut connection = database.connection().await?;
        let noted = Query::select()
            .column(Alias::new("path"))
            .from(Alias::new(UNFINISHED))
            .take();
        let noted: Vec<(String,)> = connection.fetch_all(&noted).await?;
        let noted: Vec<_> = noted
            .into_iter()
            .map(|(path,)| path)
            .filter(|path| path.starts_with(slug))
            .collect();
        let has_old_data = connection.fetch_optional::<(i32,)>(&old_data()).await?;
        drop(connection);
        // The first name can be the one of a file of the old installation. It only knows
        // names without a number.
        let first = depaper_storage::bundle_name(slug);
        let is_free = match (has_old_data, self.old_files) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(_), Some(old_files)) => {
                let named = old_files.named(vec![(Folder::ShareLinkBundles, first)]);
                named.await.is_ok_and(|named| named.is_empty())
            }
        };
        let (from, count) = (u32::from(!is_free), noted.len() + 1);
        let (lock, slug) = (Arc::clone(lock), slug.to_owned());
        let names =
            blocking(move || lock.free_names(Folder::ShareLinkBundles, &slug, ".zip", from, count));
        let names = match names.await {
            Ok(names) => names,
            Err(error) => return Ok(Err(error)),
        };
        // One more than there are notes, so one of them has none.
        let mut names = names.into_iter().map(|(_, name)| name);
        let name = names
            .find(|name| !noted.contains(name))
            .expect("there is one more name than notes");
        let mut transaction = database.begin().await?;
        super::note_files(&mut transaction, [(name.clone(), checksum.to_owned())]).await?;
        transaction.commit().await?;
        Ok(Ok(name))
    }

    /// Gives the file to its bundle, together with the end of the task.
    async fn publish(
        &self,
        name: &str,
        size: u64,
        checksum: &str,
        members: &[Member],
    ) -> Result<Result<(), Trouble>, Error> {
        let mut transaction = self.archive.database().begin().await?;
        let connection = &mut *transaction;
        if !self.task.is_ours(connection).await? {
            // The answer to an earlier commit can be lost.
            let has_succeeded = self.task.has_succeeded(connection).await?;
            return Ok(match has_succeeded {
                true => Ok(()),
                false => Err(Trouble::Overtaken),
            });
        }
        // Match the lock order of permanent removal. No compressed file
        // becomes public on the strength of the rights checked at startup.
        let documents: Vec<_> = members.iter().map(|&(id, _)| id).collect();
        crate::label::lock_these(connection, &documents).await?;
        let held = hold(connection, &[self.job.bundle]).await?;
        let Some(bundle) = held.iter().find(|held| held.packing == self.job.packing) else {
            return Ok(Err(Trouble::Overtaken));
        };
        if let Err(error) = creator_for(connection, bundle, members).await? {
            return Ok(Err(error));
        }
        let files: Vec<_> = members.iter().map(|&(_, id)| id).collect();
        let size = i64::try_from(size).unwrap_or(i64::MAX);
        let ready = Query::update()
            .table(Alias::new(BUNDLES))
            .value(Alias::new("status"), BundleStatus::Ready.name())
            .value(Alias::new("file_path"), name)
            .value(Alias::new("file_checksum"), checksum)
            .value(Alias::new("packed_files"), json!(files).to_string())
            .value(Alias::new("size_bytes"), size)
            .value(Alias::new("built_at"), now())
            .and_where(Expr::col(Alias::new("id")).eq(self.job.bundle))
            .take();
        connection.execute(&ready).await?;
        let done = Query::delete()
            .from_table(Alias::new(UNFINISHED))
            .and_where(Expr::col(Alias::new("path")).eq(name))
            .take();
        connection.execute(&done).await?;
        match self.task.succeed(connection, &Outcome::default()).await {
            Ok(()) => {}
            Err(depaper_tasks::Error::Lost) => return Ok(Err(Trouble::Overtaken)),
            Err(depaper_tasks::Error::Database(error)) => return Err(error.into()),
        }
        transaction.commit().await?;
        Ok(Ok(()))
    }

    /// Writes the reason into the bundle, together with the end of the task. If that
    /// is not possible, the queue does it, see [`failed`].
    async fn fail(&self, failure: &Failure, public: &Failure) {
        let step = || async {
            let mut transaction = self.archive.database().begin().await?;
            if !self.task.is_ours(&mut transaction).await? {
                return Ok(());
            }
            note_failure(
                &mut transaction,
                self.job,
                failure.error_type(),
                failure.message(),
            )
            .await?;
            match self.task.fail(&mut transaction, public).await {
                Ok(()) => Ok(transaction.commit().await?),
                Err(depaper_tasks::Error::Lost) => Ok(()),
                Err(depaper_tasks::Error::Database(error)) => Err(error.into()),
            }
        };
        let work = "the failure of a bundle";
        if let Err(GaveUp::Failed(error)) =
            persist(self.archive, self.task, work, TRIES, step).await
        {
            tracing::error!("cannot write why a bundle failed: {}", reasons(&error));
        }
    }
}

/// An order that somebody has overtaken changes nothing.
async fn note_failure(
    connection: &mut Connection,
    job: Job,
    kind: &str,
    message: &str,
) -> Result<(), depaper_database::Error> {
    let error = json!({
        "bundle_id": job.bundle,
        "exception_type": kind,
        "message": message,
        "timestamp": jiff::Timestamp::now().to_string(),
    });
    let update = Query::update()
        .table(Alias::new(BUNDLES))
        .value(Alias::new("status"), BundleStatus::Failed.name())
        .value(Alias::new("last_error"), error.to_string())
        .and_where(Expr::col(Alias::new("id")).eq(job.bundle))
        .and_where(Expr::col(Alias::new("packing")).eq(job.packing))
        .take();
    connection.execute(&update).await?;
    Ok(())
}

/// The words when the queue ends the task.
pub(crate) fn explain(task: &Task, cause: Cause) -> Failure {
    let message = match cause {
        cause if cause.is_interruption() && task.starts_again() => cause.message(task),
        Cause::ServerEnded | Cause::DatabaseLost => format!(
            "The server ended {ATTEMPTS} times while it packed the documents, so it does not \
             start again."
        ),
        Cause::TimeLimit(_) | Cause::Defect => cause.message(task),
    };
    Failure::new(cause.error_type(), message)
}

/// The bundle has failed too, in the transaction with the end of the task.
pub(crate) async fn failed(
    connection: &mut Connection,
    task: &Task,
    words: &str,
) -> Result<(), depaper_database::Error> {
    match Job::of(task) {
        Some(job) => note_failure(connection, job, "Interrupted", words).await,
        None => Ok(()),
    }
}
