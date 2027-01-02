//! Repository checks. Run them with `cargo xtask <command>`.

mod guide;
mod image;
mod licenses;
mod links;
mod migration;
mod origins;
mod release;
mod sbom;
mod secrets;
mod site;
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
                         Only the test programs of one half: `a-m` or `n-z`, by
                         the first letter. `a-m` also has the unit tests, and
                         `n-z` has the tests in the documentation. For `rules`,
                         it also has the checks that are no tests.
  compare                Compare Depaper with the recorded answers of
                         paperless-ngx. docs/comparison.md has the other
                         commands, `compare --help` lists them.
  check --engines        Run all tests for the processing of documents
  corpus <part>          Convert the test files of veraPDF to PDF/A-1, 2 or 3
  migration <name>       Write a migration for each database system from the
                         changes in crates/database/layout/schema.yaml
  migration <name> <dir> The same for another layout directory
  licenses <file> [--no-default-features | <folder>[:<features>]...]
                         Write the license texts of all packages in the program
                         `depaper`, or in the Rust packages in these folders,
                         for the image. Fails if a comment in one of them
                         names a copyleft program as the origin of code, and
                         nobody has read the place. With the option, it is the
                         program without the decoder for HEIC pictures
  image <table> <texts> <versions> <folder> <file>
                         Check that each file of the image in the folder belongs
                         to a part with an allowed license and its text, and
                         write the list
  sbom <licenses> <web> <name> <file>
                         Write the list of the software in an image as SPDX,
                         from its folder with the licenses and the file
                         packages.md of the web interface
  guide <folder>         Write the offline guide for HEAD to a new folder
  site <folder> [<version>]
                         Write the guide for HEAD as HTML to a new folder. The
                         pages name the version
  links                  Ask other sites whether the pages behind the external links
                         of the documentation still exist. It needs curl and some
                         minutes
  release-check <tag>    Check that a release tag has its notes and the records of
                         the screen reader and of the check for copies
  image-tags <tag> [<published tag>...]
                         Write the names that the image of a release gets
  previous-release <tag or branch> [<published tag>...]
                         Write the release that an update to this tree begins with
  secrets <folder>       Look for the passwords, tokens and keys of a test run in
                         its logs and answers. `check` and `compare` do it at
                         the end of each run. By hand, name the folder in
                         DEPAPER_TEST_RECORDS when you run the tests.
  skills                 Check the agent skills and their generated entry points
  skills-sync            Write the generated entry points from the canonical skills

`check --databases` and `migration` need the servers of dev/compose.yaml.
`check --databases` also needs the disks of `tools/test-disks.sh mount`.
`check --engines` and `corpus` need the programs that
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
        ["check", "--part", part, "a-m"] => check_part(root(), part, Some(Half::First)),
        ["check", "--part", part, "n-z"] => check_part(root(), part, Some(Half::Second)),
        ["compare"] => compare(root(), &["check"]),
        ["compare", arguments @ ..] => compare(root(), arguments),
        ["check", "--engines"] => check_engines(root()),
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
        ["sbom", licenses, web, name, file] => sbom::write(
            root(),
            Path::new(licenses),
            Path::new(web),
            name,
            Path::new(file),
        ),
        ["guide", folder] => guide::write(Path::new(folder)),
        ["site", folder] => site::write(Path::new(folder), env!("CARGO_PKG_VERSION")),
        ["site", folder, version] => site::write(Path::new(folder), version),
        ["links"] => links::check(root()),
        ["release-check", tag] => release::ready(root(), tag),
        ["image-tags", tag, others @ ..] => {
            release::image_tags(tag, others).map(|tags| println!("{}", tags.join("\n")))
        }
        ["previous-release", name, published @ ..] => {
            if let Some(tag) = release::previous(name, published) {
                println!("{tag}");
            }
            Ok(())
        }
        ["secrets", folder] => secrets::check(Path::new(folder), &[]),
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
    static PACKAGE: std::sync::LazyLock<PathBuf> = std::sync::LazyLock::new(|| {
        // A shared target directory can reuse a binary built in another checkout.
        // Keep the build path only for callers outside this Cargo package.
        std::env::var_os("CARGO_MANIFEST_DIR")
            .filter(|_| std::env::var("CARGO_PKG_NAME").as_deref() == Ok(env!("CARGO_PKG_NAME")))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
    });
    PACKAGE
        .parent()
        .expect("xtask is a direct child of the workspace root")
}

/// The words in the names of the tests that need a server. A test that needs one
/// and has another name fails in the part `rules`, so CI forgets none.
const SERVERS: [&str; 2] = ["postgres", "mariadb"];

/// Without these features, Clippy does not see the tests that need the engines.
const ENGINE_TESTS: &str = "--features=depaper-processing/engine-tests,depaper/engine-tests";

/// Everything that needs no running program.
fn rules(root: &Path) -> Result<()> {
    cargo(root, &["fmt", "--all", "--", "--check"])?;
    skills::check(root)?;
    let clippy = "clippy --workspace --all-targets --locked";
    let warnings = ["--", "-D", "warnings"];
    let arguments = clippy.split(' ').chain([ENGINE_TESTS]).chain(warnings);
    cargo(root, &arguments.collect::<Vec<_>>())?;
    // The public image is built without the decoder for HEIC pictures.
    let plain = "clippy --package depaper-processing --no-default-features --all-targets --locked";
    cargo(root, &plain.split(' ').chain(warnings).collect::<Vec<_>>())
}

/// CI divides the test programs of each part over two jobs. A program is in a half
/// by the first letter of its name, so CI forgets no new one. Both halves should
/// need about the same time. If one gets much slower, choose another letter here
/// and in ci.yml. The logs of CI have the time of each program.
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
    with_records(root, &[], |records| {
        run_tests(root, half, selection, records)
    })
}

/// Keeps the logs and the answers of all servers in this run, and then looks for the
/// passwords, tokens and keys of the tests in there. `logs` are more files to search.
fn with_records(
    root: &Path,
    logs: &[&str],
    run: impl FnOnce(&[(&str, &str)]) -> Result<()>,
) -> Result<()> {
    let folder = root.join("target/test-records");
    match std::fs::remove_dir_all(&folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let path = folder.to_str().ok_or("the path is not UTF-8")?;
    let result = run(&[(depaper_test_records::FOLDER, path)]);
    let mut others = Vec::new();
    for place in logs {
        for entry in std::fs::read_dir(root.join(place))? {
            let path = entry?.path();
            if path
                .extension()
                .is_some_and(|end| end == "log" || end == "md" || end == "txt")
            {
                others.push(path);
            }
        }
    }
    let search = secrets::check(&folder, &others);
    // One run shows all problems. A failed search keeps the texts.
    match (result, search) {
        (Ok(()), Ok(())) => Ok(std::fs::remove_dir_all(&folder)?),
        (Err(tests), Err(search)) => Err(format!("{tests}\nerror: {search}").into()),
        (result, search) => result.and(search),
    }
}

fn run_tests(
    root: &Path,
    half: Option<Half>,
    selection: &[&str],
    environment: &[(&str, &str)],
) -> Result<()> {
    install_ptah(root)?;
    let run = |targets: &[&str]| {
        // With `--package`, the dependencies would get other features, and the
        // two halves could not share the cache of CI.
        // One run shows all failures. Otherwise the next one comes only after the
        // first one is repaired, and an hour later in CI.
        let test = ["test", "--workspace", "--locked", "--no-fail-fast"];
        let arguments = [&test, targets, &["--"], selection].concat();
        run_cargo(root, &arguments, environment)
    };
    let Some(half) = half else { return run(&[]) };
    let programs = test_programs(root, half)?;
    let mut targets: Vec<_> = programs.iter().flat_map(|name| ["--test", name]).collect();
    if half == Half::First {
        targets.extend(["--lib", "--bins"]);
        return run(&targets);
    }
    let documentation = run(&["--doc"]);
    run(&targets).and(documentation)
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
    let of_half = names.filter(|name| (name.as_str() < "n") == (half == Half::First));
    of_half.collect()
}

fn compare(root: &Path, arguments: &[&str]) -> Result<()> {
    let own = ["check", "check-takeover", "check-update"];
    if own.iter().any(|command| arguments.contains(command)) {
        install_ptah(root)?;
        install(root, "pdfium")?;
        cargo(root, &["build", "--locked", "--package", "depaper"])?;
    }
    let run = "run --quiet --locked --package depaper-comparison --";
    let run: Vec<_> = run.split(' ').chain(arguments.iter().copied()).collect();
    if arguments.contains(&"check") {
        return with_records(root, &["target/comparison"], |records| {
            run_cargo(root, &run, records)
        });
    }
    cargo(root, &run)
}

fn check_engines(root: &Path) -> Result<()> {
    install(root, "word-files")?;
    with_records(root, &[], |records| all_engine_tests(root, records))
}

fn all_engine_tests(root: &Path, records: &[(&str, &str)]) -> Result<()> {
    engine_tests(root, &["--lib", "--test", "engines"], records)?;
    // PGP/MIME needs the same PDFium and Ptah as a real import. Only
    // the engine test environment supplies a private GnuPG agent.
    engine_tests(
        root,
        &[
            "--test",
            "mail_fetches",
            "encrypted::",
            "--",
            "--test-threads=1",
        ],
        records,
    )?;
    if std::env::var_os("DEPAPER_SMALL_DISK").is_none() {
        println!("not tested: a full disk, because DEPAPER_SMALL_DISK is not set");
        return Ok(());
    }
    let full_disk = ["--test", "engines", "full_disk", "--", "--ignored"];
    engine_tests(root, &full_disk, records)
}

/// Most of these files have one deliberate error, so they show what must not
/// get into an archive file.
fn convert_corpus(root: &Path, part: &str) -> Result<()> {
    let folder = install(root, "verapdf-corpus")?;
    let folder = folder.to_str().ok_or("the path is not UTF-8")?;
    let environment = [("DEPAPER_CORPUS", folder), ("DEPAPER_CORPUS_PART", part)];
    let name = "all_files_of_verapdf";
    let arguments = ["--test", "engines", name, "--", "--ignored", "--nocapture"];
    engine_tests(root, &arguments, &environment)
}

/// The tests of the processing and of the imports by the server, which start the
/// same programs. The database is SQLite, because the tests without engines use the
/// other ones.
fn engine_tests(root: &Path, arguments: &[&str], environment: &[(&str, &str)]) -> Result<()> {
    install(root, "pdfium")?;
    install(root, "verapdf")?;
    install_ptah(root)?;
    // Always both packages: with one of them, the dependencies would get other
    // features, and Cargo would compile and keep most of them twice.
    let test = "test --package depaper-processing --package depaper --locked";
    let test: Vec<_> = test.split(' ').chain([ENGINE_TESTS]).collect();
    run_cargo(root, &[&test, arguments].concat(), environment)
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

    use super::*;

    #[test]
    fn each_test_program_is_in_one_half() {
        let program = |name: &str, features: &[&str]| match features {
            [] => json!({ "kind": ["test"], "name": name }),
            _ => json!({ "kind": ["test"], "name": name, "required-features": features }),
        };
        let metadata = json!({ "packages": [
            { "targets": [{ "kind": ["lib"], "name": "a" }, program("killed", &[])] },
            { "targets": [program("heic", &["heic"]), program("engines", &["engine-tests"])] },
            { "targets": [program("notes", &[]), program("Zebra", &[]), program("mails", &[])] },
        ] });
        let programs = |half| Vec::from_iter(programs_of(&metadata, half));
        assert_eq!(programs(Half::First), ["Zebra", "heic", "killed", "mails"]);
        assert_eq!(programs(Half::Second), ["notes"]);
    }

    /// Only CI on Linux uses the script. macOS has no `timeout`.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_download_that_hangs_has_a_second_try() {
        use std::os::unix::fs::PermissionsExt;

        let folder = std::env::temp_dir().join(format!("depaper-fetch-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = |name: &str, script: &str| {
            let path = folder.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let tries = folder.join("tries");
        let path = std::env::var("PATH").unwrap();
        let run = |hangs: usize| {
            let count = format!(
                "echo \"$*\" >> {0}; [ $(wc -l < {0}) -gt {hangs} ]",
                tries.display()
            );
            program("cargo", &format!("{count} || exec sleep 60"));
            let _ = std::fs::remove_file(&tries);
            let end = Command::new(root().join("tools/fetch-dependencies.sh"))
                .arg("1")
                .env("PATH", format!("{}:{path}", folder.display()))
                .output()
                .unwrap();
            let output = String::from_utf8(end.stdout).unwrap();
            let tries = std::fs::read_to_string(&tries).unwrap();
            (end.status.success(), tries.lines().count(), output)
        };
        program("rustc", "echo this-host");
        assert_eq!(run(0), (true, 1, String::new()));
        let (is_done, tries, output) = run(1);
        assert_eq!((is_done, tries), (true, 2));
        assert!(output.starts_with("::warning::Try 1 "), "{output}");
        let (is_done, tries, output) = run(9);
        assert_eq!((is_done, tries), (false, 3));
        assert!(
            output.contains("::error::Cargo cannot download"),
            "{output}"
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
}
