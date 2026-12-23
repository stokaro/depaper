//! Repository checks. Run them with `cargo xtask <command>`.

mod migration;
mod skills;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const USAGE: &str = "\
Usage: cargo xtask <command>

  check                  Run formatting, the skill checks, Clippy and the tests
  check --databases      The same, with the tests for PostgreSQL and MariaDB
                         and for a full and a read-only disk
  check --part <part>    One part of `check --databases`, as CI runs them at the
                         same time: `postgres` and `mariadb` have the tests with
                         this word in their name, `rules` has everything else
  compare                Compare Depaper with the recorded answers of
                         paperless-ngx. docs/comparison.md has the other
                         commands, `compare --help` lists them.
  migration <name>       Write a migration for each database system from the
                         changes in crates/database/layout/schema.yaml
  migration <name> <dir> The same for another layout directory
  skills                 Check the agent skills and their generated entry points
  skills-sync            Write the generated entry points from the canonical skills

`check --databases` and `migration` need the servers of dev/compose.yaml.
`check --databases` also needs the disks of `tools/test-disks.sh mount`.";

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        ["check"] => rules(root()).and_then(|()| test(root(), &[])),
        ["check", "--databases"] => {
            rules(root()).and_then(|()| test(root(), &["--include-ignored"]))
        }
        ["check", "--part", "rules"] => {
            let [postgres, mariadb] = SERVERS;
            let others = ["--include-ignored", "--skip", postgres, "--skip", mariadb];
            rules(root()).and_then(|()| test(root(), &others))
        }
        ["check", "--part", server] if SERVERS.contains(server) => {
            test(root(), &["--include-ignored", server])
        }
        ["compare"] => compare(root(), &["check"]),
        ["compare", arguments @ ..] => compare(root(), arguments),
        ["migration", name] => {
            migration::write(root(), name, &root().join("crates/database/layout"))
        }
        ["migration", name, directory] => migration::write(root(), name, Path::new(directory)),
        ["skills"] => skills::check(root()),
        ["skills-sync"] => skills::sync(root()),
        ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask is a direct child of the workspace root")
}

/// The words in the names of the tests that need a server. A test that needs one
/// and has another name fails in the part `rules`, so CI forgets none.
const SERVERS: [&str; 2] = ["postgres", "mariadb"];

/// Everything that needs no running program.
fn rules(root: &Path) -> Result<()> {
    cargo(root, &["fmt", "--all", "--", "--check"])?;
    skills::check(root)?;
    let clippy = "clippy --workspace --all-targets --locked -- -D warnings";
    cargo(root, &clippy.split(' ').collect::<Vec<_>>())
}

fn test(root: &Path, selection: &[&str]) -> Result<()> {
    install_ptah(root)?;
    let test = ["test", "--workspace", "--locked", "--"];
    cargo(root, &[&test[..], selection].concat())
}

fn compare(root: &Path, arguments: &[&str]) -> Result<()> {
    if arguments.contains(&"check") || arguments.contains(&"check-takeover") {
        install_ptah(root)?;
        cargo(root, &["build", "--locked", "--package", "depaper"])?;
    }
    let run = "run --quiet --locked --package depaper-comparison --";
    let run: Vec<_> = run.split(' ').chain(arguments.iter().copied()).collect();
    cargo(root, &run)
}

/// Returns the path of the pinned Ptah program. The tests look for it at the
/// same place.
fn install_ptah(root: &Path) -> Result<PathBuf> {
    let directory = root.join("target/ptah");
    let status = Command::new(root.join("tools/install-ptah.sh"))
        .arg(&directory)
        .status()?;
    if !status.success() {
        return Err("tools/install-ptah.sh failed".into());
    }
    Ok(directory.join("ptah"))
}

fn postgres_server() -> String {
    std::env::var("DEPAPER_TEST_POSTGRES").unwrap_or_else(|_| "127.0.0.1:55432".into())
}

fn mariadb_server() -> String {
    std::env::var("DEPAPER_TEST_MARIADB").unwrap_or_else(|_| "127.0.0.1:53306".into())
}

fn cargo(root: &Path, arguments: &[&str]) -> Result<()> {
    let program = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(program)
        .args(arguments)
        .current_dir(root)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo {} failed: {status}", arguments.join(" ")).into())
    }
}
