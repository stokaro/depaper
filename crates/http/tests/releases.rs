//! Public release information belongs to signed-in users. The test archive
//! has no connection to the release page.

mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode, Uri};
use axum::routing::get;
use axum::{Json, Router};
use common::{Server, TestDatabase};
use depaper_database::System;
use serde_json::{Value, json};
use tokio::net::TcpListener;

fn tag(name: &str, day: u8) -> Value {
    json!({
        "tag_name": name,
        "name": format!("Build {name}"),
        "published_at": format!("2026-03-{day:02}T00:00:00Z"),
        "draft": false,
        "prerelease": false,
        "body_html": "<p class='release'>One</p><script>hidden</script><img src='http://elsewhere'>",
        "html_url": "https://example.org/a-different-project",
    })
}

#[derive(Clone, Default)]
struct Page {
    requests: Arc<Mutex<Vec<(Uri, HeaderMap)>>>,
    responses: Arc<Mutex<VecDeque<(StatusCode, Value)>>>,
}

impl Page {
    async fn archive(&self) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/releases", listener.local_addr().unwrap());
        let page = self.clone();
        let answer = move |uri: Uri, headers: HeaderMap| async move {
            page.requests.lock().unwrap().push((uri, headers));
            let (status, data) = page
                .responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_default();
            (status, Json(data))
        };
        let router = Router::new().fallback(get(answer));
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let database = TestDatabase::create(System::Sqlite).await;
        Server::with_settings(database, &[], |settings| {
            settings.release_page = Some(address)
        })
        .await
    }

    fn send(&self, status: StatusCode, data: Value) {
        self.responses.lock().unwrap().push_back((status, data));
    }

    fn requests(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

async fn later(seconds: u64) {
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(seconds)).await;
    tokio::time::resume();
}

#[tokio::test]
async fn only_a_client_request_reads_the_page_and_never_with_an_archive_credential() {
    let page = Page::default();
    let server = page.archive().await;
    let user = server.user("reader", &[]).await;
    let other = server.user("second", &[]).await;
    later(86400).await;
    server.get(CHECK).send().await.refused(401);
    user.get("/api/release_notes/?since=x")
        .await
        .wrong(&["since"]);
    assert_eq!(page.requests(), 0);

    let own = semver::Version::parse(OWN).unwrap();
    let tag_name = format!("v{}.{}.{}", own.major, own.minor, own.patch + 1);
    page.send(StatusCode::OK, tag(&tag_name, 4));
    let (a, b) = tokio::join!(user.get(CHECK), other.get(CHECK));
    assert_eq!(
        a.ok(),
        &json!({"version": tag_name, "update_available": true})
    );
    assert_eq!(a.ok(), b.ok());
    assert_eq!(page.requests(), 1);
    later(14 * 60).await;
    assert_eq!(user.get(CHECK).await.ok(), a.ok());
    assert_eq!(page.requests(), 1);
    later(61).await;
    let release = own_release();
    page.send(StatusCode::OK, tag(&release, 2));
    // Who tries 0.4.0-rc.1 can update to 0.4.0.
    let can_update = !own.pre.is_empty();
    assert_eq!(other.get(CHECK).await.ok()["update_available"], can_update);
    assert_eq!(page.requests(), 2);

    page.send(StatusCode::OK, json!([tag(&release, 1)]));
    let one = user.get(&own_notes()).await;
    let releases = one.ok()["releases"].as_array().unwrap();
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0]["version"], release);
    assert_eq!(releases[0]["body_html"], "<p>One</p>");
    assert_eq!(
        releases[0]["html_url"],
        format!("https://github.com/stokaro/depaper/releases/tag/{release}")
    );

    assert_eq!(one.ok()["depaper_version"], OWN);
    assert_eq!(one.ok()["version"], "3.6.3");
    let requests = page.requests.lock().unwrap();
    assert_eq!(requests[0].0, "/releases/latest");
    assert_eq!(requests[2].0, "/releases?per_page=100&page=1");
    for (_, headers) in requests.iter() {
        assert_eq!(headers["user-agent"], "Depaper");
        assert_eq!(headers["accept"], "application/vnd.github.html+json");
        for name in headers.keys() {
            assert!(matches!(name.as_str(), "user-agent" | "accept" | "host"));
        }
    }
}

#[tokio::test]
async fn the_notes_keep_only_stable_releases_and_filter_locally_for_each_reader() {
    let page = Page::default();
    let server = page.archive().await;
    let user = server.user("reader", &[]).await;
    let other = server.user("second", &[]).await;
    let mut draft = tag("v0.1.1", 6);
    draft["draft"] = json!(true);
    let mut preview = tag("v0.1.2", 7);
    preview["prerelease"] = json!(true);
    let list = json!([
        tag("v0.0.0", 1),
        tag("v0.2.0", 3),
        draft,
        preview,
        tag("v0.3.0-beta.1", 5),
        tag("v0.1.0", 2),
        tag("v0.3.0", 4),
        tag("wrong", 8)
    ]);
    page.send(StatusCode::OK, list);
    let at = user.get("/api/release_notes/?until=0.1.0").await;
    assert_eq!(at.ok()["releases"].as_array().unwrap().len(), 1);
    assert_eq!(at.ok()["releases"][0]["version"], "v0.1.0");
    later(11 * 3600).await;
    let some = other
        .get("/api/release_notes/?since=v0.1.0&until=0.3.0")
        .await;
    let list = some.ok()["releases"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["version"], "v0.3.0");
    assert_eq!(list[1]["version"], "v0.2.0");
    assert_eq!(page.requests(), 1);
    later(3601).await;
    page.send(StatusCode::OK, json!([]));
    assert_eq!(user.get(NOTES).await.ok()["releases"], json!([]));
    assert_eq!(page.requests(), 2);
}

#[tokio::test]
async fn the_limit_applies_after_sorting_pages_and_filtering() {
    let page = Page::default();
    let server = page.archive().await;
    let user = server.user("reader", &[]).await;
    let first: Vec<_> = (1..=100)
        .map(|n| tag(&format!("v1.0.{n}"), 1 + n % 28))
        .collect();
    page.send(StatusCode::OK, json!(first));
    page.send(StatusCode::OK, json!([tag("v1.0.0", 31)]));
    let answer = user
        .get("/api/release_notes/?since=0.0.0&until=1.0.50")
        .await;
    let notes = answer.ok()["releases"].as_array().unwrap();
    assert_eq!(notes.len(), 30);
    assert_eq!(notes[0]["version"], "v1.0.0");
    assert_eq!(page.requests(), 2);
    assert_eq!(
        page.requests.lock().unwrap()[1].0,
        "/releases?per_page=100&page=2"
    );
}

#[tokio::test]
async fn a_failed_check_does_not_replace_the_next_request() {
    let page = Page::default();
    let server = page.archive().await;
    let user = server.user("reader", &[]).await;
    page.send(StatusCode::BAD_GATEWAY, json!({}));
    page.send(StatusCode::OK, json!({"missing": true}));
    page.send(StatusCode::OK, tag("v1.2.3", 1));
    for _ in 0..2 {
        assert_eq!(
            user.get(CHECK).await.ok(),
            &json!({"version": "0.0.0", "update_available": false})
        );
    }
    assert_eq!(user.get(CHECK).await.ok()["version"], "v1.2.3");
    page.send(StatusCode::GATEWAY_TIMEOUT, json!({}));
    let (release, notes) = (own_release(), own_notes());
    page.send(StatusCode::OK, json!([tag(&release, 2)]));
    assert_eq!(user.get(&notes).await.ok()["releases"], json!([]));
    assert_eq!(
        user.get(&notes).await.ok()["releases"][0]["version"],
        release
    );
    assert_eq!(page.requests(), 5);
}

const CHECK: &str = "/api/remote_version/";
const NOTES: &str = "/api/release_notes/";
const OWN: &str = env!("CARGO_PKG_VERSION");

/// The release that this version leads to: `0.4.0` also for `0.4.0-rc.1`. The server shows
/// only releases without such an end.
fn own_release() -> String {
    let own = semver::Version::parse(OWN).unwrap();
    format!("{}.{}.{}", own.major, own.minor, own.patch)
}

/// Without `until`, the notes are those of the installed version.
fn own_notes() -> String {
    let release = own_release();
    match release == OWN {
        true => NOTES.into(),
        false => format!("{NOTES}?until={release}"),
    }
}

#[tokio::test]
async fn release_information_without_a_connection() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let user = server.user("reader", &[]).await;
    for path in [CHECK, NOTES] {
        server.get(path).send().await.refused(401);
    }
    let check = json!({ "version": "0.0.0", "update_available": false });
    let notes = json!({
        "version": "3.6.3",
        "depaper_version": OWN,
        "releases": [],
        "stars": null,
    });
    for (path, expected) in [(CHECK, check), (NOTES, notes)] {
        assert_eq!(user.get(path).await.ok(), &expected);
        let old = user
            .request("GET", path)
            .header("accept", "application/json; version=9");
        assert_eq!(old.send().await.ok(), &expected);
    }
    for (key, value) in [
        ("since", "x"),
        ("until", "1.2"),
        ("until", ""),
        ("since", "1.2.3.4"),
    ] {
        user.get(&format!("{NOTES}?{key}={value}"))
            .await
            .wrong(&[key]);
    }
    user.get(&format!("{NOTES}?since=v0.0.0&until={OWN}"))
        .await
        .ok();
}
