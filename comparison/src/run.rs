//! Runs cases against one server.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail, ensure};
use depaper_test_records::Place;
use serde_json::{Map, Value, json};

use crate::Suite;
use crate::case::{Case, Step};
use crate::client::{Body, Client, Live, Part, form_body, multipart_body};
use crate::clock::{Clock, Period};
use crate::exported;
use crate::leftovers::Objects;
use crate::limit;
use crate::names::Names;
use crate::operations::Operation;
use crate::path::Pattern;
use crate::recording::checksum;
use crate::rules::{self, Answer, RawAnswer};
use crate::totp;

/// How long it waits for the first entry of a list. An import is in the list of
/// tasks soon after the upload. A server without tasks must not stop the run for
/// minutes.
const LONGEST_WAIT_FOR_ENTRY: Duration = Duration::from_secs(10);

/// The synthetic documents are imported on one day. The suite waits for the next
/// one if this day has less time left.
const TIME_TO_FILL: time::Duration = time::Duration::minutes(5);

/// How long `heard` waits when the case names no last message.
const SILENCE: Duration = Duration::from_secs(2);

/// How long one case may take. The steps of a case have shorter limits, but not all of
/// them.
const LONGEST_CASE: Duration = Duration::from_mins(5);

/// The folder where the script in `data/script.sh` writes.
pub const SCRIPTS: &str = "scripts";

/// How long `until` and `heard` wait, for example for an import. The tasks of a
/// broken server never end. With the full time for each of them, a run would
/// last longer than its job, and nobody would get the report.
pub struct Patience {
    longest: Duration,
    /// How many waits in a row had no result.
    in_vain: Cell<u32>,
}

impl Patience {
    pub fn new(longest: Duration) -> Self {
        Self {
            longest,
            in_vain: Cell::new(0),
        }
    }

    fn longest(&self) -> Duration {
        if self.in_vain.get() < 2 {
            self.longest
        } else {
            self.longest / 100
        }
    }

    fn note(&self, has_result: bool) {
        let in_vain = if has_result {
            0
        } else {
            self.in_vain.get() + 1
        };
        self.in_vain.set(in_vain);
    }
}

impl Default for Patience {
    fn default() -> Self {
        Self::new(Duration::from_secs(120))
    }
}

/// The name of a file in the consumption folder until it is complete. Both
/// servers leave a name without an ending alone.
pub const PART: &str = ".part";

/// The computer or the container of a server.
pub trait Host {
    /// The files below a folder.
    fn files(&self, folder: &str) -> Result<BTreeMap<String, Vec<u8>>>;

    /// Runs a maintenance command with additional settings, and returns its exit
    /// code. Nobody sees what it prints, because the reference can print an
    /// error trace.
    fn run(&self, command: &str, settings: &BTreeMap<String, String>) -> Result<i32>;

    /// Puts a complete file into the consumption folder.
    fn put(&self, name: &str, content: &[u8]) -> Result<()>;

    /// Takes a file out of the consumption folder, if it is still there.
    fn take(&self, name: &str) -> Result<()>;

    /// The path of the media folder in settings and variables.
    fn media(&self) -> String;
}

/// A running server with the synthetic data.
pub struct Server {
    pub client: Client,
    pub names: Names,
    pub clock: Clock,
    /// The server that plays recordings back has none, and neither has it a
    /// live connection. It does not run the cases that need them.
    pub host: Option<Box<dyn Host>>,
    /// The cases that did not undo what they changed. `None` does not look for
    /// them.
    pub leftovers: Option<Vec<String>>,
    pub patience: Patience,
}

/// Takes the results of one variant.
pub type Done<'a> = dyn FnMut(&Case, Variant, Vec<Outcome>) -> Result<()> + 'a;

/// The header that tells the server for recordings which answer to send.
pub const LABEL: &str = "x-comparison";

/// The value of this header for a step.
pub fn label(variant: &Variant, index: usize) -> String {
    checksum(&format!("{variant}#{index}"))
}

/// A case for one user and one version of the API.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Variant {
    pub case: String,
    pub user: String,
    pub version: u8,
}

impl std::fmt::Display for Variant {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} ({}, v{})",
            self.case, self.user, self.version
        )
    }
}

/// The result of one step. An error says why there is no answer.
pub struct Outcome {
    pub operation: Operation,
    pub answer: Result<Answer, String>,
    /// The fields of `only` that a good answer does not have.
    pub missing: Vec<String>,
}

impl Server {
    /// The server of `replay.rs`.
    pub fn of_recordings(suite: &Suite, address: &str) -> Result<Self> {
        Ok(Self {
            client: Client::new(address),
            names: suite.passwords()?,
            clock: Clock::own(),
            host: None,
            leftovers: None,
            patience: Patience::default(),
        })
    }

    /// Waits for the next day if the current one is almost over.
    pub fn wait_for_enough_time(&self) {
        let left = rules::time_until_midnight(self.clock.now());
        if left < TIME_TO_FILL {
            println!(
                "waiting {} seconds for the next day",
                left.whole_seconds() + 1
            );
            std::thread::sleep(left.unsigned_abs() + Duration::from_secs(1));
        }
    }

    /// Creates the synthetic data.
    pub fn fill(&mut self, suite: &Suite, done: &mut Done) -> Result<()> {
        self.wait_for_enough_time();
        for case in &suite.data {
            within_case(case, || -> Result<()> {
                for variant in case.variants() {
                    let outcomes = self.run_variant(suite, case, &variant, true);
                    done(case, variant, outcomes)?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Runs cases that have no recording, and returns each answer with the name of its step.
    /// Later cases know the names of objects from earlier ones.
    pub fn ask(&mut self, suite: &Suite, cases: &[Case]) -> Result<Vec<(String, Answer)>> {
        let mut answers = Vec::new();
        for case in cases {
            within_case(case, || -> Result<()> {
                for variant in case.variants() {
                    let outcomes = self.run_variant(suite, case, &variant, true);
                    for (step, outcome) in case.steps.iter().zip(outcomes) {
                        let name = format!("{variant}: {}", step.title());
                        let answer = outcome.answer.map_err(|error| anyhow!("{name}: {error}"))?;
                        answers.push((name, answer));
                    }
                }
                Ok(())
            })?;
        }
        Ok(answers)
    }

    /// An export leaves out API tokens. Request new ones with the imported
    /// accounts. No other setup step may change the restored data.
    pub fn renew_tokens(&mut self, suite: &Suite) -> Result<()> {
        for case in &suite.data {
            let [step] = case.steps.as_slice() else {
                continue;
            };
            if step.request.as_deref() != Some("POST /api/token/") {
                continue;
            }
            for variant in case.variants() {
                let outcomes = self.run_variant(suite, case, &variant, true);
                for outcome in outcomes {
                    ensure!(
                        outcome.answer.is_ok_and(|answer| answer.status == 200),
                        "could not renew the token for {variant}"
                    );
                }
            }
        }
        Ok(())
    }

    /// Runs first the cases that only read, so that all of them see the
    /// synthetic data as it was created.
    pub fn run(
        &mut self,
        suite: &Suite,
        wanted: impl Fn(&Case) -> bool,
        done: &mut Done,
    ) -> Result<()> {
        let cases = suite
            .cases
            .iter()
            .flat_map(|(_, cases)| cases)
            .filter(|case| wanted(case));
        let (reading, changing): (Vec<_>, Vec<_>) = cases.partition(|case| case.only_reads());
        let mut before = match self.leftovers {
            Some(_) if !changing.is_empty() => Some(Objects::of(&self.client, &self.names)?),
            _ => None,
        };
        let mut watch = Watch::default();
        for case in reading.into_iter().chain(changing) {
            if self.host.is_none() && case.steps.iter().any(Step::needs_host) {
                continue;
            }
            watch.begin(case);
            within_case(case, || -> Result<()> {
                for variant in case.variants() {
                    let outcomes = self.run_variant(suite, case, &variant, false);
                    done(case, variant, outcomes)?;
                }
                if let (false, Some(before)) = (case.only_reads(), &mut before) {
                    let after = Objects::of(&self.client, &self.names)?;
                    let changes = before.changes(&after).into_iter();
                    let changes = changes.map(|change| format!("{}: {change}", case.id));
                    self.leftovers.get_or_insert_default().extend(changes);
                    *before = after;
                }
                Ok(())
            })?;
        }
        watch.end();
        Ok(())
    }

    pub fn check_leftovers(&self) -> Result<()> {
        let leftovers = self.leftovers.as_deref().unwrap_or_default();
        ensure!(
            leftovers.is_empty(),
            "these cases do not undo what they changed, so later cases see other data:\n{}",
            leftovers.join("\n")
        );
        Ok(())
    }

    /// `keep` leaves the names of the case for the next ones.
    fn run_variant(
        &mut self,
        suite: &Suite,
        case: &Case,
        variant: &Variant,
        keep: bool,
    ) -> Vec<Outcome> {
        let mut scene = Scene {
            clock: self.clock,
            times: self.clock.case(),
            codes: BTreeSet::new(),
            suite,
            client: &self.client,
            host: self.host.as_deref(),
            patience: &self.patience,
            names: self.names.clone(),
            live: BTreeMap::new(),
            today: [rules::today(), rules::today()],
        };
        let outcomes = case.steps.iter().enumerate().map(|(index, step)| {
            limit::step(&format!("step {} of {variant}", index + 1));
            scene.run(step, variant, &label(variant, index))
        });
        let outcomes = outcomes.collect();
        if keep {
            self.names = scene.names;
        }
        if !case.only_reads() {
            std::thread::sleep(self.clock.pause());
        }
        outcomes
    }
}

/// Says which case runs now, so that the last line of a job names the one that hangs.
fn within_case<T>(case: &Case, work: impl FnOnce() -> T) -> T {
    println!("{}", case.id);
    limit::within(LONGEST_CASE, &format!("the case {}", case.id), work)
}

/// Tells how long the cases of one file took, as soon as they are done. So a run
/// that somebody stops says something too.
#[derive(Default)]
struct Watch {
    file: String,
    cases: usize,
    since: Option<Instant>,
}

impl Watch {
    /// Less than this is not worth a line.
    const SHORTEST: Duration = Duration::from_secs(10);

    fn begin(&mut self, case: &Case) {
        let file = case.id.split('/').next().unwrap_or_default();
        if file != self.file {
            self.end();
            file.clone_into(&mut self.file);
        }
        self.cases += 1;
        self.since.get_or_insert_with(Instant::now);
    }

    fn end(&mut self) {
        let took = self.since.take().map(|since| since.elapsed());
        let cases = std::mem::take(&mut self.cases);
        if let Some(took) = took.filter(|took| *took >= Self::SHORTEST) {
            println!("{}: {cases} cases took {} s", self.file, took.as_secs());
        }
    }
}

impl Case {
    pub fn variants(&self) -> impl Iterator<Item = Variant> {
        self.versions.iter().flat_map(|version| {
            self.users.iter().map(|user| Variant {
                case: self.id.clone(),
                user: user.clone(),
                version: *version,
            })
        })
    }
}

/// The state of one variant while its steps run.
struct Scene<'a> {
    suite: &'a Suite,
    client: &'a Client,
    host: Option<&'a dyn Host>,
    patience: &'a Patience,
    names: Names,
    live: BTreeMap<String, Live>,
    clock: Clock,
    times: Period,
    /// The codes of authenticator apps that were sent: a name and a period.
    codes: BTreeSet<(String, i64)>,
    /// The dates of the first and of the current step.
    today: [String; 2],
}

impl Scene<'_> {
    fn run(&mut self, step: &Step, variant: &Variant, label: &str) -> Outcome {
        let title = step.title();
        let (method, address) = title.split_once(' ').unwrap_or((&title, ""));
        let operation = match (&step.request, self.names.fill_address(address)) {
            (Some(_), Ok(address)) => self.suite.description.operation(method, &address),
            (Some(_), Err(_)) => self.suite.description.operation(method, address),
            _ => Operation {
                method: method.into(),
                path: address.into(),
            },
        };
        let mut missing = Vec::new();
        let answer = self
            .answer(step, variant, label, &operation)
            .and_then(|mut answer| {
                // An error is always compared as a whole.
                if !step.only.is_empty() && answer.status < 400 {
                    (answer.body, missing) = only(&answer.body, &step.only)?;
                }
                Ok(answer)
            });
        Outcome {
            operation,
            answer: answer.map_err(|error| format!("{error:#}")),
            missing,
        }
    }

    fn answer(
        &mut self,
        step: &Step,
        variant: &Variant,
        label: &str,
        operation: &Operation,
    ) -> Result<Answer> {
        if let Some(user) = &step.listen {
            let mut headers = BTreeMap::new();
            if user != "nobody" {
                let cookie = self.names.fill(&format!("{{cookie.{user}}}"))?;
                headers.insert("Cookie".to_owned(), cookie);
            }
            for (name, value) in &step.headers {
                headers.insert(name.clone(), self.names.fill(value)?);
            }
            let status = match self.client.listen(&headers)? {
                Ok(live) => {
                    self.live.insert(user.clone(), live);
                    101
                }
                Err(status) => status,
            };
            return Ok(Answer {
                status,
                headers: BTreeMap::new(),
                body: Value::Null,
            });
        }
        let raw = if let Some(user) = &step.heard {
            self.heard(step, user)?
        } else if let Some(folder) = &step.files {
            return self.stored_files(folder, operation);
        } else if let Some(folder) = &step.records {
            let files = self.host()?.files(folder)?;
            json_answer(&exported::describe(&files)?)?
        } else if let Some(file) = &step.put {
            let document = self.suite.document(file)?;
            self.host()?.put(&document.file, &document.content)?;
            return Ok(Answer {
                status: 200,
                ..Answer::default()
            });
        } else if let Some(name) = &step.take {
            self.host()?.take(name)?;
            return Ok(Answer {
                status: 200,
                ..Answer::default()
            });
        } else if let Some(command) = &step.run {
            let command = self.names.fill(command)?;
            let code = self.host()?.run(&command, &step.settings)?;
            return Ok(Answer {
                status: 200,
                body: json!({ "exit code": code }),
                ..Answer::default()
            });
        } else if let Some(script) = &step.variables {
            self.variables(&self.names.fill(script)?)?
        } else if let Some(user) = &step.sign_in {
            let password = self.names.fill(&format!("{{password.{user}}}"))?;
            let headers = BTreeMap::from([(LABEL.into(), label.into())]);
            let (raw, cookie, token) = self.client.sign_in(user, &password, &headers)?;
            self.names.insert(&format!("cookie.{user}"), cookie)?;
            self.names.insert(&format!("csrf.{user}"), token)?;
            raw
        } else {
            self.request(step, variant, label)?
        };
        // The answers to these are secrets of the user.
        let gives_secrets = ["/api/token/", "/api/profile/"]
            .iter()
            .any(|own| operation.path.starts_with(own));
        if !gives_secrets || raw.status >= 400 {
            depaper_test_records::keep(Place::Answers, &raw.body);
        }
        self.keep_names(step, &raw)?;
        self.today[1] = rules::today();
        let context = self.context(operation, step.exact_text);
        Ok(self.suite.rules.apply(&raw, &context))
    }

    fn context<'c>(&'c self, operation: &'c Operation, exact_text: bool) -> rules::Situation<'c> {
        rules::Situation {
            operation,
            names: &self.names,
            base: &self.client.base,
            exact_text,
            today: &self.today,
            times: self.times,
        }
    }

    /// Sets `{code.<name>}` to the code of the authenticator app with the secret
    /// `{secret.<name>}`. A server takes each code once, so this can wait for the
    /// next one. `{used_code.<name>}` stays the same until then.
    fn renew_codes(&mut self, step: &Step) -> Result<()> {
        let text = serde_json::to_string(step)?;
        for part in text.split("{code.").skip(1) {
            let name = part.split('}').next().unwrap_or_default();
            let secret = self.names.fill(&format!("{{secret.{name}}}"))?;
            loop {
                let now = self.clock.now().unix_timestamp();
                let period = now / totp::PERIOD;
                // The request must arrive before the code ends.
                let has_time = now % totp::PERIOD < totp::PERIOD - 5;
                if has_time && self.codes.insert((name.into(), period)) {
                    let code = totp::code(&secret, period)?;
                    self.names
                        .insert(&format!("used_code.{name}"), code.clone())?;
                    self.names.insert(&format!("code.{name}"), code)?;
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        Ok(())
    }

    fn request(&mut self, step: &Step, variant: &Variant, label: &str) -> Result<RawAnswer> {
        self.renew_codes(step)?;
        let request = step.request.as_deref().unwrap_or_default();
        let (method, address) = request.split_once(' ').context("a request has a method")?;
        let address = self.names.fill_address(address)?;
        let mut headers = BTreeMap::from([
            (
                "Accept".into(),
                format!("application/json; version={}", variant.version),
            ),
            (LABEL.into(), label.into()),
        ]);
        let user = step.user.as_ref().unwrap_or(&variant.user);
        if user != "nobody" {
            let token = self.names.fill(&format!("Token {{token.{user}}}"))?;
            headers.insert("Authorization".into(), token);
        }
        for (name, value) in &step.headers {
            headers.insert(name.clone(), self.names.fill(value)?);
        }
        let until = self.until(step)?;
        let start = Instant::now();
        loop {
            let answer = self
                .client
                .send(method, &address, &headers, self.body(step)?)?;
            let Some(conditions) = &until else {
                return Ok(answer);
            };
            let longest = match wait(conditions, &answer)? {
                Wait::Done => {
                    self.patience.note(true);
                    return Ok(answer);
                }
                Wait::ForEntry => LONGEST_WAIT_FOR_ENTRY.min(self.patience.longest()),
                Wait::ForValue => self.patience.longest(),
            };
            if start.elapsed() >= longest {
                self.patience.note(false);
                bail!("the wanted value did not come within {longest:?}");
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The values to wait for, with the IDs of the objects that they name.
    fn until(&self, step: &Step) -> Result<Option<BTreeMap<String, Vec<Value>>>> {
        let mut until = step.until.clone();
        for value in until.iter_mut().flat_map(BTreeMap::values_mut).flatten() {
            *value = self.names.fill_json(value)?;
        }
        Ok(until)
    }

    fn body(&self, step: &Step) -> Result<Body> {
        if let Some(json) = &step.json {
            let json = self.names.fill_json(json)?;
            return Ok(Some((
                "application/json".into(),
                serde_json::to_vec(&json)?,
            )));
        }
        if let Some(form) = &step.form {
            let fields = form
                .iter()
                .map(|(name, value)| Ok((name.clone(), self.names.fill(value)?)));
            return Ok(Some(form_body(&fields.collect::<Result<_>>()?)));
        }
        if let Some(fields) = &step.multipart {
            let mut parts = Vec::new();
            for (name, value) in fields {
                let values = match value {
                    Value::Array(values) => values.as_slice(),
                    value => std::slice::from_ref(value),
                };
                for value in values {
                    parts.push(self.part(name, value)?);
                }
            }
            return Ok(Some(multipart_body(&parts)));
        }
        Ok(step
            .text
            .as_ref()
            .map(|text| ("text/plain".into(), text.clone().into_bytes())))
    }

    fn part(&self, name: &str, value: &Value) -> Result<Part> {
        let is_file = value.is_object() || rules::plain(value).starts_with('@');
        let (file, content) = if is_file {
            let document = self.suite.document(value)?;
            (Some(document.file.clone()), document.content.clone())
        } else {
            (None, self.names.fill(&rules::plain(value))?.into())
        };
        Ok(Part {
            name: name.into(),
            file,
            content,
        })
    }

    fn keep_names(&mut self, step: &Step, raw: &RawAnswer) -> Result<()> {
        let names = step.names()?;
        if names.is_empty() || !(200..300).contains(&raw.status) {
            return Ok(());
        }
        let body = raw.json().context("the answer is not JSON")?;
        for (name, path) in names {
            let pattern: Pattern = path.parse().map_err(anyhow::Error::msg)?;
            match pattern.select(&body).as_slice() {
                [value] if !value.is_null() => self.names.insert(&name, rules::plain(value))?,
                found => bail!("{path} has {} values, {name} needs one", found.len()),
            }
        }
        Ok(())
    }

    fn heard(&mut self, step: &Step, user: &str) -> Result<RawAnswer> {
        let until = self.until(step)?;
        let live = self
            .live
            .get_mut(user)
            .with_context(|| format!("{user} does not listen"))?;
        let mut last = Vec::new();
        for (path, wanted) in until.iter().flatten() {
            last.push((path.parse::<Pattern>().map_err(anyhow::Error::msg)?, wanted));
        }
        let wait = if last.is_empty() {
            SILENCE
        } else {
            self.patience.longest()
        };
        let messages = live.messages(wait, |message| {
            let is_wanted = |(path, wanted): &(Pattern, &Vec<Value>)| {
                path.select(message)
                    .iter()
                    .any(|value| wanted.contains(value))
            };
            !last.is_empty() && last.iter().all(is_wanted)
        })?;
        json_answer(&messages)
    }

    fn host(&self) -> Result<&dyn Host> {
        self.host.context("this server has only an address")
    }

    /// An object with the variables that a script got.
    fn variables(&self, script: &str) -> Result<RawAnswer> {
        let host = self.host()?;
        let mut files = host.files(SCRIPTS)?;
        let text = files
            .remove(script)
            .with_context(|| format!("the script {script} did not run"))?;
        let text = String::from_utf8(text)?.replace(&host.media(), "<media>");
        let variables: BTreeMap<_, _> = text
            .lines()
            .filter_map(|line| line.split_once('='))
            .collect();
        json_answer(&variables)
    }

    fn stored_files(&self, folder: &str, operation: &Operation) -> Result<Answer> {
        let files = if let Some(name) = folder.strip_prefix("export-zip/") {
            let files = self.host()?.files("export-zip")?;
            ensure!(files.len() == 1, "expected one ZIP export");
            let content = files.get(name).context("missing ZIP export")?;
            crate::zip::read(content)?
                .into_iter()
                .map(|(name, entry)| (name, entry.content))
                .collect()
        } else {
            self.host()?.files(folder)?
        };
        let context = self.context(operation, false);
        Ok(Answer {
            status: 200,
            headers: BTreeMap::new(),
            body: self.suite.rules.files(&files, &context),
        })
    }
}

/// The rules read an answer of a server, so something else gets the same form.
fn json_answer(value: &impl serde::Serialize) -> Result<RawAnswer> {
    Ok(RawAnswer {
        status: 200,
        headers: vec![("content-type".into(), "application/json".into())],
        body: serde_json::to_vec(value)?,
    })
}

/// Whether an answer has the values that `until` names.
#[derive(Debug, PartialEq)]
enum Wait {
    Done,
    ForEntry,
    ForValue,
}

/// A server without this function gives another answer. There is no sense in
/// waiting for it. An empty list is different: the server may add the entry
/// after its answer to the request before.
fn wait(conditions: &BTreeMap<String, Vec<Value>>, answer: &RawAnswer) -> Result<Wait> {
    if answer.status != 200 {
        return Ok(Wait::Done);
    }
    let body = answer.json().unwrap_or_default();
    let mut result = Wait::Done;
    for (path, wanted) in conditions {
        let pattern: Pattern = path.parse().map_err(anyhow::Error::msg)?;
        let found = pattern.select(&body);
        if found.is_empty() && pattern.meets_an_empty_list(&body) {
            return Ok(Wait::ForEntry);
        }
        if !found.is_empty() && !found.iter().any(|value| wanted.contains(value)) {
            result = Wait::ForValue;
        }
    }
    Ok(result)
}

/// Keeps the fields that a case is about. A pattern for several values gives a
/// list. The second value names the patterns for a field that does not exist.
fn only(body: &Value, patterns: &[String]) -> Result<(Value, Vec<String>)> {
    let mut kept = Map::new();
    let mut missing = Vec::new();
    for text in patterns {
        let pattern: Pattern = text.parse().map_err(anyhow::Error::msg)?;
        let found = pattern.select(body);
        if found.is_empty() && !pattern.meets_an_empty_list(body) {
            missing.push(text.clone());
        } else if text.contains(['[', '*']) {
            kept.insert(text.clone(), found.into_iter().cloned().collect());
        } else if let [value] = found.as_slice() {
            kept.insert(text.clone(), (*value).clone());
        }
    }
    Ok((kept.into(), missing))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_that_does_not_exist_is_missing() {
        let body = json!({"count": 0, "results": [], "status": {"index": null}, "all": [1]});
        let patterns = ["count", "results[].id", "status.index", "all[]"].map(String::from);
        let expected = json!({"count": 0, "results[].id": [], "status.index": null, "all[]": [1]});
        assert_eq!(only(&body, &patterns).unwrap(), (expected, vec![]));

        let patterns = ["index.status", "result[].id", "all[].id", "count"].map(String::from);
        let (kept, missing) = only(&body, &patterns).unwrap();
        assert_eq!(kept, json!({"count": 0}));
        assert_eq!(missing, ["index.status", "result[].id", "all[].id"]);
    }

    #[test]
    fn an_empty_list_is_a_reason_to_wait() {
        let wanted = BTreeMap::from([(
            String::from("results[0].status"),
            vec![json!("success"), json!("failure")],
        )]);
        let wait_after = |status, body: Value| {
            let mut answer = json_answer(&body).unwrap();
            answer.status = status;
            wait(&wanted, &answer).unwrap()
        };
        let task = |status: &str| json!({"results": [{"status": status}]});
        assert_eq!(wait_after(200, json!({"results": []})), Wait::ForEntry);
        assert_eq!(wait_after(200, task("started")), Wait::ForValue);
        assert_eq!(wait_after(200, task("failure")), Wait::Done);
        // This server has no list of tasks.
        assert_eq!(wait_after(200, json!({"detail": "x"})), Wait::Done);
        assert_eq!(wait_after(404, json!({"results": []})), Wait::Done);
    }
}
