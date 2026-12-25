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
        let start = "--part\r\nContent-Disposition: form-data; name=\"document\"; \
                     filename=\"a.pdf\"\r\n\r\n";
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
