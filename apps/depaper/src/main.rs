//! The one program of Depaper: the server and its maintenance commands.

mod administrator;
mod container;
mod health;
mod imports;
mod missing;
mod processing;
mod search;
mod sessions;

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::{self, IsTerminal};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::pin::Pin;
use std::process::ExitCode;

use administrator::NewSuperuser;
use anyhow::{Context, bail};
use clap::error::ErrorKind;
use clap::{CommandFactory, Parser, Subcommand};
use container::Step;
use depaper_config::{Environment, Files, Listen, Loaded, Problems, Settings};
use depaper_core::Archive;
use depaper_database::{Database, Ptah};
use depaper_http::WebFiles;
use depaper_processing::{CHILD_PROCESS, child_process};
use depaper_takeover::{Confirmed, Places};
use rustix::io::Errno;
use search::IndexCommand;
use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::oneshot;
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
    /// Build the search index again. The server can run meanwhile
    #[command(name = "document_index")]
    DocumentIndex(IndexCommand),
    /// Decide about the database of a paperless-ngx installation that Depaper
    /// found after it had begun with an empty archive
    #[command(subcommand)]
    OldDatabase(OldDatabase),
    /// Fail if the running server does not work, for the health check of the
    /// image
    #[command(hide = true)]
    Health,
    /// Print the user and the group that run Depaper in the container
    #[command(hide = true)]
    ContainerUser,
    /// Fail if the server would refuse the data that it finds. This changes
    /// nothing
    #[command(hide = true)]
    CheckStart,
    /// Create the folders, and give the files in them to the user of the
    /// container
    #[command(hide = true)]
    PrepareFolders,
    #[command(external_subcommand)]
    Other(Vec<OsString>),
}

impl Command {
    /// The scripts of the image call these. The server reads the same settings,
    /// and its log has the notes about them once.
    fn is_part_of_the_image(&self) -> bool {
        matches!(
            self,
            Self::Health | Self::ContainerUser | Self::CheckStart | Self::PrepareFolders
        )
    }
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
    if let Command::Other(words) = &arguments.command {
        return unknown(words);
    }
    let step = match arguments.command {
        Command::CheckStart => Step::Check,
        Command::PrepareFolders => Step::Folders,
        _ => Step::Work,
    };
    if step != Step::Work {
        start_log(false);
    }
    let environment = Environment::new(std::env::vars_os());
    let container = environment.container();
    match (&arguments.command, &container) {
        (Command::ContainerUser, Ok(container)) => {
            println!("{}", container::Owner::from(container.user));
            return ExitCode::SUCCESS;
        }
        (Command::Health, Ok(container)) => {
            start_log(false);
            let address = container::listen(environment, container);
            return end(address.and_then(|(listen, unread)| health::check(listen, &unread)));
        }
        _ => {}
    }
    let loaded = match &container {
        Ok(container) => container::load(environment, container, step),
        // Nobody knows the user who may read the configuration file.
        Err(_) => Ok((environment.load(Files::None), false)),
    };
    let (loaded, was_root) = match loaded {
        Ok(loaded) => loaded,
        Err(error) => {
            if step == Step::Work {
                start_log(false);
            }
            tracing::error!("{error:#}");
            return ExitCode::FAILURE;
        }
    };
    let Loaded {
        settings,
        warnings,
        notes,
    } = loaded;
    if step == Step::Work {
        start_log(settings.as_ref().is_ok_and(|settings| settings.debug));
    }
    if !arguments.command.is_part_of_the_image() {
        for note in notes {
            tracing::info!("{note}");
        }
        warn(&warnings);
    }
    // Both lists can have the same problem.
    let (settings, container) = match (settings, container) {
        (Ok(settings), Ok(container)) => (settings, container),
        (settings, container) => {
            if step == Step::Check {
                warn(&warnings);
            }
            let problems = [settings.err(), container.err()].into_iter().flatten();
            let problems: BTreeSet<_> = problems.flat_map(|Problems(texts)| texts).collect();
            for problem in problems {
                tracing::error!("{problem}");
            }
            return ExitCode::FAILURE;
        }
    };
    let result = match arguments.command {
        Command::PrepareFolders => {
            container::prepare_folders(&settings, &container, was_root);
            Ok(())
        }
        command => block_on(run(&command, &settings, container.is_container)),
    };
    if step == Step::Check && result.is_err() {
        // The server will not start, so it cannot say this. A spelling mistake
        // can be the reason.
        warn(&warnings);
    }
    end(result)
}

fn end(result: anyhow::Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn warn(warnings: &[String]) {
    for warning in warnings {
        tracing::warn!("{warning}");
    }
}

fn unknown(words: &[OsString]) -> ExitCode {
    let name = words.first().map(|name| name.to_string_lossy());
    let name = name.unwrap_or_default();
    if let Some(explanation) = missing::explain(&name) {
        eprintln!("error: {explanation}");
        return ExitCode::FAILURE;
    }
    let message = format!("Depaper has no command {name:?}");
    let kind = ErrorKind::InvalidSubcommand;
    Arguments::command().error(kind, message).exit()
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

async fn run(command: &Command, settings: &Settings, is_container: bool) -> anyhow::Result<()> {
    let ready = match command {
        Command::OldDatabase(decision) => return decide(decision, &places(settings)).await,
        Command::CheckStart => {
            container::wait_for_database(&settings.database).await;
            let check = depaper_takeover::check(&places(settings)).await;
            return check.map_err(container::explain);
        }
        Command::Serve => {
            settings.secret_key()?;
            Some((
                imports::check(settings, is_container)?,
                web_files(settings)?,
            ))
        }
        Command::DocumentIndex(command) if !command.check()? => return Ok(()),
        _ => None,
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
    let archive = Archive::new(database)
        .with_history(settings.keeps_history)
        .with_search(search::index(settings));
    match command {
        Command::Serve => {
            if settings.administrator.name.is_some() {
                administrator::from_settings(&archive, &settings.administrator).await?;
            }
            let (engines, web) = ready.expect("the server has checked them");
            let imports = engines.imports(archive, settings).await?;
            let queue = imports.queue(imports::limits(settings)).await?;
            let listener = listen(settings.listen).await?;
            tracing::info!("listening on {}", listener.local_addr()?);
            let schedule = settings.sign_in.session_cleanup;
            let zone = settings.time_zone.clone();
            let archive = imports.archive().clone();
            let cleaning = tokio::spawn(sessions::clean_up(archive.clone(), schedule, zone));
            let indexing = tokio::spawn(async move { archive.keep_search_index().await });
            let mut settings = depaper_http::Settings::new(settings)?;
            settings.web = web;
            let work = |stop: oneshot::Receiver<()>| {
                queue.run(async {
                    // The server is gone if nobody sends it.
                    let _ = stop.await;
                })
            };
            depaper_http::serve(listener, imports, settings, work, stop).await?;
            cleaning.abort();
            // The index can lose its last changes. The next start finds them.
            indexing.abort();
        }
        Command::ManageSuperuser => {
            administrator::from_settings(&archive, &settings.administrator).await?;
            archive.close().await;
        }
        Command::CreateSuperuser(new) => {
            // A command that waits for an answer ends with the signal. After
            // that, nobody could tell whether the account is there.
            let new = tokio::select! {
                new = administrator::answers(new, &settings.administrator) => new?,
                () = stop => bail!("a signal ended the program, and no account was created"),
            };
            administrator::create(&archive, new).await?;
            archive.close().await;
        }
        Command::DocumentIndex(command) => {
            let folder = search::folder(settings);
            tokio::select! {
                result = command.run(&archive) => result
                    .with_context(|| format!("cannot write the search index in {}", folder.display()))?,
                () = stop => bail!("a signal ended the program, and the old search index stays"),
            }
            archive.close().await;
        }
        _ => archive.close().await,
    }
    Ok(())
}

async fn listen(Listen { address, port }: Listen) -> anyhow::Result<TcpListener> {
    let mut listener = TcpListener::bind((address, port)).await;
    // All addresses means IPv4 and IPv6, and some systems have only IPv4.
    if address == Ipv6Addr::UNSPECIFIED && listener.as_ref().is_err_and(is_without_ipv6) {
        listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await;
    }
    listener.with_context(|| format!("cannot listen on {address} port {port}"))
}

fn is_without_ipv6(error: &io::Error) -> bool {
    let errno = Errno::from_io_error(error);
    errno.is_some_and(|errno| [Errno::AFNOSUPPORT, Errno::ADDRNOTAVAIL].contains(&errno))
}

async fn prepare(settings: &Settings) -> anyhow::Result<Database> {
    tracing::info!("the archive is in {}", settings.database);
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
