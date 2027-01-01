//! A server that plays the recorded answers back. With it, the tests of this
//! suite need no reference. It can also make mistakes, to show that the suite
//! finds them.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{Context, Result, anyhow};
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, Response};
use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use tokio::net::TcpListener;

use crate::clock::Clock;
use crate::names::Names;
use crate::path::{Path, Pattern};
use crate::rules::{self, Answer, Situation};
use crate::run::{self, LABEL, Variant};
use crate::zip;
use crate::{DATABASE, Suite};

/// The names of objects that no case knows get this number.
const UNKNOWN: i64 = 999_999_999;

/// What Depaper could do wrong. Each function changes an answer before it is
/// sent.
pub trait Mistake: Send + Sync {
    /// Changes an answer in the recorded form.
    fn answer(&self, _played: &Played, _answer: &mut Answer) {}

    /// Changes a whole JSON answer.
    fn body(&self, _body: &mut Value) {}

    /// Changes the bytes of a file.
    fn file(&self, _content: &mut Vec<u8>) {}
}

/// The step that an answer belongs to.
pub struct Played {
    pub variant: Variant,
    /// The method and the address.
    pub step: String,
}

pub struct NoMistake;

impl Mistake for NoMistake {}

/// Changes the name of a field in all JSON answers.
#[derive(Clone)]
pub struct Rename {
    pub from: String,
    pub to: String,
}

impl std::str::FromStr for Rename {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let (from, to) = text.split_once('=').ok_or("write it as old=new")?;
        Ok(Self {
            from: from.into(),
            to: to.into(),
        })
    }
}

impl Mistake for Rename {
    fn body(&self, body: &mut Value) {
        match body {
            Value::Array(items) => items.iter_mut().for_each(|item| self.body(item)),
            Value::Object(fields) => {
                if let Some(value) = fields.remove(&self.from) {
                    fields.insert(self.to.clone(), value);
                }
                fields.values_mut().for_each(|value| self.body(value));
            }
            _ => {}
        }
    }
}

pub struct Replay {
    /// The answers by the label that `run` sends.
    answers: HashMap<String, Reply>,
    suite: Suite,
    base: String,
    mistake: Box<dyn Mistake>,
    ids: Mutex<BTreeMap<String, i64>>,
    /// The time of the first request.
    start: OnceLock<OffsetDateTime>,
    /// Contents that a recording can describe.
    files: Vec<(Value, Vec<u8>)>,
}

struct Reply {
    played: Played,
    answer: Answer,
    /// Whether the recording has only some of the fields.
    is_part: bool,
    /// The names that the case takes from this answer, with their places.
    names: BTreeMap<String, String>,
    /// The names of all cases that must be times.
    times: Arc<HashSet<String>>,
}

impl Replay {
    /// Starts the server and returns its address. It runs until the process
    /// ends.
    pub fn start(suite: Suite, port: u16, mistake: Box<dyn Mistake>) -> Result<String> {
        let recorded = suite.recorded_answers()?;
        let steps = recorded.iter().flat_map(|(_, case, _)| &case.steps);
        let addresses = steps.filter_map(|step| step.request.as_deref());
        let times: Arc<HashSet<String>> = Arc::new(addresses.flat_map(Names::times_in).collect());
        let mut answers = HashMap::new();
        for (variant, case, recorded) in recorded {
            for (index, (answer, step)) in recorded.into_iter().zip(&case.steps).enumerate() {
                let reply = Reply {
                    is_part: !step.only.is_empty() && answer.status < 400,
                    answer,
                    names: step.names()?,
                    times: times.clone(),
                    played: Played {
                        variant: variant.clone(),
                        step: step.title(),
                    },
                };
                answers.insert(run::label(&variant, index), reply);
            }
        }
        let runtime = tokio::runtime::Runtime::new()?;
        let listener = runtime.block_on(TcpListener::bind(("127.0.0.1", port)))?;
        let base = format!("http://{}", listener.local_addr()?);
        let samples = [
            &b"%PDF-1.4"[..],
            b"RIFF\0\0\0\0WEBP",
            b"\xff\xd8\xff",
            b"\x89PNG",
            b"text",
        ];
        let documents = suite
            .documents
            .values()
            .map(|document| document.content.as_slice());
        let files = documents.chain(samples);
        let files = files.map(|content| (rules::describe(content), content.to_vec()));
        let files = files.collect();
        let replay = Self {
            answers,
            suite,
            base: base.clone(),
            mistake,
            ids: Mutex::default(),
            start: OnceLock::new(),
            files,
        };
        let router = Router::new().fallback(answer).with_state(Arc::new(replay));
        std::thread::spawn(move || runtime.block_on(async { axum::serve(listener, router).await }));
        Ok(base)
    }

    fn play(&self, label: &str) -> Result<Response<Body>> {
        let reply = self
            .answers
            .get(label)
            .with_context(|| format!("there is no recording for {label}"))?;
        let mut recorded = reply.answer.clone();
        self.mistake.answer(&reply.played, &mut recorded);
        let mut kind = recorded.headers.get("content-type").cloned();
        let mut response = Response::builder().status(recorded.status);
        for (name, value) in &recorded.headers {
            for value in value.split(" | ") {
                let value = match (name.as_str(), value.split_once("; ")) {
                    ("set-cookie", Some((cookie, attributes))) => {
                        format!("{cookie}=sample; {attributes}")
                    }
                    _ => rules::plain(&self.sample(value)),
                };
                response = response.header(name, value);
            }
        }
        let body = match &recorded.body {
            Value::Null => Vec::new(),
            Value::Object(fields) if fields.len() == 1 && fields.contains_key("file") => {
                let mut content = self.file(&fields["file"])?;
                self.mistake.file(&mut content);
                content
            }
            body if kind
                .as_deref()
                .is_some_and(|kind| kind.starts_with("text/")) =>
            {
                rules::plain(&self.value(body)).into_bytes()
            }
            body => {
                kind.get_or_insert_default();
                let mut body = if reply.is_part {
                    self.value(&reply.whole(body)?)
                } else {
                    self.value(body)
                };
                self.mistake.body(&mut body);
                serde_json::to_vec(&body)?
            }
        };
        Ok(response.body(body.into())?)
    }

    fn sample(&self, recorded: &str) -> Value {
        // The only name of a value that is not the number of an object.
        if recorded == "'{database.used}'" {
            return DATABASE.into();
        }
        let mut id = |name: &str| {
            if name.ends_with(".?") {
                return UNKNOWN;
            }
            let mut ids = self.ids.lock().expect("no other thread failed");
            let next = i64::try_from(ids.len()).expect("there are few names") + 1;
            *ids.entry(name.into()).or_insert(next)
        };
        let start = *self.start.get_or_init(OffsetDateTime::now_utc);
        self.suite
            .rules
            .sample(recorded, &self.base, start, &mut id)
    }

    fn value(&self, recorded: &Value) -> Value {
        match recorded {
            Value::String(text) => self.sample(text),
            Value::Array(items) => items.iter().map(|item| self.value(item)).collect(),
            Value::Object(fields) => {
                let field = |(key, value): (&String, &Value)| {
                    (rules::plain(&self.sample(key)), self.value(value))
                };
                Value::Object(fields.iter().map(field).collect())
            }
            other => other.clone(),
        }
    }

    /// A file that has the recorded description.
    fn file(&self, recorded: &Value) -> Result<Vec<u8>> {
        if let Value::Object(fields) = recorded {
            let entries = fields.iter().map(|(name, description)| {
                let description = rules::plain(description);
                let (description, method) = description
                    .rsplit_once(", ")
                    .context("an entry has a method")?;
                let entry = zip::Entry {
                    content: self.file(&description.into())?,
                    is_compressed: method == "compressed",
                };
                Ok((name.clone(), entry))
            });
            return zip::write(&entries.collect::<Result<_>>()?);
        }
        let names = Names::default();
        // The rules for files depend on the operation, so all are tried.
        let fits = |description: &Value| {
            description == recorded
                || self.suite.description.all().any(|(operation, _)| {
                    let situation = Situation {
                        operation: &operation,
                        names: &names,
                        base: &self.base,
                        exact_text: false,
                        today: &[],
                        times: Clock::own().case(),
                    };
                    let path = Path::default().key("file");
                    let rules = &self.suite.rules;
                    rules.value(description, &path, 200, &situation) == *recorded
                })
        };
        let mut files = self.files.iter();
        let (_, content) = files
            .find(|(description, _)| fits(description))
            .with_context(|| format!("no file has the description {recorded}"))?;
        Ok(content.clone())
    }
}

impl Reply {
    /// Makes an object from the fields that a case kept with `only`:
    /// `{"results[].id": [1]}` becomes `{"results": [{"id": 1}]}`. The fields
    /// for names are added, because the case needs them later.
    fn whole(&self, body: &Value) -> Result<Value> {
        let fields = body.as_object().context("an object with fields")?;
        let mut whole = Value::Object(Map::new());
        let mut put = |path: &str, value: &Value| {
            let pattern: Pattern = path.parse().map_err(anyhow::Error::msg)?;
            let written = pattern.put(&mut whole, value.clone());
            written.map_err(|reason| anyhow!("{path}: {reason}"))
        };
        // The lists come first. Another field can show that one is not empty.
        for path in fields.keys() {
            if let Some((list, _)) = path.split_once("[]") {
                put(list, &json!([]))?;
            }
        }
        for (path, value) in fields {
            let Some(values) = value.as_array().filter(|_| path.contains('[')) else {
                put(path, value)?;
                continue;
            };
            for (index, value) in values.iter().enumerate() {
                put(&path.replacen("[]", &format!("[{index}]"), 1), value)?;
            }
        }
        // An empty list has no object that could have a name.
        let is_empty = |path: &str| {
            let list = path.split_once('[').map(|(list, _)| list);
            let mut kept = fields
                .iter()
                .filter(|(path, _)| list.is_some() && path.split_once("[]").map(|(l, _)| l) == list)
                .peekable();
            kept.peek().is_some() && kept.all(|(_, values)| *values == json!([]))
        };
        for (name, path) in self.names.iter().filter(|(_, path)| !is_empty(path)) {
            let value = if self.times.contains(name) {
                String::from("<local time>")
            } else {
                format!("{{{name}}}")
            };
            put(path, &value.into())?;
        }
        Ok(whole)
    }
}

/// The content of the request does not matter. But hyper closes the connection
/// when nobody reads it.
async fn answer(
    State(replay): State<Arc<Replay>>,
    headers: HeaderMap,
    _content: Bytes,
) -> Response<Body> {
    // The page for signing in is opened without a label.
    replay.start.get_or_init(OffsetDateTime::now_utc);
    let Some(label) = headers.get(LABEL).and_then(|label| label.to_str().ok()) else {
        let page = Response::builder().header("set-cookie", "csrftoken=sample; Path=/");
        return page.body(Body::empty()).expect("the answer is valid");
    };
    replay.play(label).unwrap_or_else(|error| {
        let answer = Response::builder().status(500);
        answer
            .body(format!("{error:#}").into())
            .expect("the answer is valid")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_fields_become_an_object_again() {
        let whole = |body| {
            let reply = Reply {
                played: Played {
                    variant: Variant {
                        case: String::new(),
                        user: String::new(),
                        version: 10,
                    },
                    step: String::new(),
                },
                answer: Answer::default(),
                is_part: true,
                names: [
                    ("user.admin".into(), "results[1].id".into()),
                    ("added.letter".into(), "results[1].added".into()),
                ]
                .into(),
                times: Arc::new(["added.letter".into()].into()),
            };
            reply.whole(&body)
        };
        let kept = json!({"count": 2, "results[].size": [1, 2], "results[].owner.name": ["a", "b"], "results[].unknown": []});
        let expected = json!({
            "count": 2,
            "results": [
                {"size": 1, "owner": {"name": "a"}},
                {"size": 2, "owner": {"name": "b"}, "id": "{user.admin}", "added": "<local time>"}
            ]
        });
        assert_eq!(whole(kept).unwrap(), expected);
        let empty = json!({"count": 0, "results[].size": []});
        assert_eq!(whole(empty).unwrap(), json!({"count": 0, "results": []}));
        // Nobody knows which values belong together.
        assert!(whole(json!({"results[].tags[].id": [1, 2]})).is_err());
    }

    #[test]
    fn a_slow_request_does_not_end_the_connection() {
        use std::io::{Read, Write};

        let address = Replay::start(Suite::read().unwrap(), 0, Box::new(NoMistake)).unwrap();
        let mut stream = std::net::TcpStream::connect(&address["http://".len()..]).unwrap();
        let head = b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 4\r\n\r\n";
        for _ in 0..2 {
            stream.write_all(head).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(100));
            stream.write_all(b"text").unwrap();
            let mut answer = [0; 1024];
            let length = stream.read(&mut answer).unwrap();
            assert!(answer[..length].starts_with(b"HTTP/1.1 200"));
        }
    }
}
