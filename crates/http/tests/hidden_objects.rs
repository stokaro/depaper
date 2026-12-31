//! What a user can find out about hidden objects. The test asks every path of
//! the API in two worlds with different hidden objects. If any answer is
//! different, it tells something about them. One user has all permissions, and
//! cannot see the objects of others. The clerks have the permissions for one
//! kind only, so for them every object of another kind is hidden.
//!
//! A new resource is in this test without any work. If it fails for yours,
//! the message has the user, the request and both answers.

mod common;
#[path = "common/zip.rs"]
mod zip;

use std::{fmt, iter};

use common::worlds::{Accounts, HIDDEN, OTHER, REFERRED, VIEWED, VISIBLE, World};
use common::{Answer, User, whole};
use serde_json::{Map, Value, json};
use url::form_urlencoded;
use zip::files_in_zip;

/// Resources that everybody with the global permission can see as a whole. The
/// task of the resource must say so.
const FOR_EVERYBODY: [&str; 7] = [
    "/api/config/",
    "/api/custom_fields/",
    "/api/groups/",
    "/api/users/",
    "/api/workflow_actions/",
    "/api/workflow_triggers/",
    "/api/workflows/",
];

/// Resources whose objects only the user who made them and superusers see. No grant
/// changes that.
const ONLY_FOR_THE_CREATOR: [&str; 2] = ["/api/share_link_bundles/", "/api/share_links/"];

/// Lists without objects. Nobody owns a log, and only staff sees one.
const NO_OBJECTS: [&str; 1] = ["/api/logs/"];

/// Each answer has a secret of the own account and nothing about objects, so the
/// answers for two readers are never the same.
const RANDOM: [&str; 2] = ["/api/profile/", "/api/profile/totp/"];

/// Something that a refused request tells about hidden objects on purpose. Name
/// yours here only if v3.6.3 tells it too or the task asks for it, and if every
/// other answer would be worse for the users.
struct Exception {
    tells: &'static str,
    because: &'static str,
    is: fn(&Request) -> bool,
}

const EXCEPTIONS: [Exception; 6] = [
    Exception {
        tells: "another user has an object with this name",
        because: "Somebody can create an object for another user, or give one away. One owner \
                  cannot have two objects of a kind with the same name, so the server must refuse \
                  the second one. v3.6.3 does the same.",
        is: |request| {
            let json = request.json.as_ref();
            json.is_some_and(|json| json["owner"] == OTHER)
        },
    },
    Exception {
        tells: "another mail account has this name",
        because: "The task asks for names that are unique in the whole installation (#119), like \
                  v3.6.3. The answer tells nothing else about the other account.",
        is: Request::has_name_of_hidden_account,
    },
    Exception {
        tells: "a user who shall be deleted owns objects, and how many of each kind",
        because: "Without an owner, everybody could see the objects. So the server refuses the \
                  deletion (#78), and somebody has to know which objects need another owner.",
        is: |request| request.method == "DELETE" && request.path.starts_with("/api/users/"),
    },
    Exception {
        tells: "another document has this archive serial number",
        because: "The number is on the paper, so two documents cannot have the same one (#34). \
                  v3.6.3 does the same. The answer tells nothing else about the other document.",
        is: |request| {
            let json = request.json.as_ref();
            json.is_some_and(|json| {
                HIDDEN.contains(&json["archive_serial_number"].as_i64().unwrap_or(0))
            })
        },
    },
    Exception {
        tells: "a document or a version with this ID exists",
        because: "The task asks for 403 in place of 404 for the main document of a hidden file \
                  (#32), and the same for its versions (#87), notes (#88), history (#89) and share \
                  links (#96), and for a list of files (#95), like v3.6.3. The answer does not have \
                  the ID of the document.",
        is: |request| {
            let files = ["/root/", "/download/", "/preview/", "/thumb/", "/metadata/"];
            let parts = [
                "/update_version/",
                "/versions/",
                "/notes/",
                "/history/",
                "/share_links/",
            ];
            let mut names = files.iter().chain(&parts);
            let has_list = |json: &Value| json["documents"].is_array();
            names.any(|name| request.path.contains(name))
                || request.path.ends_with("/bulk_download/")
                    && request.json.as_ref().is_some_and(has_list)
        },
    },
    Exception {
        tells: "a record of a mail with this ID exists",
        because: "The task asks for 403 if one of the records belongs to somebody else, and for \
                  success with an ID that does not exist (#124), like v3.6.3. The answer tells \
                  nothing else about the record.",
        is: |request| request.path == "/api/processed_mail/bulk_delete/",
    },
];

/// The text in the hidden objects of the first world.
const WORD: &str = "amber";

/// How many differences the message of a failure shows.
const SHOWN: usize = 10;

/// Texts in the query language of the search. The names of labels and users are
/// not in the index, and each field can have a mistake of its own.
const SEARCHES: [&str; 12] = [
    "*",
    "am*er*",
    "NOT+amber",
    "title:amber",
    "correspondent:amber",
    "type:amber+OR+type:*",
    "tag:amber+OR+tag:middle",
    "path:amber*",
    "notes:amber+OR+notes.user:other",
    "custom_fields.name:amber",
    "num_notes:[1+TO+]",
    "asn:[500+TO+]",
];

/// The text in the fields of a request.
const NEW: &str = "new";

#[tokio::test]
async fn nobody_learns_anything_about_hidden_objects() {
    // In the order of the names, the hidden objects of one world are before the
    // visible ones, and those of the other world behind them.
    let mut world = World::new(WORD, true).await;
    let other_world = World::new("zinc", false).await;
    let before = world.rows_of_others().await;
    let accounts = world.accounts().await;
    let same_accounts = other_world.accounts().await;
    let schema = world.server.schema();
    let lists = lists(schema);
    for list in &lists {
        check_worlds(&accounts, list).await;
    }

    let mut differences = Vec::new();
    let readers = iter::once(&accounts.reader).chain(&accounts.clerks);
    let same_readers = iter::once(&same_accounts.reader).chain(&same_accounts.clerks);
    for (reader, same_reader) in readers.zip(same_readers) {
        let mut closed = Vec::new();
        for list in &lists {
            if !reader.get(list).await.status.is_success() {
                closed.push(list.clone());
            }
        }
        for request in requests(schema, &lists, &closed, &reader.name) {
            if request.exception().is_none() {
                let difference = request.difference(reader, same_reader).await;
                differences.extend(difference.map(|(_, text)| text));
            }
        }
    }
    // Some of these change only one of the worlds, so they are the last ones.
    let mut told = Vec::new();
    let mut requests = requests(schema, &lists, &[], &accounts.reader.name);
    // An account with a name that is free in one world gets the next ID there.
    requests.sort_by_key(|request| {
        let is_change = request.method != "GET";
        (is_change, request.has_name_of_hidden_account())
    });
    for request in requests {
        let Some(exception) = request.exception() else {
            continue;
        };
        let difference = request.difference(&accounts.reader, &same_accounts.reader);
        match difference.await {
            Some((400 | 403, _)) => told.push(exception.tells),
            Some((_, text)) => differences.push(text),
            None => {}
        }
    }

    let count = differences.len();
    differences.truncate(SHOWN);
    assert!(
        count == 0,
        "{count} answers depend on hidden objects, or are errors of the server:\n{}",
        differences.join("\n")
    );
    for Exception { tells, because, .. } in &EXCEPTIONS {
        assert!(
            told.contains(tells),
            "no answer tells that {tells}, so remove this exception: {because}"
        );
    }
    let after = world.rows_of_others().await;
    for (before, after) in before.iter().zip(&after) {
        assert_eq!(before, after, "a reader changed an object of somebody else");
    }
    assert_eq!(before.len(), after.len(), "{after:?}");
}

/// Without these objects and permissions, the test could not find a mistake in
/// this resource.
async fn check_worlds(accounts: &Accounts<'_>, list: &str) {
    let visible = format!("{list}{}/", VISIBLE[0]);
    let answer = accounts.reader.get(&visible).await;
    assert!(answer.status.is_success(), "{list} {}", answer.text);
    // Nobody can share these, so only the owner sees them.
    let mut has_clerk = list == "/api/processed_mail/";
    for clerk in &accounts.clerks {
        has_clerk |= clerk.get(&visible).await.status.is_success();
    }
    match ONLY_FOR_THE_CREATOR.contains(&list) {
        true => assert!(!has_clerk, "a clerk can see the object {visible}"),
        false => assert!(has_clerk, "no clerk can see the object {visible}"),
    }
    if FOR_EVERYBODY.contains(&list) {
        return;
    }
    let hidden = accounts.other.get(&format!("{list}{}/", HIDDEN[0])).await;
    assert!(
        hidden.status.is_success(),
        "{list} has no hidden object. Add one in common/worlds.rs."
    );
    if answer.json["user_can_change"].is_boolean() {
        let viewed = accounts.reader.get(&format!("{list}{VIEWED}/")).await;
        assert_eq!(viewed.ok()["user_can_change"], false, "{list}");
    }
}

/// The paths of the lists that also have a path for one object.
fn lists(schema: &Value) -> Vec<String> {
    let paths = schema["paths"].as_object().unwrap();
    paths
        .iter()
        .filter(|(path, operations)| {
            operations["get"].is_object()
                && paths.contains_key(&format!("{path}{{id}}/"))
                && !NO_OBJECTS.contains(&path.as_str())
        })
        .map(|(path, _)| path.clone())
        .collect()
}

/// What must be the same. The time of a new object is not, and neither is the
/// random number of a new task or the address of a new share link.
fn shown(path: &str, answer: &Answer) -> Value {
    fn without_new_values(value: &mut Value) {
        match value {
            Value::String(text) if is_new_time(text) => *text = "now".into(),
            Value::Array(items) => items.iter_mut().for_each(without_new_values),
            Value::Object(fields) => {
                if let Some(Value::String(number)) = fields.get_mut("task_id")
                    && uuid::Uuid::parse_str(number).is_ok()
                {
                    *number = "a random number".into();
                }
                // The address of a new share link.
                if let Some(Value::String(slug)) = fields.get_mut("slug")
                    && slug.len() == 50
                {
                    *slug = "a random address".into();
                }
                fields.values_mut().for_each(without_new_values);
            }
            _ => {}
        }
    }
    let mut content = match &answer.json {
        // The files in it have the time when the test wrote them.
        Value::Null if answer.header("content-type") == "application/zip" => {
            json!(files_in_zip(&answer.content))
        }
        Value::Null => answer.text.clone().into(),
        json => json.clone(),
    };
    if path.split('?').next() == Some("/api/status/") {
        // Other processes use the same disk between the two probes. Keep missing
        // readings, totals, folder names and all other status fields in the comparison.
        let space = |place: &mut Value| {
            if let Some(bytes @ Value::Number(_)) = place.get_mut("available") {
                *bytes = json!("live disk space");
            }
        };
        if let Some(storage) = content.get_mut("storage") {
            space(storage);
        }
        if let Some(Value::Array(folders)) = content.pointer_mut("/depaper/folders") {
            folders.iter_mut().for_each(space);
        }
    }
    without_new_values(&mut content);
    json!({
        "status": answer.status.as_u16(),
        "allow": answer.header("allow"),
        "file name": answer.header("content-disposition"),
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

/// The rows of the worlds have times from 1970 and 2024.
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

    fn has_name_of_hidden_account(&self) -> bool {
        let name = self.json.as_ref().and_then(|json| json["name"].as_str());
        self.path.starts_with("/api/mail_accounts/")
            && name.is_some_and(|name| name.starts_with(WORD))
    }

    fn exception(&self) -> Option<&'static Exception> {
        EXCEPTIONS.iter().find(|exception| (exception.is)(self))
    }

    /// The status in the first world and a message, if the answers in the
    /// worlds are different or the server fails.
    async fn difference(&self, reader: &User<'_>, same_reader: &User<'_>) -> Option<(u16, String)> {
        let one = self.send(reader).await;
        let status = one.status.as_u16();
        let other = self.send(same_reader).await;
        let problem = match status {
            500.. => format!("the server fails: {}", one.text),
            _ => difference(&shown(&self.path, &one), &shown(&self.path, &other))?,
        };
        Some((status, format!("{}: {self}\n  {problem}", reader.name)))
    }

    async fn send(&self, reader: &User<'_>) -> Answer {
        let accept = format!("application/json; version={}", self.version);
        let request = || {
            let call = reader.request(self.method, &self.path);
            let call = call.header("accept", &accept);
            match &self.json {
                Some(json) => call.json(json),
                None => call,
            }
        };
        whole(request).await
    }
}

/// Use the same ID for the first file of a document and the document itself.
fn object_path(template: &str, id: i64) -> String {
    let number = id.to_string();
    let path = template
        .replace("{id}", &number)
        .replace("{version_id}", &number)
        .replace("{doc_id}", &number)
        .replace("{page}", "1");
    assert!(!path.contains('{'), "missing test parameter in {template}");
    path
}

/// Most resources check the global permission before reading any input.
/// An account can use its own profile, but has no second factor or provider yet.
fn without_grants(method: &str, template: &str) -> u16 {
    match (method, template) {
        ("GET" | "PATCH", "/api/profile/")
        | ("POST", "/api/profile/generate_auth_token/")
        | ("GET", "/api/profile/social_account_providers/" | "/api/profile/totp/")
        | ("GET", "/api/remote_version/" | "/api/release_notes/")
        | ("GET", "/api/statistics/" | "/api/search/") => 200,
        ("GET", "/api/oauth/callback/") => 400,
        ("DELETE", "/api/profile/totp/") | ("GET", "/api/trash/restore/{id}/") => 404,
        (
            "POST",
            "/api/token/" | "/api/profile/totp/" | "/api/profile/disconnect_social_account/",
        ) => 400,
        _ => 403,
    }
}

/// A few operations need fields to decide which permission to check.
fn inputs(path: &str) -> Value {
    match path {
        "/api/bulk_edit_objects/" => json!({
            "operation": "delete", "object_type": "document_types", "objects": [1]
        }),
        "/api/mail_accounts/test/" => json!({
            "imap_server": "nobody.invalid", "imap_port": 993, "imap_security": 2, "username": "anna",
            "password": common::random_password()
        }),
        _ => json!({}),
    }
}

#[tokio::test]
async fn each_operation_checks_the_visitor_and_an_account_without_grants() {
    let database = common::TestDatabase::create(depaper_database::System::Sqlite).await;
    let server = common::Server::new(database).await;
    let reader = server.user("reader", &[]).await;
    let other = server.user("other", &[]).await;
    let mut differences = Vec::new();
    for (path, operations) in server.schema()["paths"].as_object().unwrap() {
        let mut target = object_path(path, 1);
        if path == "/api/search/" {
            target.push_str("?query=letter");
        }
        for (verb, operation) in operations.as_object().unwrap() {
            let method = verb.to_ascii_uppercase();
            let public = path == "/api/token/" && method == "POST";
            assert_eq!(
                operation["security"].as_array().unwrap().is_empty(),
                public,
                "{method} {path}"
            );
            // Rotating a token must not sign the test account out halfway through the list.
            let user = if path == "/api/profile/generate_auth_token/" {
                &other
            } else {
                &reader
            };
            let visit = server.request(&method, &target);
            let signed_in = user.request(&method, &target);
            let input = inputs(path);
            for (who, call, expected) in [
                ("visitor", visit, if public { 400 } else { 401 }),
                ("account", signed_in, without_grants(&method, path)),
            ] {
                let call = match method.as_str() {
                    "POST" | "PUT" | "PATCH" => call.json(&input),
                    _ => call,
                };
                let got = call.send().await.status.as_u16();
                if got != expected {
                    differences.push(format!(
                        "{who} {method} {path}: expected {expected}, got {got}"
                    ));
                }
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// Every request that the description of the API allows, without the paths of
/// lists that are closed for the reader.
fn requests(schema: &Value, lists: &[String], closed: &[String], reader: &str) -> Vec<Request> {
    let mut requests = Vec::new();
    let paths = schema["paths"].as_object().unwrap();
    for (path, operations) in paths {
        if closed.iter().any(|list| path.starts_with(list)) {
            continue;
        }
        // A path for everybody has no actor, so it cannot show an object.
        let is_open = |operation: &Value| operation["security"] == json!([]);
        if operations.as_object().unwrap().values().all(is_open) {
            continue;
        }
        let of_id = |id| object_path(path, id);
        let has_id = path.contains('{');
        let targets: Vec<_> = match has_id {
            true => [VISIBLE[0], VISIBLE[1], VIEWED, HIDDEN[0], REFERRED]
                .map(of_id)
                .into(),
            false => vec![path.clone()],
        };
        for target in &targets {
            requests.push(Request::new("OPTIONS", target));
            if operations["get"].is_object() && !RANDOM.contains(&path.as_str()) {
                requests.extend(questions(target, &operations["get"]));
            }
        }
        // Another path can change the account of the reader.
        if !has_id && !lists.iter().any(|list| path.starts_with(list)) {
            continue;
        }
        // The names are different, because the first request with one can give
        // it to an object of the reader.
        for (method, name, hidden) in [
            ("PATCH", "patch", HIDDEN[1]),
            ("PUT", "put", REFERRED),
            ("POST", "post", HIDDEN[0]),
        ] {
            let operation = &operations[name];
            if operation.is_null() {
                continue;
            }
            for (index, target) in targets.iter().enumerate() {
                for json in contents(schema, operation, &format!("{WORD} {hidden}")) {
                    requests.push(Request {
                        json: Some(json),
                        ..Request::new(method, target)
                    });
                    // The content does not matter for a hidden object.
                    if index > VISIBLE.len() {
                        break;
                    }
                }
            }
        }
        if operations["delete"].is_object() && has_id {
            // Who may delete a visible object with hidden ones below is a
            // question for the tests of the kind.
            for id in [VIEWED, HIDDEN[0], REFERRED] {
                requests.push(Request::new("DELETE", of_id(id)));
            }
            for target in &targets {
                let queries = queries(&operations["delete"]);
                let paths = queries.iter().map(|query| format!("{target}?{query}"));
                requests.extend(paths.map(|path| Request::new("DELETE", path)));
            }
        }
    }
    // The state after all changes.
    for list in lists.iter().filter(|list| !closed.contains(list)) {
        requests.extend(questions(list, &paths[list]["get"]));
    }
    // A name can be taken, and then the answer says nothing about the rest.
    for (number, request) in requests.iter_mut().enumerate() {
        for field in request.json.iter_mut().filter_map(Value::as_object_mut) {
            for value in field.values_mut().filter(|value| *value == NEW) {
                *value = format!("{NEW} {reader} {number}").into();
            }
        }
    }
    requests
}

#[test]
fn the_page_image_uses_a_real_document_in_both_worlds() {
    let schema = json!({"paths": {
        "/api/ocr_templates/document-page-image/{doc_id}/{page}/": {
            "get": {"security": [{"token": []}], "parameters": []}
        }
    }});
    let asked = requests(&schema, &[], &[], "reader");
    for id in [VISIBLE[0], HIDDEN[0]] {
        let path = format!("/api/ocr_templates/document-page-image/{id}/1/?");
        assert!(
            asked.iter().any(|r| r.method == "GET" && r.path == path),
            "{path}"
        );
    }
}

/// A path with each order and each parameter.
fn questions(path: &str, operation: &Value) -> Vec<Request> {
    let usual = ["", "full_perms=true", "page_size=1"].map(str::to_owned);
    let queries = usual.into_iter().chain(queries(operation));
    let requests = queries.flat_map(|query| {
        [9, 10].map(|version| Request {
            version,
            ..Request::new("GET", format!("{path}?{query}"))
        })
    });
    requests.collect()
}

/// Each parameter of an operation with values of visible and hidden objects.
fn queries(operation: &Value) -> Vec<String> {
    let mut queries = Vec::new();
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
                let names = names.split(", ").flat_map(|name| {
                    let ids = if name.contains("<id>") { 2 } else { 1 };
                    let ids = VISIBLE.iter().take(ids);
                    ids.map(|id| name.replace("<id>", &id.to_string()))
                });
                names.flat_map(|name| [format!("-{name}"), name]).collect()
            }
            // Custom fields belong to nobody, so none of them is hidden.
            "custom_field_query" => {
                let field = VISIBLE[0];
                let queries = [
                    json!([field, "exists", true]),
                    json!(["NOT", [field, "exists", true]]),
                    json!([field, "isnull", true]),
                    json!([field, "in", [WORD, "middle"]]),
                    json!([field, "icontains", WORD]),
                    json!([format!("middle {field}"), "exists", true]),
                    json!([HIDDEN[0], "exists", true]),
                ];
                let encoded = |query: Value| {
                    form_urlencoded::byte_serialize(query.to_string().as_bytes()).collect()
                };
                queries.map(encoded).into()
            }
            _ => {
                let ids = [VISIBLE[0], VIEWED, HIDDEN[0], REFERRED].map(|id| id.to_string());
                let schema = &parameter["schema"];
                match (schema["type"].as_str(), schema["format"].as_str()) {
                    (Some("boolean"), _) => ["true", "false"].map(str::to_owned).into(),
                    (Some("integer"), _) => ids.into(),
                    (_, Some("date" | "date-time")) => vec!["2024-03-31".into()],
                    _ => {
                        let texts = [
                            WORD.to_owned(),
                            format!("{WORD}+{}", HIDDEN[0]),
                            format!("{WORD}+{REFERRED}"),
                            "middle".into(),
                        ];
                        let mut texts: Vec<_> = texts.into_iter().chain(ids).collect();
                        if name == "query" {
                            texts.extend(SEARCHES.map(str::to_owned));
                        }
                        texts
                    }
                }
            }
        };
        queries.extend(values.iter().map(|value| format!("{name}={value}")));
    }
    queries
}

/// A right content, and then one for each field that can have the ID or this
/// text of a hidden object.
fn contents(schema: &Value, operation: &Value, text: &str) -> Vec<Value> {
    let content = &operation["requestBody"]["content"]["application/json"]["schema"];
    let content = resolve(schema, content);
    let empty = Map::new();
    let fields = content["properties"].as_object().unwrap_or(&empty);
    let required = content["required"].as_array().into_iter().flatten();
    let required: Map<_, _> = required
        .map(|name| {
            let name = name.as_str().unwrap();
            (name.to_owned(), example(&fields[name], VISIBLE[0], NEW))
        })
        .collect();
    let mut contents = vec![Value::Object(required.clone())];
    for (name, field) in fields {
        let ids = match (has(field, "integer"), has(field, "string")) {
            (true, _) => &[HIDDEN[0], REFERRED][..],
            (false, true) => &[REFERRED],
            (false, false) => continue,
        };
        for id in ids {
            let mut content = required.clone();
            content.insert(name.clone(), example(field, *id, text));
            contents.push(content.into());
        }
    }
    // A selection by filters. The list has the test of each single filter.
    if fields.contains_key("filters") {
        let name = json!({ "tags__name__icontains": WORD });
        let hidden = [HIDDEN[0], REFERRED];
        contents.push(json!({ "all": true, "filters": name }));
        contents.push(json!({ "all": true, "filters": {}, "excluded_documents": hidden }));
    }
    // One change of many documents: each operation, with a hidden document or
    // with hidden objects in its parameters.
    if let Some(parameters) = fields.get("parameters") {
        for method in fields["method"]["enum"].as_array().unwrap() {
            for (document, id) in [
                (HIDDEN[0], VISIBLE[0]),
                (VISIBLE[0], HIDDEN[0]),
                (VISIBLE[0], REFERRED),
            ] {
                let mut parameters = example(parameters, id, NEW);
                parameters["add_custom_fields"] = json!([id]);
                contents.push(json!({
                    "documents": [document],
                    "method": method,
                    "parameters": parameters,
                }));
            }
        }
    }
    if fields.contains_key("name") && fields.contains_key("owner") {
        let mut content = required;
        content.insert("name".into(), text.into());
        content.insert("owner".into(), OTHER.into());
        contents.push(content.into());
    }
    contents
}

fn resolve<'a>(root: &'a Value, schema: &'a Value) -> &'a Value {
    match schema["$ref"].as_str() {
        Some(reference) => root.pointer(reference.trim_start_matches('#')).unwrap(),
        None => schema,
    }
}

/// Whether the field has a place for a value of this type that the client can
/// choose.
fn has(field: &Value, kind: &str) -> bool {
    match field["type"].as_str() {
        Some("array") => has(&field["items"], kind),
        Some("object") => {
            let mut fields = field["properties"].as_object().into_iter().flatten();
            fields.any(|(_, field)| has(field, kind))
        }
        found => found == Some(kind) && field["enum"].is_null(),
    }
}

/// A value of the type with this ID in each number, and this text in each text.
fn example(field: &Value, id: i64, text: &str) -> Value {
    if let Some(first) = field["enum"].get(0) {
        return first.clone();
    }
    match field["type"].as_str() {
        Some("integer") => id.into(),
        Some("boolean") => false.into(),
        // A list of permissions cannot have a new text.
        Some("array") if text == NEW && !has(field, "integer") => json!([]),
        Some("array") => json!([example(&field["items"], id, text)]),
        Some("object") => {
            let fields = field["properties"].as_object().into_iter().flatten();
            let fields = fields.map(|(name, field)| (name.clone(), example(field, id, text)));
            Value::Object(fields.collect())
        }
        _ => text.into(),
    }
}

#[tokio::test]
async fn a_field_id_needs_a_visible_document_or_the_right_to_list_fields() {
    use common::{NewDocument, Server, TestDatabase};
    let server = Server::new(TestDatabase::create(depaper_database::System::Sqlite).await).await;
    let admin = server.superuser("anna").await;
    let reader = server.user("ben", &["view_document"]).await;
    for (name, owner) in [("shown", reader.id), ("hidden", admin.id)] {
        let field = admin
            .create(
                "/api/custom_fields/",
                json!({"name": name, "data_type": "string"}),
            )
            .await;
        let id = NewDocument {
            owner: Some(owner),
            ..NewDocument::default()
        }
        .insert(&server.test.database)
        .await;
        let body = json!({"custom_fields":[{"field":field["id"], "value":"test"}]});
        admin
            .send("PATCH", &format!("/api/documents/{id}/"), body)
            .await
            .ok();
        for order in [false, true] {
            let path = |id: &Value| {
                let param = if order {
                    format!("ordering=custom_field_{id}")
                } else {
                    form_urlencoded::Serializer::new(String::new())
                        .append_pair(
                            "custom_field_query",
                            &json!([id, "exists", true]).to_string(),
                        )
                        .finish()
                };
                format!("/api/documents/?{param}")
            };
            let answer = reader.get(&path(&field["id"])).await;
            if owner == reader.id {
                answer.ok();
            } else {
                let missing = reader.get(&path(&json!(9999))).await;
                assert_eq!(answer.status, 400);
                assert_eq!(
                    answer
                        .json
                        .to_string()
                        .replace(&field["id"].to_string(), "9999"),
                    missing.json.to_string()
                );
                admin.get(&path(&field["id"])).await.ok();
            }
        }
    }
}
