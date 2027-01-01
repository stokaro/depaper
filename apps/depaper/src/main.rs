//! The one program of Depaper: the server and its maintenance commands.

mod administrator;
mod ai_preview;
mod checks;
mod commands;
mod consumption;
mod container;
mod conversion;
mod export;
mod fuzzy;
mod health;
mod history;
mod importer;
mod imports;
mod jobs;
mod languages;
mod learning;
mod log;
mod mail;
mod own_folders;
mod passphrase;
mod processing;
mod reader;
mod renamer;
mod retagger;
mod sanity;
mod search;
mod share;

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::{self, Write};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::process::ExitCode;

use anyhow::{Context, bail};
use checks::{Findings, Folders, Parts};
use clap::error::ErrorKind;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use commands::{Chosen, StopSignal, Work};
use container::{Start, Step};
use depaper_config::{Environment, Files, Listen, Loaded, Problems, Settings};
use depaper_consumption::Away;
use depaper_core::{Archive, Imports, Moves, OldFiles, Renewals, Trash, WorkflowRuns, reasons};
use depaper_database::Ptah;
use depaper_http::WebFiles;
use depaper_processing::CHILD_PROCESS;
use depaper_takeover::{Confirmed, Places, Prepared};
use depaper_tasks::Schedule;
use rustix::io::Errno;
use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

#[cfg(any(
    target_env = "musl",
    all(target_os = "linux", target_env = "gnu", feature = "mimalloc")
))]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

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
    Migrate {
        /// Has no effect, because the command asks nothing
        #[arg(long = "noinput", visible_alias = "no-input")]
        _no_input: bool,
    },
    /// Look for mistakes in the settings and in the installation, and change
    /// nothing. The exit code is 0 if the server can start
    Check {
        /// Show model services and document counts in an existing archive without contacting a model
        #[arg(long)]
        ai: bool,
    },
    /// Report that Depaper has no database read cache to clear
    #[command(name = "invalidate_cachalot")]
    InvalidateCachalot,
    /// Decide about the database of a paperless-ngx installation that Depaper
    /// found after it had begun with an empty archive
    #[command(subcommand)]
    OldDatabase(OldDatabase),
    /// Fail if the running server does not work, for the health check of the
    /// image
    #[command(hide = true)]
    Health,
    /// Fail if the server or a command would refuse what it finds. This changes
    /// nothing
    #[command(hide = true)]
    CheckStart {
        /// The container starts the server and not another command
        #[arg(long)]
        server: bool,
    },
    /// Create the folders, give the files in them to the user of the container,
    /// and get the data of more languages for the text recognition
    #[command(hide = true)]
    PrepareFolders,
    /// One of the list in `commands.rs`.
    #[command(skip)]
    Maintenance(Chosen),
    #[command(external_subcommand)]
    Other(Vec<OsString>),
}

impl Command {
    /// Reads the arguments of the program. It ends here if they ask for help or
    /// are wrong.
    fn parse(words: &[OsString]) -> Self {
        let mut program = commands::define(Arguments::command());
        let matches = program.try_get_matches_from_mut(words);
        let matches = matches.unwrap_or_else(|error| error.exit());
        let (name, options) = matches.subcommand().expect("a command is required");
        let command = match commands::find(name, options) {
            Some(chosen) => chosen.map(Self::Maintenance),
            None => Arguments::from_arg_matches(&matches).map(|arguments| arguments.command),
        };
        command.unwrap_or_else(|error| error.format(&mut program).exit())
    }

    /// The start of the container calls these. The server reads the same settings,
    /// and its log has the notes about them once.
    fn is_part_of_the_image(&self) -> bool {
        matches!(
            self,
            Self::Health | Self::CheckStart { .. } | Self::PrepareFolders
        )
    }

    /// Whether the checks of the installation come first. `old-database` is a
    /// way out when something is wrong.
    fn needs_installation(&self) -> bool {
        matches!(
            self,
            Self::Serve
                | Self::Migrate { .. }
                | Self::Check { .. }
                | Self::CheckStart { .. }
                | Self::Maintenance(_)
        )
    }

    /// The other commands change nothing, or nobody has checked the folders for them.
    fn writes_log_files(&self) -> bool {
        matches!(
            self,
            Self::Serve | Self::Migrate { .. } | Self::Maintenance(_)
        )
    }

    fn is_about_the_server(&self) -> bool {
        matches!(
            self,
            Self::Serve | Self::Check { .. } | Self::CheckStart { server: true }
        )
    }
}

/// Each one writes the decision, and the next start of the server follows it.
#[derive(Subcommand)]
enum OldDatabase {
    /// Keep the data of Depaper and go on without the documents that only the
    /// old database has now, and without the files that are lost now
    Ignore,
    /// Print every file that the last start did not find, and every document
    /// that only the old database has. This changes nothing
    Report,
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
    // Depaper starts itself to process documents, to run the templates for file
    // names, to search for regular expressions, and to learn from documents. These
    // processes have no settings, and nobody else needs the command.
    let mut arguments = std::env::args_os().skip(1).peekable();
    if arguments.next_if(|first| first == CHILD_PROCESS).is_some() {
        let mut is_for = |name: &str| arguments.next_if(|task| task == name).is_some();
        if is_for(depaper_file_names::TASK) {
            return depaper_file_names::child_process(arguments);
        }
        if is_for(depaper_matching::TASK) {
            return depaper_matching::child_process(arguments);
        }
        if is_for(depaper_learning::TASK) {
            return depaper_learning::child_process(arguments);
        }
        return depaper_processing::child_process(arguments);
    }
    if arguments.next_if(|first| first == share::NAME).is_some() {
        return share::child_process(arguments);
    }
    #[cfg(target_os = "linux")]
    if arguments
        .next_if(|first| first == container::start::NAME)
        .is_some()
    {
        return container::start::run(arguments);
    }
    let words = match commands::words(std::env::args_os()) {
        Ok(words) => words,
        Err(explanation) => {
            eprintln!("error: {explanation}");
            return ExitCode::FAILURE;
        }
    };
    let command = Command::parse(&words);
    if let Command::Other(words) = &command {
        unknown(words);
    }
    let environment = Environment::of_process();
    let container = environment.container();
    let is_container = container.as_ref().is_ok_and(|one| one.is_container);
    #[cfg(target_os = "linux")]
    let inherited = match inherited_listener() {
        Ok(Some(_)) if is_container || !matches!(command, Command::Serve) => {
            eprintln!("error: a socket from systemd requires depaper serve outside the container");
            return ExitCode::FAILURE;
        }
        Ok(socket) => socket,
        Err(error) => {
            eprintln!("error: {error:#}");
            return ExitCode::FAILURE;
        }
    };
    #[cfg(not(target_os = "linux"))]
    let inherited = None;
    if is_container
        && !command.is_part_of_the_image()
        && let Err(error) = container::enter_home(&words)
    {
        eprintln!("error: {error:#}");
        return ExitCode::FAILURE;
    }
    let step = match command {
        Command::CheckStart { .. } => Step::Check,
        // The next start of the container repairs some things, so they are no
        // mistakes.
        Command::Check { .. } if is_container => Step::Check,
        Command::PrepareFolders => Step::Folders,
        _ => Step::Work,
    };
    if step != Step::Work {
        log::start(false);
    }
    if let (Command::Health, Ok(container)) = (&command, &container) {
        log::start(false);
        let address = container::listen(environment, container);
        return end(address.and_then(|(listen, unread)| health::check(listen, &unread)));
    }
    let loaded = match &container {
        Ok(container) => container::load(environment, container, step),
        // Nobody knows the user who may read the configuration file.
        Err(_) => Ok(Start::without_root(environment.load(Files::None))),
    };
    let Start {
        loaded,
        was_root,
        folders,
    } = match loaded {
        Ok(loaded) => loaded,
        Err(error) => {
            if step == Step::Work {
                log::start(false);
            }
            tracing::error!("{error:#}");
            return ExitCode::FAILURE;
        }
    };
    let Loaded {
        settings: result,
        usable: mut settings,
        warnings,
        notes,
        hidden,
    } = loaded;
    log::hide(hidden);
    if result.is_ok() {
        log::use_zone(settings.time_zone.clone());
    }
    if step == Step::Work {
        log::start(result.is_ok() && settings.debug);
    }
    if !command.writes_log_files() {
        log::without_files();
    }
    if !command.is_part_of_the_image() {
        for note in notes {
            tracing::info!("{note}");
        }
    }
    // Both can have the same problem.
    let problems = [result.as_ref().err(), container.as_ref().err()];
    let problems = problems.into_iter().flatten();
    let problems: BTreeSet<_> = problems.flat_map(|Problems(texts)| texts).collect();
    let has_right_settings = problems.is_empty();
    let mut findings = Findings {
        errors: problems.into_iter().cloned().collect(),
        warnings,
    };
    let parts = command.needs_installation().then(|| {
        if step == Step::Check || matches!(command, Command::Check { .. }) {
            checks::without_traces(&mut settings);
        }
        let responsible = match step {
            Step::Check => Folders::PreparedLater { by_root: &[] },
            _ => Folders::Ready,
        };
        match folders {
            Some(found) => findings.errors.extend(found.errors),
            None => checks::folders(&settings, responsible, &mut findings),
        }
        // In the container, a later step can still correct the folder.
        if matches!(command, Command::Check { .. }) && step == Step::Work {
            checks::log_folder(&settings, &mut findings);
        }
        let is_server = command.is_about_the_server();
        checks::installation(
            &settings,
            is_container,
            is_server,
            responsible,
            &mut findings,
        )
    });
    // A wrong path that exists is no error, and the next start takes the archive there.
    if matches!(command, Command::Check { .. }) && has_right_settings {
        checks::name_places(&settings);
    }
    let Findings { errors, warnings } = findings;
    // The server says the warnings after the scripts of the image. If it will
    // not start, it cannot say them. A spelling mistake can be the reason.
    let says_warnings =
        !command.is_part_of_the_image() || step == Step::Check && !errors.is_empty();
    if says_warnings {
        warn(&warnings);
    }
    for error in &errors {
        tracing::error!("{error}");
    }
    // Only now it is sure that the data folder is the right one. A wrong path must not become
    // a new folder with an empty archive.
    if errors.is_empty() && command.writes_log_files() {
        log::open_files(&settings.log_files);
    }
    let result = match (command, container) {
        (command, _) if !errors.is_empty() => {
            // This can take a minute, so the other errors come first.
            if has_right_settings && command.needs_installation() {
                let result = block_on(checks::database(&settings, step));
                return result.map_or_else(|error| end(Err(error)), |()| ExitCode::FAILURE);
            }
            return ExitCode::FAILURE;
        }
        (Command::PrepareFolders, Ok(container)) => {
            container::prepare_folders(&settings, &container, was_root);
            // Without a container, nobody calls this.
            languages::install(&settings)
        }
        (command, _) => block_on(run(command, &settings, step, parts, inherited)),
    };
    if step == Step::Check && !says_warnings && result.is_err() {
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

fn unknown(words: &[OsString]) -> ! {
    let name = words.first().map(|name| name.to_string_lossy());
    let message = format!("Depaper has no command {:?}", name.unwrap_or_default());
    let kind = ErrorKind::InvalidSubcommand;
    Arguments::command().error(kind, message).exit()
}

/// Runs the future, and does not wait for other work that it leaves behind.
/// By default, the end of a runtime waits for every blocking function.
fn block_on<T>(future: impl Future<Output = anyhow::Result<T>>) -> anyhow::Result<T> {
    let runtime = Runtime::new().context("cannot start the threads of the program")?;
    let result = runtime.block_on(future);
    runtime.shutdown_background();
    result
}

/// `parts` is there for every command that needs the installation.
async fn run(
    mut command: Command,
    settings: &Settings,
    step: Step,
    parts: Option<Parts>,
    inherited: Option<std::net::TcpListener>,
) -> anyhow::Result<()> {
    match &command {
        Command::InvalidateCachalot => {
            tracing::info!("there is nothing to clear. Depaper has no database read cache");
            return Ok(());
        }
        Command::OldDatabase(decision) => return decide(decision, &places(settings)).await,
        Command::CheckStart { .. } => return checks::database(settings, step).await,
        Command::Check { ai } => {
            checks::database(settings, step).await?;
            checks::history(settings).await?;
            if *ai {
                ai_preview::show(settings).await?;
            }
            tracing::info!("the checks found no error");
            return Ok(());
        }
        _ => {}
    }
    let mut stop = stop_signal().context("cannot receive signals")?;
    // A stop is safe at every moment of the preparation: the next start
    // continues a migration that did not end.
    // Preparation can create a database or take over an old one. A bad backup
    // or a missing passphrase must stop the command before either change.
    let preparation = if let Command::Maintenance(Chosen::Here(chosen)) = &mut command
        && let Some(importer) = chosen.importer()
    {
        importer.stage(settings, &mut stop).await?
    } else {
        Preparation::Ordinary
    };
    let prepared = tokio::select! {
        prepared = prepare(settings, preparation) => prepared?,
        () = &mut stop => match command {
            Command::Serve => return Ok(()),
            // The next step of the caller needs the database.
            _ => bail!("a signal ended the program before the database was ready"),
        },
    };
    let archive = Archive::new(prepared.database)
        .with_mail_tokens(depaper_http::mail_tokens(settings))
        .with_history(settings.keeps_history)
        .with_search(search::index(settings))
        .with_automatic(learning::matching(settings));
    // The server does not start without a key, and most commands need none.
    let archive = match settings.secret_key() {
        Ok(key) => archive.with_secret_key(key.expose()),
        Err(_) => archive,
    };
    if prepared.has_adopted {
        checks::share_links(&archive).await?;
    }
    match command {
        Command::Serve => {
            checks::history(settings).await?;
            if settings.administrator.name.is_some() {
                administrator::from_settings(&archive, &settings.administrator).await?;
            }
            administrator::explain_first_account(&archive).await?;
            archive.seal_configuration().await?;
            archive.seal_mail_accounts().await;
            archive.seal_workflows().await;
            checks::waiting_workflows(&archive).await?;
            let Parts {
                engines,
                web,
                install_type,
            } = parts.expect("the server needs the installation");
            let engines = engines.expect("the checks found no error");
            let old_files = old_files(settings);
            let address =
                settings.proxy.url.as_ref().map(|url| {
                    url.origin().ascii_serialization() + settings.proxy.base_path.as_str()
                });
            let archive = archive
                .with_workflow_suggestions(depaper_core::Models::new(
                    settings.language_model.clone(),
                ))
                .with_workflow_webhooks(depaper_http::Webhooks::new(settings))
                .with_workflow_mail(depaper_mail::Mailer::new(settings.mail.clone()), address);
            let imports = engines
                .imports(archive, settings, old_files.clone())
                .await?;
            checks::workflows_with_mistakes(&imports).await?;
            let trash = trash(settings, &imports, old_files);
            jobs::announce_removal(settings, &trash).await;
            mail::announce(settings, imports.archive()).await?;
            let room = mail::room(settings, &imports);
            let schedule = mail::schedule(settings, imports.archive()).await?;
            let follow_up = mail::follow_up(&schedule, room.clone()).await?;
            let sanity = sanity::sanity(settings, imports.archive(), imports.media());
            let jobs = jobs::jobs(settings, &imports, &trash, sanity);
            let fetches_mails = schedule != Schedule::Disabled;
            let jobs = mail::with_fetches(jobs, schedule, room);
            let kinds = jobs.kinds().collect();
            let queue = imports.queue(imports::limits(settings), jobs).await?;
            let watcher = consumption::watcher(settings, &imports)?;
            let listener = match inherited {
                Some(socket) => TcpListener::from_std(socket)?,
                None => listen(settings.listen).await?,
            };
            tracing::info!("listening on {}", listener.local_addr()?);
            let archive = imports.archive().clone();
            let live = archive.clone();
            let texts = archive.clone();
            let bundles = archive.clone();
            // No regular job: each run of one writes to the disk, also when there is
            // nothing to forget.
            let forgetting = tokio::spawn(async move { live.forget_live_events().await });
            let of_learning = archive.clone();
            let indexing = tokio::spawn(async move { archive.keep_search_index().await });
            let is_learning = settings.automatic.schedule != Schedule::Disabled;
            let learning = tokio::spawn(async move {
                if is_learning {
                    of_learning.learn_when_needed().await;
                }
            });
            let counting = tokio::spawn(async move { texts.count_characters().await });
            let last_trash = trash.clone();
            let moves = Moves::new(imports.clone());
            let last_moves = moves.clone();
            let renewals = Renewals::new(imports.clone());
            // The last server can have stopped in the middle of its work. The
            // names of moved files come first, so that no other work is in doubt
            // about them.
            let removing = tokio::spawn(async move {
                if let Err(error) = last_moves.repair().await {
                    tracing::error!(
                        "cannot end the moves of files that a stop has interrupted, and the \
                         server tries it again later: {}",
                        reasons(&error)
                    );
                }
                renewals.finish().await;
                last_trash.finish().await;
                if let Err(error) = bundles.order_waiting_bundles().await {
                    tracing::error!(
                        "cannot look for bundles that wait for their files, and the next start \
                         does it: {}",
                        reasons(&error)
                    );
                }
                renewals.run().await;
            });
            let moving = tokio::spawn(async move { moves.run().await });
            let acting = tokio::spawn(follow_up);
            let runs = WorkflowRuns::new(imports.clone());
            let running = tokio::spawn(async move { runs.run().await });
            let mut watching = watcher.map(|watcher| tokio::spawn(watcher.run()));
            let mut away = None;
            let stop = async {
                tokio::select! {
                    () = stop => {}
                    found = end_of(watching.as_mut()) => away = Some(found),
                }
            };
            let mut settings = depaper_http::Settings::new(settings)?;
            settings.trash = Some(trash);
            settings.web = web;
            settings.jobs = kinds;
            settings.installation.install_type = install_type;
            settings.installation.queue = Some(queue.pulse());
            settings.installation.fetches_mails = fetches_mails;
            let work = |stop: oneshot::Receiver<()>| {
                queue.run(async {
                    // The server is gone if nobody sends it.
                    let _ = stop.await;
                })
            };
            depaper_http::serve(listener, imports, settings, work, stop).await;
            forgetting.abort();
            // The index can lose its last changes. The next start finds them.
            indexing.abort();
            learning.abort();
            // The next start goes on.
            counting.abort();
            // Their notes stay, and the next start goes on.
            removing.abort();
            moving.abort();
            // Deleting, moving and marking a mail twice does no harm.
            acting.abort();
            // What waits is in the database.
            running.abort();
            // A file is in the queue, or the next start finds it in the folder.
            if let Some(watching) = watching {
                watching.abort();
            }
            // Nobody can use the server like this, so each start says it.
            if let Some(away) = away {
                return Err(away.into());
            }
        }
        Command::Maintenance(Chosen::Here(command)) => {
            let work = Work {
                settings,
                archive: &archive,
                engines: parts.and_then(|parts| parts.engines),
                stop,
            };
            command.run(work).await?;
            archive.close().await;
        }
        Command::Migrate { .. } => {
            // The server has not read a mailbox yet, so this is the best moment.
            mail::announce(settings, &archive).await?;
            archive.close().await;
        }
        _ => archive.close().await,
    }
    Ok(())
}

/// Why the watcher has ended by itself. Usually this is never ready.
async fn end_of(watching: Option<&mut JoinHandle<Away>>) -> Away {
    if let Some(watching) = watching
        && let Ok(away) = watching.await
    {
        return away;
    }
    std::future::pending().await
}

/// Take the socket before creating threads or starting any child processes.
/// listenfd removes LISTEN_PID and LISTEN_FDS and sets close-on-exec.
#[cfg(target_os = "linux")]
fn inherited_listener() -> anyhow::Result<Option<std::net::TcpListener>> {
    use rustix::net::{ipproto, sockopt};
    use std::env;

    // systemd hands descriptors to one process. Do not opt in to listenfd's
    // extensions for an absent PID or a different starting descriptor.
    if env::var("LISTEN_PID").ok().and_then(|id| id.parse().ok()) != Some(std::process::id()) {
        return Ok(None);
    }
    let Some(count) = env::var_os("LISTEN_FDS") else {
        return Ok(None);
    };
    if count == "0" {
        return Ok(None);
    }
    if count != "1" || env::var_os("LISTEN_FDS_FIRST_FD").is_some_and(|fd| fd != "3") {
        bail!("systemd must pass one TCP listener on file descriptor 3");
    }
    let listener = listenfd::ListenFd::from_env()
        .take_tcp_listener(0)
        .context("cannot take the TCP socket from systemd")?
        .context("systemd did not pass a socket")?;
    if sockopt::socket_protocol(&listener)? != Some(ipproto::TCP)
        || !sockopt::socket_acceptconn(&listener)?
    {
        bail!("the socket from systemd must be listening for TCP connections");
    }
    listener.set_nonblocking(true)?;
    Ok(Some(listener))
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

enum Preparation {
    Ordinary,
    RecordsOnly,
    Restore(std::path::PathBuf),
}

async fn prepare(settings: &Settings, preparation: Preparation) -> anyhow::Result<Prepared> {
    tracing::info!("the archive is in {}", settings.database);
    let ptah = Ptah::find(settings.ptah.clone()).await?;
    let places = places(settings);
    let prepared = match preparation {
        Preparation::Ordinary => depaper_takeover::prepare(&places, &ptah, VERSION).await?,
        Preparation::RecordsOnly => {
            depaper_takeover::prepare_for_data_only(&places, &ptah, VERSION).await?
        }
        Preparation::Restore(export) => {
            let media = depaper_storage::MediaStore::find(&places.media_directory)?;
            depaper_takeover::prepare_for_restore(&places, &ptah, VERSION, async |snapshot| {
                depaper_core::InterruptedRestores::verified_originals(snapshot, &media, &export)
                    .await
            })
            .await?
        }
    };
    Ok(prepared)
}

/// The built web interface: the folder of the setting, or the folder `web` next
/// to the program.
fn web_files(settings: &Settings, warnings: &mut Vec<String>) -> anyhow::Result<Option<WebFiles>> {
    if let Some(folder) = &settings.web {
        let files = WebFiles::open(folder);
        let problem = || format!("DEPAPER_WEB_DIR is not a built web interface: {folder:?}");
        return files.map(Some).with_context(problem);
    }
    let program = std::env::current_exe().context("cannot find the folder of the program")?;
    let folder = program.with_file_name("web");
    if !folder.exists() {
        warnings.push(format!(
            "there is no web interface in {folder:?}, so browsers can only sign in; \
             DEPAPER_WEB_DIR can name another folder"
        ));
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
        news: news(settings),
    }
}

/// What an installation does after the takeover that it did not do before.
fn news(settings: &Settings) -> Vec<String> {
    const OFFICE: &str = "PAPERLESS_TIKA_ENABLED";
    // Without this setting, paperless-ngx refuses office files.
    let had_office_files = settings.variables.iter().any(|name| name == OFFICE);
    let news = "files of Word, Excel, PowerPoint, and LibreOffice Writer, Impress and Draw are imported now";
    let news = format!("{news}. {OFFICE}=false turns this off");
    let is_new = settings.import.takes_office_files && !had_office_files;
    is_new.then_some(news).into_iter().collect()
}

/// Before Depaper deletes a file, or gives a name to a new one, it asks the
/// database of an old installation whether paperless-ngx still needs this name.
fn old_files(settings: &Settings) -> OldFiles {
    let places = places(settings);
    OldFiles::new(move |files| {
        let places = places.clone();
        async move {
            let named = depaper_takeover::named_files(&places, files).await;
            named.map_err(|error| reasons(&error))
        }
    })
}

fn trash(settings: &Settings, imports: &Imports, old_files: OldFiles) -> Trash {
    let folder = settings.directories.trash.clone();
    let (archive, media) = (imports.archive().clone(), imports.media().clone());
    Trash::new(archive, media, folder, Some(old_files))
}

async fn decide(decision: &OldDatabase, places: &Places) -> anyhow::Result<()> {
    match decision {
        OldDatabase::Ignore => {
            depaper_takeover::ignore(places).await?;
            tracing::info!(
                "Depaper keeps its data and goes on without the documents that only the old \
                 database has now, and without the files that are lost now"
            );
        }
        OldDatabase::Report => {
            let report = depaper_takeover::report(places).await?;
            // `print!` panics if nobody reads a long report to its end.
            let written = io::stdout().write_all(report.as_bytes());
            written.context("cannot write the report")?;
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
fn stop_signal() -> std::io::Result<StopSignal> {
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
