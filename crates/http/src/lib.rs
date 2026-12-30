//! The HTTP interface of the server.

mod account_mail;
mod account_pages;
mod address;
mod api;
mod authentication;
mod compression;
mod connections;
mod cookies;
mod forms;
mod front;
mod headless;
mod home_screen;
mod limit;
mod live;
mod mail_oauth;
pub use mail_oauth::mail_tokens;
mod new_password;
mod notices;
mod pages;
mod provider;
mod random;
mod remote;
mod requests;
mod resources;
mod second_step;
mod share;
mod sign_in;
mod sign_up;
mod texts;
mod web;
mod webhooks;

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::extract::Request;
use axum::http::header::{CONTENT_TYPE, LOCATION};
use axum::http::{Extensions, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::{Json, Router};
use depaper_config::{
    Accounts, DatabaseSettings, MailSettings, Problems, Proxy, Schedule, SecretKey, SignIn,
    TimeZone,
};
use depaper_core::{
    Appearance, Archive, FolderName, Imports, Pulse, SystemWatch, TaskKind, Trash, latest_migration,
};
use depaper_mail::Mailboxes;
use depaper_storage::MediaStore;
use futures_util::FutureExt;
use futures_util::future::{BoxFuture, WeakShared};
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use account_mail::AccountMail;
use address::{Addresses, Visit};
use connections::Connections;
use cookies::Cookies;
use limit::Limit;
use requests::Requests;
use resources::documents::bulk_download::Downloads;
use resources::documents::files::from_old_address;
use resources::mail_accounts::MailTests;
pub use resources::status::InstallType;
use web::Web;
pub use web::WebFiles;
pub use webhooks::Webhooks;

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
    pub compression: bool,
    pub app_title: Option<String>,
    pub app_logo: Option<String>,
    pub update_check: Option<bool>,
    /// The public release feed. Tests can use a local server or stay offline.
    pub release_page: Option<String>,
    pub trash_delay: i64,
    /// Whether the regular job removes what is older than that.
    pub empties_trash: bool,
    pub keeps_history: bool,
    /// The names of the variables that are set.
    pub variables: Vec<String>,
    /// The ones of them with a wrong value that does not count.
    pub without_effect: Vec<String>,
    pub accounts: Accounts,
    /// The server for outgoing mail.
    pub mail: MailSettings,
    pub mail_providers: depaper_config::MailProviders,
    pub models: depaper_core::Models,
    pub mail_tokens: Arc<dyn depaper_core::MailTokenSource>,
    /// How the server reaches the mailboxes of mail accounts.
    pub mailboxes: Mailboxes,
    /// The kinds of tasks that the queue of this server can do as regular jobs.
    pub jobs: Vec<TaskKind>,
    /// The regular job and the requests share it. Without it, the server has one
    /// that deletes the originals.
    pub trash: Option<Trash>,
    pub connections: depaper_config::Connections,
    pub log_folder: PathBuf,
    pub scratch: PathBuf,
    pub installation: Installation,
}

/// What the status of the system says about this installation.
#[derive(Clone, Debug)]
pub struct Installation {
    /// Only the program knows it, so the caller sets it.
    pub install_type: InstallType,
    /// `postgresql`, `mysql` or `sqlite`.
    database_type: &'static str,
    /// Only the database name or file name, without the directory, user or address.
    database: String,
    latest_migration: &'static str,
    folders: Vec<(FolderName, PathBuf)>,
    /// The queue of this process. The caller adds it.
    pub queue: Option<Pulse>,
    /// Whether the schedule fetches mails. The caller knows it.
    pub fetches_mails: bool,
}

impl Installation {
    fn new(settings: &depaper_config::Settings) -> Self {
        let directories = &settings.directories;
        let mut folders = vec![
            (FolderName::Data, directories.data.clone()),
            (FolderName::Media, directories.media.clone()),
            (FolderName::Scratch, directories.scratch.clone()),
        ];
        if settings.consumption.is_on {
            folders.push((FolderName::Consumption, directories.consumption.clone()));
        }
        let (database_type, database) = match &settings.database {
            DatabaseSettings::Sqlite { file, .. } => (
                "sqlite",
                file.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            ),
            DatabaseSettings::Postgres(server) => ("postgresql", server.name.clone()),
            DatabaseSettings::MariaDb(server) => ("mysql", server.name.clone()),
        };
        Self {
            install_type: InstallType::default(),
            database_type,
            database,
            latest_migration: latest_migration(settings.database.system()),
            folders,
            queue: None,
            fetches_mails: false,
        }
    }
}

impl Settings {
    /// Takes over what the server needs. The files of the web interface, the
    /// jobs and the trash are no settings, so the caller adds them.
    pub fn new(settings: &depaper_config::Settings) -> Result<Self, Problems> {
        let mut without_effect = settings.without_effect.clone();
        if depaper_core::rejects_all_options(&settings.ocr.user_arguments) {
            without_effect.push("PAPERLESS_OCR_USER_ARGS".into());
        }
        Ok(Self {
            secret_key: settings.secret_key()?.clone(),
            proxy: settings.proxy.clone(),
            sign_in: settings.sign_in.clone(),
            time_zone: settings.time_zone.clone(),
            web: None,
            compression: settings.compression,
            app_title: settings.app_title.clone(),
            app_logo: settings.app_logo.clone(),
            update_check: settings.update_check,
            release_page: Some("https://api.github.com/repos/stokaro/depaper/releases".into()),
            trash_delay: settings.trash_delay,
            empties_trash: matches!(settings.trash_schedule, Schedule::At(_)),
            keeps_history: settings.keeps_history,
            variables: settings.variables.clone(),
            without_effect,
            accounts: settings.accounts.clone(),
            mail: settings.mail.clone(),
            mail_providers: settings.mail_providers.clone(),
            models: depaper_core::Models::new(settings.language_model.clone()),
            mail_tokens: mail_tokens(settings),
            mailboxes: Mailboxes::new(
                settings.mail.certificates.clone(),
                settings.allows_internal_mail_servers,
            ),
            jobs: Vec::new(),
            trash: None,
            connections: settings.connections,
            log_folder: settings.log_files.folder.clone(),
            installation: Installation::new(settings),
            scratch: settings.directories.scratch.clone(),
        })
    }
}

/// What all requests share.
pub(crate) struct State {
    archive: Archive,
    imports: Imports,
    trash: Trash,
    media: MediaStore,
    settings: Settings,
    requests: Requests,
    addresses: Addresses,
    cookies: Cookies,
    web: Web,
    compression_places: Arc<tokio::sync::Semaphore>,
    token_limit: Limit<Option<IpAddr>>,
    /// The failed attempts for each account on the sign-in page, with a wrong
    /// password or a wrong code.
    sign_in_limit: Limit<String>,
    /// The wrong codes after a right password that an app has sent for each
    /// account. The page has a limit of its own, so a broken app does not close
    /// it.
    code_limit: Limit<String>,
    /// The addresses of shared files that did not work.
    share_limit: Limit<Option<IpAddr>>,
    account_mail: AccountMail,
    mailboxes: Mailboxes,
    mail_tests: MailTests,
    watch: SystemWatch,
    releases: resources::releases::Releases,
    downloads: Downloads,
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

    /// The name of the installation.
    fn title_of<'a>(&'a self, appearance: &'a Appearance) -> &'a str {
        let title = appearance.title.as_ref();
        let title = title.or(self.settings.app_title.as_ref());
        title.map_or("Depaper", String::as_str)
    }

    async fn title(&self) -> String {
        let appearance = self.archive.appearance().await.unwrap_or_else(|error| {
            tracing::error!(%error, "the title cannot be read");
            Default::default()
        });
        self.title_of(&appearance).to_owned()
    }

    /// The address of the logo without the base path. `stored` is the path below
    /// the media folder that an administrator has saved.
    fn logo(&self, stored: Option<&str>) -> Option<String> {
        let stored = stored.map(|path| format!("/{path}"));
        stored.or(self.settings.app_logo.clone())
    }
}

/// Answers requests until `stop` is ready. Then it finishes the running ones,
/// also those without a client. It waits for the end of the background work and
/// closes the database, but only within the time limit. `work` gets the same
/// signal to stop.
pub async fn serve<W>(
    listener: TcpListener,
    imports: Imports,
    settings: Settings,
    work: impl FnOnce(oneshot::Receiver<()>) -> W,
    stop: impl Future<Output = ()>,
) where
    W: Future<Output = ()> + Send + 'static,
{
    let (stopping, stopped) = oneshot::channel();
    let (stop_work, work_stopped) = oneshot::channel();
    let work = tokio::spawn(work(work_stopped));
    let archive = imports.archive().clone();
    let live = archive.clone();
    let requests = Requests::default();
    let connections = Connections::new(settings.connections);
    let state = state(imports, settings, &requests);
    let router = router_for(&state);
    let is_proxy = move |address| state.addresses.is_proxy(address);
    let server = connections::serve(listener, router, connections, is_proxy, async move {
        stop.await;
        tracing::info!("the server stops");
        let _ = stopping.send(());
        // Nothing else ends these connections.
        live.stop_listening().await;
        let _ = stop_work.send(());
    });
    let end = async {
        server.await;
        requests.finished().await;
        if let Err(error) = work.await {
            tracing::error!("the background work ended with a defect: {error}");
        }
        archive.close().await;
    };
    let limit = async {
        let _ = stopped.await;
        tokio::time::sleep(STOP_TIMEOUT).await;
    };
    tokio::select! {
        () = end => {}
        () = limit => {
            tracing::warn!(
                "some requests or imports need more than {STOP_TIMEOUT:?}, the server does not \
                 wait for them"
            );
        }
    }
}

/// All paths of the server.
pub fn router(imports: Imports, settings: Settings) -> Router {
    router_for(&state(imports, settings, &Requests::default()))
}

fn state(imports: Imports, mut settings: Settings, requests: &Requests) -> Arc<State> {
    let archive = imports.archive().clone();
    let account_mail = AccountMail::new(&settings);
    let archive = archive
        .with_mail_tokens(Arc::clone(&settings.mail_tokens))
        .with_secret_key(settings.secret_key.expose())
        .with_provider_groups(
            settings.sign_in.sync_groups && !settings.sign_in.providers.is_empty(),
        )
        .with_confirmation(account_mail.needs_confirmation());
    let trash = settings.trash.take();
    let installation = &mut settings.installation;
    let folders = std::mem::take(&mut installation.folders);
    let (queue, fetches_mails) = (installation.queue.take(), installation.fetches_mails);
    let jobs = settings.jobs.clone();
    let watch = SystemWatch::new(imports.clone(), queue, jobs, fetches_mails, folders);
    Arc::new(State {
        watch,
        account_mail,
        mailboxes: settings.mailboxes.clone(),
        mail_tests: MailTests::new(),
        releases: resources::releases::Releases::new(settings.release_page.take()),
        downloads: Downloads::new(),
        trash: trash
            .unwrap_or_else(|| Trash::new(archive.clone(), imports.media().clone(), None, None)),
        addresses: Addresses::new(&settings.proxy),
        cookies: Cookies::new(&settings.proxy),
        web: Web::new(settings.web.take(), &settings),
        compression_places: Arc::new(tokio::sync::Semaphore::new(2)),
        token_limit: Limit::new(settings.sign_in.token_rate),
        sign_in_limit: Limit::new(sign_in::ATTEMPTS),
        code_limit: Limit::new(sign_in::ATTEMPTS),
        share_limit: Limit::new(share::WRONG_ADDRESSES),
        archive,
        media: imports.media().clone(),
        requests: requests.clone(),
        imports,
        settings,
    })
}

fn router_for(state: &Arc<State>) -> Router {
    let archive = state.archive.clone();
    let checks = Arc::new(OneAtATime::new());
    let (for_logo, for_web) = (Arc::clone(state), Arc::clone(state));
    let (for_old, for_live) = (Arc::clone(state), Arc::clone(state));
    let for_manifest = Arc::clone(state);
    let logo = move |request: Request| {
        let state = Arc::clone(&for_logo);
        async move { web::logo(&state, request).await }
    };
    let manifest = async move || home_screen::manifest(&for_manifest).await;
    let address = format!("{}/logo/", state.base());
    let to_logo = async move || redirect(&address);
    let others = move |request: Request| async move { web::answer(&for_web, request).await };
    let live = move |request: Request| live::answer(Arc::clone(&for_live), request);
    let old = async move |path, request| match from_old_address(for_old.base(), &path) {
        Some(new) => new,
        None => web::answer(&for_old, request).await,
    };
    let server = Router::new()
        .route(
            "/healthz",
            get(move || health(archive.clone(), Arc::clone(&checks))),
        )
        .route("/logo/", get(logo.clone()))
        .route("/logo/{*name}", get(logo))
        .route("/logo", get(to_logo))
        .route("/favicon.ico", get(web::icon))
        .route("/manifest.webmanifest", get(manifest))
        .route(live::PATH, any(live))
        .route("/fetch/{name}/{id}", get(old))
        .merge(sign_in::router(state))
        .merge(headless::router(state))
        .merge(provider::router(state))
        .merge(second_step::router(state))
        .merge(account_pages::router(state))
        .merge(sign_up::router(state))
        .merge(new_password::router(state))
        .merge(share::router(state))
        .merge(resources::router(Arc::clone(state)))
        .fallback(any(others));
    let server = account_mail::notice::around(server, state);
    let server = remote::around(server, state);
    front::around(state.requests.around(server), Arc::clone(state))
}

/// Tells a container or a load balancer whether the server can do its work.
/// The reason for a failure is in the log, not in the answer.
async fn health(archive: Archive, checks: Arc<OneAtATime<bool>>) -> Response {
    if checks.result(|| is_healthy(archive)).await {
        return Json(json!({ "status": "ok" })).into_response();
    }
    let answer = Json(json!({ "status": "unavailable" }));
    (StatusCode::SERVICE_UNAVAILABLE, answer).into_response()
}

async fn is_healthy(archive: Archive) -> bool {
    // This drops a statement, which other code must not do. But it changes
    // nothing, and the pool checks the connection before somebody else gets it.
    let failure = match tokio::time::timeout(HEALTH_TIMEOUT, archive.ping()).await {
        Ok(Ok(())) => return true,
        Ok(Err(error)) => format!("{error:?}"),
        Err(_) => format!("no answer within {HEALTH_TIMEOUT:?}"),
    };
    tracing::error!(failure, "the database is not available");
    false
}

/// Work that runs only once at the same time. Whoever wants it meanwhile gets
/// the same result. The health check goes before all requests, and strangers can
/// ask for it, so a crowd of them must not cost more than one connection.
#[derive(Debug)]
struct OneAtATime<T: Clone>(Mutex<Option<WeakShared<BoxFuture<'static, T>>>>);

impl<T: Clone> OneAtATime<T> {
    fn new() -> Self {
        Self(Mutex::new(None))
    }

    /// The work goes on as long as somebody waits for its result.
    async fn result<F>(&self, start: impl FnOnce() -> F) -> T
    where
        F: Future<Output = T> + Send + 'static,
    {
        let work = {
            let mut current = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let running = current.as_ref().and_then(WeakShared::upgrade);
            running
                .filter(|work| work.peek().is_none())
                .unwrap_or_else(|| {
                    let work = start().boxed().shared();
                    *current = work.downgrade();
                    work
                })
        };
        work.await
    }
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
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::body::Body;
    use axum::http::Request;
    use depaper_core::ImportSettings;
    use depaper_database::{Database, DatabaseSettings};
    use depaper_processing::{Processing, Programs, ThumbnailSettings};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::password::random_password;
    use super::*;

    fn settings() -> Settings {
        let loaded =
            depaper_config::load([("PAPERLESS_SECRET_KEY".into(), random_password().into())]);
        Settings::new(&loaded.settings.unwrap()).unwrap()
    }

    fn imports(database: Database, folder: &Path) -> Imports {
        let media = folder.join("media");
        std::fs::create_dir_all(&media).unwrap();
        let import_settings = ImportSettings {
            processing: depaper_processing::Settings::default(),
            arguments: depaper_processing::UserArguments::default(),
            remote_ocr: Default::default(),
            allows_internal_model_servers: true,
            time_zone: TimeZone::UTC,
            deletes_duplicates: false,
            scripts: None,
            largest_upload: None,
            thumbnails: ThumbnailSettings::default(),
            takes_office_files: true,
            mail_layout: depaper_processing::MailLayout::default(),
            printed_dates: depaper_core::PrintedDates::default(),
            names: depaper_core::FileNames::default(),
            expression_time: Duration::from_millis(100),
            apart: Arc::default(),
            old_files: None,
        };
        let processing = Processing::new(Programs::find(), depaper_processing::Limits::default());
        let media = MediaStore::open(&media).unwrap();
        let archive = Archive::new(database);
        Imports::new(archive, media, folder, processing, import_settings).unwrap()
    }

    async fn health_of(database: Database, folder: &Path) -> (StatusCode, String) {
        let request = Request::get("/healthz").header("host", "localhost");
        let request = request.body(Body::empty()).unwrap();
        let router = router(imports(database, folder), settings());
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
            health_of(database.clone(), directory.path()).await,
            (StatusCode::OK, r#"{"status":"ok"}"#.into())
        );
        database.close().await;
        let expected = (
            StatusCode::SERVICE_UNAVAILABLE,
            r#"{"status":"unavailable"}"#.into(),
        );
        assert_eq!(health_of(database, directory.path()).await, expected);
    }

    #[tokio::test(start_paused = true)]
    async fn a_crowd_shares_one_health_check() {
        let (checks, count) = (OneAtATime::new(), Arc::new(AtomicUsize::new(0)));
        let check = || {
            let count = Arc::clone(&count);
            async move {
                tokio::time::sleep(Duration::from_secs(1)).await;
                count.fetch_add(1, Ordering::Relaxed) + 1
            }
        };
        // The first one goes away, and the others still get the result.
        let first = tokio::time::timeout(Duration::from_millis(500), checks.result(check));
        let others = futures_util::future::join_all((0..50).map(|_| checks.result(check)));
        let (first, others) = tokio::join!(first, others);
        assert!(first.is_err());
        assert_eq!(others, [1; 50]);
        // A result is not for those who ask later, also while somebody has not
        // taken it yet.
        assert_eq!(checks.result(check).await, 2);
        let mut slow = Box::pin(checks.result(check));
        assert!(futures_util::poll!(&mut slow).is_pending());
        assert_eq!(checks.result(check).await, 3);
        assert_eq!(checks.result(check).await, 4);
        assert_eq!(slow.await, 3);
    }

    #[tokio::test]
    async fn a_database_connection_in_use_does_not_delay_the_end() {
        let directory = tempfile::tempdir().unwrap();
        let database = DatabaseSettings::sqlite(directory.path().join("depaper.sqlite3"));
        let database = Database::connect(&database).await.unwrap();
        let _in_use = database.connection().await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let imports = imports(database.clone(), directory.path());
        let work = async |_| ();
        let end = serve(listener, imports, settings(), work, std::future::ready(()));
        // Docker kills a container after ten seconds.
        tokio::time::timeout(Duration::from_secs(9), end)
            .await
            .expect("the server waits for the connection");
        let closed = database.connection().await;
        assert!(closed.is_err(), "the server did not close the database");
    }
}
