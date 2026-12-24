//! Repository checks. Run them with `cargo xtask <command>`.

mod image;
mod licenses;
mod migration;
mod origins;
mod skills;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde_json::Value;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const USAGE: &str = "\
Usage: cargo xtask <command>

  check                  Run formatting, the skill checks, Clippy and the tests
  check --databases      The same, with the tests for PostgreSQL and MariaDB
                         and for a full and a read-only disk
  check --part <part>    One part of `check --databases`, as CI runs them at the
                         same time: `postgres` and `mariadb` have the tests with
                         this word in their name, `rules` has everything else
  check --part <part> <half>
                         Only the test programs of one half: `a-p` or `q-z`, by
                         the first letter. `a-p` also has the unit tests and the
                         tests in the documentation, and `q-z` of `rules` has
                         the checks that are no tests.
  compare                Compare Depaper with the recorded answers of
                         paperless-ngx. docs/comparison.md has the other
                         commands, `compare --help` lists them.
  check --engines        Run Clippy and all tests for the processing of documents
  check --office         The same for office files
  corpus <part>          Convert the test files of veraPDF to PDF/A-1, 2 or 3
  migration <name>       Write a migration for each database system from the
                         changes in crates/database/layout/schema.yaml
  migration <name> <dir> The same for another layout directory
  licenses <file> [<folder>[:<features>]...]
                         Write the license texts of all packages in the program
                         `depaper`, or in the Rust packages in these folders,
                         for the image. Fails if a comment in one of them
                         names a copyleft program as the origin of code, and
                         nobody has read the place
  image <table> <texts> <versions> <folder> <file>
                         Check that each file of the image in the folder belongs
                         to a part with an allowed license and its text, and
                         write the list
  skills                 Check the agent skills and their generated entry points
  skills-sync            Write the generated entry points from the canonical skills

`check --databases` and `migration` need the servers of dev/compose.yaml.
`check --databases` also needs the disks of `tools/test-disks.sh mount`.
`check --engines`, `check --office` and `corpus` need the programs that
tools/install-engine-packages.sh installs.";

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        ["check"] => rules(root()).and_then(|()| test(root(), None, &[])),
        ["check", "--databases"] => {
            rules(root()).and_then(|()| test(root(), None, &["--include-ignored"]))
        }
        ["check", "--part", part] => check_part(root(), part, None),
        ["check", "--part", part, "a-p"] => check_part(root(), part, Some(Half::First)),
        ["check", "--part", part, "q-z"] => check_part(root(), part, Some(Half::Second)),
        ["compare"] => compare(root(), &["check"]),
        ["compare", arguments @ ..] => compare(root(), arguments),
        ["check", "--engines"] => check_engines(root()),
        ["check", "--office"] => check_office(root()),
        ["corpus", part @ ("1" | "2" | "3")] => convert_corpus(root(), part),
        ["migration", name] => {
            migration::write(root(), name, &root().join("crates/database/layout"))
        }
        ["migration", name, directory] => migration::write(root(), name, Path::new(directory)),
        ["licenses", file, programs @ ..] => licenses::write(root(), Path::new(file), programs),
        ["image", table, texts, versions, folder, file] => {
            let tables = [table, texts, versions].map(Path::new);
            image::write_list(tables, Path::new(folder), Path::new(file))
        }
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

/// The libraries for office files take minutes to build. Everywhere else they are
/// behind a feature, and this package always has them. `check --office` is the
/// only check that builds them.
const OFFICE_PART: &str = "gridcraft-pdf";

/// Everything that needs no running program.
fn rules(root: &Path) -> Result<()> {
    cargo(root, &["fmt", "--all", "--", "--check"])?;
    skills::check(root)?;
    let clippy = ["clippy", "--workspace", "--exclude", OFFICE_PART];
    let how = ["--all-targets", "--locked", "--", "-D", "warnings"];
    cargo(root, &[&clippy[..], &how].concat())
}

/// CI divides the test programs of each part over two jobs. A program is in a half
/// by the first letter of its name, so CI forgets no new one.
#[derive(Clone, Copy, PartialEq)]
enum Half {
    First,
    Second,
}

fn check_part(root: &Path, part: &str, half: Option<Half>) -> Result<()> {
    let [postgres, mariadb] = SERVERS;
    if SERVERS.contains(&part) {
        return test(root, half, &["--include-ignored", part]);
    }
    if part != "rules" {
        return Err(format!("there is no part {part}").into());
    }
    if half != Some(Half::First) {
        rules(root)?;
    }
    let others = ["--include-ignored", "--skip", postgres, "--skip", mariadb];
    test(root, half, &others)
}

fn test(root: &Path, half: Option<Half>, selection: &[&str]) -> Result<()> {
    install_ptah(root)?;
    let run = |targets: &[&str]| {
        // With `--package`, the dependencies would get other features, and the
        // two halves could not share the cache of CI.
        let test = ["test", "--workspace", "--exclude", OFFICE_PART, "--locked"];
        cargo(root, &[&test, targets, &["--"], selection].concat())
    };
    let Some(half) = half else { return run(&[]) };
    let programs = test_programs(root, half)?;
    let mut targets: Vec<_> = programs.iter().flat_map(|name| ["--test", name]).collect();
    if half == Half::First {
        targets.extend(["--lib", "--bins"]);
        run(&["--doc"])?;
    }
    run(&targets)
}

/// The names of all test programs in one half.
fn test_programs(root: &Path, half: Half) -> Result<BTreeSet<String>> {
    let metadata = "metadata --no-deps --format-version 1 --locked";
    let output = Command::new(env!("CARGO"))
        .args(metadata.split(' '))
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    Ok(programs_of(&serde_json::from_slice(&output.stdout)?, half))
}

/// Leaves out the programs that `check --engines` runs. If another one needs a
/// feature that is off, Cargo ends with an error, so nobody can overlook it.
fn programs_of(metadata: &Value, half: Half) -> BTreeSet<String> {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let packages = list(&metadata["packages"]);
    let targets = packages
        .iter()
        .flat_map(|package| list(&package["targets"]));
    let programs = targets.filter(|target| {
        target["kind"][0] == "test"
            && !list(&target["required-features"]).contains(&"engine-tests".into())
    });
    let names = programs.filter_map(|target| target["name"].as_str().map(String::from));
    let of_half = names.filter(|name| (name.as_str() < "q") == (half == Half::First));
    of_half.collect()
}

fn compare(root: &Path, arguments: &[&str]) -> Result<()> {
    if arguments.contains(&"check") || arguments.contains(&"check-takeover") {
        install_ptah(root)?;
        install(root, "pdfium")?;
        cargo(root, &["build", "--locked", "--package", "depaper"])?;
    }
    let run = "run --quiet --locked --package depaper-comparison --";
    let run: Vec<_> = run.split(' ').chain(arguments.iter().copied()).collect();
    cargo(root, &run)
}

/// The libraries for office files take long to build, so CI has a job for them.
fn check_office(root: &Path) -> Result<()> {
    let packages = "--package depaper-processing --package depaper-office --package gridcraft-pdf";
    let clippy = format!("clippy {packages} --all-targets --all-features --locked -- -D warnings");
    cargo(root, &clippy.split(' ').collect::<Vec<_>>())?;
    install(root, "pdfium")?;
    install(root, "verapdf")?;
    let test = "test --package depaper-processing --all-features --locked --test engines office::";
    cargo(root, &test.split(' ').collect::<Vec<_>>())
}

fn check_engines(root: &Path) -> Result<()> {
    let clippy = "clippy --package depaper-processing --package depaper --all-targets \
                  --features depaper-processing/engine-tests,depaper/engine-tests --locked \
                  -- -D warnings";
    cargo(root, &clippy.split_whitespace().collect::<Vec<_>>())?;
    install(root, "word-files")?;
    engine_tests(root, &[], &[])?;
    import_tests(root, &[])?;
    if std::env::var_os("DEPAPER_SMALL_DISK").is_none() {
        println!("not tested: a full disk, because DEPAPER_SMALL_DISK is not set");
        return Ok(());
    }
    engine_tests(root, &["full_disk", "--", "--ignored"], &[])?;
    import_tests(root, &["full_disk", "--", "--ignored"])
}

/// Most of these files have one deliberate error, so they show what must not
/// get into an archive file.
fn convert_corpus(root: &Path, part: &str) -> Result<()> {
    let folder = install(root, "verapdf-corpus")?;
    let folder = folder.to_str().ok_or("the path is not UTF-8")?;
    let environment = [("DEPAPER_CORPUS", folder), ("DEPAPER_CORPUS_PART", part)];
    let arguments = ["all_files_of_verapdf", "--", "--ignored", "--nocapture"];
    engine_tests(root, &arguments, &environment)
}

/// The imports of the server with the same programs. The database is SQLite,
/// because the tests without engines use the other ones.
fn import_tests(root: &Path, arguments: &[&str]) -> Result<()> {
    install_ptah(root)?;
    let test = "test --package depaper --features engine-tests --test engines --locked";
    let test: Vec<_> = test.split(' ').chain(arguments.iter().copied()).collect();
    cargo(root, &test)
}

fn engine_tests(root: &Path, arguments: &[&str], environment: &[(&str, &str)]) -> Result<()> {
    install(root, "pdfium")?;
    install(root, "verapdf")?;
    let test = "test --package depaper-processing --features engine-tests --locked";
    let mut test: Vec<_> = test.split(' ').collect();
    if !arguments.is_empty() {
        test.extend(["--test", "engines"]);
        test.extend(arguments);
    }
    run_cargo(root, &test, environment)
}

/// Returns the path of the pinned Ptah program.
fn install_ptah(root: &Path) -> Result<PathBuf> {
    Ok(install(root, "ptah")?.join("ptah"))
}

/// Runs the script that installs a tool, and returns its folder. The tests look
/// for the tools at the same places.
fn install(root: &Path, tool: &str) -> Result<PathBuf> {
    let directory = root.join("target").join(tool);
    let script = format!("tools/install-{tool}.sh");
    let status = Command::new(root.join(&script)).arg(&directory).status()?;
    if !status.success() {
        return Err(format!("{script} failed").into());
    }
    Ok(directory)
}

fn postgres_server() -> String {
    std::env::var("DEPAPER_TEST_POSTGRES").unwrap_or_else(|_| "127.0.0.1:55432".into())
}

fn mariadb_server() -> String {
    std::env::var("DEPAPER_TEST_MARIADB").unwrap_or_else(|_| "127.0.0.1:53306".into())
}

fn cargo(root: &Path, arguments: &[&str]) -> Result<()> {
    run_cargo(root, arguments, &[])
}

fn run_cargo(root: &Path, arguments: &[&str], environment: &[(&str, &str)]) -> Result<()> {
    let program = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(program)
        .args(arguments)
        .envs(environment.iter().copied())
        .current_dir(root)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo {} failed: {status}", arguments.join(" ")).into())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Half, programs_of};

    #[test]
    fn each_test_program_is_in_one_half() {
        let program = |name: &str, features: &[&str]| match features {
            [] => json!({ "kind": ["test"], "name": name }),
            _ => json!({ "kind": ["test"], "name": name, "required-features": features }),
        };
        let metadata = json!({ "packages": [
            { "targets": [{ "kind": ["lib"], "name": "a" }, program("pages", &[])] },
            { "targets": [program("heic", &["heic"]), program("engines", &["engine-tests"])] },
            { "targets": [program("queue", &[]), program("Zebra", &[]), program("pages", &[])] },
        ] });
        let programs = |half| Vec::from_iter(programs_of(&metadata, half));
        assert_eq!(programs(Half::First), ["Zebra", "heic", "pages"]);
        assert_eq!(programs(Half::Second), ["queue"]);
    }
}
