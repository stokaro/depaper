//! The documents and queries of the search part. `search.rs` compares the
//! answers.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use time::{Date, Month};

use crate::client::{Body, Client, Part, multipart_body};
use crate::recording::{checksum, write_json};
use crate::rules::{self, RawAnswer, plain};
use crate::run::{Host, Missing, Server};

/// The names of all cases of this part begin like this.
pub const PREFIX: &str = "corpus/";

/// The setting for the queries in `near`. No document has a relation to the best
/// one that is below this value. `compose.near.yaml` has it too.
pub const NEAR: (&str, &str) = ("PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD", "-1");

/// The import of all documents. The job in `ci.yml` has 15 minutes for this part,
/// and a program that needs longer must fail with a message before that.
const LONGEST_IMPORT: Duration = Duration::from_secs(480);

/// How many documents are saved again.
const LONGEST_WAIT_FOR_SIMILAR: usize = 100;

/// A query about the order needs more results than the part that is compared.
pub const TEN: usize = 10;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Text {
    documents: usize,
    words: Vec<String>,
    sentences: Vec<String>,
    topics: Vec<Vec<String>>,
    correspondents: Vec<String>,
    document_types: Vec<String>,
    storage_paths: Vec<String>,
    tags: Vec<String>,
    notes: Vec<String>,
    more: BTreeMap<String, More>,
    queries: Queries,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct More {
    title: String,
    content: String,
    #[serde(default)]
    created: Day,
}

/// A date, or how many days it is before today. The checksum of the documents
/// has the number, so a recording stays valid on the next day.
#[derive(Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Day {
    Ago(i64),
    Date(String),
}

impl Day {
    /// The date in the time zone of the servers.
    fn date(&self) -> String {
        match self {
            Self::Ago(days) => rules::days_ago(*days),
            Self::Date(date) => date.clone(),
        }
    }
}

/// All other documents are from later years.
impl Default for Day {
    fn default() -> Self {
        Self::Date("1999-12-31".into())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Queries {
    pub order: Vec<String>,
    pub set: Vec<String>,
    pub dates: Vec<Dates>,
    pub sorted: Vec<Sorted>,
    pub clear: Vec<Clear>,
    pub similar: Vec<String>,
    pub near: Vec<String>,
}

/// The documents from this period are the right answer.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dates {
    pub ask: String,
    pub from: Day,
    pub to: Day,
}

impl Queries {
    /// The parameters of all queries except `similar` and `near`.
    fn usual(&self) -> impl Iterator<Item = &str> {
        let dates = self.dates.iter().map(|query| &query.ask);
        let sorted = self.sorted.iter().map(|query| &query.ask);
        let clear = self.clear.iter().map(|query| &query.ask);
        let plain = self.order.iter().chain(&self.set);
        plain
            .chain(dates)
            .chain(sorted)
            .chain(clear)
            .map(String::as_str)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sorted {
    pub ask: String,
    pub by: Key,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    Created,
    Title,
    ArchiveSerialNumber,
    Correspondent,
    DocumentType,
    Notes,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clear {
    pub ask: String,
    pub first: String,
    pub second: String,
}

/// One synthetic document. Its file has the content.
#[derive(Default, Serialize)]
struct Document {
    title: String,
    content: String,
    created: Day,
    correspondent: Option<String>,
    document_type: Option<String>,
    storage_path: Option<String>,
    tags: Vec<String>,
    archive_serial_number: Option<usize>,
    note: Option<String>,
    room: Option<String>,
    contract_number: Option<String>,
}

pub struct Corpus {
    text: Text,
    /// The documents by the names of their files, without the ending.
    documents: BTreeMap<String, Document>,
}

/// The documents that each query found, the best one first. A space is between
/// two documents and `=` between two with the same score.
pub type Answers = BTreeMap<String, String>;

/// The file with the answers of the reference.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Recorded {
    /// The checksum of the documents.
    documents: String,
    answers: Answers,
}

impl Corpus {
    pub fn read(text: &str) -> Result<Self> {
        let text: Text = serde_saphyr::from_str(text).context("corpus.yaml")?;
        let mut documents: BTreeMap<_, _> = (0..text.documents)
            .map(|number| (format!("{number:04}"), text.document(number)))
            .collect();
        for (name, more) in &text.more {
            let document = Document {
                title: more.title.clone(),
                content: format!("{}\n", more.content),
                created: more.created.clone(),
                ..Document::default()
            };
            ensure!(
                documents.insert(name.clone(), document).is_none(),
                "there are two documents {name}"
            );
        }
        let queries = &text.queries;
        let named = queries
            .clear
            .iter()
            .flat_map(|clear| [&clear.first, &clear.second]);
        for name in named.chain(&queries.similar) {
            ensure!(documents.contains_key(name), "there is no document {name}");
        }
        for near in &queries.near {
            ensure!(
                !queries.usual().any(|ask| ask == near),
                "{near} is there twice"
            );
        }
        Ok(Self { text, documents })
    }

    pub fn queries(&self) -> &Queries {
        &self.text.queries
    }

    /// The documents that were created in this period, with both days.
    pub fn created_between(&self, from: &Day, to: &Day) -> Vec<&str> {
        let period = from.date()..=to.date();
        let documents = self.documents.iter();
        let fits = documents.filter(|(_, document)| period.contains(&document.created.date()));
        fits.map(|(name, _)| name.as_str()).collect()
    }

    pub fn checksum(&self) -> String {
        checksum(&self.documents)
    }

    /// Creates the documents on an empty server.
    pub fn fill(&self, server: &Server) -> Result<()> {
        server.wait_for_enough_time();
        let mut api = Api::new(server)?;
        let mut objects = BTreeMap::new();
        for (kind, names) in [
            ("correspondents", &self.text.correspondents),
            ("document_types", &self.text.document_types),
            ("storage_paths", &self.text.storage_paths),
            ("tags", &self.text.tags),
        ] {
            for name in names {
                // 0 turns the automatic assignment off.
                let object = json!({"name": name, "matching_algorithm": 0, "path": "{{ title }}-{{ doc_pk }}"});
                objects.insert((kind, name), api.create(kind, &object)?);
            }
        }
        let mut field = |name: &str| {
            let field = json!({"name": name, "data_type": "string"});
            api.create("custom_fields", &field)
        };
        let room = field("Room")?;
        let contract_number = field("Contract Number")?;
        for (name, document) in &self.documents {
            let mut parts = vec![Part {
                name: "document".into(),
                file: Some(format!("{name}.txt")),
                content: document.content.clone().into(),
            }];
            let mut field = |name: &str, value: String| {
                parts.push(Part {
                    name: name.into(),
                    file: None,
                    content: value.into(),
                });
            };
            field("title", document.title.clone());
            field("created", document.created.date());
            for (name, kind, value) in [
                ("correspondent", "correspondents", &document.correspondent),
                ("document_type", "document_types", &document.document_type),
                ("storage_path", "storage_paths", &document.storage_path),
            ] {
                if let Some(value) = value {
                    field(name, objects[&(kind, value)].to_string());
                }
            }
            for tag in &document.tags {
                field("tags", objects[&("tags", tag)].to_string());
            }
            if let Some(number) = document.archive_serial_number {
                field("archive_serial_number", number.to_string());
            }
            let values = [
                (room, &document.room),
                (contract_number, &document.contract_number),
            ];
            let values = values.iter().filter_map(|(field, value)| {
                let value = value.as_deref()?;
                Some((field.to_string(), value.into()))
            });
            let values: Map<String, Value> = values.collect();
            if !values.is_empty() {
                field("custom_fields", Value::from(values).to_string());
            }
            api.send(
                "POST",
                "/api/documents/post_document/",
                Some(multipart_body(&parts)),
            )?;
        }
        api.wait_for("consume_file", self.documents.len())?;
        for (name, id) in api.documents()? {
            if let Some(note) = &self.documents[&name].note {
                api.post(
                    &format!("/api/documents/{id}/notes/"),
                    &json!({"note": note}),
                )?;
            }
        }
        api.wait_for_search()
    }

    /// Saves documents again until the server finds similar ones. The reference
    /// finds none after the imports. That ends with one of the next changes.
    pub fn wait_for_similar_documents(server: &Server) -> Result<()> {
        let api = Api::new(server)?;
        let documents = api.documents()?;
        let any = documents
            .values()
            .next()
            .context("there are no documents")?;
        for id in documents.values().take(LONGEST_WAIT_FOR_SIMILAR) {
            let found = api.find(&format!("more_like_id={any}"))?;
            if found.is_some_and(|found| !found.is_empty()) {
                return Ok(());
            }
            let address = format!("/api/documents/{id}/");
            let title = api.send("GET", &address, None)?["title"].clone();
            api.send_json("PATCH", &address, &json!({"title": title}))?;
            std::thread::sleep(Duration::from_secs(1));
        }
        bail!("the server finds no similar documents")
    }

    /// Sends all queries except `near`. A query that the server refuses has no
    /// answer.
    pub fn ask(&self, server: &Server) -> Result<Answers> {
        let api = Api::new(server)?;
        let ids = api.documents()?;
        let mut answers = Answers::new();
        for ask in self.queries().usual() {
            answers.extend(api.find(ask)?.map(|found| (ask.into(), found)));
        }
        for name in &self.text.queries.similar {
            let id = ids
                .get(name)
                .with_context(|| format!("the server has no {name}"))?;
            let found = api.find(&format!("more_like_id={id}"))?;
            answers.extend(found.map(|found| (similar(name), found)));
        }
        Ok(answers)
    }

    /// Sends the queries of `near` to a server that has the setting `NEAR`.
    pub fn ask_near(&self, server: &Server) -> Result<Answers> {
        let api = Api::new(server)?;
        api.wait_for_search()?;
        let mut answers = Answers::new();
        for ask in &self.queries().near {
            answers.extend(api.find(ask)?.map(|found| (ask.clone(), found)));
        }
        Ok(answers)
    }

    /// The parameters of all queries except the ones for similar documents.
    fn asks(&self) -> impl Iterator<Item = &str> {
        let queries = self.queries();
        queries
            .usual()
            .chain(queries.near.iter().map(String::as_str))
    }

    pub fn write(&self, file: &Path, answers: Answers) -> Result<()> {
        for ask in self.asks() {
            ensure!(answers.contains_key(ask), "the reference refuses {ask}");
        }
        let few = self.text.queries.order.iter().filter_map(|ask| {
            let found = names(&answers[ask]).len();
            (found <= TEN).then(|| format!("{ask} finds {found}"))
        });
        let few: Vec<_> = few.collect();
        ensure!(
            few.is_empty(),
            "a query about the order needs more than {TEN} documents, but {}",
            few.join(", ")
        );
        write_json(
            file,
            &Recorded {
                documents: self.checksum(),
                answers,
            },
        )
    }

    /// Whether the file has an answer to each query about these documents.
    pub fn is_current(&self, file: &Path) -> bool {
        let answers = self.recorded(file).unwrap_or_default();
        let similar = self.text.queries.similar.iter().map(|name| similar(name));
        let mut asks = self.asks().map(String::from).chain(similar);
        asks.all(|ask| answers.contains_key(&ask))
    }

    pub fn recorded(&self, file: &Path) -> Result<Answers> {
        let text = std::fs::read(file).with_context(|| file.display().to_string())?;
        let recorded: Recorded = serde_json::from_slice(&text)?;
        ensure!(
            recorded.documents == self.checksum(),
            "the documents of the search part changed since the recording, run `cargo xtask compare record corpus/`"
        );
        Ok(recorded.answers)
    }

    /// The value of a field that orders the documents.
    pub fn value(&self, name: &str, key: Key) -> String {
        let document = &self.documents[name];
        let text = |value: &Option<String>| value.clone().unwrap_or_default();
        match key {
            Key::Created => document.created.date(),
            Key::Title => document.title.clone(),
            Key::Correspondent => text(&document.correspondent),
            Key::DocumentType => text(&document.document_type),
            Key::ArchiveSerialNumber => document
                .archive_serial_number
                .map(|number| number.to_string())
                .unwrap_or_default(),
            Key::Notes => usize::from(document.note.is_some()).to_string(),
        }
    }
}

pub fn similar(name: &str) -> String {
    format!("more_like_id={name}")
}

/// The documents of an answer in their order.
pub fn names(answer: &str) -> Vec<&str> {
    answer
        .split([' ', '='])
        .filter(|name| !name.is_empty())
        .collect()
}

/// Requests of the user `admin`.
struct Api<'a> {
    client: &'a Client,
    host: Option<&'a dyn Host>,
    headers: BTreeMap<String, String>,
}

impl<'a> Api<'a> {
    fn new(server: &'a Server) -> Result<Self> {
        let headers = [("Accept".into(), "application/json; version=10".into())].into();
        let mut api = Self {
            client: &server.client,
            host: server.host.as_deref(),
            headers,
        };
        let user = json!({"username": "admin", "password": server.names.fill("{password.admin}")?});
        let answer = api.send_json("POST", "/api/token/", &user)?;
        let token = answer["token"].as_str().context("there is no token")?;
        api.headers
            .insert("Authorization".into(), format!("Token {token}"));
        Ok(api)
    }

    fn send(&self, method: &str, address: &str, body: Body) -> Result<Value> {
        let answer = self.client.send(method, address, &self.headers, body)?;
        Self::content(method, address, &answer)
    }

    fn content(method: &str, address: &str, answer: &RawAnswer) -> Result<Value> {
        ensure!(
            (200..300).contains(&answer.status),
            "{method} {address} has the status {}",
            answer.status
        );
        answer
            .json()
            .with_context(|| format!("the answer to {method} {address} is not JSON"))
    }

    fn send_json(&self, method: &str, address: &str, body: &Value) -> Result<Value> {
        let body = ("application/json".into(), body.to_string().into_bytes());
        self.send(method, address, Some(body))
    }

    /// Creates something. If Depaper has no such endpoint yet, `stand_in.rs`
    /// does it.
    fn post(&self, address: &str, object: &Value) -> Result<Value> {
        let body = ("application/json".into(), object.to_string().into_bytes());
        let headers = &self.headers;
        let answer = self.client.send("POST", address, headers, Some(body))?;
        if let (404 | 405, Some(host)) = (answer.status, self.host) {
            let missing = Missing {
                method: "POST",
                address,
                user: "admin",
                body: object.clone(),
            };
            if let Some(answer) = host.stand_in(&missing)? {
                return Ok(answer);
            }
        }
        Self::content("POST", address, &answer)
    }

    fn create(&mut self, kind: &str, object: &Value) -> Result<i64> {
        let object = self.post(&format!("/api/{kind}/"), object)?;
        object["id"].as_i64().context("the new object has no id")
    }

    /// The number of tasks. The tasks themselves are not read, because a failed
    /// one can hold an error trace.
    fn count(&self, task: &str, status: &str) -> Result<usize> {
        let address = format!("/api/tasks/?task_type={task}&status={status}&page_size=1");
        let answer = self.send("GET", &address, None)?;
        Ok(serde_json::from_value(answer["count"].clone())?)
    }

    fn wait_for(&self, task: &str, wanted: usize) -> Result<()> {
        let start = Instant::now();
        while self.count(task, "success")? < wanted {
            ensure!(
                self.count(task, "failure")? == 0,
                "a task of the type {task} failed"
            );
            if start.elapsed() > LONGEST_IMPORT {
                bail!("the tasks of the type {task} did not end in time");
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        Ok(())
    }

    /// Waits until the search has all changes. Only Depaper says that it does
    /// not have them.
    fn wait_for_search(&self) -> Result<()> {
        let start = Instant::now();
        while !self.send("GET", "/api/documents/?query=*&page_size=1", None)?["search_warning"]
            .is_null()
        {
            ensure!(
                start.elapsed() < LONGEST_IMPORT,
                "the search does not have all documents in time"
            );
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok(())
    }

    /// The numbers of all documents by the names of their files.
    fn documents(&self) -> Result<BTreeMap<String, i64>> {
        let answer = self.send(
            "GET",
            "/api/documents/?page_size=100000&fields=id,original_file_name",
            None,
        )?;
        let documents = answer["results"]
            .as_array()
            .context("there are no results")?;
        let entry = |document: &Value| Some((name_of(document)?, document["id"].as_i64()?));
        documents
            .iter()
            .map(|document| entry(document).context("a document has no name"))
            .collect()
    }

    /// The found documents, or nothing if the server refuses the query.
    fn find(&self, ask: &str) -> Result<Option<String>> {
        let address = format!("/api/documents/?{ask}&page_size=100000&truncate_content=true");
        let answer = self.client.send("GET", &address, &self.headers, None)?;
        if answer.status == 400 {
            return Ok(None);
        }
        let answer = Self::content("GET", &address, &answer)?;
        let results = answer["results"]
            .as_array()
            .context("there are no results")?;
        // A field decides about the order, or the similarity, which the answer
        // does not have.
        let by_score = !ask.contains("ordering=") && !ask.contains("more_like_id=");
        let mut groups: Vec<(&Value, Vec<String>)> = Vec::new();
        for document in results {
            let score = &document["__search_hit__"]["score"];
            let name = name_of(document).context("a document has no name")?;
            match groups.last_mut() {
                Some((last, names)) if by_score && *last == score => names.push(name),
                _ => groups.push((score, vec![name])),
            }
        }
        let groups = groups.into_iter().map(|(_, mut names)| {
            names.sort();
            names.join("=")
        });
        Ok(Some(groups.collect::<Vec<_>>().join(" ")))
    }
}

/// The name of the file without its ending.
fn name_of(document: &Value) -> Option<String> {
    let name = plain(document.get("original_file_name")?);
    Some(name.strip_suffix(".txt")?.into())
}

/// Numbers without a pattern that are the same each time.
struct Numbers {
    document: usize,
    next: usize,
}

impl Numbers {
    fn below(&mut self, end: usize) -> usize {
        self.next += 1;
        let digest = Sha256::digest(format!("{} {}", self.document, self.next));
        let number = digest
            .iter()
            .take(4)
            .fold(0, |number, byte| number * 256 + usize::from(*byte));
        number % end
    }

    /// Small numbers come more often.
    fn rather_small(&mut self, end: usize) -> usize {
        self.below(end).min(self.below(end))
    }

    fn one_of<'a>(&mut self, texts: &'a [String]) -> &'a str {
        &texts[self.below(texts.len())]
    }
}

impl Text {
    fn document(&self, number: usize) -> Document {
        let mut numbers = Numbers {
            document: number,
            next: 0,
        };
        let words = |numbers: &mut Numbers, count: usize| {
            let words = (0..count).map(|_| {
                let end = self.words.len();
                // The last words are rare, but not too rare for a query.
                let word = match numbers.below(8) {
                    0 => numbers.below(end),
                    _ => numbers.rather_small(end),
                };
                self.words[word].as_str()
            });
            let mut text = words.collect::<Vec<_>>().join(" ");
            if let Some(first) = text.get(..1) {
                text.replace_range(..1, &first.to_uppercase());
            }
            text
        };
        let length = 2 + numbers.below(3);
        let title = words(&mut numbers, length);
        let mut content = String::new();
        for _ in 0..=numbers.rather_small(16) {
            let sentence = if numbers.below(8) == 0 {
                numbers.one_of(&self.sentences).to_owned()
            } else {
                let length = 5 + numbers.below(8);
                words(&mut numbers, length) + "."
            };
            content += &sentence;
            content.push('\n');
        }
        if number.is_multiple_of(4) {
            let topic = &self.topics[number / 4 % self.topics.len()];
            let words: Vec<_> = (0..5).map(|_| numbers.one_of(topic)).collect();
            content += &format!("About {}.\n", words.join(" and "));
        }
        let mut maybe = |texts: &[String], of: usize| {
            (numbers.below(of) > 0).then(|| numbers.one_of(texts).to_owned())
        };
        let correspondent = maybe(&self.correspondents, 5);
        let document_type = maybe(&self.document_types, 4);
        let storage_path = maybe(&self.storage_paths, 3);
        let tags: BTreeSet<_> = (0..3).filter_map(|_| maybe(&self.tags, 2)).collect();
        let day = numbers.below(24 * 365);
        let first = Date::from_calendar_date(2001, Month::January, 1).expect("the date is valid");
        let day = time::Duration::days(i64::try_from(day).expect("the number is small"));
        Document {
            title,
            content,
            created: Day::Date((first + day).to_string()),
            correspondent,
            document_type,
            storage_path,
            tags: tags.into_iter().collect(),
            // The numbers run against the order of the documents.
            archive_serial_number: number
                .is_multiple_of(3)
                .then(|| 1000 + (self.documents - number) / 3),
            note: number
                .is_multiple_of(8)
                .then(|| self.notes[number / 8 % self.notes.len()].clone()),
            room: number
                .is_multiple_of(7)
                .then(|| ["cellar", "attic", "garage"][number / 7 % 3].into()),
            contract_number: number
                .is_multiple_of(9)
                .then(|| format!("K-{}", number / 9)),
        }
    }
}
