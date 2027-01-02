//! The import of files. Every new document comes through here, whatever brings
//! its file: an upload, a folder, a mail or a workflow.
//!
//! A source calls [`Imports::add`] with a file and with what it knows about the
//! document, or [`FolderFiles::offer`] for a file in the folder of a user.
//! That writes a task. The queue runs it later, perhaps after a
//! restart, and the result is one complete document or a failure with a reason.
//! `docs/imports.md` explains the rules and how to add a source.

mod area;
mod copies;
mod dates;
mod duplicate;
mod folder;
mod made;
mod missing;
mod notes;
mod place;
mod places_by_id;
mod progress;
mod removals;
mod service;
mod shares;
mod target;
mod values;
mod work;
mod workflows;

use std::collections::HashSet;
use std::io;
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, counted};
use depaper_processing::{FileError, MailLayout, Processing, Stop, is_accepted, refusal};
use depaper_storage::{Apart, MediaStore};
use depaper_tasks::{
    Added, Jobs, Key, Kind as TaskKind, Limits, NewTask, Queue, Status, Trigger, add,
};
use depaper_texts::Text;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore};

pub(crate) use self::missing::texts as missing_texts;
use crate::document::custom_field::read_fields;
use crate::document::version;
use crate::pages::Assignment;
use crate::work::Works;
use crate::{
    Access, Action, Actor, Archive, CustomValue, Error, FileNames, Kind, OldFiles, Problems, Right,
};
pub use area::FOLDER as IMPORT_AREA;
use area::{Area, Sum};
pub(crate) use area::{Incoming, RESERVE, checksum};
pub use dates::PrintedDates;
pub(crate) use dates::day_of;
pub use folder::{FolderFiles, Known, Leftover, Offered};
pub(crate) use made::{MAIL, Made, MadeFile, OfMail, values_like};
pub(crate) use notes::{ExportNote, OwnFile, delete as delete_note, noted_places, write_unneeded};
pub use place::FolderFile;
use place::Place;
pub use places_by_id::PlacesById;
use removals::{Removals, Superfluous};
use shares::Shares;
pub use target::ImportTarget;
pub use values::ImportValues;
pub(crate) use values::{clean_name, stem};
pub(crate) use work::{about_pixels, is_about_the_name, outcome, read_file, tell_log};

/// How many imports of one user can wait. Each has a file on the disk.
pub const MOST_WAITING: i64 = 10_000;

/// How many files one user can send at the same time. More of them wait. A
/// client that sends slowly keeps its place, and must not take those of others.
const INCOMING_OF_USER: usize = 20;

/// How many files are written or examined at the same time, so that uploads do
/// not take all threads.
const FILES_AT_ONCE: usize = 8;

/// How many files of one user are searched for properties at the same time. The
/// server has only a few places for all, see [`Processing::properties`].
const PROPERTIES_OF_USER: usize = 1;

/// How many documents are searched for suggestions at the same time. A slow rule can take ten
/// seconds, and needs a process of its own.
const SEARCHES_AT_ONCE: usize = 4;

/// How long such a search waits for its place.
const LONGEST_WAIT: Duration = Duration::from_secs(20);

/// How much of an incoming file is kept in memory before it goes to the disk.
const BLOCK: usize = 1 << 20;

/// Only created after the administrator has enabled scripts locally.
#[derive(Clone)]
pub struct ImportScripts {
    pub before: Option<Result<PathBuf, &'static str>>,
    pub after: Option<Result<PathBuf, &'static str>>,
    pub environment: Vec<(String, std::ffi::OsString)>,
    pub scratch: PathBuf,
    pub base: String,
}

impl std::fmt::Debug for ImportScripts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportScripts")
            .field("before", &self.before.is_some())
            .field("after", &self.after.is_some())
            .finish_non_exhaustive()
    }
}

/// What decides how files are imported.
#[derive(Clone, Debug)]
pub struct ImportSettings {
    pub scripts: Option<ImportScripts>,
    /// A value that an administrator saved in the application configuration
    /// wins over the one here.
    pub processing: depaper_processing::Settings,
    /// The external service and network policy set by the administrator.
    pub remote_ocr: depaper_config::RemoteOcr,
    /// Applies to both addresses in the application configuration.
    pub allows_internal_model_servers: bool,
    /// More options for the text recognition, unless others are saved.
    pub arguments: depaper_processing::UserArguments,
    /// For the date of a document that has no other one, and for the times on
    /// the pages of a mail.
    pub time_zone: jiff::tz::TimeZone,
    /// Whether a file that the archive has already is refused and deleted.
    /// Otherwise it becomes a second document.
    pub deletes_duplicates: bool,
    /// The largest uploaded file, in bytes.
    pub largest_upload: Option<u64>,
    pub thumbnails: depaper_processing::ThumbnailSettings,
    /// Whether office files are imported.
    pub takes_office_files: bool,
    pub mail_layout: MailLayout,
    pub printed_dates: PrintedDates,
    pub names: FileNames,
    /// The processor time for the regular expression of one tag, correspondent, type or path.
    pub expression_time: Duration,
    /// It knows the folders of Depaper, so that no file from there is imported and
    /// deleted.
    pub apart: Arc<Apart>,
    /// Knows the names that an old installation uses. Without it, new files have
    /// their default names in an installation that has seen an old database.
    pub old_files: Option<OldFiles>,
}

/// A file that becomes a document, or a version of one.
pub struct Import {
    /// Depaper deletes its copy after a success, or when the archive has the
    /// same file and the settings refuse a second one. After every other failure
    /// it stays.
    pub file: Received,
    /// The name of the file as the sender gave it.
    pub name: String,
    pub trigger: Trigger,
    pub target: ImportTarget,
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
    files: Semaphore,
    logos: Arc<Semaphore>,
    properties: PlacesById,
    /// For the search in the text of a document, for each user and for all together.
    searches_of_user: PlacesById,
    searches: Semaphore,
    incoming: PlacesById,
    /// One place for each document that gets a new version, so that two versions
    /// do not plan the same number. Workers of one server share these places.
    /// Two servers find out in the last transaction.
    versions: PlacesById,
    tidying: Mutex<()>,
    looks: place::Looks,
    shares: Shares,
    /// The way to the workers that delete the files in the folders of users.
    superfluous: UnboundedSender<Superfluous>,
    /// The other end, until the queue begins.
    news: std::sync::Mutex<Option<UnboundedReceiver<Superfluous>>>,
}

impl Inner {
    /// Gives a file whose content is stored to the worker of its folder. The row says
    /// the same, so nothing is lost if nobody listens.
    fn hand_over(&self, place: &Place, checksum: &str) {
        if let Place::Folder(file) = place {
            let _ = self.superfluous.send(Superfluous {
                file: file.clone(),
                checksum: checksum.into(),
            });
        }
    }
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
        let (superfluous, news) = unbounded_channel();
        archive.templates().tell(processing.own_program().into());
        Ok(Self(Arc::new(Inner {
            archive,
            media,
            area: Area::open(data)?,
            processing,
            settings,
            files: Semaphore::new(FILES_AT_ONCE),
            logos: Arc::new(Semaphore::new(1)),
            properties: PlacesById::new(PROPERTIES_OF_USER),
            searches_of_user: PlacesById::new(1),
            searches: Semaphore::new(SEARCHES_AT_ONCE),
            incoming: PlacesById::new(INCOMING_OF_USER),
            versions: PlacesById::new(1),
            tidying: Mutex::new(()),
            looks: place::Looks::default(),
            shares: Shares::default(),
            superfluous,
            news: std::sync::Mutex::new(Some(news)),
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

    /// What makes certain that a folder of a user is no folder of Depaper.
    pub fn apart(&self) -> Arc<Apart> {
        Arc::clone(&self.0.settings.apart)
    }

    /// The way for the files of the consumption folder.
    pub fn folder_files(&self) -> FolderFiles {
        FolderFiles::new(self.0.archive.clone())
    }

    pub(crate) fn processing(&self) -> &Processing {
        &self.0.processing
    }

    /// The program that starts itself for templates and expressions.
    pub(crate) fn own_program(&self) -> &Path {
        self.0.processing.own_program()
    }

    pub(crate) fn settings(&self) -> &ImportSettings {
        &self.0.settings
    }

    /// Opens the queue that does the imports, the changes of many documents and
    /// the regular jobs. It first closes the records of servers that are gone,
    /// and looks at the files that they left.
    pub async fn queue(&self, limits: Limits, jobs: Jobs) -> Result<Queue<Works>, Error> {
        let database = self.0.archive.database().clone();
        let bell = self.0.archive.task_bell().clone();
        let queue = Queue::open(database, Works::new(self.clone()), jobs, limits, bell).await?;
        self.clean_area().await?;
        work::check_fronts(&self.0.archive, true).await?;
        let news = self.0.news.lock().ok().and_then(|mut news| news.take());
        if let Some(news) = news {
            let removals = Removals {
                archive: self.0.archive.clone(),
                media: self.0.media.clone(),
                apart: Arc::clone(&self.0.settings.apart),
                news,
            };
            // It ends together with the last user of this value.
            tokio::spawn(removals.run());
        }
        Ok(queue)
    }

    /// Starts a regular job now, and returns the number of its task. The record
    /// belongs to nobody, like those of the schedule.
    pub async fn start_job(&self, actor: &Actor, kind: TaskKind) -> Result<String, Error> {
        if !actor.is_superuser() {
            return Err(Error::Forbidden(Text::JobNeedsSuperuser));
        }
        let task = NewTask {
            kind,
            trigger: Trigger::Manual,
            owner: None,
            input: serde_json::Map::new(),
            private_input: None,
        };
        let mut transaction = self.0.archive.database().begin().await?;
        let added = add(&mut transaction, &task).await?;
        transaction.commit().await?;
        self.0.archive.task_bell().ring();
        Ok(added.task_id)
    }

    /// Begins to receive a file. The caller writes the content into the result,
    /// and nothing remains if it stops before [`Imports::add`].
    ///
    /// A client that sends a file again sends the key of the first time.
    /// `docs/imports.md` has the rules. Only users have keys.
    pub async fn receive(&self, actor: &Actor, key: Option<&str>) -> Result<Received, Error> {
        actor.require(Right::To(Action::Add, Kind::Document))?;
        let place = self.0.incoming.enter_as(actor).await;
        let key = key.zip(actor.user_id()).map(|(text, user)| Key {
            user,
            text: text.into(),
        });
        let mut connection = self.0.archive.database().connection().await?;
        let is_known = match &key {
            Some(key) => key.find(&mut connection).await?.is_some(),
            None => false,
        };
        let content = if is_known {
            // It needs no space on the disk and no place in the queue.
            Content::Known(Box::new(Sum::new()))
        } else {
            check_waiting(&mut connection, actor.user_id(), 1).await?;
            drop(connection);
            let imports = self.clone();
            let file = self.with_files(move || imports.0.area.create()).await;
            Content::New(Box::new(file.map_err(|error| self.0.area.failure(error))?))
        };
        Ok(Received {
            imports: self.clone(),
            content: Some(content),
            key,
            buffer: Vec::new(),
            _place: place,
        })
    }

    /// Adds a file to the queue, and returns the number of its task. After
    /// that, the file is not lost when the server stops.
    ///
    /// The values must be right for this actor. Nobody waits for the answer to
    /// a file from a mail, so a file that Depaper cannot read becomes a task that
    /// fails. The answer to an upload is an error at once.
    ///
    /// A file with a key that this user sent before adds nothing. The result is
    /// the newest task for the first file, or an error if the content is not
    /// the same.
    pub async fn add(&self, actor: &Actor, import: Import) -> Result<String, Error> {
        self.add_import(actor, import, None).await
    }

    /// Like [`Self::add`], but a version already names its destination document.
    /// A merge can have moved the file since the client chose that document.
    pub async fn add_for_document(&self, actor: &Actor, import: Import) -> Result<String, Error> {
        let expected = match &import.target {
            ImportTarget::Version { document, .. } => Some(*document),
            ImportTarget::Document(_) => None,
        };
        self.add_import(actor, import, expected).await
    }

    async fn add_import(
        &self,
        actor: &Actor,
        import: Import,
        expected: Option<i64>,
    ) -> Result<String, Error> {
        actor.require(Right::To(Action::Add, Kind::Document))?;
        let target = match import.target {
            ImportTarget::Version { document, label } => {
                let document = self.0.archive.document_for_version(actor, document).await?;
                if expected.is_some_and(|id| id != document) {
                    return Err(Error::NotFound);
                }
                ImportTarget::Version {
                    document,
                    label: version::checked_label(label.as_deref())?,
                }
            }
            target @ ImportTarget::Document(_) => target,
        };
        let mut received = import.file;
        let key = received.key.take();
        let content = received.finish().await?;
        let checksum = target.key_checksum(content.checksum());
        let sent = key.map(|key| Sent { key, checksum });
        let source = content.source();
        if let Some(sent) = &sent
            && let Some(task) = self.task_of(sent).await?
        {
            return Ok(task);
        }
        // Without a file, the task was there at the begin of this upload, and
        // somebody has deleted it in the meantime.
        let source = source.ok_or(Error::NotFound)?;
        let added = self.add_new(
            actor,
            source,
            sent.as_ref(),
            &import.name,
            import.trigger,
            target,
        );
        let (error, sent) = match (added.await, &sent) {
            (Err(error), Some(sent)) => (error, sent),
            (added, _) => return added,
        };
        // Another request with this key can be faster. The database refuses the
        // key a second time then, or something is not possible anymore. The
        // task is there, and this error has no meaning.
        match self.task_of(sent).await {
            Ok(Some(task)) => Ok(task),
            Err(error @ Error::OtherContent) => Err(error),
            _ => Err(error),
        }
    }

    /// The task for a file that came before with this key.
    async fn task_of(&self, sent: &Sent) -> Result<Option<String>, Error> {
        let mut connection = self.0.archive.database().connection().await?;
        match sent.key.find(&mut connection).await? {
            Some(known) if known.checksum == sent.checksum => Ok(Some(known.task_id)),
            Some(_) => Err(Error::OtherContent),
            None => Ok(None),
        }
    }

    async fn add_new(
        &self,
        actor: &Actor,
        source: Source,
        sent: Option<&Sent>,
        name: &str,
        trigger: Trigger,
        target: ImportTarget,
    ) -> Result<String, Error> {
        let Source {
            place,
            path,
            mut received,
        } = source;
        let name = clean_name(name);
        let is_upload = matches!(trigger, Trigger::ApiUpload | Trigger::WebUi);
        let media_type = self.media_type(&path, &name).await;
        let takes_office_files = self.0.settings.takes_office_files;
        let media_type = match media_type {
            Ok(media_type) => {
                if is_upload && !is_accepted(&media_type, &name, takes_office_files) {
                    let problem = match refusal(media_type) {
                        FileError::Unsupported { media_type } => {
                            Text::ImpossibleFileType { media_type }
                        }
                        error => Text::UnusableFile {
                            reason: error.to_string(),
                        },
                    };
                    return Err(Problems::one("document", problem).into());
                }
                media_type
            }
            Err(depaper_processing::Error::File(error)) if is_upload => {
                let problem = match error {
                    FileError::Empty => Text::EmptyFile,
                    FileError::OfficeNeedsPassword => Text::OfficeNeedsPassword,
                    error => Text::UnusableFile {
                        reason: error.to_string(),
                    },
                };
                return Err(Problems::one("document", problem).into());
            }
            Err(error) if is_upload => return Err(Error::Processing(error)),
            // The import finds the reason again, and the record has it then.
            Err(_) => "application/octet-stream".into(),
        };

        let mut transaction = self.0.archive.database().begin().await?;
        let file = Described {
            place,
            name,
            media_type,
            trigger,
        };
        let added = write_task(&mut transaction, actor, file, target).await?;
        if let Some(Sent { key, checksum }) = sent {
            key.store(&mut transaction, checksum, &added).await?;
        }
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
        self.0.archive.task_bell().ring();
        Ok(added.task_id)
    }

    pub(crate) async fn media_type(
        &self,
        file: &Path,
        name: &str,
    ) -> Result<String, depaper_processing::Error> {
        let (imports, file, name) = (self.clone(), file.to_owned(), name.to_owned());
        self.with_files(move || {
            let Inner {
                processing,
                settings,
                ..
            } = &*imports.0;
            processing.media_type(&file, &name, settings.takes_office_files, &Stop::new())
        })
        .await
    }

    pub(crate) async fn place_for_properties(&self, actor: &Actor) -> Option<OwnedSemaphorePermit> {
        self.0.properties.enter_as(actor).await
    }

    /// A place for the search in the text of one document. A user has one at a time.
    pub(crate) async fn place_for_search(&self, actor: &Actor) -> Result<impl Sized + '_, Error> {
        let places = async {
            let own = self.0.searches_of_user.enter_as(actor).await;
            // Nobody closes it.
            (own, self.0.searches.acquire().await.ok())
        };
        let places = tokio::time::timeout(LONGEST_WAIT, places);
        places.await.map_err(|_| Error::Crowded)
    }

    /// How the next document is read, with the saved configuration.
    pub(crate) async fn current_settings(&self) -> Result<depaper_processing::Settings, Error> {
        let saved = self.0.archive.saved_configuration().await?;
        let settings = &self.0.settings;
        Ok(
            match saved.over(&settings.processing, &settings.arguments) {
                Ok(effect) => effect.settings,
                // Only an import needs all of them.
                Err(_) => settings.processing.clone(),
            },
        )
    }

    /// Does work with files on another thread, when there is a place.
    pub(crate) async fn with_files<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> T {
        // Nobody closes it.
        let _place = self.0.files.acquire().await;
        blocking(work).await
    }

    pub(crate) async fn logo_place(&self) -> OwnedSemaphorePermit {
        self.0
            .logos
            .clone()
            .acquire_owned()
            .await
            .expect("the logo queue stays open")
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
            let removed = counted(removed, "unfinished upload");
            tracing::info!("removed {removed}");
        }
        if unknown > 0 {
            tracing::warn!(
                "no import waits for {} with {} MiB in {}; imports failed, or the database is older \
                 than the files; docs/imports.md explains what to do with them",
                counted(unknown, "file"),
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
        let made = tasks.iter();
        let made: Vec<_> = made
            .flat_map(|(text,)| Assignment::stored_files(text))
            .collect();
        let places = tasks.iter().filter_map(|(place,)| Place::read(place));
        let places = places.chain(notes::sources(&mut connection).await?);
        Ok(places
            .filter_map(|place| match place {
                Place::Area(name) => Some(name),
                Place::Folder(_) => None,
            })
            .chain(made)
            .collect())
    }
}

/// One user cannot fill the queue for everybody. `new` is the number of files
/// that a request adds.
pub(crate) async fn check_waiting(
    connection: &mut Connection,
    user: Option<i64>,
    new: usize,
) -> Result<(), Error> {
    let Some(user) = user else { return Ok(()) };
    let id = Expr::col(Alias::new("id"));
    let waiting = Query::select()
        .expr(id.count())
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("owner_id")).eq(user))
        .and_where(Expr::col(Alias::new("status")).eq(Status::Pending.name()))
        .take();
    let (waiting,): (i64,) = connection.fetch_one(&waiting).await?;
    if waiting.saturating_add_unsigned(new as u64) > MOST_WAITING {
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

/// A file that a client sent with a key.
struct Sent {
    key: Key,
    /// See [`ImportTarget::key_checksum`].
    checksum: String,
}

/// The file of an import that begins.
struct Source {
    place: Place,
    path: PathBuf,
    received: Option<Box<Incoming>>,
}

/// What the record of an import says about its file.
struct Described {
    place: Place,
    name: String,
    media_type: String,
    trigger: Trigger,
}

/// Checks the values of a new document, and adds the task of its import.
async fn write_task(
    connection: &mut Connection,
    actor: &Actor,
    file: Described,
    target: ImportTarget,
) -> Result<Added, Error> {
    let sender = actor.user_id();
    let (target, owner) = match target {
        ImportTarget::Document(values) => {
            let values = checked(connection, actor, *values).await?;
            let owner = values.owner_id;
            (values.into(), owner)
        }
        target @ ImportTarget::Version { .. } => (target, sender),
    };
    check_waiting(connection, sender, 1).await?;
    let task = NewTask {
        kind: TaskKind::ConsumeFile,
        trigger: file.trigger,
        owner,
        input: target.to_input(sender, &file),
        private_input: Some(target.to_private_input(&file.place).to_string()),
    };
    Ok(add(connection, &task).await?)
}

/// A file that arrives. It is on the disk, and disappears with this value.
pub struct Received {
    imports: Imports,
    /// Nothing while another thread writes, and after an error.
    content: Option<Content>,
    key: Option<Key>,
    buffer: Vec<u8>,
    _place: Option<OwnedSemaphorePermit>,
}

enum Content {
    New(Box<Incoming>),
    /// A file came before with this key. Only the checksum of this one matters.
    Known(Box<Sum>),
}

impl Content {
    fn size(&self) -> u64 {
        match self {
            Self::New(file) => file.size(),
            Self::Known(sum) => sum.size(),
        }
    }

    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        match self {
            Self::New(file) => file.write(data),
            Self::Known(sum) => {
                sum.add(data);
                Ok(())
            }
        }
    }

    fn checksum(&self) -> String {
        match self {
            Self::New(file) => file.checksum(),
            Self::Known(sum) => sum.checksum(),
        }
    }

    /// Nothing if there is no file.
    fn source(self) -> Option<Source> {
        let Self::New(file) = self else { return None };
        Some(Source {
            place: Place::Area(file.name().into()),
            path: file.path().to_owned(),
            received: Some(file),
        })
    }
}

impl Received {
    /// The bytes that have arrived.
    pub fn size(&self) -> u64 {
        self.content.as_ref().map_or(0, Content::size) + self.buffer.len() as u64
    }

    pub async fn write(&mut self, data: &[u8]) -> Result<(), Error> {
        let size = self.size() + data.len() as u64;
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

    fn take(&mut self) -> Result<Content, Error> {
        let content = self.content.take();
        content.ok_or_else(|| self.failure(io::Error::other("the file is incomplete")))
    }

    fn failure(&self, error: io::Error) -> Error {
        self.imports.0.area.failure(error)
    }

    async fn flush(&mut self) -> Result<(), Error> {
        let mut content = self.take()?;
        let mut buffer = std::mem::take(&mut self.buffer);
        let written = self.imports.with_files(move || {
            content.write(&buffer)?;
            buffer.clear();
            Ok((content, buffer))
        });
        let (content, buffer) = written.await.map_err(|error| self.failure(error))?;
        (self.content, self.buffer) = (Some(content), buffer);
        Ok(())
    }

    /// Makes the file survive the end of the server.
    async fn finish(mut self) -> Result<Content, Error> {
        self.flush().await?;
        let content = self.take()?;
        let finished = self.imports.with_files(move || {
            if let Content::New(file) = &content {
                file.finish()?;
            }
            Ok(content)
        });
        finished.await.map_err(|error| self.failure(error))
    }
}

/// Runs work that blocks on a thread for it. The log names the task there too.
pub(crate) async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let span = tracing::Span::current();
    match tokio::task::spawn_blocking(move || span.in_scope(work)).await {
        Ok(result) => result,
        Err(error) => match error.try_into_panic() {
            Ok(panic) => resume_unwind(panic),
            // The program ends, and this task with it.
            Err(_) => std::future::pending().await,
        },
    }
}
