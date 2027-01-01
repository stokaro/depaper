//! Runs the examples of the guide for the API in a shell, as they are on the page, against a
//! running server. `crates/http/tests/description/guide.rs` has the requests without a shell.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod installation;
#[allow(dead_code)]
mod program;

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use common::TestDatabase;
use depaper_database::System;
use installation::{Client, Installation, SOON};
use program::exchange;
use serde_json::json;

const DOCS: &str = "../../docs";

/// The blocks for a shell that use the API, by page.
fn examples() -> BTreeMap<String, Vec<String>> {
    let mut pages = BTreeMap::new();
    for entry in fs::read_dir(std::env::current_dir().unwrap().join(DOCS)).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "md") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let blocks = blocks(&text);
        let blocks: Vec<_> = blocks.into_iter().filter(|one| uses_the_api(one)).collect();
        if !blocks.is_empty() {
            let name = path.file_name().unwrap().to_str().unwrap();
            pages.insert(name.to_owned(), blocks);
        }
    }
    pages
}

/// The first two blocks of `api.md` do not send anything yet.
fn uses_the_api(block: &str) -> bool {
    ["/api/", "api() {", "read -r token"]
        .iter()
        .any(|part| block.contains(part))
}

fn blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut open: Option<String> = None;
    for line in text.lines() {
        match (&mut open, line.trim_start()) {
            (None, "```sh") => open = Some(String::new()),
            (Some(_), "```") => blocks.extend(open.take()),
            (Some(block), _) => {
                block.push_str(line);
                block.push('\n');
            }
            (None, _) => {}
        }
    }
    blocks
}

/// Runs the blocks one after the other in one shell, as a reader does. A reader replaces the
/// address in the first block, and types the token after the second one.
fn run(folder: &Path, client: &Client, blocks: &[String]) -> String {
    const ADDRESS: &str = "server=https://docs.example.com\n";
    let token = client.token.strip_prefix("Token ").unwrap();
    let blocks = blocks.concat();
    assert_eq!(blocks.matches(ADDRESS).count(), 1, "{blocks}");
    let blocks = blocks.replace(ADDRESS, &format!("server=http://{}\n", client.address));
    let mut shell = Command::new("sh")
        .args(["-eu", "-c", &blocks])
        .current_dir(folder)
        // What the steps of imports.md take from the log and from the task.
        .env("kept", folder.join("kept"))
        .env("name", "Water bill.txt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = shell.stdin.take().unwrap();
    writeln!(input, "{token}").unwrap();
    drop(input);
    let output = shell.wait_with_output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{blocks}\n{text}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    text
}

/// The guide says "`POST /api/tasks/run/` with `{…}`", and only a running server has jobs.
fn start_the_check_of_the_files(client: &Client) {
    let page = std::env::current_dir()
        .unwrap()
        .join(DOCS)
        .join("file-check.md");
    let text = fs::read_to_string(page).unwrap();
    let (_, rest) = text.split_once("`POST /api/tasks/run/`** with `").unwrap();
    let (content, _) = rest.split_once('`').unwrap();
    let headers = [
        ("Authorization", &*client.token),
        ("Content-Type", "application/json"),
    ];
    let line = "POST /api/tasks/run/";
    let (status, answer) = exchange(&client.address, line, &headers, content.as_bytes()).unwrap();
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&answer));
}

#[tokio::test]
async fn the_examples_for_a_shell_work() {
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = Installation::new(&database.settings);
    let server = installation.start();
    let client = installation.client(&server);
    let folder = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| fs::write(folder.path().join(name), text).unwrap();
    // The type comes from the content, and a text needs no other program.
    write("scan.pdf", "Invoice of the invented pelican company\n");
    write("kept", "A file that waited for its import\n");

    start_the_check_of_the_files(&client);
    let mut pages = examples();
    let api = pages.remove("api.md").unwrap();
    let first = api[..2].concat();
    assert!(
        first.contains("api() {") && first.contains("read -r token"),
        "{first}"
    );
    let printed = run(folder.path(), &client, &api);
    assert!(printed.contains(r#""title": "Gas bill""#), "{printed}");
    assert!(printed.contains("\"Gas bill for March\"\n"), "{printed}");
    assert_eq!(client.json("/api/documents/", &[])["count"], 0);
    assert_eq!(client.json("/api/trash/", &[])["count"], 1);

    // One example names document 12.
    let mut last = 0;
    while last < 12 {
        let text = format!("Letter after the document {last}");
        let task = client.upload("letter.txt", text.as_bytes()).unwrap();
        last = client.end_of(&task, SOON)["related_document"]
            .as_i64()
            .unwrap();
    }
    let names: Vec<_> = pages.keys().map(String::as_str).collect();
    assert_eq!(names, ["file-names.md", "imports.md"]);
    let mut printed = BTreeMap::new();
    for (name, blocks) in pages {
        let blocks: Vec<_> = [first.clone()].into_iter().chain(blocks).collect();
        printed.insert(name, run(folder.path(), &client, &blocks));
    }
    let preview = printed["file-names.md"].lines().last().unwrap();
    let year = client.json("/api/documents/12/", &[])["created"]
        .as_str()
        .unwrap()[..4]
        .to_owned();
    assert!(
        preview.ends_with(&format!("\"{year}/letter.txt\"")),
        "{preview}"
    );
    let uploads = printed["imports.md"].matches('"').count() / 2;
    assert_eq!(uploads, 3, "{}", printed["imports.md"]);
    for task in client.tasks() {
        let task = task["task_id"].as_str().unwrap();
        assert_eq!(client.end_of(task, SOON)["status"], "SUCCESS");
    }
    let found = client.json("/api/documents/?title__iexact=Water%20bill", &[]);
    assert_eq!(found["count"], json!(1), "{found}");
}
