//! What a user can find out about objects of others. The test asks every path
//! of the API in two worlds with different hidden objects. If any answer is
//! different, it tells something about them.
//!
//! A new resource is in this test without any work. If it fails for yours,
//! the message has the request and both answers.

mod common;

use std::fmt;

use common::worlds::{HIDDEN, REFERRED, VISIBLE, World};
use common::{Answer, User};
use serde_json::{Map, Value, json};

/// Resources that everybody with the global permission can see as a whole. The
/// task of the resource must say so.
const FOR_EVERYBODY: [&str; 2] = ["/api/groups/", "/api/users/"];

/// How many differences the message of a failure shows.
const SHOWN: usize = 10;

/// The text in the fields of a request.
const NEW: &str = "new";

#[tokio::test]
async fn nobody_learns_anything_about_hidden_objects() {
    // In the order of the names, the hidden objects of one world are before the
    // visible ones, and those of the other world behind them.
    let mut world = World::new("amber", true).await;
    let other_world = World::new("zinc", false).await;
    let before = world.hidden_rows().await;
    let (reader, other) = world.accounts().await;
    let (same_reader, _) = other_world.accounts().await;
    let schema = world.server.schema();
    let resources = resources(schema);
    for list in &resources {
        let answer = reader.get(&format!("{list}{}/", VISIBLE[0])).await;
        assert!(answer.status.is_success(), "{list} {}", answer.text);
        if !FOR_EVERYBODY.contains(&list.as_str()) {
            let hidden = other.get(&format!("{list}{}/", HIDDEN[0])).await;
            assert!(
                hidden.status.is_success(),
                "{list} has no hidden object, so this test cannot find a mistake there. Add one \
                 in common/worlds.rs."
            );
        }
    }

    let mut differences = Vec::new();
    for request in requests(schema, &resources) {
        let one = shown(&request.send(&reader).await);
        let same = shown(&request.send(&same_reader).await);
        if let Some(difference) = difference(&one, &same) {
            differences.push(format!("{request}\n  {difference}"));
        }
        let is_error = one["status"].as_u64() >= Some(500);
        assert!(!is_error, "{request}\n  {one}");
    }
    let count = differences.len();
    differences.truncate(SHOWN);
    assert!(
        count == 0,
        "{count} answers depend on hidden objects:\n{}",
        differences.join("\n")
    );
    let after = world.hidden_rows().await;
    for (before, after) in before.iter().zip(&after) {
        assert_eq!(before, after, "the reader changed a hidden object");
    }
    assert_eq!(before.len(), after.len(), "{after:?}");
}

/// The paths of the lists that also have a path for one object.
fn resources(schema: &Value) -> Vec<String> {
    let paths = schema["paths"].as_object().unwrap();
    let lists = paths.keys();
    let lists = lists.filter(|path| paths.contains_key(&format!("{path}{{id}}/")));
    lists.cloned().collect()
}

/// What must be the same. The time of a new object is not.
fn shown(answer: &Answer) -> Value {
    fn without_new_times(value: &mut Value) {
        match value {
            Value::String(text) if is_new_time(text) => *text = "now".into(),
            Value::Array(items) => items.iter_mut().for_each(without_new_times),
            Value::Object(fields) => fields.values_mut().for_each(without_new_times),
            _ => {}
        }
    }
    let mut content = match &answer.json {
        Value::Null => answer.text.clone().into(),
        json => json.clone(),
    };
    without_new_times(&mut content);
    json!({
        "status": answer.status.as_u16(),
        "allow": answer.header("allow"),
        "content": content,
    })
}

/// The first field that is not the same, with both values.
fn difference(one: &Value, other: &Value) -> Option<String> {
    let nothing = json!("nothing");
    match (one, other) {
        (one, other) if one == other => None,
        (Value::Object(one), Value::Object(other)) => {
            one.keys().chain(other.keys()).find_map(|key| {
                let of = |fields: &Map<_, _>| fields.get(key).unwrap_or(&nothing).clone();
                let inside = difference(&of(one), &of(other))?;
                Some(format!("{key}.{inside}"))
            })
        }
        (Value::Array(one), Value::Array(other)) if one.len() == other.len() => {
            let mut pairs = one.iter().zip(other).enumerate();
            pairs.find_map(|(index, (one, other))| {
                Some(format!("{index}.{}", difference(one, other)?))
            })
        }
        (one, other) => Some(format!(" {one} in one world and {other} in the other")),
    }
}

/// The rows of the worlds are from 1970 and 2024.
fn is_new_time(text: &str) -> bool {
    text.len() >= 19 && text.as_bytes()[10] == b'T' && text > "2025"
}

struct Request {
    method: &'static str,
    path: String,
    version: u8,
    json: Option<Value>,
}

impl fmt::Display for Request {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} {} in version {}",
            self.method, self.path, self.version
        )?;
        match &self.json {
            Some(json) => write!(formatter, " {json}"),
            None => Ok(()),
        }
    }
}

impl Request {
    fn new(method: &'static str, path: impl Into<String>) -> Self {
        Self {
            method,
            path: path.into(),
            version: 10,
            json: None,
        }
    }

    async fn send(&self, reader: &User<'_>) -> Answer {
        let accept = format!("application/json; version={}", self.version);
        let call = reader.request(self.method, &self.path);
        let call = call.header("accept", accept);
        match &self.json {
            Some(json) => call.json(json).send().await,
            None => call.send().await,
        }
    }
}

fn requests(schema: &Value, resources: &[String]) -> Vec<Request> {
    let mut requests = Vec::new();
    let paths = schema["paths"].as_object().unwrap();
    for (path, operations) in paths {
        // A path for everybody has no actor, so it cannot show an object.
        let is_open = |operation: &Value| operation["security"] == json!([]);
        if operations.as_object().unwrap().values().all(is_open) {
            continue;
        }
        let of_id = |id: i64| match path.split_once("{id}") {
            Some((start, end)) => format!("{start}{id}{end}"),
            None => path.clone(),
        };
        let has_id = path.contains("{id}");
        let targets: Vec<_> = match has_id {
            true => [VISIBLE[0], VISIBLE[1], HIDDEN[0], REFERRED]
                .map(of_id)
                .into(),
            false => vec![path.clone()],
        };
        for target in &targets {
            requests.push(Request::new("OPTIONS", target));
            if operations["get"].is_object() {
                requests.extend(questions(target, &operations["get"]));
            }
        }
        // Another path can change the account of the reader.
        if !has_id && !resources.contains(path) {
            continue;
        }
        for (method, name) in [("PATCH", "patch"), ("PUT", "put"), ("POST", "post")] {
            let operation = &operations[name];
            if operation.is_null() {
                continue;
            }
            for (index, target) in targets.iter().enumerate() {
                for json in contents(schema, operation) {
                    requests.push(Request {
                        json: Some(json),
                        ..Request::new(method, target)
                    });
                    // The content does not matter for a hidden object.
                    if index >= VISIBLE.len() {
                        break;
                    }
                }
            }
        }
        if operations["delete"].is_object() && has_id {
            // Who may delete a visible object with hidden ones below is a
            // question for the tests of the kind.
            for id in [HIDDEN[0], REFERRED] {
                requests.push(Request::new("DELETE", of_id(id)));
            }
        }
    }
    // The state after all changes.
    for list in resources {
        requests.extend(questions(list, &paths[list]["get"]));
    }
    // A name can be taken, and then the answer says nothing about the rest.
    for (number, request) in requests.iter_mut().enumerate() {
        for field in request.json.iter_mut().filter_map(Value::as_object_mut) {
            for value in field.values_mut().filter(|value| *value == NEW) {
                *value = format!("{NEW} {number}").into();
            }
        }
    }
    requests
}

/// A path with each order and each parameter.
fn questions(path: &str, operation: &Value) -> Vec<Request> {
    let mut queries = vec![
        String::new(),
        "full_perms=true".into(),
        "page_size=1".into(),
    ];
    for parameter in operation["parameters"].as_array().into_iter().flatten() {
        let name = parameter["name"].as_str().unwrap();
        if parameter["in"] != "query" {
            continue;
        }
        let values = match name {
            "ordering" => {
                let text = parameter["description"].as_str().unwrap();
                let names = text.strip_prefix("One or more of ").unwrap();
                let (names, _) = names.split_once(", with commas").unwrap();
                let names = names.split(", ");
                names
                    .flat_map(|name| [name.to_owned(), format!("-{name}")])
                    .collect()
            }
            _ => vec![
                "amber".to_owned(),
                "middle".into(),
                "true".into(),
                VISIBLE[0].to_string(),
                HIDDEN[0].to_string(),
                REFERRED.to_string(),
            ],
        };
        queries.extend(values.iter().map(|value| format!("{name}={value}")));
    }
    let requests = queries.into_iter().flat_map(|query| {
        [9, 10].map(|version| Request {
            version,
            ..Request::new("GET", format!("{path}?{query}"))
        })
    });
    requests.collect()
}

/// A right content, and then one for each field that can name hidden objects.
fn contents(schema: &Value, operation: &Value) -> Vec<Value> {
    let content = &operation["requestBody"]["content"]["application/json"]["schema"];
    let content = resolve(schema, content);
    let empty = Map::new();
    let fields = content["properties"].as_object().unwrap_or(&empty);
    let required = content["required"].as_array().into_iter().flatten();
    let required: Map<_, _> = required
        .map(|name| {
            let name = name.as_str().unwrap();
            (name.to_owned(), example(&fields[name], VISIBLE[0]))
        })
        .collect();
    let mut contents = vec![Value::Object(required.clone())];
    for (name, field) in fields {
        if !has_number(field) {
            continue;
        }
        for id in [HIDDEN[0], REFERRED] {
            let mut content = required.clone();
            content.insert(name.clone(), example(field, id));
            contents.push(content.into());
        }
    }
    contents
}

fn resolve<'a>(root: &'a Value, schema: &'a Value) -> &'a Value {
    match schema["$ref"].as_str() {
        Some(reference) => root.pointer(reference.trim_start_matches('#')).unwrap(),
        None => schema,
    }
}

/// Whether the field has a place for the ID of an object.
fn has_number(field: &Value) -> bool {
    match field["type"].as_str() {
        Some("integer") => field["enum"].is_null(),
        Some("array") => has_number(&field["items"]),
        Some("object") => field["properties"]
            .as_object()
            .is_some_and(|fields| fields.values().any(has_number)),
        _ => false,
    }
}

/// A value of the type with this ID in each number.
fn example(field: &Value, id: i64) -> Value {
    match field["type"].as_str() {
        Some("integer") => match field["enum"].get(0) {
            Some(first) => first.clone(),
            None => id.into(),
        },
        Some("boolean") => false.into(),
        Some("array") => match has_number(field) {
            true => json!([example(&field["items"], id)]),
            false => json!([]),
        },
        Some("object") => {
            let fields = field["properties"].as_object().into_iter().flatten();
            let fields = fields.map(|(name, field)| (name.clone(), example(field, id)));
            Value::Object(fields.collect())
        }
        _ => NEW.into(),
    }
}
