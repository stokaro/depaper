//! The one program of Depaper: the server and its maintenance commands.

mod administrator;
mod processing;
mod sessions;

use std::io::IsTerminal;
use std::pin::Pin;
use std::process::ExitCode;

use administrator::NewSuperuser;
use anyhow::{Context, bail};
use clap::{Parser, Subcommand};
use depaper_config::{Listen, Loaded, Settings};
use depaper_core::Archive;
use depaper_database::{Database, Ptah};
use depaper_http::WebFiles;
use depaper_processing::{CHILD_PROCESS, child_process, remove_leftovers};
use depaper_storage::{LOCK_LIMIT, MediaStore};
use depaper_takeover::{Confirmed, Places};
use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::signal::unix::{SignalKind, signal};
use tokio::task::spawn_blocking;
use tracing::Level;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Parser)]
#[command(version, about)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Prepare the database and answer requests until a signal to stop
    Serve,
    /// Prepare the database and exit
    Migrate,
    /// Create the administrator that the settings PAPERLESS_ADMIN_USER,
    /// PAPERLESS_ADMIN_MAIL and PAPERLESS_ADMIN_PASSWORD describe, if there is
    /// no superuser
    #[command(name = "manage_superuser")]
    ManageSuperuser,
    /// Create an account with all permissions
    #[command(name = "createsuperuser")]
    CreateSuperuser(NewSuperuser),
    /// Decide about the database of a paperless-ngx installation that Depaper
    /// found after it had begun with an empty archive
    #[command(subcommand)]
    OldDatabase(OldDatabase),
}

/// Each one writes the decision, and the next start of the server follows it.
#[derive(Subcommand)]
enum OldDatabase {
    /// Keep the data of Depaper and do not look at the old database again
    Ignore,
    /// Remove the data of Depaper and take the old database over
    TakeOver {
        /// Confirm that all documents leave the archive of Depaper. Their files
        /// stay in the media directory
        #[arg(long)]
        delete_depaper_data: bool,
        /// Confirm that everything is lost that has changed in Depaper since it
        /// took the old database over
        #[arg(long, requires = "delete_depaper_data")]
        delete_changes_since_takeover: bool,
    },
}

fn main() -> ExitCode {
    // Depaper starts itself to process documents. These processes have no
    // settings, and nobody else needs the command.
    let mut arguments = std::env::args_os().skip(1).peekable();
    if arguments.next_if(|first| first == CHILD_PROCESS).is_some() {
        return child_process(arguments);
    }
    let arguments = Arguments::parse();
    let Loaded {
        settings,
        warnings,
        notes,
    } = depaper_config::load(std::env::vars_os());
    start_log(settings.as_ref().is_ok_and(|settings| settings.debug));
    for note in notes {
        tracing::info!("{note}");
    }
    for warning in warnings {
        tracing::warn!("{warning}");
    }
    let settings = match settings {
        Ok(settings) => settings,
        Err(problems) => {
            for problem in problems.0 {
                tracing::error!("{problem}");
            }
            return ExitCode::FAILURE;
        }
    };
    match block_on(run(&arguments.command, &settings)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn start_log(debug: bool) {
    let level = if debug { Level::DEBUG } else { Level::INFO };
    tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .init();
}

/// Runs the future, and does not wait for other work that it leaves behind.
/// By default, the end of a runtime waits for every blocking function.
fn block_on<T>(future: impl Future<Output = anyhow::Result<T>>) -> anyhow::Result<T> {
    let runtime = Runtime::new().context("cannot start the threads of the program")?;
    let result = runtime.block_on(future);
    runtime.shutdown_background();
    result
}

async fn run(command: &Command, settings: &Settings) -> anyhow::Result<()> {
    let web = match command {
        Command::OldDatabase(decision) => return decide(decision, &places(settings)).await,
        Command::Serve => {
            settings.secret_key()?;
            check_processing(settings)?;
            web_files(settings)?
        }
        Command::Migrate | Command::ManageSuperuser | Command::CreateSuperuser(_) => None,
    };
    let mut stop = stop_signal().context("cannot receive signals")?;
    // A stop is safe at every moment of the preparation: the next start
    // continues a migration that did not end.
    let database = tokio::select! {
        database = prepare(settings) => database?,
        () = &mut stop => match command {
            Command::Serve => return Ok(()),
            // The next step of the caller needs the database.
            _ => bail!("a signal ended the program before the database was ready"),
        },
    };
    let archive = Archive::new(database).with_history(settings.keeps_history);
    match command {
        Command::Serve => {
            if settings.administrator.name.is_some() {
                administrator::from_settings(&archive, &settings.administrator).await?;
            }
            let media = settings.directories.media.clone();
            let media = spawn_blocking(move || MediaStore::open(&media)).await??;
            let of_requests = media.clone();
            spawn_blocking(move || remove_unfinished_files(&media));
            let folder = processing::limits(settings).folder;
            spawn_blocking(move || remove_unfinished_work(&folder));
            let Listen { address, port } = settings.listen;
            let listener = TcpListener::bind((address, port))
                .await
                .with_context(|| format!("cannot listen on {address} port {port}"))?;
            tracing::info!("listening on {}", listener.local_addr()?);
            let schedule = settings.sign_in.session_cleanup;
            let zone = settings.time_zone.clone();
            let cleaning = tokio::spawn(sessions::clean_up(archive.clone(), schedule, zone));
            let mut settings = depaper_http::Settings::new(settings)?;
            settings.web = web;
            depaper_http::serve(listener, archive, of_requests, settings, stop).await?;
            cleaning.abort();
        }
        Command::ManageSuperuser => {
            administrator::from_settings(&archive, &settings.administrator).await?;
            archive.close().await;
        }
        Command::CreateSuperuser(new) => {
            // A command that waits for an answer ends with the signal.
            tokio::select! {
                result = administrator::create(&archive, new, &settings.administrator) => result?,
                () = stop => bail!("a signal ended the program, and no account was created"),
            }
            archive.close().await;
        }
        Command::Migrate | Command::OldDatabase(_) => archive.close().await,
    }
    Ok(())
}

async fn prepare(settings: &Settings) -> anyhow::Result<Database> {
    let ptah = Ptah::find(settings.ptah.clone()).await?;
    Ok(depaper_takeover::prepare(&places(settings), &ptah, VERSION).await?)
}

/// The built web interface: the folder of the setting, or the folder `web` next
/// to the program.
fn web_files(settings: &Settings) -> anyhow::Result<Option<WebFiles>> {
    if let Some(folder) = &settings.web {
        let files = WebFiles::open(folder);
        let problem = || format!("DEPAPER_WEB_DIR is not a built web interface: {folder:?}");
        return files.map(Some).with_context(problem);
    }
    let program = std::env::current_exe().context("cannot find the folder of the program")?;
    let folder = program.with_file_name("web");
    if !folder.exists() {
        tracing::warn!(
            "there is no web interface in {folder:?}, so browsers can only sign in; \
             DEPAPER_WEB_DIR can name another folder"
        );
        return Ok(None);
    }
    let files = WebFiles::open(&folder);
    let problem = || format!("{folder:?} is not a built web interface");
    files.map(Some).with_context(problem)
}

fn places(settings: &Settings) -> Places {
    Places {
        database: settings.database.clone(),
        data_directory: settings.directories.data.clone(),
        media_directory: settings.directories.media.clone(),
    }
}

/// No import calls the processing yet (#39). A setting that cannot work stops
/// the start already now.
fn check_processing(settings: &Settings) -> anyhow::Result<()> {
    let (reading, warnings) = processing::settings(settings)?;
    for warning in warnings {
        tracing::warn!("{warning}");
    }
    tracing::debug!(?reading, "the settings for reading documents");
    Ok(())
}

/// The private folders of a server that was killed have parts of documents.
fn remove_unfinished_work(folder: &std::path::Path) {
    match remove_leftovers(folder) {
        Ok(0) => {}
        Ok(1) => tracing::info!("removed 1 temporary folder of an interrupted process"),
        Ok(count) => {
            tracing::info!("removed {count} temporary folders of interrupted processes");
        }
        Err(error) => tracing::warn!("cannot look for old temporary folders: {error}"),
    }
}

/// This can take a while in a large archive, so requests do not wait for it.
fn remove_unfinished_files(media: &MediaStore) {
    let leftovers = match media.lock(LOCK_LIMIT) {
        Ok(lock) => lock.remove_leftovers(),
        Err(error) => {
            tracing::warn!("cannot look for unfinished files: {error}");
            return;
        }
    };
    match leftovers.removed {
        0 => {}
        1 => tracing::info!("removed 1 unfinished file of an interrupted process"),
        count => tracing::info!("removed {count} unfinished files of interrupted processes"),
    }
    for error in leftovers.skipped {
        tracing::warn!("cannot look for unfinished files in one place: {error}");
    }
}

async fn decide(decision: &OldDatabase, places: &Places) -> anyhow::Result<()> {
    match decision {
        OldDatabase::Ignore => {
            depaper_takeover::ignore(places).await?;
            tracing::info!("Depaper keeps its data and does not look at the old database again");
        }
        OldDatabase::TakeOver {
            delete_depaper_data,
            delete_changes_since_takeover,
        } => {
            let confirmed = Confirmed {
                delete_depaper_data: *delete_depaper_data,
                delete_changes_since_takeover: *delete_changes_since_takeover,
            };
            depaper_takeover::take_over(places, confirmed).await?;
            tracing::info!(
                "the next start removes the data of Depaper and takes the old database over"
            );
        }
    }
    Ok(())
}

/// Is ready after the signal of a container runtime or of Ctrl+C. The signals
/// count from the call of this function on, not from the first poll.
fn stop_signal() -> std::io::Result<Pin<Box<dyn Future<Output = ()> + Send>>> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    Ok(Box::pin(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
    }))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::block_on;

    #[test]
    fn a_blocking_function_does_not_delay_the_end() {
        let start = Instant::now();
        block_on(async {
            tokio::task::spawn_blocking(|| std::thread::sleep(Duration::from_secs(20)));
            Ok(())
        })
        .unwrap();
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}
