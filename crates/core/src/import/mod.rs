//! The import of files. Every new document comes through here, whatever brings
//! its file: an upload, a folder, a mail or a workflow.
//!
//! A source calls [`Imports::add`] with a file and with what it knows about the
//! document. That writes a task. The queue runs it later, perhaps after a
//! restart, and the result is one complete document or a failure with a reason.
//! `docs/imports.md` explains the rules and how to add a source.

mod area;
mod duplicate;
mod notes;
mod place;
mod values;
mod work;

use std::collections::{HashMap, HashSet};
use std::io;
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_processing::{Processing, Processor, Stop, is_accepted, processor};
use depaper_storage::MediaStore;
use depaper_tasks::{Bell, Limits, NewTask, Queue, Status, Trigger, add};
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore};

use crate::document::custom_field::read_fields;
use crate::{Access, Action, Actor, Archive, CustomValue, Error, Kind, Problems, Right};
use area::{Area, Incoming};
use place::Place;
pub use values::ImportValues;
use values::clean_name;

/// How many imports of one user can wait. Each has a file on the disk.
pub const MOST_WAITING: i64 = 10_000;

/// How many files one user can send at the same time. More of them wait. A
/// client that sends slowly keeps its place, and must not take those of others.
const INCOMING_OF_USER: usize = 20;

/// How many files are written or examined at the same time, so that uploads do
/// not take all threads.
const FILES_AT_ONCE: usize = 8;

/// How much of an incoming file is kept in memory before it goes to the disk.
const BLOCK: usize = 1 << 20;

/// What decides how files are imported.
#[derive(Clone, Debug)]
pub struct ImportSettings {
    pub processing: depaper_processing::Settings,
    /// For the date of a document that has no other one.
    pub time_zone: jiff::tz::TimeZone,
    /// Whether a file that the archive has already is refused and deleted.
    /// Otherwise it becomes a second document.
    pub deletes_duplicates: bool,
    /// The largest uploaded file, in bytes.
    pub largest_upload: Option<u64>,
    pub thumbnails: depaper_processing::ThumbnailSettings,
}

/// A file that becomes a document.
pub struct Import {
    pub file: ImportFile,
    /// The name of the file as the sender gave it.
    pub name: String,
    pub trigger: Trigger,
    pub values: ImportValues,
}

/// Where the file comes from, and by that whose it is.
pub enum ImportFile {
    /// Depaper has it already, see [`Imports::receive`]. It deletes its copy
    /// after a success, or when the archive has the same file and the settings
    /// refuse a second one. After every other failure it stays.
    Received(Received),
    /// A file of a user at this place, for example in the consumption folder.
    /// Depaper deletes it after a successful import. After a failure it stays.
    /// The path must be a text in UTF-8, and Depaper needs the right to delete
    /// the file.
    InPlace(PathBuf),
}

/// Imports files. Clones share one state.
#[derive(Clone)]
pub struct Imports(Arc<Inner>);

struct Inner {
    archive: Archive,
    media: MediaStore,
    area: Area,
    processing: Processing,
    settings: ImportSettings,
    bell: Bell,
    files: Semaphore,
    /// The places for incoming files, by the user.
    incoming: std::sync::Mutex<HashMap<i64, Arc<Semaphore>>>,
    tidying: Mutex<()>,
}

impl Imports {
    /// `data` is the folder of the server for its own files. The files that
    /// wait for their import are below it.
    pub fn new(
        archive: Archive,
        media: MediaStore,
        data: &Path,
        processing: Processing,
        settings: ImportSettings,
    ) -> Result<Self, Error> {
        Ok(Self(Arc::new(Inner {
            archive,
            media,
            area: Area::open(data)?,
            processing,
            settings,
            bell: Bell::default(),
            files: Semaphore::new(FILES_AT_ONCE),
            incoming: std::sync::Mutex::default(),
            tidying: Mutex::new(()),
        })))
    }

    /// The archive that gets the documents.
    pub fn archive(&self) -> &Archive {
        &self.0.archive
    }

    /// The folder that gets the files of the documents.
    pub fn media(&self) -> &MediaStore {
        &self.0.media
    }

    /// Opens the queue that does the imports. It first closes the records of
    /// servers that are gone, and looks at the files that they left.
    pub async fn queue(&self, limits: Limits) -> Result<Queue<Self>, Error> {
        let database = self.0.archive.database().clone();
        let queue = Queue::open(database, self.clone(), limits, self.0.bell.clone()).await?;
        self.clean_area().await?;
        Ok(queue)
    }

    /// Begins to receive a file. The caller writes the content into the result,
    /// and nothing remains if it stops before [`Imports::add`].
    pub async fn receive(&self, actor: &Actor) -> Result<Received, Error> {
        actor.require(Right::To(Action::Add, Kind::Document))?;
        let place = match actor.user_id() {
            Some(user) => Some(self.place_of(user).await),
            None => None,
        };
        let mut connection = self.0.archive.database().connection().await?;
        check_waiting(&mut connection, actor.user_id()).await?;
        drop(connection);
        let imports = self.clone();
        let file = self.with_files(move || imports.0.area.create()).await;
        Ok(Received {
            imports: self.clone(),
            file: Some(Box::new(file.map_err(|error| self.0.area.failure(error))?)),
            buffer: Vec::new(),
            _place: place,
        })
    }

    async fn place_of(&self, user: i64) -> OwnedSemaphorePermit {
        let places = {
            let mut incoming = self
                .0
                .incoming
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let new = || Arc::new(Semaphore::new(INCOMING_OF_USER));
            Arc::clone(incoming.entry(user).or_insert_with(new))
        };
        // Nobody closes it.
        places.acquire_owned().await.expect("the places are open")
    }

    /// Adds a file to the queue, and returns the number of its task. After
    /// that, the file is not lost when the server stops.
    ///
    /// The values must be right for this actor. Nobody waits for the answer to
    /// a file from a folder or a mail, so a file that Depaper cannot read
    /// becomes a task that fails. The answer to an upload is an error at once.
    pub async fn add(&self, actor: &Actor, import: Import) -> Result<String, Error> {
        actor.require(Right::To(Action::Add, Kind::Document))?;
        let Import {
            file,
            name,
            trigger,
            values,
        } = import;
        let name = clean_name(&name);
        let is_upload = matches!(trigger, Trigger::ApiUpload | Trigger::WebUi);
        let (place, path, mut received) = match file {
            ImportFile::InPlace(path) if path.to_str().is_none() => {
                let problem = "The path of the file is not a text in UTF-8.";
                return Err(Problems::one("document", problem).into());
            }
            ImportFile::InPlace(path) => (Place::Outside(path.clone()), path, None),
            ImportFile::Received(received) => {
                let file = received.finish().await?;
                let place = Place::Area(file.name().into());
                (place, file.path().to_owned(), Some(file))
            }
        };
        let media_type = self.media_type(&path).await;
        let media_type = match media_type {
            Ok(media_type) if is_upload && !is_possible(&media_type, &name) => {
                let problem = format!("Depaper cannot import files of the type {media_type}.");
                return Err(Problems::one("document", problem).into());
            }
            Ok(media_type) => media_type,
            Err(depaper_processing::Error::File(error)) if is_upload => {
                let problem = format!("The file cannot be imported: {error}.");
                return Err(Problems::one("document", problem).into());
            }
            Err(error) if is_upload => return Err(Error::Processing(error)),
            // The import finds the reason again, and the record has it then.
            Err(_) => "application/octet-stream".into(),
        };

        let mut transaction = self.0.archive.database().begin().await?;
        let values = checked(&mut transaction, actor, values).await?;
        check_waiting(&mut transaction, actor.user_id()).await?;
        let task = NewTask {
            kind: depaper_tasks::Kind::ConsumeFile,
            trigger,
            owner: values.owner_id,
            input: values.to_input(&name, &media_type),
            private_input: Some(place.to_json().to_string()),
        };
        let added = add(&mut transaction, &task).await?;
        // From here on, the task can be there: after an error, and also when
        // nobody waits for this function anymore. The next start removes a file
        // without a task.
        if let Some(file) = &mut received {
            file.leave();
        }
        transaction.commit().await?;
        if let Some(file) = received
            && let Err(error) = blocking(move || file.keep()).await
        {
            // The import finds the file also under its first name.
            tracing::warn!("cannot rename a file that waits for its import: {error}");
        }
        self.0.bell.ring();
        Ok(added.task_id)
    }

    async fn media_type(&self, file: &Path) -> Result<String, depaper_processing::Error> {
        let (imports, file) = (self.clone(), file.to_owned());
        self.with_files(move || imports.0.processing.media_type(&file, &Stop::new()))
            .await
    }

    /// Does work with files on another thread, when there is a place.
    async fn with_files<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static) -> T {
        // Nobody closes it.
        let _place = self.0.files.acquire().await;
        blocking(work).await
    }

    /// Removes what servers were receiving when they ended.
    async fn clean_area(&self) -> Result<(), Error> {
        let area = self.0.area.clone();
        let contents = blocking(move || area.contents()).await;
        let contents = contents.map_err(|error| self.0.area.failure(error))?;
        // The files come first: a task that is added in between has its file
        // locked.
        let needed = self.needed_files().await?;
        let finished = contents.finished.iter();
        let unknown = finished.filter(|(name, _)| !needed.contains(name));
        let (unknown, size) = unknown.fold((0, 0_u64), |(count, sum), (_, size)| {
            (count + 1, sum + size)
        });
        let area = self.0.area.clone();
        let removed = blocking(move || area.remove(contents, &needed)).await;
        if removed > 0 {
            tracing::info!("removed {removed} uploads that did not come to their end");
        }
        if unknown > 0 {
            tracing::warn!(
                "{unknown} files with {} MiB in {} wait for no import; their imports failed, or \
                 the database is older than they are; docs/imports.md explains what to do with them",
                size.div_ceil(1 << 20),
                self.0.area.folder().display()
            );
        }
        Ok(())
    }

    /// The names of the files that a task or a note needs.
    async fn needed_files(&self) -> Result<HashSet<String>, Error> {
        let mut connection = self.0.archive.database().connection().await?;
        let open = [Status::Pending, Status::Started].map(|status| status.name());
        let tasks = Query::select()
            .column(Alias::new("private_input"))
            .from(Alias::new("depaper_tasks"))
            .and_where(Expr::col(Alias::new("status")).is_in(open))
            .and_where(Expr::col(Alias::new("private_input")).is_not_null())
            .take();
        let tasks: Vec<(String,)> = connection.fetch_all(&tasks).await?;
        let places = tasks.iter().filter_map(|(place,)| Place::read(place));
        let places = places.chain(notes::sources(&mut connection).await?);
        Ok(places
            .filter_map(|place| match place {
                Place::Area(name) => Some(name),
                Place::Outside(_) => None,
            })
            .collect())
    }
}

/// Whether an upload can have this type. There is no import for office
/// files (#116) and for mails (#117) yet.
fn is_possible(media_type: &str, name: &str) -> bool {
    let processor = processor(media_type, false);
    is_accepted(media_type, name, false) && matches!(processor, None | Some(Processor::Depaper(_)))
}

/// One user cannot fill the queue for everybody.
async fn check_waiting(connection: &mut Connection, user: Option<i64>) -> Result<(), Error> {
    let Some(user) = user else { return Ok(()) };
    let id = Expr::col(Alias::new("id"));
    let waiting = Query::select()
        .expr(id.count())
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("owner_id")).eq(user))
        .and_where(Expr::col(Alias::new("status")).eq(Status::Pending.name()))
        .take();
    let (waiting,): (i64,) = connection.fetch_one(&waiting).await?;
    if waiting >= MOST_WAITING {
        return Err(Error::TooManyImports);
    }
    Ok(())
}

/// Checks the values for the actor, and gives those of custom fields the form
/// that the database keeps.
async fn checked(
    connection: &mut Connection,
    actor: &Actor,
    mut values: ImportValues,
) -> Result<ImportValues, Error> {
    let mut problems = Problems::default();
    let references = [
        (
            "correspondent",
            Kind::Correspondent,
            values.correspondent_id,
        ),
        ("document_type", Kind::DocumentType, values.document_type_id),
        ("storage_path", Kind::StoragePath, values.storage_path_id),
    ];
    for (field, kind, id) in references {
        let found = actor.check_references(connection, field, kind, &[], id.as_slice());
        problems.extend(found.await?);
    }
    let found = actor.check_references(connection, "tags", Kind::Tag, &[], &values.tags);
    problems.extend(found.await?);

    let ids: Vec<_> = values.custom_fields.iter().map(|(id, _)| *id).collect();
    let name = "custom_fields";
    let found = actor.check_references(connection, name, Kind::CustomField, &[], &ids);
    problems.extend(found.await?);
    let fields = read_fields(connection, &ids).await?;
    let mut linked = Vec::new();
    for (id, value) in &mut values.custom_fields {
        let Some(field) = fields.get(id) else {
            continue;
        };
        match field.read(value) {
            Err(problem) => problems.add(name, problem),
            Ok(read) => {
                *value = read.as_ref().map(CustomValue::json).unwrap_or_default();
                if let Some(CustomValue::Documents(documents)) = read {
                    linked.extend(documents);
                }
            }
        }
    }
    let found = actor.check_references(connection, name, Kind::Document, &[], &linked);
    problems.extend(found.await?);
    if !problems.is_empty() {
        return Err(problems.into());
    }
    if !linked.is_empty() {
        // A link appears in both documents.
        let change = Access::Change;
        actor
            .require_all(connection, change, Kind::Document, &linked)
            .await?;
    }
    Ok(values)
}

/// A file that arrives. It is on the disk, and disappears with this value.
pub struct Received {
    imports: Imports,
    /// Nothing while another thread writes, and after an error.
    file: Option<Box<Incoming>>,
    buffer: Vec<u8>,
    _place: Option<OwnedSemaphorePermit>,
}

impl Received {
    pub async fn write(&mut self, data: &[u8]) -> Result<(), Error> {
        let written = self.file.as_ref().map_or(0, |file| file.size());
        let size = written + (self.buffer.len() + data.len()) as u64;
        if let Some(limit) = self.imports.0.settings.largest_upload
            && size > limit
        {
            return Err(Error::TooLarge { limit });
        }
        self.buffer.extend_from_slice(data);
        if self.buffer.len() >= BLOCK {
            self.flush().await?;
        }
        Ok(())
    }

    fn take(&mut self) -> Result<Box<Incoming>, Error> {
        let file = self.file.take();
        file.ok_or_else(|| self.failure(io::Error::other("the file is incomplete")))
    }

    fn failure(&self, error: io::Error) -> Error {
        self.imports.0.area.failure(error)
    }

    async fn flush(&mut self) -> Result<(), Error> {
        let mut file = self.take()?;
        let mut buffer = std::mem::take(&mut self.buffer);
        let written = self.imports.with_files(move || {
            file.write(&buffer)?;
            buffer.clear();
            Ok((file, buffer))
        });
        let (file, buffer) = written.await.map_err(|error| self.failure(error))?;
        (self.file, self.buffer) = (Some(file), buffer);
        Ok(())
    }

    /// Makes the file survive the end of the server.
    async fn finish(mut self) -> Result<Box<Incoming>, Error> {
        self.flush().await?;
        let file = self.take()?;
        let finished = self.imports.with_files(move || {
            file.finish()?;
            Ok(file)
        });
        finished.await.map_err(|error| self.failure(error))
    }
}

/// Runs work that blocks on a thread for it.
pub(crate) async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result,
        Err(error) => match error.try_into_panic() {
            Ok(panic) => resume_unwind(panic),
            // The program ends, and this task with it.
            Err(_) => std::future::pending().await,
        },
    }
}
