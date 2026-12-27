//! What a phone or a computer needs to know to put the interface on its home
//! screen like an app.

use axum::Json;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use crate::State;

/// The color `--steel` of `tokens.css` on a light page.
const STEEL: &str = "#dfe5e9";

/// The manifest is for everybody, because a browser can ask for it without the
/// cookies. So it says no more than the page for the sign-in.
#[derive(Serialize)]
struct Manifest {
    name: String,
    short_name: String,
    start_url: String,
    scope: String,
    display: &'static str,
    background_color: &'static str,
    theme_color: &'static str,
    icons: Vec<Icon>,
}

#[derive(Serialize)]
struct Icon {
    src: String,
    sizes: &'static str,
    #[serde(rename = "type")]
    media_type: &'static str,
    /// A system cuts a `maskable` picture into its own form, for example into a
    /// circle.
    purpose: &'static str,
}

pub(crate) async fn manifest(state: &State) -> Response {
    let title = state.title().await;
    let start = format!("{}/", state.base());
    let icon = |name: &str, sizes, purpose| Icon {
        src: format!("{start}icons/{name}.png"),
        sizes,
        media_type: "image/png",
        purpose,
    };
    let manifest = Manifest {
        name: title.clone(),
        short_name: title,
        icons: vec![
            icon("192", "192x192", "any"),
            icon("512", "512x512", "any"),
            icon("round-512", "512x512", "maskable"),
        ],
        scope: start.clone(),
        start_url: start,
        display: "standalone",
        background_color: STEEL,
        theme_color: STEEL,
    };
    // An administrator can change the title at any time.
    let headers = [
        (CONTENT_TYPE, "application/manifest+json"),
        (CACHE_CONTROL, "no-cache"),
    ];
    (headers, Json(manifest)).into_response()
}
