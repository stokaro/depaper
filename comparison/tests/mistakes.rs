//! A server gives wrong answers here, and each test shows that the cases find
//! one kind of them. A new case can also fail such a test. Then the case cannot
//! find this mistake, and the message says what to change.

mod common;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use depaper_comparison::check::{Problem, Results};
use depaper_comparison::replay::{Mistake, Played};
use depaper_comparison::run::Variant;
use depaper_comparison::{Answer, Suite, zip};
use serde_json::{Value, json};

use common::run;

static SUITE: LazyLock<Suite> = LazyLock::new(|| Suite::read().unwrap());

/// The names of the variants that fail.
fn failing(results: &Results) -> BTreeSet<String> {
    let failures = results.failures().map(|(variant, _)| variant.to_string());
    failures.collect()
}

/// Gives another answer to some variants.
struct Instead(HashMap<String, Answer>);

impl Mistake for Instead {
    fn answer(&self, played: &Played, answer: &mut Answer) {
        if let Some(other) = self.0.get(&played.variant.to_string()) {
            answer.clone_from(other);
        }
    }
}

impl Instead {
    /// Runs these variants only. All of them read.
    fn failing(self) -> BTreeSet<String> {
        let cases: HashSet<_> = self.0.keys().map(|variant| case_of(variant)).collect();
        failing(&run(&SUITE, self, |case| cases.contains(&case.id)))
    }
}

fn case_of(variant: &str) -> String {
    variant.rsplit_once(" (").unwrap().0.into()
}

/// A request that reads something, and its recorded answer.
struct Read {
    variant: Variant,
    path: String,
    /// The parameters, for example `page=2`.
    query: Vec<String>,
    only: Vec<String>,
    answer: Answer,
}

/// What a parameter is known by: the path and its name. An order also has its
/// value, for example `ordering=-name`, because a server can know one order and
/// ignore another one.
type Parameter = (String, String);

impl Read {
    fn all() -> Vec<Self> {
        let recorded = SUITE.recorded_answers().unwrap().into_iter();
        let single = recorded.filter(|(_, case, answers)| {
            case.only_reads() && case.steps.len() == 1 && answers.len() == 1
        });
        let reads = single.filter_map(|(variant, case, mut answers)| {
            let step = &case.steps[0];
            // The parameters of a page are not a contract.
            let address = step.request.as_ref()?.strip_prefix("GET ")?;
            let address = Some(address).filter(|address| address.starts_with("/api/"))?;
            let (path, query) = address.split_once('?').unwrap_or((address, ""));
            let query = query.split('&').filter(|part| !part.is_empty());
            Some(Self {
                variant,
                path: path.into(),
                query: query.map(String::from).collect(),
                only: step.only.clone(),
                answer: answers.remove(0),
            })
        });
        reads.collect()
    }

    /// The names of the parameters. A name can come more than once.
    fn names(&self) -> Vec<&str> {
        let names = self.query.iter().map(|part| name_of(part));
        let mut seen = HashSet::new();
        names.filter(|name| seen.insert(*name)).collect()
    }

    fn parameter(&self, name: &str) -> Parameter {
        let is_order = |part: &&String| name == "ordering" && name_of(part) == name;
        let name = self.query.iter().find(is_order).map_or(name, |part| part);
        (self.path.clone(), name.into())
    }

    /// The answer to the same request with other parameters.
    fn sibling<'a>(&self, all: &'a [Self], query: &[String]) -> Option<&'a Answer> {
        let fits = |other: &&Self| {
            other.path == self.path
                && other.query == query
                && other.only == self.only
                && other.variant.user == self.variant.user
                && other.variant.version == self.variant.version
        };
        all.iter().find(fits).map(|other| &other.answer)
    }

    /// Whether the answer names another page. It does that only when the server
    /// follows the parameters for pages.
    fn has_other_pages(&self) -> bool {
        let is_filled = |name| !self.answer.body.get(name).unwrap_or(&Value::Null).is_null();
        is_filled("next") || is_filled("previous")
    }
}

fn name_of(part: &str) -> &str {
    part.split('=').next().unwrap()
}

/// Parameters that these tests cannot show, and why. A `*` is any path.
const EXEMPT: [(&str, &str, &str); 26] = [
    ("/api/correspondents/", "name", NOT_A_FILTER),
    ("/api/document_types/", "name", NOT_A_FILTER),
    ("/api/storage_paths/", "name", NOT_A_FILTER),
    ("/api/tags/", "name", NOT_A_FILTER),
    ("/api/tags/", "is_top", NOT_A_FILTER),
    ("/api/documents/", "created", NOT_A_FILTER),
    ("/api/documents/", "nonsense", NOT_A_FILTER),
    ("/api/documents/", "title", NOT_A_FILTER),
    ("/api/documents/", "title__contains", NOT_A_FILTER),
    ("/api/documents/{document.tax}/history/", "page", NO_PAGES),
    (
        "/api/documents/{document.tax}/history/",
        "page_size",
        NO_PAGES,
    ),
    ("/api/processed_mail/", "rule", NO_MAIL),
    ("/api/processed_mail/", "status", NO_MAIL),
    ("/api/processed_mail/", "ordering=-processed", NO_MAIL),
    ("/api/saved_views/", "ordering=name", TWO_NAMES),
    ("/api/saved_views/", "ordering=-name", TWO_NAMES),
    ("*", "ordering=nonsense", NOT_AN_ORDER),
    ("/api/processed_mail/", "ordering=other", NOT_AN_ORDER),
    ("*", "full_perms", ONE_FIELD_MORE),
    ("*", "include_selection_data", ONE_FIELD_MORE),
    (
        "/api/documents/{document.invoice-march}/download/",
        "original",
        "this document has no archive file, so both files are the same",
    ),
    (
        "/api/documents/{document.contract}/",
        "version",
        ONE_VERSION,
    ),
    (
        "/api/documents/{document.contract}/download/",
        "version",
        ONE_VERSION,
    ),
    ("/api/tasks/status_counts/", "is_complete", NOT_A_FILTER),
    ("/api/tasks/status_counts/", "status", NOT_A_FILTER),
    (
        "/api/tasks/summary/",
        "days",
        "all tasks of a run are from the same day",
    ),
];
const NOT_A_FILTER: &str = "the reference has no such filter and ignores the parameter";
const NOT_AN_ORDER: &str = "the reference ignores an order that it does not know";
const TWO_NAMES: &str = "one of the two names begins with a small letter, so the order of Depaper \
                         is the opposite one of the reference; depaper-http tests it";
const NO_PAGES: &str = "the list has no pages";
const NO_MAIL: &str = "the reference has no mail server, so the list is empty";
const ONE_VERSION: &str = "the document has one version, and the case also asks for a wrong one";
const ONE_FIELD_MORE: &str = "the answer has a field that it does not have without the parameter";

fn is_exempt((path, name): &Parameter) -> bool {
    let is_it = |p: &str, n: &str| (p == path || p == "*") && n == name;
    EXEMPT.iter().any(|(path, name, _)| is_it(path, name))
}

/// A request, the parameters that its new answer is about, and this answer.
type Wrong<'r> = (&'r Read, Vec<&'r str>, Answer);

/// Runs a mistake and returns the parameters of the variants that fail.
fn found(wrong: Vec<Wrong<'_>>) -> BTreeSet<Parameter> {
    let mut parameters = HashMap::new();
    let mut answers = HashMap::new();
    for (read, names, answer) in wrong {
        let variant = read.variant.to_string();
        let names = names.into_iter().map(|name| read.parameter(name));
        parameters.insert(variant.clone(), names.collect::<Vec<_>>());
        answers.insert(variant, answer);
    }
    let failing = Instead(answers).failing();
    let found = failing
        .iter()
        .flat_map(|variant| parameters[variant].clone());
    found.collect()
}

/// Fails with a list of the parameters that no case shows.
fn assert_all(wanted: BTreeSet<Parameter>, found: &BTreeSet<Parameter>, advice: &str) {
    let missing: Vec<_> = wanted
        .difference(found)
        .filter(|parameter| !is_exempt(parameter))
        .collect();
    assert!(missing.is_empty(), "{advice}: {missing:#?}");
}

#[test]
fn a_parameter_that_the_server_ignores_is_found() {
    let reads = Read::all();
    let good = |read: &&Read| read.answer.status == 200;
    let mut wanted = BTreeSet::new();
    let mut seen = BTreeSet::new();
    // Each round leaves another parameter of a request out.
    for position in 0.. {
        let mut instead = Vec::new();
        let mut is_last = true;
        for read in reads.iter().filter(good) {
            let names = read.names();
            let Some(name) = names.get(position) else {
                continue;
            };
            is_last = false;
            wanted.insert(read.parameter(name));
            if name.starts_with("page") && read.has_other_pages() {
                seen.insert(read.parameter(name));
                continue;
            }
            let rest = read.query.iter().filter(|part| name_of(part) != *name);
            let rest: Vec<_> = rest.cloned().collect();
            if let Some(answer) = read.sibling(&reads, &rest) {
                instead.push((read, vec![*name], answer.clone()));
            }
        }
        if is_last {
            break;
        }
        seen.extend(found(instead));
    }
    assert!(wanted.len() > 200, "{}", wanted.len());
    // The list has one order without this parameter. Nobody sees whether a
    // server ignores it, but the opposite order shows that the server knows it.
    wanted.retain(|(path, name)| {
        let Some(order) = name.strip_prefix("ordering=") else {
            return true;
        };
        let opposite = match order.strip_prefix('-') {
            Some(order) => order.into(),
            None => format!("-{order}"),
        };
        !seen.contains(&(path.clone(), format!("ordering={opposite}")))
    });
    let advice = "the answers are the same without these parameters. Choose a value that only a \
                  part of the objects has, and add the same request without the parameter";
    assert_all(wanted, &seen, advice);
    let unneeded = EXEMPT
        .iter()
        .filter(|(path, name, _)| seen.contains(&(String::from(*path), String::from(*name))));
    let unneeded: Vec<_> = unneeded.collect();
    assert!(unneeded.is_empty(), "remove them: {unneeded:?}");
}

#[test]
fn a_change_that_the_server_does_not_keep_is_found() {
    let mut wanted = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for (_, case, answers) in SUITE.recorded_answers().unwrap() {
        let steps = case.steps.iter().zip(&answers);
        let requests = steps.filter_map(|(step, answer)| {
            let (method, address) = step.request.as_ref()?.split_once(' ')?;
            (answer.status < 300).then_some((method, address))
        });
        let requests: Vec<_> = requests.collect();
        for (index, (method, address)) in requests.iter().enumerate() {
            if !["PATCH", "PUT"].contains(method) {
                continue;
            }
            let operation = SUITE.description.operation(method, address).to_string();
            // The answer about a document has its versions too.
            let shows = |method: &str, other: &str| match method {
                "GET" => address.starts_with(other),
                _ => other == *address,
            };
            let mut later = requests[index + 1..].iter().filter(|(m, a)| shows(m, a));
            if later.next().is_some_and(|(method, _)| *method == "GET") {
                seen.insert(operation.clone());
            }
            wanted.insert(operation);
        }
    }
    assert!(wanted.len() > 20, "{}", wanted.len());
    let missing: Vec<_> = wanted.difference(&seen).collect();
    assert!(
        missing.is_empty(),
        "no case reads the object again after these requests: {missing:#?}"
    );
}

/// The same list without its objects.
fn nothing_of(body: &Value) -> Option<Value> {
    if body.is_array() {
        return Some(json!([]));
    }
    let fields = body.as_object()?;
    let is_list = |name: &str| name == "results" || name.contains("[]");
    fields.keys().find(|name| is_list(name))?;
    let fields = fields.iter().map(|(name, value)| {
        let value = match name.as_str() {
            "count" => json!(0),
            "next" | "previous" => Value::Null,
            name if is_list(name) => json!([]),
            _ => value.clone(),
        };
        (name.clone(), value)
    });
    Some(fields.collect())
}

#[test]
fn a_filter_that_finds_nothing_is_found() {
    let reads = Read::all();
    let mut wanted = BTreeSet::new();
    let mut instead = Vec::new();
    for read in reads.iter().filter(|read| read.answer.status == 200) {
        let Some(body) = nothing_of(&read.answer.body) else {
            continue;
        };
        let names = read.names();
        wanted.extend(names.iter().map(|name| read.parameter(name)));
        let answer = Answer {
            body,
            ..read.answer.clone()
        };
        instead.push((read, names, answer));
    }
    let advice = "no case finds an object with these parameters";
    assert_all(wanted, &found(instead), advice);
}

/// The operator of a filter that a server could take for the given one.
fn similar_operator(operator: &str) -> Option<&str> {
    match operator {
        "gt" => Some("gte"),
        "gte" => Some("gt"),
        "lt" => Some("lte"),
        "lte" => Some("lt"),
        "istartswith" | "iendswith" | "iexact" => Some("icontains"),
        _ => None,
    }
}

#[test]
fn a_filter_with_a_similar_operator_is_found() {
    let reads = Read::all();
    let mut wanted = BTreeSet::new();
    let mut instead = Vec::new();
    for read in reads.iter().filter(|read| read.answer.status == 200) {
        for (index, part) in read.query.iter().enumerate() {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            let Some((field, operator)) = name.rsplit_once("__") else {
                continue;
            };
            let Some(other) = similar_operator(operator) else {
                continue;
            };
            wanted.insert(read.parameter(name));
            let mut query = read.query.clone();
            query[index] = format!("{field}__{other}={value}");
            if let Some(answer) = read.sibling(&reads, &query) {
                instead.push((read, vec![name], answer.clone()));
            }
        }
    }
    assert!(wanted.len() > 80, "{}", wanted.len());
    let advice = "another operator gives the same answers. Use one value for all operators of a \
                  field: the value of an object as the limit, and letters that one object has at \
                  the begin and another one in the middle";
    assert_all(wanted, &found(instead), advice);
}

/// Changes the texts of an answer that a rule wrote.
struct Texts(fn(&str) -> Option<String>);

impl Texts {
    fn change(&self, value: &mut Value) {
        match value {
            Value::String(text) => {
                if let Some(other) = self.0(text) {
                    *text = other;
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| self.change(item)),
            Value::Object(fields) => fields.values_mut().for_each(|value| self.change(value)),
            _ => {}
        }
    }

    /// The variants whose answers change.
    fn touched(&self) -> BTreeSet<String> {
        let recorded = SUITE.recorded_answers().unwrap().into_iter();
        let touched = recorded.filter(|(_, case, answers)| {
            let mut answers = answers.iter();
            !case.steps.iter().any(|step| step.needs_host())
                && answers.any(|answer| {
                    let mut body = answer.body.clone();
                    self.change(&mut body);
                    body != answer.body
                })
        });
        touched.map(|(variant, _, _)| variant.to_string()).collect()
    }
}

impl Mistake for Texts {
    fn answer(&self, _played: &Played, answer: &mut Answer) {
        self.change(&mut answer.body);
    }
}

fn assert_found_in_each_case(change: fn(&str) -> Option<String>) {
    let touched = Texts(change).touched();
    assert!(touched.len() > 20, "{}", touched.len());
    let cases: BTreeSet<_> = touched.iter().map(|variant| case_of(variant)).collect();
    let results = run(&SUITE, Texts(change), |case| cases.contains(&case.id));
    let failing = failing(&results);
    let missing: Vec<_> = touched.difference(&failing).collect();
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn a_time_from_another_year_is_found() {
    assert_found_in_each_case(|text| {
        let time = match text.strip_prefix('<')?.strip_suffix('>')? {
            "time in a history" | "time in a history of this case" => "1970-01-01 00:00:00.123456",
            "time in UTC" | "time in UTC of this case" => "1970-01-01T00:00:00.123456Z",
            name if name.starts_with("local time") => "1970-01-01T05:30:00.123456+05:30",
            _ => return None,
        };
        Some(time.into())
    });
}

#[test]
fn a_time_that_the_server_does_not_renew_is_found() {
    // The reference changed the object in this case. This server keeps the time
    // from before.
    assert_found_in_each_case(|text| Some(text.strip_suffix(" of this case>")?.to_owned() + ">"));
}

#[test]
fn a_task_that_fails_is_found() {
    fn fail(text: &str) -> Option<String> {
        (text == "success").then(|| "failure".into())
    }
    let results = run(&SUITE, Texts(fail), |case| case.id.starts_with("bulk/"));
    let failing = failing(&results);
    assert!(
        failing.contains("bulk/tags of documents (admin, v10)"),
        "{failing:?}"
    );
}

/// Changes the ZIP files.
struct Files(fn(&mut Vec<u8>));

impl Mistake for Files {
    fn file(&self, content: &mut Vec<u8>) {
        if content.starts_with(b"PK") {
            self.0(content);
        }
    }
}

#[test]
fn a_wrong_zip_file_is_found() {
    fn change(content: &mut Vec<u8>, change: fn(&mut zip::Entries)) {
        let mut entries = zip::read(content).unwrap();
        change(&mut entries);
        *content = zip::write(&entries).unwrap();
    }
    fn rename(entries: &mut zip::Entries) {
        let (_, entry) = entries.pop_first().unwrap();
        entries.insert("other.txt".into(), entry);
    }
    let mistakes: [fn(&mut Vec<u8>); 5] = [
        |content| content.extend(b"something else"),
        |content| content.truncate(content.len() / 2),
        |content| change(content, |entries| drop(entries.pop_first())),
        |content| change(content, rename),
        |content| {
            change(content, |entries| {
                let mut entry = entries.first_entry().unwrap();
                entry.get_mut().content = b"wrong".into();
            });
        },
    ];
    let with_zip_file = [
        "bulk/download: POST /api/documents/bulk_download/",
        "sharing/",
    ];
    for mistake in mistakes {
        let results = run(&SUITE, Files(mistake), |case| {
            with_zip_file.iter().any(|start| case.id.starts_with(start))
        });
        let failing = failing(&results);
        let of = |start: &str| failing.iter().any(|name| name.starts_with(start));
        assert!(of("bulk/") && of("sharing/"), "{failing:?}");
    }
}

/// The first answer to each question that waits for something has an empty
/// list, because the server has not added the task yet.
struct SlowTasks {
    waiting: HashSet<String>,
    seen: Mutex<HashSet<String>>,
}

impl Mistake for SlowTasks {
    fn answer(&self, played: &Played, answer: &mut Answer) {
        let question = format!("{} {}", played.variant, played.step);
        if self.waiting.contains(&question) && self.seen.lock().unwrap().insert(question) {
            answer.body = nothing_of(&answer.body).unwrap();
        }
    }
}

/// The cases that wait for a task, and their questions.
fn waiting_for_tasks() -> (HashSet<String>, HashSet<String>) {
    let recorded = SUITE.recorded_answers().unwrap();
    let steps = recorded.iter().flat_map(|(variant, case, _)| {
        let steps = case.steps.iter().filter(|step| step.until.is_some());
        steps.map(move |step| (case, format!("{variant} {}", step.title())))
    });
    let steps = steps.filter(|(_, question)| question.contains("?task_id="));
    let (cases, waiting) = steps
        .map(|(case, question)| (case.id.clone(), question))
        .unzip();
    assert!(HashSet::len(&waiting) > 15, "{waiting:#?}");
    (cases, waiting)
}

#[test]
fn a_task_that_comes_late_is_no_mistake() {
    let (cases, waiting) = waiting_for_tasks();
    let mistake = SlowTasks {
        waiting,
        seen: Mutex::default(),
    };
    let results = run(&SUITE, mistake, |case| cases.contains(&case.id));
    let problems: BTreeMap<_, _> = results
        .failures()
        .map(|(variant, problems)| (variant.to_string(), problems[0].to_string()))
        .collect();
    assert!(problems.is_empty(), "{problems:#?}");
}

/// No task ever ends.
struct HangingTasks(HashSet<String>);

impl Mistake for HangingTasks {
    fn answer(&self, played: &Played, answer: &mut Answer) {
        let question = format!("{} {}", played.variant, played.step);
        if self.0.contains(&question) {
            let hang = |text: &str| (text == "success").then(|| String::from("started"));
            Texts(hang).change(&mut answer.body);
        }
    }
}

#[test]
fn tasks_that_never_end_do_not_stop_the_run() {
    let (cases, waiting) = waiting_for_tasks();
    let count = u32::try_from(waiting.len()).unwrap();
    let start = Instant::now();
    let results = run(&SUITE, HangingTasks(waiting), |case| {
        cases.contains(&case.id)
    });
    let reason = |(_, problems): (_, &[Problem])| problems[0].to_string();
    let reasons = results.failures().map(reason);
    let late = reasons.filter(|reason| reason.contains("did not come within"));
    assert!(late.count() > 15);
    let whole = start.elapsed();
    assert!(whole < common::LONGEST_WAIT * count / 3, "{whole:?}");
}

#[test]
fn no_recorded_answer_is_empty_because_of_a_wrong_name() {
    for (variant, case, answers) in SUITE.recorded_answers().unwrap() {
        for (step, answer) in case.steps.iter().zip(answers) {
            if step.only.is_empty() || answer.status >= 400 {
                continue;
            }
            let fields = answer.body.as_object().unwrap();
            for name in &step.only {
                assert!(
                    fields.contains_key(name),
                    "{variant}: {}: there is no {name}",
                    step.title()
                );
            }
        }
    }
}
