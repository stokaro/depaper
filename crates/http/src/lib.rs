//! The HTTP interface of the server.

mod address;
mod api;
mod authentication;
mod limit;
mod resources;

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, LOCATION};
use axum::http::uri::Uri;
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::{Json, Router};
use depaper_config::{Proxy, SignIn, TimeZone};
use depaper_core::Archive;
use serde_json::json;
use tokio::net::TcpListener;

use address::Addresses;
use limit::Limit;

/// How long the database may take before the server calls itself unavailable.
const HEALTH_TIMEOUT: Duration = Duration::from_secs(2);

/// How long running requests and the database get after the signal to stop.
/// Docker kills a container after ten seconds.
const STOP_TIMEOUT: Duration = Duration::from_secs(8);

/// The settings that the answers depend on.
#[derive(Clone, Debug)]
pub struct Settings {
    pub proxy: Proxy,
    pub sign_in: SignIn,
    pub time_zone: TimeZone,
}

/// What all requests share.
pub(crate) struct State {
    archive: Archive,
    settings: Settings,
    addresses: Addresses,
    token_limit: Limit,
}

/// Answers requests until `stop` is ready. Then it finishes the running ones
/// and closes the database, but only within the time limit.
pub async fn serve(
    listener: TcpListener,
    archive: Archive,
    settings: Settings,
    stop: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let (stopping, stopped) = tokio::sync::oneshot::channel();
    let router = router(archive.clone(), settings);
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    let server = axum::serve(listener, service).with_graceful_shutdown(async move {
        stop.await;
        tracing::info!("the server stops");
        let _ = stopping.send(());
    });
    let end = async {
        server.await?;
        // A request can lose its client and still use a connection.
        archive.close().await;
        Ok(())
    };
    let limit = async {
        let _ = stopped.await;
        tokio::time::sleep(STOP_TIMEOUT).await;
    };
    tokio::select! {
        result = end => result,
        () = limit => {
            tracing::warn!("some requests need more than {STOP_TIMEOUT:?}, the server does not wait for them");
            Ok(())
        }
    }
}

/// All paths of the server.
pub fn router(archive: Archive, settings: Settings) -> Router {
    let state = Arc::new(State {
        addresses: Addresses::new(&settings.proxy),
        token_limit: Limit::new(settings.sign_in.token_rate),
        archive: archive.clone(),
        settings,
    });
    Router::new()
        .route("/healthz", get(move || health(archive.clone())))
        .merge(resources::router(state))
        .fallback(any(web_interface))
}

/// Tells a container or a load balancer whether the server can do its work.
/// The reason for a failure is in the log, not in the answer.
async fn health(archive: Archive) -> Response {
    let failure = match tokio::time::timeout(HEALTH_TIMEOUT, archive.ping()).await {
        Ok(Ok(())) => return Json(json!({ "status": "ok" })).into_response(),
        Ok(Err(error)) => format!("{error:?}"),
        Err(_) => format!("no answer within {HEALTH_TIMEOUT:?}"),
    };
    tracing::error!(failure, "the database is not available");
    let answer = Json(json!({ "status": "unavailable" }));
    (StatusCode::SERVICE_UNAVAILABLE, answer).into_response()
}

/// Leads a browser to another address with the status 302. A relative address
/// works behind a proxy that adds a path too.
pub(crate) fn redirect(address: &str) -> Response {
    let headers = [
        (LOCATION, address),
        (CONTENT_TYPE, "text/html; charset=utf-8"),
    ];
    (StatusCode::FOUND, headers).into_response()
}

/// Every other path belongs to the web interface, which this server does not
/// have yet. The login page and the pages behind it come with #28.
async fn web_interface(request: Request) -> Response {
    const LOGIN: &str = "/accounts/login/";
    let uri: &Uri = request.uri();
    if uri.path().starts_with(LOGIN) {
        let text = "This server has no web interface yet. The API is at /api/.";
        return (StatusCode::NOT_FOUND, text).into_response();
    }
    let next = uri.path_and_query().map_or("/", |next| next.as_str());
    let next: String = form_urlencoded::byte_serialize(next.as_bytes()).collect();
    let next = next.replace("%2F", "/");
    redirect(&format!("{LOGIN}?next={next}"))
}

#[cfg(test)]
#[path = "../../database/tests/common/password.rs"]
mod password;

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::Request;
    use depaper_database::{Database, DatabaseSettings};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::password::random_password;
    use super::*;

    fn settings() -> Settings {
        let loaded =
            depaper_config::load([("PAPERLESS_SECRET_KEY".into(), random_password().into())]);
        let settings = loaded.settings.unwrap();
        Settings {
            proxy: settings.proxy,
            sign_in: settings.sign_in,
            time_zone: settings.time_zone,
        }
    }

    async fn health_of(database: Database) -> (StatusCode, String) {
        let request = Request::get("/healthz").body(Body::empty()).unwrap();
        let router = router(Archive::new(database), settings());
        let response = router.oneshot(request).await.unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn the_server_is_unavailable_when_the_database_does_not_answer() {
        let directory = tempfile::tempdir().unwrap();
        let settings = DatabaseSettings::sqlite(directory.path().join("secret-name.sqlite3"));
        let database = Database::connect(&settings).await.unwrap();
        assert_eq!(
            health_of(database.clone()).await,
            (StatusCode::OK, r#"{"status":"ok"}"#.into())
        );
        database.close().await;
        let expected = (
            StatusCode::SERVICE_UNAVAILABLE,
            r#"{"status":"unavailable"}"#.into(),
        );
        assert_eq!(health_of(database).await, expected);
    }

    #[tokio::test]
    async fn a_database_connection_in_use_does_not_delay_the_end() {
        let directory = tempfile::tempdir().unwrap();
        let database = DatabaseSettings::sqlite(directory.path().join("depaper.sqlite3"));
        let database = Database::connect(&database).await.unwrap();
        let _in_use = database.connection().await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let archive = Archive::new(database.clone());
        let end = serve(listener, archive, settings(), std::future::ready(()));
        // Docker kills a container after ten seconds.
        tokio::time::timeout(Duration::from_secs(9), end)
            .await
            .expect("the server waits for the connection")
            .unwrap();
        let closed = database.connection().await;
        assert!(closed.is_err(), "the server did not close the database");
    }
}
