//! What the guide says about the API: each operation that a page names exists, and a server
//! answers each example as it is printed. `apps/depaper/tests/documentation.rs` runs the
//! examples for a shell.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use depaper_database::System;
use serde_json::{Value, json};

use crate::common::{NewDocument, Server, TestDatabase, User};

const DOCS: &str = "../../docs";

/// Blocks with the language `json` are no requests. A request is a block with the language
/// `http`, so that its method and its path are on the page too.
const OTHER_JSON: [(&str, usize); 2] = [("export.md", 2), ("live-connection.md", 3)];

/// Addresses without an entry in the description.
const UNDESCRIBED: [&str; 5] = [
    "/api/",
    "/api/schema/",
    "/api/schema/view/",
    "/api/auth/headless/app/v1/",
    "/api/auth/headless/browser/v1/",
];

/// `clients.md` also names the API of Paperless-AI, which is another program.
const OF_OTHER_PROGRAMS: [&str; 8] = [
    "/api/auth/token",
    "GET /api/documents",
    "POST /api/documents/upload",
    "GET /api/documents?q=<word>",
    "GET /api/documents/<id>",
    "GET /api/documents/<id>/file?original=true",
    "/api/documents/<id>",
    "/api/documents/<id>/notes",
];

/// The tests of this crate have no regular jobs, so `apps/depaper/tests/documentation.rs` has
/// the example that starts one.
const OF_A_RUNNING_SERVER: &str = "/api/tasks/run/";

struct Page {
    name: String,
    text: String,
}

struct Request {
    line: usize,
    method: String,
    path: String,
    body: Option<Value>,
}

fn pages() -> Vec<Page> {
    let root = std::env::current_dir().unwrap().join(DOCS);
    let mut files = Vec::new();
    collect(&root, &mut files);
    files.sort();
    let pages = files.into_iter().map(|file| Page {
        name: file.strip_prefix(&root).unwrap().display().to_string(),
        text: std::fs::read_to_string(file).unwrap(),
    });
    pages.collect()
}

fn collect(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "md") {
            files.push(path);
        }
    }
}

impl Page {
    /// The blocks with this language, with the number of the line where each one begins.
    fn blocks(&self, language: &str) -> Vec<(usize, String)> {
        let mut blocks = Vec::new();
        let mut open: Option<(usize, String, String)> = None;
        for (number, line) in (1..).zip(self.text.lines()) {
            let fence = line.trim_start().strip_prefix("```");
            open = match (open, fence) {
                (None, Some(name)) => Some((number, name.into(), String::new())),
                (Some((start, name, text)), Some(_)) => {
                    if name == language {
                        blocks.push((start, text));
                    }
                    None
                }
                (Some((start, name, text)), None) => Some((start, name, text + line + "\n")),
                (None, None) => None,
            };
        }
        assert!(open.is_none(), "{} has an open block", self.name);
        blocks
    }

    /// The lines outside of the blocks, with their numbers.
    fn lines(&self) -> Vec<(usize, &str)> {
        let mut is_code = false;
        let lines = (1..).zip(self.text.lines());
        let lines = lines.filter(|(_, line)| {
            let is_fence = line.trim_start().starts_with("```");
            is_code ^= is_fence;
            !is_code && !is_fence
        });
        lines.collect()
    }

    /// The code in the lines, such as `GET /api/tags/`, with the text until the next one.
    fn codes(&self) -> Vec<(usize, &str, &str)> {
        let mut codes = Vec::new();
        for (number, line) in self.lines() {
            let parts: Vec<_> = line.split('`').collect();
            for (place, code) in parts.iter().enumerate().skip(1).step_by(2) {
                codes.push((
                    number,
                    *code,
                    parts.get(place + 1).copied().unwrap_or_default(),
                ));
            }
        }
        codes
    }

    /// The blocks with requests, and the sentences such as "`POST …` with `{…}`".
    fn requests(&self) -> Vec<Request> {
        let mut requests = Vec::new();
        for (line, block) in self.blocks("http") {
            let (first, body) = block.split_once('\n').unwrap();
            let (method, path) = first.split_once(' ').unwrap();
            let body = Some(body.trim()).filter(|body| !body.is_empty());
            requests.push(Request {
                line,
                method: method.into(),
                path: path.into(),
                body: body.map(|body| serde_json::from_str(body).unwrap()),
            });
        }
        for pair in self.codes().windows(2) {
            let [(line, request, between), (_, body, _)] = pair else {
                unreachable!("a window has two parts")
            };
            let between = between.trim_start_matches("**").trim();
            if between == "with"
                && body.starts_with('{')
                && let Some((method, path)) = request.split_once(' ')
                && path.starts_with("/api/")
            {
                requests.push(Request {
                    line: *line,
                    method: method.into(),
                    path: path.into(),
                    body: Some(serde_json::from_str(body).unwrap()),
                });
            }
        }
        requests.sort_by_key(|request| request.line);
        requests
    }
}

/// An operation of the description for a path such as `/api/tags/3/` or `/api/tags/<id>/`.
fn described<'a>(description: &'a Value, path: &str) -> Option<&'a Value> {
    let fits = |known: &str| {
        known.split('/').count() == path.split('/').count()
            && known
                .split('/')
                .zip(path.split('/'))
                .all(|(known, given)| known.starts_with('{') || known == given)
    };
    let mut paths = description["paths"].as_object().unwrap().iter();
    paths.find(|(known, _)| fits(known)).map(|(_, one)| one)
}

/// Why this is no operation of the server.
fn mistake(description: &Value, code: &str) -> Option<String> {
    let (method, address) = match code.split_once(' ') {
        Some((method, address)) if method.bytes().all(|b| b.is_ascii_uppercase()) => {
            (Some(method), address)
        }
        _ => (None, code),
    };
    if !address.starts_with("/api/") || address.contains(' ') {
        return None;
    }
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    if UNDESCRIBED.contains(&path) {
        return None;
    }
    let Some(methods) = described(description, path) else {
        return Some(format!("there is no path {path}"));
    };
    let operation = &methods[method.unwrap_or("GET").to_ascii_lowercase()];
    if operation.is_null() {
        return method.map(|method| format!("{path} has no {method}"));
    }
    let known = operation["parameters"].as_array();
    let known: Vec<_> = known.into_iter().flatten().collect();
    let names = query.split('&').filter(|part| !part.is_empty());
    let mut names = names.map(|part| part.split('=').next().unwrap());
    // Every operation takes `format`.
    names
        .find(|name| *name != "format" && known.iter().all(|one| one["name"] != *name))
        .map(|name| format!("{path} has no parameter {name}"))
}

#[tokio::test]
async fn the_guide_names_only_operations_that_the_server_has() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let mut problems = Vec::new();
    let mut checked = 0;
    for page in pages() {
        for (line, code, _) in page.codes() {
            if page.name == "clients.md" && OF_OTHER_PROGRAMS.contains(&code) {
                continue;
            }
            checked += usize::from(code.contains("/api/"));
            if let Some(mistake) = mistake(server.schema(), code) {
                problems.push(format!("docs/{}:{line}: {mistake}", page.name));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(checked > 200, "{checked}");

    let mistake = |code| mistake(server.schema(), code);
    assert_eq!(mistake("DELETE /api/tags/<id>/"), None);
    assert_eq!(mistake("/api/tags/?name__icontains=a"), None);
    for wrong in ["/api/tag/", "DELETE /api/tags/", "GET /api/tags/?nam=a"] {
        assert!(mistake(wrong).is_some(), "{wrong}");
    }
}

/// The JSON sign-in has no entry in the description, because its addresses and its answers
/// follow the rules of another program. So its own page has to name each address.
#[test]
fn the_guide_has_each_address_of_the_json_sign_in() {
    let source = include_str!("../../src/headless.rs");
    let paths: Vec<_> = source
        .lines()
        .filter_map(|line| line.trim().strip_prefix("(\"")?.split_once("\", Action::"))
        .map(|(path, _)| path)
        .collect();
    assert!(paths.contains(&"auth/login"), "{paths:?}");
    let pages = pages();
    let page = pages
        .iter()
        .find(|page| page.name == "application-sign-in.md");
    let codes: Vec<_> = page.unwrap().codes();
    for path in paths {
        let is_there = codes.iter().any(|(_, code, _)| {
            let address = code.split_once(' ').map(|(_, address)| address);
            address == Some(path)
        });
        assert!(is_there, "docs/application-sign-in.md does not name {path}");
    }
}

/// An archive that has all objects of the examples. Its documents have the IDs 1 to 30, its
/// workflows, tags and links to a provider begin with 1 too.
async fn archive() -> Server {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let user = server.superuser("tester").await;
    let titles = ["Travel invoice", "Ticket"].into_iter();
    for title in titles.chain(std::iter::repeat("Letter")).take(30) {
        let file = crate::common::NewFile {
            page_count: Some(4),
            ..Default::default()
        };
        let document = NewDocument {
            file,
            ..NewDocument::titled(title)
        };
        document.insert(&server.test.database).await;
    }
    for name in ["Travel", "Home", "Meter"] {
        user.create("/api/tags/", json!({ "name": name })).await;
    }
    for number in 1..=7 {
        let workflow = json!({
            "name": format!("Workflow {number}"),
            "order": number,
            "triggers": [{ "type": 5 }],
            "actions": [{ "type": 1, "assign_tags": [1] }],
        });
        user.create("/api/workflows/", workflow).await;
        let link = format!(
            "INSERT INTO depaper_social_accounts \
             (id, user_id, provider, provider_uid, details, linked_at) \
             VALUES ({number}, {}, 'company', 'number {number}', '{{}}', 1)",
            user.id
        );
        server.test.sql(&link).await;
    }
    server
}

/// Each request needs its documents in the trash, also after the one before it.
async fn fill_the_trash(user: &User<'_>) {
    for id in [15, 16] {
        let answer = user.delete(&format!("/api/documents/{id}/")).await;
        assert!(
            [204, 404].contains(&answer.status.as_u16()),
            "{}",
            answer.text
        );
    }
}

/// Sends the requests as they are on the page, with the token of a superuser.
#[tokio::test]
async fn the_requests_in_the_guide_work() {
    let mut sent = BTreeMap::new();
    for page in pages() {
        let other = OTHER_JSON.iter().find(|(name, _)| *name == page.name);
        assert_eq!(
            page.blocks("json").len(),
            other.map_or(0, |(_, count)| *count),
            "write a request in docs/{} as a block `http` with its method and path",
            page.name
        );
        let requests = page.requests();
        if requests.is_empty() {
            continue;
        }
        let server = archive().await;
        let user = server.superuser("reader").await;
        server
            .test
            .sql(&format!(
                "UPDATE depaper_social_accounts SET user_id = {}",
                user.id
            ))
            .await;
        for request in requests {
            let Request {
                line,
                method,
                path,
                body,
            } = request;
            if path == OF_A_RUNNING_SERVER {
                continue;
            }
            if path.starts_with("/api/trash/") {
                fill_the_trash(&user).await;
            }
            let answer = match &body {
                Some(body) => user.send(&method, &path, body.clone()).await,
                None => user.get(&path).await,
            };
            let place = format!("docs/{}:{line}: {method} {path}", page.name);
            assert!(
                answer.status.is_success(),
                "{place}: {} {}",
                answer.status,
                answer.text
            );
            sent.insert(place, answer);
        }
    }
    assert!(sent.len() > 15, "{:?}", sent.keys());
    // The pages also say what the answer has.
    let answer = |text: &str| {
        let mut found = sent.iter().filter(|(place, _)| place.contains(text));
        let (Some((_, answer)), None) = (found.next(), found.next()) else {
            panic!("expected one example with {text}");
        };
        answer
    };
    assert_eq!(answer("title__icontains=invoice").ids(), [1]);
    assert_eq!(answer("name__icontains=trav").names(), ["Travel"]);
    assert_eq!(answer("term=invo").ok(), &json!(["invoice"]));
    let counts = &answer("documents/counts/").ok()["counts"];
    assert_eq!(counts.as_array().unwrap().len(), 2, "{counts}");
}
