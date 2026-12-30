//! The search index of the program: the checks of #50.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod program;

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use common::{TestDatabase, random_password};
use depaper_database::System;
use program::{MEDIA, Server, basic, failure, get_with, program};
use serde_json::Value;

#[tokio::test]
async fn the_model_index_commands_do_nothing_without_separate_approval() {
    let archive = Archive::with_documents(2).await;
    for action in ["rebuild", "update", "compact", "migrate"] {
        let output = archive
            .program(&["document_llmindex", action, "--no-progress-bar"])
            .env("PAPERLESS_AI_ENABLED", "true")
            .env("PAPERLESS_AI_LLM_EMBEDDING_BACKEND", "ollama")
            .env("DEPAPER_AI_LLM_APPROVAL", "ollama http://localhost:11434")
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{log}");
        assert!(log.contains("disabled"), "{log}");
    }
    assert!(!archive.test.directory.path().join("depaper-llm").exists());
}

/// A prepared archive, and what its administrator needs to sign in.
struct Archive {
    test: TestDatabase,
    credential: String,
}

impl Archive {
    async fn with_documents(count: usize) -> Self {
        let test = TestDatabase::create(System::Sqlite).await;
        let password = random_password();
        let mut create = program("manage_superuser", &test.settings);
        create
            .env("PAPERLESS_ADMIN_USER", "admin")
            .env("PAPERLESS_ADMIN_PASSWORD", &password);
        assert!(Server::run(&mut create).wait_for_end().success());
        let numbers = format!(
            "WITH RECURSIVE n (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM n WHERE n < {count})"
        );
        test.run_sql(&format!(
            "PRAGMA foreign_keys = OFF;
             BEGIN;
             {numbers} INSERT INTO depaper_documents (id, title, title_fold, title_sort, created, \
             added_at, modified_at, current_file_id, last_version_number) \
             SELECT n, 'Letter', 'letter', 'letter', '2024-03-31', 5, 5, n, 0 FROM n;
             {numbers} INSERT INTO depaper_document_files (id, document_id, version_number, \
             added_at, mime_type, checksum) SELECT n, n, 0, 5, 'text/plain', 'a' || n FROM n;
             {numbers} INSERT INTO depaper_document_texts (file_id, content, content_fold) \
             SELECT n, 'pelican number' || n, 'pelican number' || n FROM n;
             UPDATE depaper_installation SET last_document_id = {count};
             COMMIT;"
        ))
        .await;
        // The server does not start without any original of its documents.
        let originals = test.directory.path().join("media/documents/originals");
        fs::create_dir_all(&originals).unwrap();
        fs::write(originals.join(format!("{count:07}.txt")), "").unwrap();
        Self {
            test,
            credential: basic("admin", &password),
        }
    }

    fn program(&self, arguments: &[&str]) -> Command {
        let mut command = program(arguments[0], &self.test.settings);
        command
            .args(&arguments[1..])
            .env(MEDIA, self.test.directory.path().join("media"));
        command
    }

    fn run(&self, arguments: &[&str]) -> (Option<i32>, String) {
        let Output { status, stderr, .. } = self.program(arguments).output().unwrap();
        (status.code(), String::from_utf8(stderr).unwrap())
    }

    fn get(&self, address: &str, path: &str) -> Value {
        let answer = get_with(address, path, &self.credential);
        assert!(answer.starts_with("HTTP/1.1 200 "), "{answer}");
        serde_json::from_str(answer.split_once("\r\n\r\n").unwrap().1).unwrap()
    }

    /// The number of the found documents, after the index is complete.
    fn count(&self, address: &str, query: &str) -> i64 {
        let start = Instant::now();
        loop {
            let list = self.get(address, &format!("/api/documents/?page_size=1&{query}"));
            if list.get("search_warning").is_none() {
                return list["count"].as_i64().unwrap();
            }
            assert!(start.elapsed() < Duration::from_secs(120), "{list}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn folder(&self) -> PathBuf {
        self.test.directory.path().join("depaper-search")
    }

    fn indexes(&self) -> Vec<PathBuf> {
        let files = fs::read_dir(self.folder()).unwrap();
        let files = files.map(|file| file.unwrap().path());
        files.filter(|path| path.is_dir()).collect()
    }
}

#[tokio::test]
async fn retagging_previews_without_opening_the_media() {
    let archive = Archive::with_documents(1).await;
    let media = archive.test.directory.path().join("media");
    fs::rename(&media, archive.test.directory.path().join("offline")).unwrap();
    // The global settings check still needs the configured directory.
    fs::create_dir(&media).unwrap();
    let (code, log) = archive.run(&["document_retagger", "-T", "--suggest"]);
    assert_eq!(code, Some(0), "{log}");
    assert!(!media.join("documents").exists());
}

#[tokio::test]
async fn retagging_reaches_a_running_search_without_another_edit() {
    let archive = Archive::with_documents(1).await;
    archive
        .test
        .run_sql(
            "INSERT INTO depaper_tags (id, name, name_sort, name_fold, color, is_inbox_tag, \
         match_text, match_algorithm, match_ignores_case) \
         VALUES (1, 'Shore', 'shore', 'shore', '', FALSE, 'pelican', 1, TRUE)",
        )
        .await;
    let server = Server::run(&mut archive.program(&["serve"]));
    let (_, address) = server.read_until("listening on ");
    let query = "query=tag%3Ashore";
    assert_eq!(archive.count(&address, query), 0);
    let command = |options: &[&str]| {
        let output = archive
            .program(&["document_retagger", "-T", "--no-progress-bar"])
            .args(options)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let preview = command(&["--suggest", "--base-url", "https://archive.example.test/"]);
    assert!(
        preview.contains("https://archive.example.test/documents/1"),
        "{preview}"
    );
    assert!(preview.contains("Shore"), "{preview}");
    assert_eq!(archive.count(&address, "tags__id__all=1"), 0);
    let summary = command(&["--id-range", "1", "1"]);
    assert!(summary.contains("Tags | add 1 | remove 0"), "{summary}");
    assert_eq!(archive.count(&address, "tags__id__all=1"), 1);
    let start = Instant::now();
    while archive.count(&address, query) == 0 {
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(100));
    }
    let unchanged = command(&["--suggest", "--overwrite"]);
    assert!(unchanged.contains("Nothing would change."), "{unchanged}");
}

#[tokio::test]
async fn the_first_start_builds_the_index_and_the_next_ones_use_it() {
    let archive = Archive::with_documents(100).await;
    // What v3.6.3 left behind.
    let old = archive.test.directory.path().join("index");
    fs::create_dir(&old).unwrap();
    fs::write(old.join("meta.json"), "{}").unwrap();
    let documents = "/api/documents/?page_size=1000";
    let mut modified = None;
    let mut index = None;
    for _ in 0..2 {
        let mut server = Server::run(&mut archive.program(&["serve"]));
        let (before, address) = server.read_until("listening on ");
        assert_eq!(archive.count(&address, "query=*"), 100);
        assert_eq!(archive.count(&address, "text=number100"), 1);
        let list = archive.get(&address, documents)["results"].clone();
        assert_eq!(*modified.get_or_insert(list.clone()), list);
        assert_eq!(*index.get_or_insert(archive.indexes()), archive.indexes());
        server.signal("-TERM");
        assert!(server.wait_for_end().success(), "{before}");
    }
    assert_eq!(fs::read_dir(&old).unwrap().count(), 1);

    let (code, log) = archive.run(&["document_index", "reindex", "--if-needed"]);
    let line = "the search index is current, with 100 documents";
    assert!(code == Some(0) && log.contains(line), "{log}");
    assert_eq!(index.unwrap(), archive.indexes());

    let mut server = archive.program(&["serve"]);
    let server = Server::run(server.env("PAPERLESS_SEARCH_LANGUAGE", "de"));
    server.wait_for("is for english and not for german, so Depaper builds a new one");
}

#[tokio::test]
async fn the_settings_of_the_search_have_an_effect() {
    let archive = Archive::with_documents(3).await;
    let threshold = "PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD";
    let found = |value: Option<&str>, query: &str| {
        let mut serve = archive.program(&["serve"]);
        serve.envs(value.map(|value| (threshold, value)));
        let server = Server::run(&mut serve);
        archive.count(&server.wait_for("listening on "), query)
    };
    assert_eq!(found(None, "query=pelcan"), 0);
    assert_eq!(found(Some("0.5"), "query=pelcan"), 3);
    assert_eq!(found(Some("0.5"), "query=NOT%20pelcan"), 3);

    let refusal = |name: &str, value: &str| failure(archive.program(&["serve"]).env(name, value));
    let log = refusal("PAPERLESS_SEARCH_LANGUAGE", "xx");
    assert!(log.contains("PAPERLESS_SEARCH_LANGUAGE"), "{log}");
    for allowed in ["ar", "arabic", "de", "german", "tr", "turkish"] {
        assert!(log.contains(allowed), "{log}");
    }
    let log = refusal(threshold, "high");
    assert!(log.contains(threshold), "{log}");
}

#[tokio::test]
async fn a_kill_during_the_build_loses_nothing() {
    let archive = Archive::with_documents(3000).await;
    for _ in 0..2 {
        let server = Server::run(&mut archive.program(&["serve"]));
        server.wait_for("of 3000 documents need a new entry");
        server.signal("-KILL");
    }
    let server = Server::run(&mut archive.program(&["serve"]));
    let address = server.wait_for("listening on ");
    // Everything else works meanwhile.
    assert_eq!(
        archive.get(&address, "/api/documents/?page_size=1")["count"],
        3000
    );
    assert_eq!(archive.count(&address, "query=pelican"), 3000);
    server.wait_for("the search index is complete, with 3000 documents");
}

#[tokio::test]
async fn the_command_builds_the_index_while_the_server_runs() {
    let archive = Archive::with_documents(50).await;
    let server = Server::run(&mut archive.program(&["serve"]));
    let address = server.wait_for("listening on ");
    assert_eq!(archive.count(&address, "query=pelican"), 50);
    let old = archive.indexes();
    // The option of the old program can be before the command and behind it.
    for arguments in [
        &["document_index", "reindex"][..],
        &[
            "document_index",
            "--no-progress-bar",
            "reindex",
            "--recreate",
        ],
        &["document_index", "reindex", "--heap-size-mb", "16"],
    ] {
        let (code, log) = archive.run(arguments);
        let line = "the new search index is complete, with 50 documents";
        assert!(code == Some(0) && log.contains(line), "{log}");
        let has_progress = log.contains("0 of 50 documents are left");
        assert_eq!(
            has_progress,
            !arguments.contains(&"--no-progress-bar"),
            "{log}"
        );
        assert_eq!(archive.count(&address, "query=pelican"), 50);
    }
    assert_ne!(old, archive.indexes());

    // The folder disappears while the server runs, and no server is there to
    // build it again.
    drop(server);
    fs::remove_dir_all(archive.folder()).unwrap();
    let (code, log) = archive.run(&["document_index", "reindex", "--if-needed", "--recreate"]);
    let line = "with 50 documents; entries that are new, changed or gone: 50";
    assert!(code == Some(0) && log.contains(line), "{log}");
}

#[tokio::test]
async fn the_command_has_the_exit_codes_of_the_old_one() {
    let archive = Archive::with_documents(1).await;
    for (arguments, expected) in [
        (&["document_index"][..], 2),
        (&["document_index", "bogus"], 2),
        (&["document_index", "reindex", "--bogus"], 2),
        (&["document_index", "reindex", "--heap-size-mb", "1"], 2),
        (&["document_index", "optimize"], 0),
        (&["document_index", "optimize", "--no-progress-bar"], 0),
    ] {
        let (code, log) = archive.run(arguments);
        assert_eq!(code, Some(expected), "{arguments:?} {log}");
    }
    fs::write(archive.folder(), "in the way").unwrap();
    let log = failure(&mut archive.program(&["document_index", "reindex"]));
    assert!(log.contains("depaper-search"), "{log}");
}

mod terminal;

#[tokio::test]
async fn fuzzy_matches_go_to_the_trash_only_after_confirmation() {
    let archive = Archive::with_documents(4).await;
    archive.test.run_sql(
        "UPDATE depaper_document_texts SET content = CASE file_id WHEN 4 THEN '' ELSE 'A letter' END"
    ).await;
    let name = "document_fuzzy_match";
    let table = |options: &[&str]| {
        let output = archive.program(&[name]).args(options).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let before = table(&["--ratio", "100"]);
    assert_eq!(before.matches("100.0%").count(), 3);
    assert!(before.contains("#1 Letter\t#2 Letter"));
    assert_eq!(table(&["--processes", "1"]), before);
    assert!(
        table(&["--url", "https://dms.example.test"])
            .contains("https://dms.example.test/documents/3/details")
    );
    for options in [
        vec![name, "--ratio", "101"],
        vec![name, "--processes", "0"],
        vec![name, "--delete"],
    ] {
        assert_eq!(archive.run(&options).0, Some(1));
    }
    let mut prompt = terminal::Terminal::start(&archive.program(&[name, "--delete"]));
    prompt.answer("[y/N]", "n");
    assert!(prompt.end().0);
    // Recognition can replace the text while the administrator reads the table.
    let mut prompt = terminal::Terminal::start(&archive.program(&[name, "--delete"]));
    prompt.wait_for("[y/N]");
    archive
        .test
        .run_sql("UPDATE depaper_document_texts SET content = 'Different' WHERE file_id = 1")
        .await;
    prompt.answer("", "yes");
    assert!(!prompt.end().0);
    archive
        .test
        .run_sql("UPDATE depaper_document_texts SET content = 'A letter' WHERE file_id = 1")
        .await;
    assert_eq!(table(&["--delete", "--yes"]), before);
    assert!(table(&[]).contains("No matching pairs."));
    let mut server = Server::run(&mut archive.program(&["serve"]));
    let address = server.wait_for("listening on ");
    let ids = |path| {
        let answer = archive.get(&address, path);
        let mut ids: Vec<_> = answer["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| one["id"].as_i64().unwrap())
            .collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(ids("/api/documents/"), [1, 4]);
    assert_eq!(ids("/api/trash/"), [2, 3]);
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}
