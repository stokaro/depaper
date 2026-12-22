//! The one program of Depaper: the server and its maintenance commands.

mod settings;

use std::io::IsTerminal;
use std::pin::Pin;
use std::process::ExitCode;

use anyhow::Context;
use clap::{Parser, Subcommand};
use depaper_database::{Database, Ptah};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

use crate::settings::Settings;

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
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .init();
    match run(&arguments.command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn run(command: &Command) -> anyhow::Result<()> {
    let settings = Settings::read(|name| std::env::var(name).ok())?;
    let mut stop = stop_signal().context("cannot receive signals")?;
    // A stop is safe at every moment of the preparation: the next start
    // continues a migration that did not end.
    let database = tokio::select! {
        database = prepare(&settings) => database?,
        () = &mut stop => return Ok(()),
    };
    if let Command::Serve = command {
        let (address, port) = settings.listen;
        let listener = TcpListener::bind((address, port))
            .await
            .with_context(|| format!("cannot listen on {address} port {port}"))?;
        tracing::info!("listening on {}", listener.local_addr()?);
        depaper_http::serve(listener, database.clone(), stop).await?;
    }
    database.close().await;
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
