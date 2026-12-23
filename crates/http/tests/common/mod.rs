//! The whole HTTP part with a real database, and a client for it. The client
//! compares every answer with the description of the API.

#![allow(dead_code, reason = "not every test file needs everything")]

pub mod browser;
#[path = "../../../core/tests/common/mod.rs"]
mod core;
mod schema;
pub mod worlds;

use std::fs;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use depaper_core::{Action, Kind, Right, UserInput};
use depaper_http::Settings;
use depaper_storage::MediaStore;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use url::form_urlencoded;

#[allow(unused_imports, reason = "not every test file needs everything")]
pub use self::core::{
    NewDocument, NewFile, Test, TestDatabase, app::App, documents::insert, owned_by,
    random_password,
};

pub struct Server {
    pub test: Test,
    secret_key: String,
    router: Router,
    schema: Value,
    /// The parent of the media folder.
    pub folder: tempfile::TempDir,
}

fn media(folder: &Path) -> MediaStore {
    let media = folder.join("media");
    fs::create_dir_all(&media).unwrap();
    MediaStore::open(&media).unwrap()
}

/// The settings of a server with these variables.
fn settings(secret_key: &str, variables: &[(&str, &str)]) -> Settings {
    let secret = ("PAPERLESS_SECRET_KEY".into(), secret_key.into());
    let variables = variables.iter();
    let variables = variables.map(|(name, value)| ((*name).into(), (*value).into()));
    let settings = depaper_config::load(variables.chain([secret])).settings;
    Settings::new(&settings.unwrap()).unwrap()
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
        let secret_key = random_password();
        let mut test = Test::new(database).await;
        test.archive = test.archive.with_secret_key(&secret_key);
        let folder = tempfile::tempdir().unwrap();
        let mut settings = settings(&secret_key, variables);
        change(&mut settings);
        let router = depaper_http::router(test.archive.clone(), media(folder.path()), settings);
        let request = Request::get("/api/schema/?format=json").header("host", "localhost");
        let request = request.body(Body::empty()).unwrap();
        let answer = router.clone().oneshot(request).await.unwrap();
        let schema = answer.into_body().collect().await.unwrap().to_bytes();
        Self {
            test,
            secret_key,
            router,
            schema: serde_json::from_slice(&schema).unwrap(),
            folder,
        }
    }

    /// The description of the API.
    pub fn schema(&self) -> &Value {
        &self.schema
    }

    /// The same database behind a server with other settings.
    pub fn restart(&mut self, variables: &[(&str, &str)]) {
        let settings = settings(&self.secret_key, variables);
        let media = media(self.folder.path());
        self.router = depaper_http::router(self.test.archive.clone(), media, settings);
    }

    /// A user with these permissions.
    pub async fn user(&self, name: &str, permissions: &[&str]) -> User<'_> {
        let (id, password) = self.test.user(name, permissions).await;
        User {
            server: self,
            id,
            name: name.into(),
            password,
            token: self.test.archive.token_of(id).await.unwrap(),
        }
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
            token: self.test.archive.token_of(id).await.unwrap(),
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
        self.request("GET", path).send().await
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
        if method != Method::OPTIONS && method != Method::HEAD {
            schema::compare(&self.server.schema, &method, &path, is_partial, &answer);
        }
        answer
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
