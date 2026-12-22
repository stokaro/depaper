//! The one program of Depaper: the server and its maintenance commands.

use std::io::IsTerminal;
use std::pin::Pin;
use std::process::ExitCode;

use anyhow::{Context, bail};
use clap::{Parser, Subcommand};
use depaper_config::{Listen, Loaded, Settings};
use depaper_database::{Database, Ptah};
use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::signal::unix::{SignalKind, signal};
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
}

fn main() -> ExitCode {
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
    if let Command::Serve = command {
        settings.secret_key()?;
    }
    let mut stop = stop_signal().context("cannot receive signals")?;
    // A stop is safe at every moment of the preparation: the next start
    // continues a migration that did not end.
    let database = tokio::select! {
        database = prepare(settings) => database?,
        () = &mut stop => match command {
            Command::Serve => return Ok(()),
            // The next step of the caller needs the database.
            Command::Migrate => bail!("a signal ended the program before the database was ready"),
        },
    };
    match command {
        Command::Serve => {
            let Listen { address, port } = settings.listen;
            let listener = TcpListener::bind((address, port))
                .await
                .with_context(|| format!("cannot listen on {address} port {port}"))?;
            tracing::info!("listening on {}", listener.local_addr()?);
            depaper_http::serve(listener, database, stop).await?;
        }
        Command::Migrate => database.close().await,
    }
    Ok(())
}

async fn prepare(settings: &Settings) -> anyhow::Result<Database> {
    let ptah = Ptah::find(settings.ptah.clone()).await?;
    Ok(depaper_database::prepare(&settings.database, &ptah, VERSION).await?)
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
