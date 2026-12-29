//! The release page is public. It gets neither an archive address nor a version
//! number from us. Filtering by the installed version happens here.

mod feed;
mod markup;

use axum::Json;
use schemars::JsonSchema;
use semver::Version;
use serde::Serialize;

use crate::api::{Call, Endpoint, Failure, Parameter, Permission, REFERENCE_VERSION};
use crate::texts::Text;

pub(crate) use feed::Releases;

const OWN: &str = env!("CARGO_PKG_VERSION");

#[derive(Serialize, JsonSchema)]
struct RemoteVersion {
    /// Tag of the latest public release, or 0.0.0 when unavailable.
    version: String,
    update_available: bool,
}

#[derive(Serialize, JsonSchema)]
struct ReleaseNotes {
    /// API compatibility version.
    version: &'static str,
    depaper_version: &'static str,
    releases: Vec<Release>,
    /// Depaper does not query the repository for a star count.
    stars: Option<u64>,
}

#[derive(Clone, Serialize, JsonSchema)]
struct Release {
    version: String,
    name: String,
    body_html: String,
    html_url: String,
    published_at: String,
}

pub(super) fn endpoints() -> [Endpoint<Call>; 2] {
    [
        Endpoint::new("remote_version/", Permission::SignedIn).get("retrieve", newest),
        Endpoint::new("release_notes/", Permission::SignedIn)
            .get("retrieve", notes)
            .parameters(vec![
                Parameter::text(
                    "until",
                    "Through this release. Defaults to the installed version",
                ),
                Parameter::text(
                    "since",
                    "After this release. Omit for only the release at until",
                ),
            ]),
    ]
}

fn version(text: &str) -> Option<Version> {
    let number = text.strip_prefix('v').unwrap_or(text);
    Version::parse(number).ok()
}

fn installed() -> Version {
    Version::parse(OWN).expect("Cargo validates the package version")
}

async fn newest(call: Call) -> Result<Json<RemoteVersion>, Failure> {
    let list = call.request.state.releases.latest().await;
    let newest = list.first();
    Ok(Json(RemoteVersion {
        update_available: newest
            .is_some_and(|item| item.number.cmp_precedence(&installed()).is_gt()),
        version: newest.map_or_else(|| "0.0.0".into(), |item| item.release.version.clone()),
    }))
}

async fn notes(call: Call) -> Result<Json<ReleaseNotes>, Failure> {
    let read = |key| {
        call.request
            .query
            .get(key)
            .map(|s| version(s).ok_or_else(|| Failure::invalid(key, Text::ReleaseVersion)))
            .transpose()
    };
    let until = read("until")?.unwrap_or_else(installed);
    let since = read("since")?;
    let list = call.request.state.releases.notes().await;
    let releases = list
        .iter()
        .filter(|item| {
            let at = item.number.cmp_precedence(&until);
            match &since {
                None => at.is_eq(),
                Some(start) => !at.is_gt() && item.number.cmp_precedence(start).is_gt(),
            }
        })
        .take(30)
        .map(|item| item.release.clone())
        .collect();
    Ok(Json(ReleaseNotes {
        version: REFERENCE_VERSION,
        depaper_version: OWN,
        releases,
        stars: None,
    }))
}
