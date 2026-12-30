//! `GET /api/status/`: how the server is. Administrators look at it, and programs that watch
//! the server ask for it.

use axum::Json;
use depaper_core::{
    DAYS_OF_TASKS, FolderHealth, FolderName, Health, LastRun, SearchStatus, SystemStatus,
};
use rustix::system::uname;
use schemars::JsonSchema;
use serde::Serialize;

use crate::Installation;
use crate::api::{Call, Endpoint, Failure, Permission, REFERENCE_VERSION};
use crate::texts::Text;

/// How the server was installed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(rename = "SystemInstallType")]
pub enum InstallType {
    #[default]
    BareMetal,
    Docker,
    Kubernetes,
}

/// How a part of the server is. With `WARNING`, somebody should look at it. With `ERROR`, it
/// does not work. With `DISABLED`, this server does not have it
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
#[schemars(rename = "SystemState")]
enum State {
    Ok,
    Warning,
    Error,
    Disabled,
}

/// The state of the server and its parts. Each state other than `OK` has a
/// sentence with the reason
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SystemStatus")]
struct StatusJson {
    /// The version of paperless-ngx whose API this server follows
    pngx_version: &'static str,
    /// The version of Depaper
    depaper_version: &'static str,
    server_os: String,
    install_type: InstallType,
    storage: StorageJson,
    database: DatabaseJson,
    tasks: TasksJson,
    depaper: OwnJson,
}

/// The disk with the files of the documents, in bytes. Null if it does not answer
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SystemStorage")]
struct StorageJson {
    total: Option<u64>,
    available: Option<u64>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SystemDatabase")]
struct DatabaseJson {
    /// `postgresql`, `mysql` or `sqlite`
    r#type: &'static str,
    /// The name of the database or the SQLite file, without its directory
    url: String,
    status: State,
    error: Option<String>,
    migration_status: MigrationsJson,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SystemMigrations")]
struct MigrationsJson {
    latest_migration: &'static str,
    /// Always empty. The server does not start before it has applied all of them
    unapplied_migrations: Vec<String>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SystemTasks")]
struct TasksJson {
    /// Always empty. Depaper needs no message broker, its queue is in the database
    redis_url: &'static str,
    redis_status: State,
    redis_error: Option<String>,
    /// The queue of this server
    celery_status: State,
    /// Always empty
    celery_url: &'static str,
    celery_error: Option<String>,
    index_status: State,
    index_last_modified: Option<String>,
    index_error: Option<String>,
    classifier_status: State,
    /// The last training that has succeeded. The server only learns when something is new, so
    /// an old time is no problem
    classifier_last_trained: Option<String>,
    classifier_error: Option<String>,
    sanity_check_status: State,
    sanity_check_last_run: Option<String>,
    sanity_check_error: Option<String>,
    llmindex_status: State,
    llmindex_last_modified: Option<String>,
    llmindex_error: Option<String>,
    summary: SummaryJson,
}

/// The tasks of the last days
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SystemTaskSummary")]
struct SummaryJson {
    days: i64,
    total_count: u64,
    pending_count: u64,
    success_count: u64,
    failure_count: u64,
}

/// What only Depaper has
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SystemOfDepaper")]
struct OwnJson {
    mail: MailJson,
    imports: ImportsJson,
    folders: Vec<FolderJson>,
    /// The programs that are missing
    programs: Vec<ProgramJson>,
}

/// The regular fetch of mails
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SystemMail")]
struct MailJson {
    status: State,
    last_run: Option<String>,
    error: Option<String>,
}

/// The files that wait for their import
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SystemImports")]
struct ImportsJson {
    status: State,
    error: Option<String>,
    waiting: u64,
    /// When the oldest one came
    waiting_since: Option<String>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SystemFolder")]
struct FolderJson {
    /// `data`, `media`, `scratch` or `consumption`
    name: &'static str,
    status: State,
    error: Option<String>,
    /// The size of its disk in bytes
    total: Option<u64>,
    available: Option<u64>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "SystemProgram")]
struct ProgramJson {
    name: &'static str,
    status: State,
    error: Option<String>,
}

pub(super) fn endpoint() -> Endpoint<Call> {
    Endpoint::new("status/", Permission::Watching).get("retrieve", read)
}

async fn read(call: Call) -> Result<Json<StatusJson>, Failure> {
    let state = &call.request.state;
    let status = state.watch.status().await;
    let installation = &state.settings.installation;
    Ok(Json(StatusJson {
        pngx_version: REFERENCE_VERSION,
        depaper_version: env!("CARGO_PKG_VERSION"),
        server_os: server_os(),
        install_type: installation.install_type,
        storage: storage(&status),
        database: database(installation, &status, &call),
        tasks: tasks(&status, &call, state.archive.embedding_status().await),
        depaper: own(&status, &call),
    }))
}

/// For example `Linux-6.12.0-x86_64`. The name of the computer is not a part of it.
fn server_os() -> String {
    let system = uname();
    let parts = [system.sysname(), system.release(), system.machine()];
    parts.map(|part| part.to_string_lossy()).join("-")
}

fn storage(status: &SystemStatus) -> StorageJson {
    let media = status
        .folders
        .iter()
        .find(|folder| folder.name == FolderName::Media);
    let space = media.and_then(|folder| folder.space);
    StorageJson {
        total: space.map(|space| space.total),
        available: space.map(|space| space.free),
    }
}

fn database(installation: &Installation, status: &SystemStatus, call: &Call) -> DatabaseJson {
    let (state, error) = words(&status.database, call);
    DatabaseJson {
        r#type: installation.database_type,
        url: installation.database.clone(),
        status: state,
        error,
        migration_status: MigrationsJson {
            latest_migration: installation.latest_migration,
            unapplied_migrations: Vec::new(),
        },
    }
}

fn tasks(status: &SystemStatus, call: &Call, model: depaper_core::IndexHealth) -> TasksJson {
    use depaper_core::IndexHealth;
    let (llmindex_status, time, problem) = match model {
        IndexHealth::Disabled => (State::Disabled, None, Some(Text::StatusNoAi)),
        IndexHealth::Waiting => (State::Warning, None, Some(Text::StatusModelWaiting)),
        IndexHealth::Failed(at) => (State::Error, at, Some(Text::StatusModelFailed)),
        IndexHealth::Ready(at) => (State::Ok, Some(at), None),
    };
    let (redis_status, redis_error) = words(&status.database, call);
    let (celery_status, celery_error) = words(&status.queue, call);
    let (index_status, index_last_modified, index_error) = index(status, call);
    let run = |run: &LastRun, moment: Option<i64>| {
        let (state, error) = words(&run.health, call);
        (state, moment.map(|moment| call.local_time(moment)), error)
    };
    let training = &status.training;
    let (classifier_status, classifier_last_trained, classifier_error) =
        run(training, training.succeeded_at);
    let check = &status.file_check;
    let (sanity_check_status, sanity_check_last_run, sanity_check_error) =
        run(check, check.ended_at);
    let numbers = status.tasks;
    TasksJson {
        redis_url: "",
        redis_status,
        redis_error,
        celery_status,
        celery_url: "",
        celery_error,
        index_status,
        index_last_modified,
        index_error,
        classifier_status,
        classifier_last_trained,
        classifier_error,
        sanity_check_status,
        sanity_check_last_run,
        sanity_check_error,
        llmindex_status,
        llmindex_last_modified: time.map(|v| call.local_time(v)),
        llmindex_error: problem.map(|p| call.language().plain_text(&p)),
        summary: SummaryJson {
            days: DAYS_OF_TASKS,
            total_count: numbers.total,
            pending_count: numbers.pending,
            success_count: numbers.succeeded,
            failure_count: numbers.failed,
        },
    }
}

fn index(status: &SystemStatus, call: &Call) -> (State, Option<String>, Option<String>) {
    let Some(search) = &status.search else {
        let error = call.language().plain_text(&Text::StatusNoIndex);
        return (State::Disabled, None, Some(error));
    };
    let message = search.message.as_ref();
    let state = match search.status {
        SearchStatus::Complete => State::Ok,
        SearchStatus::Behind => State::Warning,
        SearchStatus::Failed => State::Error,
    };
    let since = |moment: std::time::SystemTime| moment.duration_since(std::time::UNIX_EPOCH).ok();
    let written = search.last_change.and_then(since);
    let written = written.and_then(|time| i64::try_from(time.as_micros()).ok());
    (
        state,
        written.map(|moment| call.local_time(moment)),
        message.map(|text| call.language().plain_text(text)),
    )
}

fn own(status: &SystemStatus, call: &Call) -> OwnJson {
    let (state, error) = words(&status.imports.health, call);
    let (mail_state, mail_error) = words(&status.mails.health, call);
    let program = |name: &&'static str| ProgramJson {
        name,
        status: State::Error,
        error: Some(
            call.language()
                .plain_text(&Text::StatusProgramMissing { program: name }),
        ),
    };
    OwnJson {
        mail: MailJson {
            status: mail_state,
            last_run: status.mails.ended_at.map(|moment| call.local_time(moment)),
            error: mail_error,
        },
        imports: ImportsJson {
            status: state,
            error,
            waiting: status.imports.number,
            waiting_since: status.imports.since.map(|moment| call.local_time(moment)),
        },
        folders: status.folders.iter().map(|one| folder(one, call)).collect(),
        programs: match &status.missing_programs {
            Some(missing) => missing.iter().map(program).collect(),
            None => vec![ProgramJson {
                name: "",
                status: State::Warning,
                error: Some(call.language().plain_text(&Text::StatusProgramsSilent)),
            }],
        },
    }
}

fn folder(folder: &FolderHealth, call: &Call) -> FolderJson {
    let (status, error) = words(&folder.health, call);
    FolderJson {
        name: match folder.name {
            FolderName::Data => "data",
            FolderName::Media => "media",
            FolderName::Scratch => "scratch",
            FolderName::Consumption => "consumption",
        },
        status,
        error,
        total: folder.space.map(|space| space.total),
        available: folder.space.map(|space| space.free),
    }
}

fn words(health: &Health, call: &Call) -> (State, Option<String>) {
    let (state, text) = match health {
        Health::Good => return (State::Ok, None),
        Health::Off(reason) => (State::Disabled, reason),
        Health::Warning(text) => (State::Warning, text),
        Health::Broken(text) => (State::Error, text),
    };
    (state, Some(call.language().plain_text(text)))
}
