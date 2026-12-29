//! Delivers the built web interface, and the logo of the installation.
//! `web/README.md` lists what the interface expects from a server.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use axum::extract::Request;
use axum::http::header::{
    ACCEPT_ENCODING, ALLOW, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_ENCODING, CONTENT_TYPE,
    SET_COOKIE, VARY,
};
use axum::http::uri::PathAndQuery;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use depaper_core::Appearance;
use depaper_storage::Folder;
use serde_json::{Map, Value};

use crate::api::{Answer, Content, StoredFile, Use, Validators, blocking, disposition, mark_of};
use crate::pages::{self, server_problem};
use crate::random::random_text;
use crate::texts::{self, Text};
use crate::{State, api, authentication, redirect, sign_in};

const INDEX: &str = "index.html";
const BASE: &str = r#"<base href="/">"#;
const NONCE: &str = r#"<meta property="csp-nonce" content="">"#;
const COOKIE_PREFIX: &str = r#"<meta name="cookie-prefix" content="">"#;
const ROOT: &str = r#"<html lang="en">"#;
/// The browser draws an empty page in this mode, before it has any style.
const COLOR_SCHEME: &str = r#"<meta name="color-scheme" content="light dark" />"#;

/// Browsers keep these files for a year, because a changed file has another
/// name.
const ASSETS: &str = "assets/";

/// The folder with the built interface.
#[derive(Clone, Debug)]
pub struct WebFiles {
    index: String,
    /// The addresses below the folder, with a slash between the parts. Nothing
    /// outside of this list can be read.
    files: HashMap<String, PathBuf>,
}

impl WebFiles {
    /// Reads the list of the files. Later changes in the folder do not count.
    pub fn open(folder: &Path) -> io::Result<Self> {
        let index = std::fs::read_to_string(folder.join(INDEX))?;
        for place in [BASE, NONCE, COOKIE_PREFIX, ROOT, COLOR_SCHEME] {
            if index.matches(place).count() != 1 {
                let text = format!("{INDEX} does not have {place} exactly once");
                return Err(io::Error::new(io::ErrorKind::InvalidData, text));
            }
        }
        let mut files = HashMap::new();
        let mut folders = vec![(String::new(), folder.to_owned())];
        while let Some((address, folder)) = folders.pop() {
            for entry in std::fs::read_dir(folder)? {
                let entry = entry?;
                // The build has no other names.
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    folders.push((format!("{address}{name}/"), entry.path()));
                } else if kind.is_file() {
                    files.insert(format!("{address}{name}"), entry.path());
                } else {
                    // A link can lead out of the folder. Without its files, the
                    // interface would be an empty page.
                    let text = format!(
                        "{:?} is a link or a special file; put the files themselves into the \
                         folder",
                        entry.path()
                    );
                    return Err(io::Error::new(io::ErrorKind::InvalidData, text));
                }
            }
        }
        files.remove(INDEX);
        Ok(Self { index, files })
    }
}

/// The interface with the addresses of this installation.
#[derive(Debug)]
pub(crate) struct Web {
    files: Option<WebFiles>,
    /// `PAPERLESS_STATIC_URL` as a path of the server, without the base path.
    static_path: Option<String>,
}

impl Web {
    pub fn new(files: Option<WebFiles>, state: &crate::Settings) -> Self {
        let base = state.proxy.base_path.as_str();
        let static_url = state.proxy.static_url.as_deref().and_then(static_url);
        let files = files.map(|mut files| {
            let index = &files.index;
            let index = index.replace(BASE, &format!(r#"<base href="{base}/">"#));
            let prefix = &state.proxy.cookie_prefix;
            let prefix = format!(r#"<meta name="cookie-prefix" content="{prefix}">"#);
            let index = index.replace(COOKIE_PREFIX, &prefix);
            files.index = match &static_url {
                Some(url) => index.replace(&format!("\"./{ASSETS}"), &format!("\"{url}{ASSETS}")),
                None => index,
            };
            files
        });
        Self {
            files,
            static_path: static_url.map(|url| {
                let path = url.strip_prefix(base);
                path.filter(|path| path.starts_with('/'))
                    .unwrap_or(&url)
                    .to_owned()
            }),
        }
    }

    /// The start page with a new nonce, in the mode that the user has chosen.
    fn page(&self, mode: Option<Mode>) -> Response {
        let Some(files) = &self.files else {
            return texts::plain(StatusCode::NOT_FOUND, Text::InterfaceMissing);
        };
        let Some(nonce) = random_text() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let with_nonce = format!(r#"<meta property="csp-nonce" content="{nonce}">"#);
        let mut page = files.index.replace(NONCE, &with_nonce);
        if let Some(mode) = mode.map(Mode::name) {
            let root = format!(r#"<html lang="en" data-theme="{mode}">"#);
            let scheme = format!(r#"<meta name="color-scheme" content="{mode}" />"#);
            page = page.replace(ROOT, &root).replace(COLOR_SCHEME, &scheme);
            // One of the two colors for the bar of a phone counts now, whatever the system has.
            for one in [Mode::Light, Mode::Dark].map(Mode::name) {
                let counts = if one == mode { "all" } else { "not all" };
                let of_system = format!(r#"media="(prefers-color-scheme: {one})""#);
                page = page.replace(&of_system, &format!(r#"media="{counts}""#));
            }
        }
        pages::html(StatusCode::OK, &content_policy(&nonce), page)
    }

    /// The name of the file that the path means, if it can only be a file.
    pub(crate) fn file_name<'a>(&self, path: &'a str) -> Option<&'a str> {
        let is_known = |name: &str| {
            let files = self.files.as_ref();
            name.starts_with(ASSETS) || files.is_some_and(|files| files.files.contains_key(name))
        };
        // An address of the reference. A browser that finds the interface there
        // would take a page for a script.
        let in_static = path.strip_prefix("/static/");
        let in_own = self
            .static_path
            .as_deref()
            .and_then(|own| path.strip_prefix(own));
        in_own
            .or(in_static)
            .or(path.strip_prefix('/').filter(|name| is_known(name)))
    }
}

/// A user has chosen it, in place of the mode of the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Light,
    Dark,
}

impl Mode {
    /// Reads the preferences in the same way as the interface. Other clients
    /// store some switches as texts.
    fn chosen(preferences: &Map<String, Value>) -> Option<Self> {
        let is_on = |name: &str| match preferences.get("dark_mode")?.get(name)? {
            Value::Bool(is_on) => Some(*is_on),
            Value::String(text) => text.parse().ok(),
            _ => None,
        };
        if is_on("use_system").unwrap_or(true) {
            return None;
        }
        Some(match is_on("enabled") {
            Some(true) => Self::Dark,
            _ => Self::Light,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// The address goes into a page as it is.
fn static_url(url: &str) -> Option<String> {
    let is_plain = |one: char| one.is_ascii_alphanumeric() || "/-._~".contains(one);
    let is_path = url.starts_with('/') && !url.starts_with("//") && url.chars().all(is_plain);
    if !is_path {
        tracing::warn!(
            "PAPERLESS_STATIC_URL has no effect, because it is not a path such as \
             /paperless/static/; Depaper delivers the files itself"
        );
        return None;
    }
    let url = url.trim_end_matches('/');
    (!url.is_empty()).then(|| format!("{url}/"))
}

/// Nothing from another place and no inline script. React Aria adds one style
/// element and gives it the nonce. PDF.js decodes images with WebAssembly. A
/// frame shows a PDF in the viewer of the browser, if the user wants that.
fn content_policy(nonce: &str) -> String {
    format!(
        "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; \
         style-src 'self' 'nonce-{nonce}'; img-src 'self' blob: data:; font-src 'self' data:; \
         connect-src 'self'; manifest-src 'self'; frame-src 'self'; base-uri 'self'; \
         form-action 'self'; frame-ancestors 'self'"
    )
}

/// Answers every path that belongs to nothing else.
pub(crate) async fn answer(state: &State, request: Request) -> Response {
    let (method, headers) = (request.method(), request.headers());
    let is_reading = [Method::GET, Method::HEAD].contains(method);
    if let Some(name) = state.web.file_name(request.uri().path())
        && is_reading
    {
        return file(&state.web, name, headers, state.settings.compression).await;
    }
    let user = match authentication::session(state, headers).await {
        Ok(Some(user)) => user,
        Ok(None) => return to_sign_in(state, &request),
        Err(failure) => return server_problem(state, headers, failure),
    };
    let token = state.cookies.csrf_token(headers).map(str::to_owned);
    let Some(token) = token.or_else(random_text) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let methods = [(ALLOW, "GET, HEAD, OPTIONS")];
    let mut answer = match *method {
        _ if is_reading => {
            let preferences = state.archive.preferences(&user).await;
            // The interface asks again, and says what is wrong.
            let preferences = preferences.unwrap_or_else(|error| {
                tracing::error!(%error, "the mode of the page cannot be read");
                Map::new()
            });
            state.web.page(Mode::chosen(&preferences))
        }
        Method::OPTIONS => methods.into_response(),
        _ => {
            let page = [(CONTENT_TYPE, "text/html; charset=utf-8")];
            (StatusCode::METHOD_NOT_ALLOWED, methods, page).into_response()
        }
    };
    let headers = answer.headers_mut();
    api::add_versions(headers);
    // The page keeps private data on the screen. A browser that stores it would
    // show it again after the sign-out.
    let nowhere = HeaderValue::from_static("private, no-store");
    headers.insert(CACHE_CONTROL, nowhere);
    headers.append(SET_COOKIE, state.cookies.new_csrf_token(&token));
    answer
}

fn to_sign_in(state: &State, request: &Request) -> Response {
    let path = request.uri().path_and_query();
    let next = format!("{}{}", state.base(), path.map_or("/", PathAndQuery::as_str));
    let mut answer = redirect(&sign_in::address(state, &next));
    if state.cookies.session(request.headers()).is_some() {
        // The browser can forget a session that is over.
        let headers = answer.headers_mut();
        headers.append(SET_COOKIE, state.cookies.no_session());
    }
    answer
}

async fn file(web: &Web, name: &str, request: &HeaderMap, compression: bool) -> Response {
    let find = |name: &str| web.files.as_ref().and_then(|web| web.files.get(name));
    let Some(path) = find(name) else {
        return texts::plain(StatusCode::NOT_FOUND, Text::NoSuchFile);
    };
    // The build has a smaller copy of many static files. The sign-in
    // and application pages contain secrets and have no such copy.
    let copy = if compression {
        find(&format!("{name}.gz"))
    } else {
        None
    };
    let sent = copy.filter(|_| accepts_gzip(request));
    let content = match tokio::fs::read(sent.unwrap_or(path)).await {
        Ok(content) => content,
        Err(error) => {
            tracing::error!(%error, name, "a file of the web interface cannot be read");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let caching = match name.starts_with(ASSETS) {
        true => "public, max-age=31536000, immutable",
        false => "public, max-age=3600",
    };
    let headers = [(CONTENT_TYPE, content_type(name)), (CACHE_CONTROL, caching)];
    let mut answer = (headers, content).into_response();
    let headers = answer.headers_mut();
    if copy.is_some() {
        headers.append(VARY, HeaderValue::from_static("Accept-Encoding"));
    }
    if sent.is_some() {
        headers.insert(CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    }
    answer
}

pub(crate) fn accepts_gzip(headers: &HeaderMap) -> bool {
    let values = headers.get_all(ACCEPT_ENCODING).iter();
    let entries = values.flat_map(|value| value.to_str().unwrap_or_default().split(','));
    let entries: Vec<_> = entries
        .map(|entry| {
            let (name, weight) = entry.split_once(';').unwrap_or((entry, ""));
            let accepted = match weight.trim().split_once('=') {
                Some((key, value)) if key.trim().eq_ignore_ascii_case("q") => value
                    .trim()
                    .parse::<f32>()
                    .is_ok_and(|q| q > 0.0 && q <= 1.0),
                _ => weight.trim().is_empty(),
            };
            (name.trim(), accepted)
        })
        .collect();
    // The star means everything that has no entry of its own.
    let find = |wanted: &str| {
        let mut entries = entries.iter();
        let entry = entries.find(|(name, _)| name.eq_ignore_ascii_case(wanted));
        entry.map(|(_, is_accepted)| *is_accepted)
    };
    find("gzip").or_else(|| find("*")).unwrap_or(false)
}

fn content_type(name: &str) -> &'static str {
    let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
    match ending.to_ascii_lowercase().as_str() {
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "md" | "txt" => "text/plain; charset=utf-8",
        "wasm" => "application/wasm",
        "woff2" => "font/woff2",
        ending => image_type(ending).unwrap_or("application/octet-stream"),
    }
}

fn image_type(ending: &str) -> Option<&'static str> {
    Some(match ending.to_ascii_lowercase().as_str() {
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        _ => return None,
    })
}

/// The current logo under any name, because an old page can still have the name
/// of the last one. It is for everybody: the sign-in page shows it.
pub(crate) async fn logo(state: &State, request: Request) -> Response {
    let (method, headers) = (request.method(), request.headers());
    let missing = || texts::plain(StatusCode::NOT_FOUND, Text::NoSuchFile);
    let appearance = match state.archive.appearance().await {
        Ok(appearance) => appearance,
        Err(error) => return server_problem(state, headers, error.into()),
    };
    match logo_file(state, &appearance).await {
        Some(file) => file.answer(method, headers).into_response(),
        None => missing(),
    }
}

/// The file of the current logo, if it is there and is a picture.
pub(crate) async fn logo_file(state: &State, appearance: &Appearance) -> Option<StoredFile> {
    // An administrator can write any path into the setting.
    let path = state.logo(appearance.logo.as_deref())?;
    let name = path.trim_start_matches('/').strip_prefix("logo/")?;
    let media_type = image_type(name.rsplit_once('.')?.1)?;
    let (media, stored) = (state.media.clone(), name.to_owned());
    let opened = blocking(move || {
        let file = media.open_file(Folder::Logo, &stored).ok()?;
        let metadata = file.metadata().ok()?;
        Some((file, metadata))
    });
    let (file, metadata) = opened.await?;
    Some(StoredFile {
        mark: None,
        validators: Some(Validators::new(&mark_of("logo", &metadata), &metadata, 0)),
        content: Content::Open(file),
        metadata,
        media_type: media_type.into(),
        disposition: disposition(Use::Save, name),
    })
}

/// Browsers and other programs ask for this address without looking at a page.
pub(crate) async fn icon() -> Response {
    let headers = [
        (CONTENT_TYPE, "image/x-icon"),
        (CONTENT_DISPOSITION, "inline; filename=\"favicon.ico\""),
        (CACHE_CONTROL, "public, max-age=3600"),
    ];
    let content: &[u8] = include_bytes!("favicon.ico");
    (headers, content).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_mode_of_the_user_counts_only_in_place_of_the_system() {
        use Mode::{Dark, Light};
        for (stored, expected) in [
            (json!({}), None),
            (json!({ "dark_mode": null }), None),
            (json!({ "dark_mode": { "enabled": true } }), None),
            (
                json!({ "dark_mode": { "use_system": 0, "enabled": true } }),
                None,
            ),
            (json!({ "dark_mode": { "use_system": false } }), Some(Light)),
            (
                json!({ "dark_mode": { "use_system": false, "enabled": true } }),
                Some(Dark),
            ),
            (
                json!({ "dark_mode": { "use_system": "false", "enabled": "true" } }),
                Some(Dark),
            ),
            (
                json!({ "dark_mode": { "use_system": false, "enabled": "<b>" } }),
                Some(Light),
            ),
        ] {
            let preferences = stored.as_object().unwrap();
            assert_eq!(Mode::chosen(preferences), expected, "{stored}");
        }
    }

    #[test]
    fn a_client_says_whether_it_can_unpack_a_file() {
        let accepts = |values: &[&'static str]| {
            let values = values.iter().map(|value| HeaderValue::from_static(value));
            accepts_gzip(&values.map(|value| (ACCEPT_ENCODING, value)).collect())
        };
        for good in [
            &["gzip, deflate, br, zstd"][..],
            &["br;q=1.0, GZIP; q=0.5"],
            &["br", "gzip"],
            &["*"],
            &["*;q=0, gzip"],
            &["gzip;q=1.000"],
        ] {
            assert!(accepts(good), "{good:?}");
        }
        for wrong in [
            &[][..],
            &[""],
            &["br"],
            &["identity"],
            &["gzip;q=0"],
            &["gzip; q=0.000, *"],
            &["*;q=0"],
            &["gzipped"],
        ] {
            assert!(!accepts(wrong), "{wrong:?}");
        }
    }
}
