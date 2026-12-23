//! The HTTP interface of the server.

mod address;
mod api;
mod authentication;
mod cookies;
mod front;
mod limit;
mod notices;
mod pages;
mod random;
mod resources;
mod sign_in;
mod web;

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, Request};
use axum::http::header::{CONTENT_TYPE, LOCATION};
use axum::http::{Extensions, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::{Json, Router};
use depaper_config::{Problems, Proxy, SecretKey, SignIn, TimeZone};
use depaper_core::Archive;
use depaper_storage::MediaStore;
use serde_json::json;
use tokio::net::TcpListener;

use address::{Addresses, Visit};
use cookies::Cookies;
use limit::Limit;
use resources::documents::files::from_old_address;
use web::Web;
pub use web::WebFiles;

/// How long the database may take before the server calls itself unavailable.
const HEALTH_TIMEOUT: Duration = Duration::from_secs(2);

/// How long running requests and the database get after the signal to stop.
/// Docker kills a container after ten seconds.
const STOP_TIMEOUT: Duration = Duration::from_secs(8);

/// The settings that the answers depend on.
#[derive(Clone, Debug)]
pub struct Settings {
    pub secret_key: SecretKey,
    pub proxy: Proxy,
    pub sign_in: SignIn,
    pub time_zone: TimeZone,
    /// The built web interface. Without it, the server has only the API and the
    /// sign-in page.
    pub web: Option<WebFiles>,
    /// The folder with the logo of the installation.
    pub logos: PathBuf,
    pub app_title: Option<String>,
    pub app_logo: Option<String>,
    pub update_check: Option<bool>,
    pub trash_delay: i64,
    pub audit_log: bool,
}

impl Settings {
    /// Takes over what the server needs. The files of the web interface are not
    /// a setting, so the caller adds them.
    pub fn new(settings: &depaper_config::Settings) -> Result<Self, Problems> {
        Ok(Self {
            secret_key: settings.secret_key()?.clone(),
            proxy: settings.proxy.clone(),
            sign_in: settings.sign_in.clone(),
            time_zone: settings.time_zone.clone(),
            web: None,
            logos: settings.directories.media.join("logo"),
            app_title: settings.app_title.clone(),
            app_logo: settings.app_logo.clone(),
            update_check: settings.update_check,
            trash_delay: settings.trash_delay,
            audit_log: settings.audit_log,
        })
    }
}

/// What all requests share.
pub(crate) struct State {
    archive: Archive,
    media: MediaStore,
    settings: Settings,
    addresses: Addresses,
    cookies: Cookies,
    web: Web,
    token_limit: Limit<Option<IpAddr>>,
    /// The failed attempts for each account on the sign-in page.
    sign_in_limit: Limit<String>,
}

impl State {
    /// The path in front of all addresses, empty or without a slash at its end.
    fn base(&self) -> &str {
        self.settings.proxy.base_path.as_str()
    }

    /// Who sends a request, and to which address. The front has found it out
    /// already.
    fn visit(&self, headers: &HeaderMap, extensions: &Extensions) -> Visit {
        let known = extensions.get().cloned();
        known.unwrap_or_else(|| self.addresses.visit(headers, extensions))
    }

    /// The address of the logo without the base path. `stored` is the path below
    /// the media folder that an administrator has saved.
    fn logo(&self, stored: Option<&str>) -> Option<String> {
        let stored = stored.map(|path| format!("/{path}"));
        stored.or(self.settings.app_logo.clone())
    }
}

/// Answers requests until `stop` is ready. Then it finishes the running ones
/// and closes the database, but only within the time limit.
pub async fn serve(
    listener: TcpListener,
    archive: Archive,
    media: MediaStore,
    settings: Settings,
    stop: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let (stopping, stopped) = tokio::sync::oneshot::channel();
    let router = router(archive.clone(), media, settings);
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
pub fn router(archive: Archive, media: MediaStore, mut settings: Settings) -> Router {
    let archive = archive.with_secret_key(settings.secret_key.expose());
    let state = Arc::new(State {
        addresses: Addresses::new(&settings.proxy),
        cookies: Cookies::new(&settings.proxy),
        web: Web::new(settings.web.take(), &settings),
        token_limit: Limit::new(settings.sign_in.token_rate),
        sign_in_limit: Limit::new(sign_in::ATTEMPTS),
        archive: archive.clone(),
        media,
        settings,
    });
    let (for_logo, for_web) = (Arc::clone(&state), Arc::clone(&state));
    let for_old = Arc::clone(&state);
    let logo = move |Path(name): Path<String>| async move { web::logo(&for_logo, &name).await };
    let others = move |request: Request| async move { web::answer(&for_web, request).await };
    let old = async move |path, request| match from_old_address(for_old.base(), &path) {
        Some(new) => new,
        None => web::answer(&for_old, request).await,
    };
    let server = Router::new()
        .route("/healthz", get(move || health(archive.clone())))
        .route("/logo/{name}", get(logo))
        .route("/fetch/{name}/{id}", get(old))
        .merge(sign_in::router(&state))
        .merge(resources::router(Arc::clone(&state)))
        .fallback(any(others));
    front::around(server, state)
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

/// Leads a browser to another address with the status 302. The address is
/// relative, or it starts with the base path.
pub(crate) fn redirect(address: &str) -> Response {
    let headers = [
        (LOCATION, address),
        (CONTENT_TYPE, "text/html; charset=utf-8"),
    ];
    (StatusCode::FOUND, headers).into_response()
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
        Settings::new(&loaded.settings.unwrap()).unwrap()
    }

    fn media(folder: &tempfile::TempDir) -> MediaStore {
        MediaStore::open(folder.path()).unwrap()
    }

    async fn health_of(database: Database, media: MediaStore) -> (StatusCode, String) {
        let request = Request::get("/healthz").header("host", "localhost");
        let request = request.body(Body::empty()).unwrap();
        let router = router(Archive::new(database), media, settings());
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
            health_of(database.clone(), media(&directory)).await,
            (StatusCode::OK, r#"{"status":"ok"}"#.into())
        );
        database.close().await;
        let expected = (
            StatusCode::SERVICE_UNAVAILABLE,
            r#"{"status":"unavailable"}"#.into(),
        );
        assert_eq!(health_of(database, media(&directory)).await, expected);
    }

    #[tokio::test]
    async fn a_database_connection_in_use_does_not_delay_the_end() {
        let directory = tempfile::tempdir().unwrap();
        let database = DatabaseSettings::sqlite(directory.path().join("depaper.sqlite3"));
        let database = Database::connect(&database).await.unwrap();
        let _in_use = database.connection().await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let archive = Archive::new(database.clone());
        let end = serve(
            listener,
            archive,
            media(&directory),
            settings(),
            std::future::ready(()),
        );
        // Docker kills a container after ten seconds.
        tokio::time::timeout(Duration::from_secs(9), end)
            .await
            .expect("the server waits for the connection")
            .unwrap();
        let closed = database.connection().await;
        assert!(closed.is_err(), "the server did not close the database");
    }
}
