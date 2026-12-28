//! The operations through the complete program, as a browser uses them.

use std::path::Path;
use std::time::{Duration, Instant};

use depaper_database::System;
use serde_json::{Value, json};

use super::{pdf, run};
use crate::common::{TestDatabase, random_password};
use crate::program::{Server, basic, exchange, program};

struct Client {
    address: String,
    credential: String,
}

impl Client {
    fn post(&self, path: &str, content_type: &str, content: &[u8]) -> Value {
        let headers = [
            ("Authorization", &*self.credential),
            ("Content-Type", content_type),
        ];
        let answer = exchange(&self.address, &format!("POST {path}"), &headers, content);
        let (status, answer) = answer.unwrap();
        let text = String::from_utf8(answer).unwrap();
        assert_eq!(status, 200, "{path}: {text}");
        serde_json::from_str(&text).unwrap()
    }

    fn json(&self, path: &str) -> Value {
        let headers = [("Authorization", &*self.credential)];
        let answer = exchange(&self.address, &format!("GET {path}"), &headers, b"");
        let (status, answer) = answer.unwrap();
        assert_eq!(status, 200, "{path}");
        serde_json::from_slice(&answer).unwrap()
    }

    /// Asks again until the answer is right.
    fn until(&self, path: &str, is_right: impl Fn(&Value) -> bool) -> Value {
        let start = Instant::now();
        loop {
            let answer = self.json(path);
            if is_right(&answer) {
                return answer;
            }
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "{path}: {answer}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The record of a task after its end.
    fn end_of(&self, task: &str) -> Value {
        let is_open = |record: &Value| {
            let status = record["results"][0]["status"].as_str();
            matches!(status, None | Some("pending" | "started"))
        };
        let path = format!("/api/tasks/?task_id={task}");
        self.until(&path, |record| !is_open(record))["results"][0].take()
    }

    fn upload(&self, content: &[u8]) -> i64 {
        self.upload_named("a", content)
    }

    fn upload_named(&self, name: &str, content: &[u8]) -> i64 {
        let start = format!(
            "--part\r\nContent-Disposition: form-data; name=\"document\"; \
                     filename=\"{name}.pdf\"\r\n\r\n"
        );
        let form = [start.as_bytes(), content, b"\r\n--part--\r\n"].concat();
        let content_type = "multipart/form-data; boundary=part";
        let task = self.post("/api/documents/post_document/", content_type, &form);
        let record = self.end_of(task.as_str().unwrap());
        assert_eq!(record["status"], "success", "{record}");
        record["related_document_ids"][0].as_i64().unwrap()
    }

    fn edit(&self, operation: &str, request: &Value) -> Value {
        let path = format!("/api/documents/{operation}/");
        let answer = self.post(&path, "application/json", request.to_string().as_bytes());
        self.end_of(answer["task_id"].as_str().unwrap())
    }

    /// The status and the tag of a file, for a client that has a copy with this
    /// tag.
    fn file(&self, id: i64, kind: &str, tag: Option<&str>) -> (u16, String) {
        let path = format!("/api/documents/{id}/{kind}/");
        let known = tag.map(|tag| format!("{}\r\nIf-None-Match: {tag}", self.credential));
        // Only the headers are a text.
        let credential = known.as_deref().unwrap_or(&self.credential);
        let answer = get_head(&self.address, &path, credential);
        let status = answer.split(' ').nth(1).unwrap().parse().unwrap();
        let tag = answer.lines().find_map(|line| line.strip_prefix("etag: "));
        (status, tag.unwrap().trim().to_owned())
    }
}

impl Client {
    fn legacy(&self, version: u8, method: &str, mut target: Value, parameters: Value) -> Value {
        target["method"] = json!(method);
        target["parameters"] = parameters;
        let accept = format!("application/json; version={version}");
        let headers = [
            ("Authorization", &*self.credential),
            ("Content-Type", "application/json"),
            ("Accept", &accept),
        ];
        let response = exchange(
            &self.address,
            "POST /api/documents/bulk_edit/",
            &headers,
            target.to_string().as_bytes(),
        );
        let (status, body) = response.unwrap();
        assert_eq!(status, 200, "{method} in v{version}");
        let answer: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(answer["result"], "OK");
        self.end_of(answer["task_id"].as_str().unwrap())
    }

    fn versions(&self, id: i64, count: usize) -> Value {
        self.until(&format!("/api/documents/{id}/"), |document| {
            document["versions"].as_array().unwrap().len() == count
        })
    }

    fn old_methods(&self, version: u8, folder: &Path, password: &str) {
        let run_old = |method, target, parameters| {
            let record = self.legacy(version, method, target, parameters);
            assert_eq!(record["status"], "success", "{method} in v{version}");
        };
        let name = format!("Chapel{version}");
        let id = self.upload_named(&name, &pdf(&[&name, "Cabin", "Camp", "Bridge"], false));
        let target = json!({"documents":[id]});
        run_old("split", target.clone(), json!({"pages":"1,2-4"}));
        let list = format!("/api/documents/?title__istartswith={name}&ordering=title");
        let docs = self.until(&list, |docs| docs["count"] == 3);
        let docs = docs["results"].as_array().unwrap();
        let find = |suffix: &str, count| {
            let doc = docs
                .iter()
                .find(|doc| doc["title"] == format!("{name}{suffix}"))
                .unwrap();
            assert_eq!(doc["page_count"], count);
            doc["id"].as_i64().unwrap()
        };
        assert_eq!(find("", 4), id);
        let first = find(" (split 1)", 1);
        let second = find(" (split 2)", 3);
        let part = json!({"documents":[second]});
        let record = self.legacy(version, "delete_pages", part.clone(), json!({"pages":[9]}));
        assert_eq!(record["status"], "failure");
        assert_eq!(
            self.json(&format!("/api/documents/{second}/"))["versions"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        run_old("delete_pages", part, json!({"pages":[1]}));
        assert_eq!(self.versions(second, 2)["page_count"], 2);

        run_old("rotate", target.clone(), json!({"degrees":90}));
        assert_eq!(self.versions(id, 2)["page_count"], 4);
        run_old(
            "edit_pdf",
            target.clone(),
            json!({"operations":[{"page":2},{"page":4}],"update_document":true}),
        );
        assert_eq!(self.versions(id, 3)["page_count"], 2);
        run_old(
            "merge",
            json!({"documents":[first,second]}),
            json!({"metadata_document_id":first}),
        );
        let docs = self.until(&list, |docs| docs["count"] == 4);
        assert!(docs["results"].as_array().unwrap().iter().any(|doc| {
            doc["title"] == format!("{name} (split 1) (merged)") && doc["page_count"] == 3
        }));
        run_old("reprocess", target, json!({"remote_ocr":false}));
        run_old(
            "delete",
            json!({"all":true,"filters":{"id__in":first.to_string()}}),
            json!({}),
        );
        let docs = self.until(&list, |docs| docs["count"] == 3);
        assert!(
            docs["results"]
                .as_array()
                .unwrap()
                .iter()
                .all(|doc| doc["id"] != first)
        );

        let paths = ["plain.pdf", "secret.pdf"].map(|file| folder.join(file));
        std::fs::write(&paths[0], pdf(&[&format!("Mill{version}")], false)).unwrap();
        let [plain, locked] = paths.each_ref().map(|p| p.to_str().unwrap());
        run(
            "qpdf",
            &["--encrypt", password, password, "256", "--", plain, locked],
        );
        let id = self.upload(&std::fs::read(locked).unwrap());
        run_old(
            "remove_password",
            json!({"documents":[id]}),
            json!({"password":password,"update_document":true}),
        );
        assert_eq!(self.versions(id, 2)["page_count"], 1);
    }
}

#[tokio::test]
async fn legacy_methods_use_the_page_and_import_tasks_in_both_versions() {
    let database = TestDatabase::create(System::Sqlite).await;
    let folder = tempfile::tempdir().unwrap();
    let password = random_password();
    let mut command = program("serve", &database.settings);
    for (name, path) in [
        ("PAPERLESS_MEDIA_ROOT", "media"),
        ("PAPERLESS_SCRATCH_DIR", "scratch"),
    ] {
        let path = folder.path().join(path);
        std::fs::create_dir(&path).unwrap();
        command.env(name, path);
    }
    command
        .env("DEPAPER_PDFIUM", crate::programs().pdfium)
        .env("PAPERLESS_ADMIN_USER", "ada")
        .env("PAPERLESS_ADMIN_PASSWORD", &password);
    let mut server = Server::run(&mut command);
    let client = Client {
        address: server.wait_for("listening on "),
        credential: basic("ada", &password),
    };
    let secret = random_password();
    for version in [9, 10] {
        let files = tempfile::tempdir().unwrap();
        client.old_methods(version, files.path(), &secret);
    }
    let tasks = client.json("/api/tasks/?page_size=1000").to_string();
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    let log = server.rest_of_log();
    assert!(!log.contains(&secret[..32]));
    assert!(!tasks.contains(&secret[..32]));
    for (method, replacement, uses) in [
        ("delete", "delete", 2),
        ("reprocess", "reprocess", 2),
        ("rotate", "rotate", 2),
        ("edit_pdf", "edit_pdf", 2),
        ("remove_password", "remove_password", 2),
        ("merge", "merge", 2),
        ("split", "edit_pdf", 2),
        ("delete_pages", "edit_pdf", 4),
    ] {
        let message =
            format!("bulk_edit method {method} is deprecated. Use /api/documents/{replacement}/");
        assert_eq!(log.matches(&message).count(), uses, "{method}");
    }
}

/// The start of an answer. The rest can be a picture.
fn get_head(address: &str, path: &str, credential: &str) -> String {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(address).unwrap();
    let head = format!(
        "GET {path} HTTP/1.1\r\nHost: {address}\r\nAuthorization: {credential}\r\n\
         Connection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    let answer = String::from_utf8_lossy(&answer);
    let (head, _) = answer.split_once("\r\n\r\n").unwrap();
    head.to_ascii_lowercase()
}

/// Whether any file below the folder has these bytes.
fn has_bytes(folder: &Path, wanted: &str) -> bool {
    std::fs::read_dir(folder).unwrap().any(|entry| {
        let path = entry.unwrap().path();
        if path.is_dir() {
            return has_bytes(&path, wanted);
        }
        let content = std::fs::read(path).unwrap_or_default();
        content
            .windows(wanted.len())
            .any(|part| part == wanted.as_bytes())
    })
}

#[tokio::test]
async fn new_pages_have_new_tags_and_a_password_stays_nowhere() {
    let database = TestDatabase::create(System::Sqlite).await;
    let folder = tempfile::tempdir().unwrap();
    let password = random_password();
    let mut command = program("serve", &database.settings);
    for (name, path) in [
        ("PAPERLESS_MEDIA_ROOT", "media"),
        ("PAPERLESS_SCRATCH_DIR", "scratch"),
    ] {
        let path = folder.path().join(path);
        std::fs::create_dir(&path).unwrap();
        command.env(name, path);
    }
    command
        .env("DEPAPER_PDFIUM", crate::programs().pdfium)
        .env("PAPERLESS_ADMIN_USER", "ada")
        .env("PAPERLESS_ADMIN_PASSWORD", &password);
    let mut server = Server::run(&mut command);
    let client = Client {
        address: server.wait_for("listening on "),
        credential: basic("ada", &password),
    };

    let id = client.upload(&pdf(&["Boathouse", "Storeroom"], false));
    let old = ["preview", "thumb"].map(|kind| (kind, client.file(id, kind, None).1));
    for (kind, tag) in &old {
        assert_eq!(client.file(id, kind, Some(tag)).0, 304, "{kind}");
    }
    let record = client.edit("rotate", &json!({ "documents": [id], "degrees": 90 }));
    assert_eq!(record["status"], "success", "{record}");
    let path = format!("/api/documents/{id}/");
    client.until(&path, |document| {
        document["versions"].as_array().unwrap().len() == 2
    });
    for (kind, tag) in &old {
        let (status, new) = client.file(id, kind, Some(tag));
        assert!(status == 200 && new != *tag, "{kind}: {status}, {new}");
    }

    let (right, wrong) = (random_password(), random_password());
    let paths = ["plain.pdf", "locked.pdf"].map(|name| folder.path().join(name));
    std::fs::write(&paths[0], pdf(&["Lighthouse"], false)).unwrap();
    let [plain, locked] = paths.each_ref().map(|path| path.to_str().unwrap());
    run(
        "qpdf",
        &["--encrypt", &right, &right, "256", "--", plain, locked],
    );
    let id = client.upload(&std::fs::read(locked).unwrap());
    let remove = |password: &str| {
        let request = json!({ "documents": [id], "password": password, "update_document": true });
        client.edit("remove_password", &request)
    };
    assert_eq!(remove(&wrong)["status"], "failure");
    assert_eq!(remove(&right)["status"], "success");
    let path = format!("/api/documents/{id}/");
    client.until(&path, |document| {
        document["versions"].as_array().unwrap().len() == 2
    });
    let history = client
        .json(&format!("/api/documents/{id}/history/"))
        .to_string();
    let tasks = client.json("/api/tasks/?page_size=1000").to_string();
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    let log = server.rest_of_log();
    let data = command
        .get_envs()
        .find(|(name, _)| *name == "PAPERLESS_DATA_DIR");
    let data = Path::new(data.unwrap().1.unwrap()).to_owned();
    for password in [&right, &wrong] {
        // The special characters after it look different in JSON.
        let start = &password[..32];
        for (name, text) in [("history", &history), ("tasks", &tasks), ("log", &log)] {
            assert!(!text.contains(start), "the {name} has the password");
        }
        for folder in [
            &data,
            &folder.path().join("media"),
            &folder.path().join("scratch"),
        ] {
            assert!(!has_bytes(folder, start), "{folder:?} has the password");
        }
    }
}
