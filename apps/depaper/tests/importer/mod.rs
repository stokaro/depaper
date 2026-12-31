//! An archive that imports files, without the web server. The tests are here
//! and not beside the import, because reading a document needs a program that
//! is its own child process.

#![allow(dead_code, reason = "not every test file needs everything")]

use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use depaper_core::{
    Actor, Archive, Document, DocumentDetails, Error, FileNames, FolderFile, Import,
    ImportSettings, ImportTarget, ImportValues, Imports, Offered, SharingDetails,
};
use depaper_processing::{Processing, Programs, ThumbnailSettings};
use depaper_storage::{Identity, MediaStore};
use depaper_tasks::{Jobs, Limits, Patience, Status, Trigger};
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::common::{Test, TestDatabase, check_lengths, check_path_keys};

pub struct Importer {
    pub test: Test,
    pub settings: ImportSettings,
    pub programs: Programs,
    pub at_once: usize,
    /// The time limit of a task.
    pub time: Duration,
    /// The time limit of an office file.
    pub office_time: Duration,
    /// With the folders of a server.
    pub folder: TempDir,
}

/// A queue at work. It ends with [`Working::stop`].
pub struct Working {
    pub imports: Imports,
    stop: oneshot::Sender<()>,
    queue: JoinHandle<()>,
}

/// What a client sees of a task.
#[derive(Clone, Debug)]
pub struct Record {
    pub status: String,
    pub trigger: String,
    pub owner: Option<i64>,
    pub result: Value,
    /// The text that a filter for results looks at.
    pub searched: Option<String>,
    pub private_input: Option<String>,
    pub attempt: i32,
}

/// Much shorter than for a real server, and longer than the time between two
/// signs of life.
pub const PATIENCE: Patience = Patience {
    own_lock: Duration::from_secs(5),
    other_lock: Duration::from_secs(7),
    stop: Duration::from_millis(500),
};

pub fn settings() -> ImportSettings {
    ImportSettings {
        processing: depaper_processing::Settings::default(),
        arguments: depaper_processing::UserArguments::default(),
        remote_ocr: Default::default(),
        allows_internal_model_servers: true,
        time_zone: depaper_config::TimeZone::UTC,
        deletes_duplicates: false,
        scripts: None,
        largest_upload: None,
        thumbnails: ThumbnailSettings::default(),
        takes_office_files: true,
        mail_layout: depaper_processing::MailLayout::default(),
        printed_dates: depaper_core::PrintedDates::default(),
        names: FileNames::default(),
        // The programs of the tests are not optimized, so they need much more of it.
        expression_time: Duration::from_secs(5),
        apart: Arc::default(),
        old_files: None,
    }
}

pub fn programs() -> Programs {
    Programs {
        own: env!("CARGO_BIN_EXE_depaper").into(),
        ..Programs::find()
    }
}

pub fn open(
    archive: Archive,
    folder: &Path,
    programs: &Programs,
    settings: &ImportSettings,
    office_time: Duration,
) -> Imports {
    let limits = depaper_processing::Limits {
        folder: folder.join("scratch"),
        office_time,
        ..Default::default()
    };
    Imports::new(
        archive,
        MediaStore::open(&folder.join("media")).unwrap(),
        &folder.join("data"),
        Processing::new(programs.clone(), limits),
        settings.clone(),
    )
    .unwrap()
}

impl Importer {
    pub async fn new(raw: TestDatabase) -> Self {
        let folder = tempfile::tempdir().unwrap();
        for name in ["data", "media", "scratch", "consume"] {
            fs::create_dir(folder.path().join(name)).unwrap();
        }
        Self {
            test: Test::new(raw).await,
            settings: settings(),
            programs: programs(),
            at_once: 1,
            time: Duration::from_secs(60),
            office_time: Duration::from_secs(60),
            folder,
        }
    }

    pub fn scripts(&mut self, before: Option<&str>, after: Option<&str>) {
        let script = |name, text| {
            let path = self.path(name);
            fs::write(&path, format!("#!/bin/sh\nset -eu\n{text}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            Ok(path)
        };
        self.settings.scripts = Some(depaper_core::ImportScripts {
            before: before.map(|body| script("before", body)),
            after: after.map(|body| script("after", body)),
            scratch: self.path("scratch"),
            base: String::new(),
            environment: vec![],
        });
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// The upload that a failed import has left. The record says where it is,
    /// and does not show the folders of the server.
    pub fn kept_file(&self, record: &Record) -> PathBuf {
        let message = record.message();
        let place = message.split_once("Depaper keeps the file as ");
        let place = place.and_then(|(_, rest)| rest.split_once(" in the data folder."));
        let (place, _) = place.unwrap_or_else(|| panic!("no place in {message:?}"));
        assert!(place.starts_with("depaper-imports/"), "{message}");
        self.path("data").join(place)
    }

    /// The files below a folder, without the ones for locks.
    pub fn files(&self, name: &str) -> Vec<String> {
        let mut found = Vec::new();
        collect(&self.path(name), "", &mut found);
        found.retain(|name| !name.ends_with(".lock"));
        found.sort();
        found
    }

    /// A file in the consumption folder.
    pub fn file(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.path("consume").join(name);
        fs::write(&path, content).unwrap();
        path
    }

    /// Runs a shell script before each program that reads a document. It can write
    /// everywhere. A script in the place of such a program can write only into the
    /// folder of its work.
    pub fn before_programs(&mut self, script: &str) {
        let own = self.programs.own.clone();
        let script = format!("{script}\nexec '{}' \"$@\"", own.display());
        self.programs.own = self.program("before", &script);
        self.programs.others.push(own);
    }

    /// A shell script that takes the place of a program.
    pub fn program(&self, name: &str, script: &str) -> PathBuf {
        let path = self.path(name);
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    pub fn imports(&self) -> Imports {
        let archive = self.test.archive.clone();
        let folder = self.folder.path();
        open(
            archive,
            folder,
            &self.programs,
            &self.settings,
            self.office_time,
        )
    }

    pub async fn start(&self) -> Working {
        let imports = self.imports();
        let limits = Limits {
            at_once: self.at_once,
            time: self.time,
            patience: PATIENCE,
        };
        let queue = imports.queue(limits, Jobs::default()).await.unwrap();
        let (stop, stopped) = oneshot::channel();
        let queue = tokio::spawn(queue.run(async {
            let _ = stopped.await;
        }));
        Working {
            imports,
            stop,
            queue,
        }
    }

    pub async fn record(&self, task: &str) -> Record {
        self.records()
            .await
            .into_iter()
            .find(|(id, _)| id == task)
            .unwrap()
            .1
    }

    pub async fn records(&self) -> Vec<(String, Record)> {
        use depaper_database::sea_query::{Alias, Order, Query};
        type Row = (
            String,
            String,
            String,
            Option<i64>,
            Option<String>,
            Option<String>,
            Option<String>,
            i32,
        );
        let columns = [
            "task_id",
            "status",
            "trigger_source",
            "owner_id",
            "result",
            "message_fold",
            "private_input",
            "attempt",
        ];
        let read = Query::select()
            .columns(columns.map(Alias::new))
            .from(Alias::new("depaper_tasks"))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        let rows: Vec<Row> = connection.fetch_all(&read).await.unwrap();
        let rows = rows.into_iter();
        rows.map(
            |(id, status, trigger, owner, result, searched, private_input, attempt)| {
                let result =
                    result.map_or(Value::Null, |text| serde_json::from_str(&text).unwrap());
                let record = Record {
                    status,
                    trigger,
                    owner,
                    result,
                    searched,
                    private_input,
                    attempt,
                };
                (id, record)
            },
        )
        .collect()
    }

    /// Waits for the end of a task, and returns its record.
    pub async fn end_of(&self, task: &str) -> Record {
        for _ in 0..600 {
            let record = self.record(task).await;
            if ![Status::Pending.name(), Status::Started.name()].contains(&&*record.status) {
                return record;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the task {task} has no end");
    }

    /// The attempts with a note about their files.
    pub async fn notes(&self) -> Vec<i64> {
        use depaper_database::sea_query::{Alias, Query};
        let read = Query::select()
            .column(Alias::new("task_id"))
            .from(Alias::new("depaper_unfinished_imports"))
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        let notes: Vec<(i64,)> = connection.fetch_all(&read).await.unwrap();
        notes.into_iter().map(|(task,)| task).collect()
    }

    /// Waits until the notes about files are done. They say nothing about a file in a
    /// folder of a user, see [`is_gone`].
    pub async fn is_tidy(&self) -> bool {
        check_path_keys(&self.test.database).await;
        assert_eq!(check_lengths(&self.test.database).await, 0);
        for _ in 0..100 {
            if self.notes().await.is_empty() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        false
    }

    pub async fn document(&self, actor: &Actor, id: i64) -> Document {
        let details = DocumentDetails::all();
        let found = self
            .test
            .archive
            .get_details(actor, id, SharingDetails::default(), details)
            .await;
        found.unwrap().object
    }

    /// The name and the content of an original.
    pub async fn original(&self, id: i64) -> (String, Vec<u8>) {
        let system = Actor::system();
        let stored = self.test.archive.stored_version(&system, id, Some(id));
        let name = stored.await.unwrap().shown_original();
        let path = self.path("media/documents/originals").join(&name);
        let content = fs::read(path).unwrap_or_else(|error| panic!("{name}: {error}"));
        (name, content)
    }

    pub async fn document_ids(&self) -> Vec<i64> {
        let system = Actor::system();
        let list = self
            .test
            .archive
            .list(&system, crate::common::everything::<Document>());
        list.await.unwrap().all_ids.unwrap()
    }
}

fn collect(folder: &Path, prefix: &str, found: &mut Vec<String>) {
    let entries = match fs::read_dir(folder) {
        // A running server removes empty folders.
        Err(error) if error.kind() == ErrorKind::NotFound && !prefix.is_empty() => return,
        entries => entries.unwrap(),
    };
    for entry in entries {
        let entry = entry.unwrap();
        let name = format!("{prefix}{}", entry.file_name().to_str().unwrap());
        if entry.file_type().unwrap().is_dir() {
            collect(&entry.path(), &format!("{name}/"), found);
        } else if entry.file_name() != ".depaper-archive" {
            // It only says that the folder belongs to the archive.
            found.push(name);
        }
    }
}

pub async fn upload(
    imports: &Imports,
    actor: &Actor,
    name: &str,
    content: &[u8],
    target: impl Into<ImportTarget>,
) -> Result<String, Error> {
    let mut received = imports.receive(actor, None).await?;
    for part in content.chunks(1000) {
        received.write(part).await?;
    }
    let import = Import {
        file: received,
        name: name.into(),
        trigger: Trigger::ApiUpload,
        target: target.into(),
    };
    imports.add(actor, import).await
}

/// So long, nobody has changed a file. Then it is imported also without an end.
pub const STILL: Duration = Duration::from_mins(5);

/// As the consumption folder does it.
pub async fn consume(imports: &Imports, path: &Path) -> String {
    let (files, file) = (imports.folder_files(), folder_file(path));
    let no_values = || async { Ok(ImportValues::default()) };
    let offered = files.offer(&file, no_values, true, STILL);
    match offered.await.unwrap() {
        Offered::Taken(task) => task,
        other => panic!("{path:?}: {other:?}"),
    }
}

/// Whether the file goes. The import does not wait for that.
pub async fn is_gone(path: &Path) -> bool {
    for _ in 0..1000 {
        if !path.exists() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

/// The file that is at this place now.
pub fn folder_file(path: &Path) -> FolderFile {
    file_at(path).unwrap()
}

pub fn file_at(path: &Path) -> io::Result<FolderFile> {
    Ok(FolderFile {
        folder: path.parent().unwrap().into(),
        name: path.file_name().unwrap().into(),
        identity: Identity::of(&fs::symlink_metadata(path)?),
    })
}

impl Record {
    pub fn message(&self) -> &str {
        self.result["error_message"].as_str().unwrap()
    }

    /// The failed import of a file in the consumption folder has left it there.
    pub fn stays_in_its_folder(&self) -> bool {
        self.message().ends_with("The file stays in its folder.")
    }
}

impl Working {
    pub async fn upload(
        &self,
        actor: &Actor,
        name: &str,
        content: &[u8],
        target: impl Into<ImportTarget>,
    ) -> Result<String, Error> {
        upload(&self.imports, actor, name, content, target).await
    }

    pub async fn consume(&self, path: &Path) -> String {
        consume(&self.imports, path).await
    }

    pub async fn stop(self) {
        let _ = self.stop.send(());
        self.queue.await.unwrap();
    }
}
