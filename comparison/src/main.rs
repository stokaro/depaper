use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use depaper_comparison::check::{Changes, List, PassedBefore, Results};
use depaper_comparison::corpus::{self, Answers, Corpus};
use depaper_comparison::depaper::{Depaper, Old};
use depaper_comparison::reference::{self, Database, Part, Reference, System};
use depaper_comparison::replay::{Mistake, NoMistake, Rename, Replay};
use depaper_comparison::run::Server;
use depaper_comparison::update::{self, Tables};
use depaper_comparison::{Case, Suite, counts, report};

/// Compares the external behavior of Depaper with paperless-ngx
#[derive(Parser)]
struct Arguments {
    /// The folder for logs, reports and the state of a kept reference
    #[arg(long, default_value = "target/comparison", global = true)]
    output: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Compare Depaper with the recorded answers
    Check {
        #[command(flatten)]
        filter: Filter,
        #[command(flatten)]
        programs: Programs,
        #[command(flatten)]
        listing: Listing,
    },
    /// Fill the reference, start Depaper on what it leaves, and run the cases
    /// that only read
    CheckTakeover {
        /// Only the cases whose names begin like this, for example `tags/`
        filter: Option<String>,
        /// The database of the reference. The default is one after the other
        #[arg(long)]
        system: Option<System>,
        /// Import a fresh SQLite reference export into an empty installation
        #[arg(long, conflicts_with = "system")]
        from_export: bool,
        #[command(flatten)]
        programs: Programs,
        #[command(flatten)]
        listing: Listing,
    },
    /// Fill an earlier version of Depaper, start this one on its files and its
    /// database, and run the cases that only read
    CheckUpdate {
        /// Only the cases whose names begin like this, for example `tags/`
        filter: Option<String>,
        /// The folder with the earlier version, from tools/earlier-version.sh
        #[arg(long)]
        from: PathBuf,
        /// The database. The default is one after the other
        #[arg(long)]
        system: Option<System>,
        #[command(flatten)]
        programs: Programs,
        #[command(flatten)]
        listing: Listing,
    },
    /// Start the reference and compare it with its recorded answers
    CheckReference {
        #[command(flatten)]
        filter: Filter,
        /// Only one of several parts of the cases, for example `1/3`, so that
        /// several computers can share the work
        #[arg(long)]
        part: Option<Share>,
        /// Leave the reference running for the next command
        #[arg(long)]
        keep: bool,
    },
    /// Start the reference and record its answers
    Record {
        #[command(flatten)]
        filter: Filter,
        /// Only the cases without a valid recording: the new ones, and the ones
        /// whose steps or files changed
        #[arg(long)]
        changed: bool,
        /// Leave the reference running for the next command
        #[arg(long)]
        keep: bool,
    },
    /// Remove a reference that was left running
    Stop,
    /// Serve the recorded answers
    Replay {
        #[arg(long, default_value_t = 18018)]
        port: u16,
        /// Change the name of a field in all answers
        #[arg(long, value_name = "OLD=NEW")]
        rename: Option<Rename>,
    },
}

#[derive(Args)]
struct Programs {
    /// The program of Depaper. The default is the one that Cargo built beside
    /// this suite
    #[arg(long)]
    program: Option<PathBuf>,
    #[arg(long, default_value = "target/ptah/ptah")]
    ptah: PathBuf,
    /// The folder with the library PDFium
    #[arg(long, default_value = "target/pdfium")]
    pdfium: PathBuf,
}

impl Programs {
    /// The three are in one folder, as an installation without containers has them.
    fn of(folder: &Path) -> Self {
        Self {
            program: Some(folder.join("depaper")),
            ptah: folder.join("ptah"),
            pdfium: folder.into(),
        }
    }

    fn program(&self) -> Result<PathBuf> {
        match &self.program {
            Some(program) => Ok(program.clone()),
            None => Ok(std::env::current_exe()?.with_file_name("depaper")),
        }
    }

    fn tools(&self) -> [(&'static str, PathBuf); 2] {
        let pdfium = format!("libpdfium{}", std::env::consts::DLL_SUFFIX);
        [
            ("DEPAPER_PTAH", self.ptah.clone()),
            ("DEPAPER_PDFIUM", self.pdfium.join(pdfium)),
        ]
    }

    fn start(&self, suite: &Suite, log: &Path, old: Old) -> Result<Depaper> {
        Depaper::start(suite, &self.program()?, self.tools(), log, old)
    }
}

/// What to do with the list of the cases that pass.
#[derive(Args)]
struct Listing {
    /// Add the cases that pass now to the list
    #[arg(long)]
    accept: bool,
    /// Remove a case from the list, for example `tags/list` or only
    /// `tags/list (viewer, v9)`. It passed before, so say why in the pull
    /// request
    #[arg(long, value_name = "CASE")]
    remove: Vec<String>,
    /// Do not fail when a case passes that is not in the list
    #[arg(long)]
    allow_unlisted: bool,
}

#[derive(Args)]
struct Filter {
    /// Only the cases whose names begin like this, for example `tags/`
    filter: Option<String>,
    /// Leave the search part out. It has its own data and takes some minutes
    #[arg(long)]
    skip_corpus: bool,
}

impl Filter {
    fn wants(&self, id: &str) -> bool {
        self.filter
            .as_ref()
            .is_none_or(|start| id.starts_with(start))
    }

    /// The search part has its own data. It runs only as a whole.
    fn wants_corpus(&self) -> bool {
        !self.skip_corpus
            && self
                .filter
                .as_ref()
                .is_none_or(|filter| filter.starts_with("corpus"))
    }

    fn wants_cases(&self) -> bool {
        let filter = self.filter.as_ref();
        filter.is_none_or(|filter| !filter.starts_with("corpus"))
    }

    /// Whether the case ran. The synthetic data is always created.
    fn ran(&self, id: &str) -> bool {
        if id.starts_with(corpus::PREFIX) {
            return self.wants_corpus();
        }
        self.wants_cases() && (id.starts_with("data/") || self.wants(id))
    }

    /// Whether all cases ran that this pattern can describe.
    fn ran_all(&self, pattern: &str) -> bool {
        if pattern.starts_with(corpus::PREFIX) {
            return self.wants_corpus();
        }
        self.filter.is_none()
    }
}

/// One of several parts of the cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Share {
    /// From 1.
    number: usize,
    of: usize,
}

impl Share {
    /// Leaves the cases of this part. The slow cases stand together in a few
    /// files, so each part gets some of every file.
    fn take(self, suite: &mut Suite) {
        let mut parts = (1..=self.of).cycle();
        for (_, cases) in &mut suite.cases {
            cases.retain(|_| parts.next() == Some(self.number));
        }
    }
}

impl std::str::FromStr for Share {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let numbers = text.split_once('/');
        let numbers = numbers.and_then(|(one, of)| Some((one.parse().ok()?, of.parse().ok()?)));
        match numbers {
            Some((number, of)) if (1..=of).contains(&number) => Ok(Self { number, of }),
            _ => Err("write it like 1/3"),
        }
    }
}

fn main() -> ExitCode {
    match run(&Arguments::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Returns whether everything is as expected.
fn run(arguments: &Arguments) -> Result<bool> {
    let output = &arguments.output;
    std::fs::create_dir_all(output)?;
    let mut suite = Suite::read()?;
    match &arguments.command {
        Command::Check {
            filter,
            programs,
            listing,
        } => {
            let start =
                |log: &str| programs.start(&suite, &output.join(log), Old::nothing(&suite)?);
            let mut results = Results::default();
            if filter.wants_cases() {
                let depaper = start("depaper.log")?;
                results.add_cases(&suite, &mut depaper.server(), true, |case| {
                    filter.wants(&case.id)
                })?;
            }
            if filter.wants_corpus() {
                let mut depaper = start("depaper-corpus.log")?;
                let log = output.join("depaper-corpus-near.log");
                let answers = answers_of_depaper(&suite.corpus, &mut depaper, &log);
                results.add_search(&suite, answers.map_err(|error| format!("{error:#}")))?;
            }
            let ran = |line: &str| filter.ran(line);
            let is_good = conclude(&suite, output, &results, List::New, listing, ran)?;
            let unused = results.unused(&suite, |entry| filter.ran_all(&entry.case));
            for entry in &unused {
                println!("no case needs this entry of differences.yaml: {entry}");
            }
            Ok(is_good && unused.is_empty())
        }
        Command::CheckTakeover {
            filter,
            system,
            from_export,
            programs,
            listing,
        } => {
            let wanted = |id: &str| filter.as_ref().is_none_or(|start| id.starts_with(start));
            let changing = changing(&suite);
            let ran = |line: &str| only_read(line, &changing, wanted);
            let (system, list, method) = if *from_export {
                (Some(System::Sqlite), List::Imported, "import")
            } else {
                (*system, List::TakenOver, "takeover")
            };
            let systems = [System::Sqlite, System::Postgres, System::MariaDb].into_iter();
            let mut is_good = true;
            for system in systems.filter(|one| system.is_none_or(|system| system == *one)) {
                println!("The reference has the database {system:?}.");
                let output = &output.join(format!("{method}-{system:?}").to_lowercase());
                let part = Part::Takeover(system);
                let reference = Reference::start(&suite, output, part)?;
                let mut server = reference.server()?;
                server.fill(&suite, &mut |_, _, _| Ok(()))?;
                let before = counts::of_reference(&suite, &server)?;
                // Depaper goes on with the same system, so it has to give the same name.
                let database = counts::database_type(&server)?;
                server.names.insert("database.used", database)?;
                let old = if *from_export {
                    reference.export(&server)?
                } else {
                    reference.leave(&server, part)?
                };
                let depaper = programs.start(&suite, &output.join("depaper.log"), old)?;
                let mut server = depaper.server();
                if *from_export {
                    server.renew_tokens(&suite)?;
                }
                let counts = counts::compare(&before, &server)?;
                let mut results = Results::default();
                results.add_cases(&suite, &mut server, false, |case| {
                    wanted(&case.id) && case.only_reads()
                })?;
                is_good &= conclude(&suite, output, &results, list, listing, ran)?;
                for count in counts {
                    println!("{count}");
                    // The exporter omits the task queue and its history.
                    is_good &= if *from_export && count.list == "/api/tasks/" {
                        count.depaper == Some(0)
                    } else {
                        count.is_good()
                    };
                }
            }
            Ok(is_good)
        }
        Command::CheckUpdate {
            filter,
            from,
            system,
            programs,
            listing,
        } => {
            let wanted = |id: &str| filter.as_ref().is_none_or(|start| id.starts_with(start));
            let changing = changing(&suite);
            let ran = |line: &str| only_read(line, &changing, wanted);
            let systems = [System::Sqlite, System::Postgres, System::MariaDb].into_iter();
            let mut is_good = true;
            for system in systems.filter(|one| system.is_none_or(|system| system == *one)) {
                println!("The earlier Depaper has the database {system:?}.");
                let output = &output.join(format!("update-{system:?}").to_lowercase());
                std::fs::create_dir_all(output)?;
                let update = Update {
                    suite: &suite,
                    earlier: &Programs::of(from),
                    now: programs,
                    output,
                    system,
                };
                // The cases need the synthetic data as it is, so the other things are in an
                // installation of their own.
                let mut results = Results::default();
                is_good &= update.run(&mut |moment, server| match moment {
                    Moment::Before => Ok(()),
                    Moment::After => results.add_cases(&suite, server, false, |case| {
                        wanted(&case.id) && case.only_reads()
                    }),
                })?;
                is_good &= conclude(&suite, output, &results, List::New, listing, ran)?;
                is_good &= update.with_extras()?;
            }
            Ok(is_good)
        }
        Command::CheckReference { filter, part, keep } => {
            if let Some(part) = part {
                part.take(&mut suite);
            }
            let mut results = Results::default();
            let mut leftovers = Ok(());
            if filter.wants_cases() {
                let wanted = |case: &Case| filter.wants(&case.id);
                let reference = Reference::start_for(&suite, output, wanted)?;
                let mut server = reference.server()?;
                let fill = !reference.is_filled(&suite.checksum()?)?;
                results.add_cases(&suite, &mut server, fill, wanted)?;
                finish(reference, *keep, suite.checksum()?, &server)?;
                leftovers = server.check_leftovers();
            }
            if filter.wants_corpus() {
                let mut reference = Reference::start(&suite, output, Part::Corpus)?;
                let server = reference.server()?;
                let answers = answers_of_reference(&suite, &mut reference, &server, *keep)?;
                results.add_search(&suite, Ok(answers))?;
                finish(reference, *keep, suite.corpus.checksum(), &server)?;
            }
            show(&results);
            leftovers?;
            Ok(results.failures().count() == 0)
        }
        Command::Record {
            filter,
            changed,
            keep,
        } => {
            let stale = suite.without_recording()?;
            let wanted =
                |case: &Case| filter.wants(&case.id) && (!changed || stale.contains(&case.id));
            let mut cases = suite.cases.iter().flat_map(|(_, cases)| cases);
            if filter.wants_cases() && (!changed || cases.any(wanted)) {
                let reference = Reference::start_for(&suite, output, wanted)?;
                let mut server = reference.server()?;
                suite.description = reference::record_operations(
                    &server,
                    &suite.directory.join("operations.json"),
                )?;
                let fill = !reference.is_filled(&suite.checksum()?)?;
                let recorded = reference::record(&suite, &mut server, fill, wanted);
                finish(reference, *keep, suite.checksum()?, &server)?;
                recorded?;
            }
            if filter.wants_corpus() && (!changed || !suite.corpus.is_current(&suite.corpus_file()))
            {
                let mut reference = Reference::start(&suite, output, Part::Corpus)?;
                let server = reference.server()?;
                let answers = answers_of_reference(&suite, &mut reference, &server, *keep)?;
                finish(reference, *keep, suite.corpus.checksum(), &server)?;
                suite.corpus.write(&suite.corpus_file(), answers)?;
            }
            Ok(true)
        }
        Command::Stop => {
            for part in [Part::Cases, Part::Corpus] {
                Reference::stop_kept(&suite, output, part)?;
            }
            Ok(true)
        }
        Command::Replay { port, rename } => {
            let mistake: Box<dyn Mistake> = match rename.clone() {
                Some(rename) => Box::new(rename),
                None => Box::new(NoMistake),
            };
            println!("{}", Replay::start(suite, *port, mistake)?);
            loop {
                std::thread::park();
            }
        }
    }
}

/// One update of a filled installation.
struct Update<'a> {
    suite: &'a Suite,
    earlier: &'a Programs,
    now: &'a Programs,
    output: &'a Path,
    system: System,
}

/// What the test does before the earlier version ends, and after the update.
enum Moment {
    Before,
    After,
}

impl Update<'_> {
    /// Fills the earlier version, starts this one on its data and looks for losses. Returns
    /// whether nothing is missing. `look` gets the server after the update.
    fn run(&self, look: &mut dyn FnMut(Moment, &mut Server) -> Result<()>) -> Result<bool> {
        let Self {
            suite,
            output,
            system,
            ..
        } = *self;
        let database = Database::start(suite, system)?;
        let tables = |depaper: &Depaper| match &database {
            Some(database) => Tables::read(system, |sql| database.ask(system, sql)),
            None => Tables::read(system, |sql| depaper.ask(sql)),
        };
        let mut old = Old::nothing(suite)?;
        old.settings
            .extend(database.iter().flat_map(Database::settings));
        let log = output.join("depaper-earlier.log");
        let earlier = self.earlier.start(suite, &log, old)?;
        let mut server = earlier.server();
        let mut filled = Results::default();
        filled.add_cases(suite, &mut server, true, |_| false)?;
        let refused: Vec<_> = filled.failures().collect();
        for (variant, problems) in &refused {
            println!("the earlier version does not take this data: {variant}");
            for problem in *problems {
                println!("    {problem}");
            }
        }
        look(Moment::Before, &mut server)?;
        // This version goes on with the same system, so it has to give the same name.
        let name = counts::database_type(&server)?;
        server.names.insert("database.used", name)?;
        let lists = counts::of_earlier(&server)?;
        let before = (tables(&earlier)?, earlier.documents()?);
        let names = server.names.clone();
        // It holds the files of the earlier version.
        drop(server);
        let log = output.join("depaper.log");
        let depaper = earlier.update(&self.now.program()?, self.now.tools(), names, &log)?;
        let mut server = depaper.server();
        let after = (tables(&depaper)?, depaper.documents()?);
        let mut losses = counts::changes(&lists, &server)?;
        losses.extend(before.0.losses(&after.0));
        losses.extend(update::lost_files(&before.1, &after.1));
        for loss in &losses {
            println!("{loss}");
        }
        println!(
            "{} lists, {} files and all tables were compared. These tables had no row: {}",
            lists.len(),
            before.1.len(),
            before.0.empty().join(", ")
        );
        look(Moment::After, &mut server)?;
        Ok(refused.is_empty() && losses.is_empty())
    }

    /// The same with things that the synthetic data does not have.
    fn with_extras(&self) -> Result<bool> {
        let mut answers = BTreeMap::new();
        let mut changes = Vec::new();
        let is_complete = self.run(&mut |moment, server| {
            match moment {
                Moment::Before => {
                    update::prepare(self.suite, server)?;
                    answers = update::answers(self.suite, server)?;
                }
                Moment::After => {
                    changes = update::changed(&answers, &update::answers(self.suite, server)?)?;
                }
            }
            Ok(())
        })?;
        println!("{} questions got an answer before and after", answers.len());
        for change in &changes {
            println!("{change}");
        }
        Ok(is_complete && changes.is_empty())
    }
}

/// The cases that change something.
fn changing(suite: &Suite) -> HashSet<&str> {
    let cases = suite.cases.iter().flat_map(|(_, cases)| cases);
    cases
        .filter(|case| !case.only_reads())
        .map(|case| case.id.as_str())
        .collect()
}

/// Whether a line of a list belongs to a wanted case that only reads. After a takeover
/// or an update, no other one runs.
fn only_read(line: &str, changing: &HashSet<&str>, wanted: impl Fn(&str) -> bool) -> bool {
    let case = line.rsplit_once(" (").map_or(line, |(case, _)| case);
    let is_data = ["data/", corpus::PREFIX]
        .iter()
        .any(|start| case.starts_with(start));
    wanted(case) && !is_data && !changing.contains(case)
}

fn answers_of_depaper(corpus: &Corpus, depaper: &mut Depaper, log: &Path) -> Result<Answers> {
    let server = depaper.server();
    corpus.fill(&server)?;
    let mut answers = corpus.ask(&server)?;
    depaper.restart(&[corpus::NEAR], log)?;
    answers.extend(corpus.ask_near(&depaper.server())?);
    Ok(answers)
}

/// With `keep`, the reference gets its usual settings again for the next run.
fn answers_of_reference(
    suite: &Suite,
    reference: &mut Reference,
    server: &Server,
    keep: bool,
) -> Result<Answers> {
    let corpus = &suite.corpus;
    if !reference.is_filled(&corpus.checksum())? {
        corpus.fill(server)?;
        Corpus::wait_for_similar_documents(server)?;
    }
    let mut answers = corpus.ask(server)?;
    reference.restart(suite, true)?;
    answers.extend(corpus.ask_near(server)?);
    if keep {
        reference.restart(suite, false)?;
    }
    Ok(answers)
}

fn finish(reference: Reference, keep: bool, data: String, server: &Server) -> Result<()> {
    if keep {
        reference.keep(data, server)
    } else {
        reference.stop()
    }
}

/// Writes the report and compares the results with the list of cases that
/// passed before. `ran` says whether the case of a line ran.
fn conclude(
    suite: &Suite,
    output: &Path,
    results: &Results,
    list: List,
    listing: &Listing,
    ran: impl Fn(&str) -> bool,
) -> Result<bool> {
    let text = report::write(suite, results, "Depaper");
    let mut failures = String::new();
    for (variant, problems) in results.failures() {
        failures += &format!("{variant}\n");
        for problem in problems {
            failures += &format!("    {problem}\n");
        }
    }
    std::fs::write(output.join("report.md"), &text)?;
    std::fs::write(output.join("failures.txt"), failures)?;
    println!("{}", text.split("<details>").next().unwrap_or_default());
    println!(
        "The whole report is in {0}/report.md, and all differences are in {0}/failures.txt.",
        output.display()
    );
    let mut before = PassedBefore::read(suite, list)?;
    for case in &listing.remove {
        before.remove(case)?;
    }
    // A takeover retains the whole database. An export omits the task history
    // and the results of maintenance jobs, so it has its own list.
    let both = before.and(&PassedBefore::read(suite, List::New)?);
    let expected = if list == List::TakenOver {
        &both
    } else {
        &before
    };
    let changes = expected.compare(results, ran);
    if listing.accept {
        before.accept(&changes);
        println!("{} cases added to {}", changes.won.len(), list.file());
    }
    if listing.accept || !listing.remove.is_empty() {
        before.write(suite)?;
    }
    let allow_unlisted = listing.accept || listing.allow_unlisted;
    Ok(judge(results, &changes, list, allow_unlisted))
}

fn show(results: &Results) {
    for (variant, problems) in results.failures() {
        println!("{variant}");
        for problem in problems {
            println!("    {problem}");
        }
    }
    println!(
        "{} of {} cases differ",
        results.failures().count(),
        results.checked.len()
    );
}

/// A case that passed before must pass now, and a new one must be in the list.
/// Otherwise nobody would see when it fails later.
fn judge(results: &Results, changes: &Changes, list: List, allow_unlisted: bool) -> bool {
    let (file, command) = (list.file(), list.command());
    for line in &changes.lost {
        let mut failures = results.failures();
        match failures.find(|(variant, _)| variant.to_string() == *line) {
            Some((_, problems)) => {
                println!("passed before and fails now: {line}");
                for problem in problems {
                    println!("    {problem}");
                }
            }
            None => println!("is in {file}, but there is no such case: {line}"),
        }
    }
    if !changes.lost.is_empty() {
        println!(
            "If this is right, run `{command} --remove <case>` and say why in the pull request."
        );
    }
    if !allow_unlisted && !changes.won.is_empty() {
        for line in &changes.won {
            println!("passes now, but is not in {file}: {line}");
        }
        println!("Run `{command} --accept` and commit {file}.");
    }
    changes.lost.is_empty() && (allow_unlisted || changes.won.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_case_is_in_one_part() {
        let names = |suite: &Suite| {
            let cases = suite.cases.iter().flat_map(|(_, cases)| cases);
            cases.map(|case| case.id.clone()).collect::<Vec<_>>()
        };
        let mut all = names(&Suite::read().unwrap());
        let mut parts = Vec::new();
        for text in ["1/3", "2/3", "3/3"] {
            let mut suite = Suite::read().unwrap();
            text.parse::<Share>().unwrap().take(&mut suite);
            let part = names(&suite);
            assert!(part.len().abs_diff(all.len() / 3) <= 1, "{text}");
            parts.extend(part);
        }
        all.sort();
        parts.sort();
        assert_eq!(parts, all);
        for wrong in ["", "3", "0/3", "4/3", "1/", "a/b"] {
            assert!(wrong.parse::<Share>().is_err(), "{wrong}");
        }
    }
}
