//! The whole HTTP part with a real database, and a client for it. The client
//! compares every answer with the description of the API.

#![allow(dead_code, reason = "not every test file needs everything")]

pub mod browser;
#[path = "../../../core/tests/common/mod.rs"]
mod core;
pub mod description;
#[path = "../../../core/tests/common/log.rs"]
pub mod log;
mod schema;
pub mod worlds;

use std::fs;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use depaper_core::{
    Action, Archive, FileNames, ImportSettings, Imports, Kind, Right, SearchIndex, UserInput,
};
use depaper_http::Settings;
use depaper_processing::{Processing, Programs, ThumbnailSettings};
use depaper_storage::MediaStore;
use depaper_test_records::Place;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tower::ServiceExt;
use url::form_urlencoded;

#[allow(unused_imports, reason = "not every test file needs everything")]
pub use self::core::{
    NewDocument, NewFile, Test, TestDatabase,
    app::{App, RecoveryCodes},
    documents::{insert, mark},
    owned_by, random_password,
};

pub struct Server {
    pub test: Test,
    secret_key: String,
    pub imports: Imports,
    router: Router,
    schema: Value,
    /// The parent of the media folder, of the folder with the uploads and of the
    /// search index.
    pub folder: tempfile::TempDir,
    keeper: JoinHandle<()>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.keeper.abort();
    }
}

/// An upload starts the program of the server, so its tests are in
/// `apps/depaper`. They use this file too.
fn imports(archive: Archive, folder: &Path, change: impl FnOnce(&mut ImportSettings)) -> Imports {
    let media = folder.join("media");
    fs::create_dir_all(&media).unwrap();
    let mut settings = ImportSettings {
        processing: depaper_processing::Settings::default(),
        arguments: depaper_processing::UserArguments::default(),
        remote_ocr: Default::default(),
        allows_internal_model_servers: true,
        time_zone: depaper_config::TimeZone::UTC,
        deletes_duplicates: false,
        scripts: None,
        largest_upload: None,
        thumbnails: ThumbnailSettings::default(),
        takes_office_files: true,
        mail_layout: depaper_processing::MailLayout::default(),
        printed_dates: depaper_core::PrintedDates::default(),
        names: FileNames::default(),
        expression_time: Duration::from_millis(100),
        apart: Arc::default(),
        old_files: None,
    };
    change(&mut settings);
    let media = MediaStore::open(&media).unwrap();
    let mut programs = Programs::find();
    if let Some(server) = option_env!("CARGO_BIN_EXE_depaper") {
        programs.own = server.into();
    }
    let limits = depaper_processing::Limits {
        folder: folder.join("scratch"),
        ..Default::default()
    };
    let processing = Processing::new(programs, limits);
    Imports::new(archive, media, folder, processing, settings).unwrap()
}

pub(super) fn config(secret_key: &str, variables: &[(&str, &str)]) -> depaper_config::Settings {
    let secret = ("PAPERLESS_SECRET_KEY".into(), secret_key.into());
    let variables = variables.iter();
    let variables = variables.map(|(name, value)| ((*name).into(), (*value).into()));
    let settings = depaper_config::load(variables.chain([secret])).settings;
    settings.unwrap()
}

/// The settings of a server with these variables.
fn settings(secret_key: &str, variables: &[(&str, &str)]) -> Settings {
    let mut settings = Settings::new(&config(secret_key, variables)).unwrap();
    settings.release_page = None;
    settings
}

impl Server {
    pub async fn new(database: TestDatabase) -> Self {
        Self::with(database, &[]).await
    }

    pub async fn with(database: TestDatabase, variables: &[(&str, &str)]) -> Self {
        Self::with_settings(database, variables, |_| ()).await
    }

    pub async fn with_settings(
        database: TestDatabase,
        variables: &[(&str, &str)],
        change: impl FnOnce(&mut Settings),
    ) -> Self {
        Self::with_test(Test::new(database).await, variables, change).await
    }

    pub async fn with_test(
        mut test: Test,
        variables: &[(&str, &str)],
        change: impl FnOnce(&mut Settings),
    ) -> Self {
        log::Log::record();
        let secret_key = random_password();
        let folder = tempfile::tempdir().unwrap();
        let index = folder.path().join("search");
        let config = config(&secret_key, variables);
        let index = SearchIndex::new(
            index,
            config.search_language,
            config.time_zone,
            config.search_threshold,
        )
        .with_embeddings(
            folder.path().join("depaper-llm"),
            config.language_model.clone(),
        );
        test.archive = test
            .archive
            .with_secret_key(&secret_key)
            .with_history(config.keeps_history)
            .with_search(index);
        let archive = test.archive.clone();
        let keeper = tokio::spawn(async move { archive.keep_search_index().await });
        let imports = imports(test.archive.clone(), folder.path(), |settings| {
            settings.remote_ocr = config.remote_ocr.clone();
            settings.allows_internal_model_servers = config.allows_internal_model_servers;
        });
        let mut settings = settings(&secret_key, variables);
        change(&mut settings);
        let router = depaper_http::router(imports.clone(), settings);
        let request = Request::get("/api/schema/?format=json").header("host", "localhost");
        let request = request.body(Body::empty()).unwrap();
        let answer = router.clone().oneshot(request).await.unwrap();
        let schema = answer.into_body().collect().await.unwrap().to_bytes();
        Self {
            test,
            secret_key,
            imports,
            router,
            schema: serde_json::from_slice(&schema).unwrap(),
            folder,
            keeper,
        }
    }

    /// The description of the API.
    pub fn schema(&self) -> &Value {
        &self.schema
    }

    /// The same database behind a server with other settings.
    pub fn restart(&mut self, variables: &[(&str, &str)]) {
        let settings = settings(&self.secret_key, variables);
        self.router = depaper_http::router(self.imports.clone(), settings);
    }

    /// Answers requests over the network until the signal, without other work.
    pub async fn listen(&self, listener: TcpListener, stop: oneshot::Receiver<()>) {
        let settings = settings(&self.secret_key, &[]);
        let stop = async { stop.await.unwrap() };
        let end = depaper_http::serve(listener, self.imports.clone(), settings, async |_| (), stop);
        end.await;
    }

    /// The same server with other settings and with a port, until the test stops
    /// it. After that, the archive is closed.
    pub async fn run(&self, variables: &[(&str, &str)]) -> Running {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        let stopped = async {
            let _ = stopped.await;
        };
        let (imports, settings) = (self.imports.clone(), settings(&self.secret_key, variables));
        let end = depaper_http::serve(listener, imports, settings, async |_| (), stopped);
        Running {
            address,
            stop,
            end: tokio::spawn(end),
        }
    }

    /// Waits until PostgreSQL shows so many rows, for example of locks.
    pub async fn wait_for(&self, count: i64, rows: &str) {
        self.test.wait_for(count, rows).await;
    }

    /// The same server with a limit for the size of an upload.
    pub fn limit_uploads(&mut self, bytes: u64) {
        self.change_imports(|settings| settings.largest_upload = Some(bytes));
    }

    /// The same server with `PAPERLESS_TIKA_ENABLED=false`.
    pub fn refuse_office_files(&mut self) {
        self.change_imports(|settings| settings.takes_office_files = false);
    }

    pub fn change_imports(&mut self, change: impl FnOnce(&mut ImportSettings)) {
        self.imports = imports(self.test.archive.clone(), self.folder.path(), change);
        self.router = depaper_http::router(self.imports.clone(), settings(&self.secret_key, &[]));
    }

    /// The files that wait for their import.
    pub fn waiting_files(&self) -> Vec<Vec<u8>> {
        let area = fs::read_dir(self.folder.path().join("depaper-imports")).unwrap();
        let files = area.map(|entry| entry.unwrap().path());
        files
            .filter(|file| file.is_file())
            .map(|file| fs::read(file).unwrap())
            .collect()
    }

    /// A user with these permissions.
    pub async fn user(&self, name: &str, permissions: &[&str]) -> User<'_> {
        let (id, password) = self.test.user(name, permissions).await;
        User {
            server: self,
            id,
            name: name.into(),
            password,
            token: self.token_of(id).await,
        }
    }

    async fn token_of(&self, user: i64) -> String {
        let token = self.test.archive.token_of(user).await.unwrap();
        depaper_test_records::secret(&token);
        token
    }

    /// A user with all permissions for one kind, and without a password.
    pub async fn clerk(&self, name: &str, kind: Kind) -> User<'_> {
        let rights = Action::ALL.map(|action| Right::To(action, kind).code());
        let input = UserInput {
            username: Some(name.into()),
            permissions: Some(rights.into()),
            ..Default::default()
        };
        let id = self.test.create::<depaper_core::User>(input).await;
        let id = id.object.id;
        User {
            server: self,
            id,
            name: name.into(),
            password: String::new(),
            token: self.token_of(id).await,
        }
    }

    pub async fn superuser(&self, name: &str) -> User<'_> {
        let user = self.user(name, &[]).await;
        let input = UserInput {
            is_superuser: Some(true),
            ..Default::default()
        };
        self.test.change::<depaper_core::User>(user.id, input).await;
        user
    }

    /// An answer whose content is not read yet.
    pub async fn raw(&self, mut request: Request<Body>) -> axum::response::Response {
        let address = SocketAddr::from(([127, 0, 0, 1], 40_000));
        request.extensions_mut().insert(ConnectInfo(address));
        self.router.clone().oneshot(request).await.unwrap()
    }

    pub fn request(&self, method: &str, path: &str) -> Call<'_> {
        self.request_to("depaper.test", method, path)
    }

    pub fn request_to(&self, host: &str, method: &str, path: &str) -> Call<'_> {
        Call {
            server: self,
            request: Request::builder().method(method).uri(path),
            address: "127.0.0.1".parse().unwrap(),
            body: Vec::new(),
        }
        .header("host", host)
    }

    pub fn get(&self, path: &str) -> Call<'_> {
        self.request("GET", path)
    }

    pub fn post(&self, path: &str, json: &Value) -> Call<'_> {
        self.request("POST", path).json(json)
    }
}

/// A server with a port.
pub struct Running {
    pub address: SocketAddr,
    pub stop: oneshot::Sender<()>,
    pub end: JoinHandle<()>,
}

/// A user who sends requests with the API token.
pub struct User<'a> {
    server: &'a Server,
    pub id: i64,
    pub name: String,
    pub password: String,
    pub token: String,
}

impl User<'_> {
    pub fn request(&self, method: &str, path: &str) -> Call<'_> {
        let token = format!("Token {}", self.token);
        self.server
            .request(method, path)
            .header("authorization", &token)
    }

    pub async fn get(&self, path: &str) -> Answer {
        whole(|| self.request("GET", path)).await
    }

    pub async fn send(&self, method: &str, path: &str, json: Value) -> Answer {
        self.request(method, path).json(&json).send().await
    }

    pub async fn delete(&self, path: &str) -> Answer {
        self.request("DELETE", path).send().await
    }

    /// The answer to `POST` must be a new object.
    pub async fn create(&self, path: &str, json: Value) -> Value {
        let answer = self.send("POST", path, json).await;
        assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.text);
        answer.json
    }
}

/// Sends the request again while the answer has a warning that the search index
/// is not complete. A busy computer needs that.
pub async fn whole<'a>(request: impl Fn() -> Call<'a>) -> Answer {
    let start = Instant::now();
    loop {
        let answer = request().send().await;
        if answer.json["search_warning"].is_null() {
            return answer;
        }
        assert!(start.elapsed().as_secs() < 120, "{}", answer.text);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A request of a test.
#[must_use]
pub struct Call<'a> {
    server: &'a Server,
    request: axum::http::request::Builder,
    address: IpAddr,
    body: Vec<u8>,
}

impl Call<'_> {
    pub fn header(mut self, name: &str, value: impl AsRef<[u8]>) -> Self {
        self.request = self.request.header(name, value.as_ref());
        self
    }

    pub fn basic(self, name: &str, password: &str) -> Self {
        let value = STANDARD.encode(format!("{name}:{password}"));
        self.header("authorization", format!("Basic {value}"))
    }

    pub fn json(self, json: &Value) -> Self {
        self.content("application/json", &json.to_string())
    }

    pub fn form(self, fields: &[(&str, &str)]) -> Self {
        let mut content = form_urlencoded::Serializer::new(String::new());
        let content = content.extend_pairs(fields).finish();
        self.content("application/x-www-form-urlencoded", &content)
    }

    /// A form in several parts, as a browser sends it.
    pub fn parts(self, parts: &[Part<'_>]) -> Self {
        let boundary = "a-border-between-the-parts";
        let mut body = Vec::new();
        for Part {
            name,
            file,
            content,
        } in parts
        {
            let file = file.map(|file| format!("; filename=\"{file}\""));
            let file = file.unwrap_or_default();
            let head = format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"{file}\r\n\r\n"
            );
            body.extend_from_slice(head.as_bytes());
            body.extend_from_slice(content);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        let content_type = format!("multipart/form-data; boundary={boundary}");
        Self { body, ..self }.header("content-type", content_type)
    }

    pub fn content(self, content_type: &str, content: &str) -> Self {
        self.body(content).header("content-type", content_type)
    }

    pub fn body(mut self, content: &str) -> Self {
        self.body = content.into();
        self
    }

    pub fn from(mut self, address: &str) -> Self {
        self.address = address.parse().unwrap();
        self
    }

    pub async fn send(self) -> Answer {
        let mut request = self.request.body(Body::from(self.body)).unwrap();
        let address = SocketAddr::new(self.address, 40_000);
        request.extensions_mut().insert(ConnectInfo(address));
        let (method, path) = (request.method().clone(), request.uri().path().to_owned());
        let query = request.uri().query().unwrap_or_default();
        let is_partial = query.contains("fields=");
        let answer = self.server.router.clone().oneshot(request).await.unwrap();
        let (status, headers) = (answer.status(), answer.headers().clone());
        let body = answer.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8_lossy(&body).into_owned();
        let answer = Answer {
            status,
            headers,
            json: serde_json::from_str(&text).unwrap_or_default(),
            text,
            content: body.into(),
        };
        record(&path, &answer);
        if method != Method::OPTIONS && method != Method::HEAD {
            schema::compare(&self.server.schema, &method, &path, is_partial, &answer);
        }
        answer
    }
}

/// Keeps the answer for the search for secrets. A few paths give users their own ones. Such an
/// answer is not kept, and no other one may have what it gives.
fn record(path: &str, answer: &Answer) {
    const GIVE_SECRETS: [&str; 3] = ["/api/auth/headless/", "/api/profile/", "/api/token/"];
    let media_type = answer.header("content-type").split(';').next();
    if !matches!(media_type, Some("application/json" | "text/html")) {
        return;
    }
    let mut secrets = Vec::new();
    if GIVE_SECRETS.iter().any(|own| path.starts_with(own)) {
        find_secrets(&answer.json, &mut secrets);
    }
    for secret in &secrets {
        depaper_test_records::secret(secret);
    }
    if !secrets.is_empty() {
        return;
    }
    // Whoever may change a workflow gets its secrets, see docs/decisions/stored-secrets.md. The
    // tests of workflows show that nobody else does.
    if path.starts_with("/api/workflow") && answer.status.is_success() {
        let mut json = answer.json.clone();
        remove_fields(&mut json, &["headers", "passwords"]);
        depaper_test_records::keep(Place::Answers, json.to_string().as_bytes());
    } else {
        depaper_test_records::keep(Place::Answers, &answer.content);
    }
}

fn remove_fields(json: &mut Value, names: &[&str]) {
    match json {
        Value::Array(items) => items.iter_mut().for_each(|item| remove_fields(item, names)),
        Value::Object(fields) => {
            fields.retain(|name, _| !names.contains(&&**name));
            fields
                .values_mut()
                .for_each(|field| remove_fields(field, names));
        }
        _ => {}
    }
}

fn find_secrets<'a>(json: &'a Value, found: &mut Vec<&'a str>) {
    const NAMES: [&str; 5] = [
        "access_token",
        "auth_token",
        "secret",
        "session_token",
        "token",
    ];
    match json {
        // A new token is the whole answer.
        Value::String(token) => found.push(token),
        Value::Array(items) => items.iter().for_each(|item| match item {
            Value::String(_) => {}
            other => find_secrets(other, found),
        }),
        Value::Object(fields) => fields.iter().for_each(|(name, value)| match value {
            Value::String(secret) if NAMES.contains(&&**name) => found.push(secret),
            Value::String(_) => {}
            other => find_secrets(other, found),
        }),
        _ => {}
    }
}

#[derive(Debug)]
pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub json: Value,
    pub text: String,
    pub content: Vec<u8>,
}

/// One part of a form.
#[derive(Clone, Copy)]
pub struct Part<'a> {
    pub name: &'a str,
    /// Only a file has it.
    pub file: Option<&'a str>,
    pub content: &'a [u8],
}

pub fn text<'a>(name: &'a str, value: &'a str) -> Part<'a> {
    Part {
        name,
        file: None,
        content: value.as_bytes(),
    }
}

pub fn file<'a>(name: &'a str, content: &'a [u8]) -> Part<'a> {
    Part {
        name: "document",
        file: Some(name),
        content,
    }
}

impl Answer {
    pub fn header(&self, name: &str) -> &str {
        let value = self.headers.get(name).map(|value| value.to_str().unwrap());
        value.unwrap_or_default()
    }

    /// The names in a list.
    pub fn names(&self) -> Vec<&str> {
        let results = self.results().iter();
        results
            .map(|result| result["name"].as_str().unwrap())
            .collect()
    }

    /// The IDs in a list.
    pub fn ids(&self) -> Vec<i64> {
        let results = self.results().iter();
        results
            .map(|result| result["id"].as_i64().unwrap())
            .collect()
    }

    pub fn results(&self) -> &Vec<Value> {
        self.ok()["results"].as_array().unwrap()
    }

    /// Checks an answer without success.
    pub fn refused(&self, status: u16) {
        assert_eq!(self.status.as_u16(), status, "{}", self.text);
        assert!(self.json["detail"].is_string(), "{}", self.text);
    }

    /// Checks that the fields and no others are wrong.
    pub fn wrong(&self, fields: &[&str]) {
        assert_eq!(self.status, StatusCode::BAD_REQUEST, "{}", self.text);
        let problems = self.json.as_object().unwrap();
        assert_eq!(problems.keys().collect::<Vec<_>>(), fields, "{}", self.text);
    }

    pub fn ok(&self) -> &Value {
        assert_eq!(self.status, StatusCode::OK, "{}", self.text);
        &self.json
    }
}

/// The two lists of grants, as a client sends them.
pub fn grants(view: &[i64], change: &[i64]) -> Value {
    json!({
        "view": { "users": view, "groups": [] },
        "change": { "users": change, "groups": [] },
    })
}
