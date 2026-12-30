//! Operations on many documents as the server does them: the request, and then
//! its task in the queue.
#![allow(dead_code, reason = "not every test file needs everything")]

use std::sync::Arc;
use std::time::Duration;

use depaper_core::{
    Actor, BulkAction, BulkEdit, BulkInput, DocumentSelection, Error, FileNames, ImportSettings,
    Imports, Trigger, User, UserInput, VersionMerge,
};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_processing::{Processing, Programs, ThumbnailSettings};
use depaper_storage::MediaStore;
use depaper_tasks::{Jobs, Limits, Patience};
use tokio::sync::oneshot;
use tokio::time::sleep;

use crate::common::Test;

/// A user with all rights. The operations need an account, so `Test::system`
/// cannot start them.
pub async fn administrator(test: &Test) -> Actor {
    let (user, _) = test.user("many-administrator", &[]).await;
    let superuser = UserInput {
        is_superuser: Some(true),
        ..Default::default()
    };
    test.change::<User>(user, superuser).await;
    test.actor(user).await
}

/// The outer error refuses the request. The inner one has the words of a task
/// that failed.
pub async fn change_documents(
    test: &Test,
    actor: &Actor,
    documents: &[i64],
    input: &BulkInput,
) -> Result<Result<(), String>, Error> {
    let edit = BulkEdit {
        method: "test",
        action: BulkAction::Change(Box::new(input.clone())),
        trigger: Trigger::ApiUpload,
    };
    let selection = DocumentSelection::Ids(documents.into());
    let start = async |_: &Imports| {
        let archive = &test.archive;
        archive.start_bulk_edit(actor, &selection, &edit).await
    };
    run(test, start).await
}

/// The others become versions of the first one.
pub async fn join_documents(
    test: &Test,
    actor: &Actor,
    root: i64,
    others: &[i64],
    label: Option<&str>,
) -> Result<Result<(), String>, Error> {
    let merge = VersionMerge {
        documents: [&[root], others].concat(),
        root,
        label: label.map(String::from),
        trigger: Trigger::ApiUpload,
    };
    run(test, async |imports: &Imports| {
        imports.start_version_merge(actor, &merge).await
    })
    .await
}

/// Starts an operation, and runs its task. The outer error refuses the request.
/// The inner one has the words of a task that failed.
async fn run(
    test: &Test,
    start: impl AsyncFnOnce(&Imports) -> Result<String, Error>,
) -> Result<Result<(), String>, Error> {
    let folder = tempfile::tempdir().unwrap();
    let limits = Limits {
        at_once: 1,
        time: Duration::from_mins(1),
        patience: Patience {
            own_lock: Duration::from_secs(5),
            other_lock: Duration::from_secs(7),
            stop: Duration::from_millis(500),
        },
    };
    let imports = imports(test, folder.path());
    let task = start(&imports).await?;
    let queue = imports.queue(limits, Jobs::default()).await.unwrap();
    let (stop, stopped) = oneshot::channel();
    let end = async {
        let end = end_of(test, &task).await;
        let _ = stop.send(());
        end
    };
    let ((), end) = tokio::join!(queue.run(async { drop(stopped.await) }), end);
    Ok(end)
}

/// These tests import no file.
pub fn imports(test: &Test, folder: &std::path::Path) -> Imports {
    let media = folder.join("media");
    std::fs::create_dir(&media).unwrap();
    let limits = depaper_processing::Limits {
        folder: folder.join("scratch"),
        ..Default::default()
    };
    let settings = ImportSettings {
        processing: depaper_processing::Settings::default(),
        arguments: depaper_processing::UserArguments::default(),
        remote_ocr: Default::default(),
        allows_internal_model_servers: true,
        time_zone: jiff::tz::TimeZone::UTC,
        deletes_duplicates: false,
        scripts: None,
        largest_upload: None,
        thumbnails: ThumbnailSettings::default(),
        takes_office_files: true,
        mail_layout: depaper_processing::MailLayout::default(),
        printed_dates: depaper_core::PrintedDates::default(),
        names: FileNames::default(),
        expression_time: std::time::Duration::from_millis(100),
        apart: Arc::default(),
        old_files: None,
    };
    Imports::new(
        test.archive.clone(),
        MediaStore::open(&media).unwrap(),
        folder,
        Processing::new(Programs::find(), limits),
        settings,
    )
    .unwrap()
}

async fn end_of(test: &Test, task: &str) -> Result<(), String> {
    let record = Query::select()
        .columns(["status", "result"].map(Alias::new))
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("task_id")).eq(task))
        .take();
    for _ in 0..3000 {
        let mut connection = test.database.connection().await.unwrap();
        let (status, result): (String, Option<String>) =
            connection.fetch_one(&record).await.unwrap();
        drop(connection);
        match &*status {
            "success" => return Ok(()),
            "failure" => return Err(result.unwrap()),
            _ => sleep(Duration::from_millis(10)).await,
        }
    }
    panic!("the task {task} has no end");
}
