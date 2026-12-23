//! The description of the API that the web interface is built with.

mod common;

use std::path::Path;

use common::{Server, TestDatabase};
use depaper_database::System;

/// The interface makes its types from this file, so its build needs no server.
/// A change of the API then shows in the interface as an error of the compiler.
const COPY: &str = "../../web/api/description.json";

/// Run this test with `DEPAPER_UPDATE_DESCRIPTION=1` to write the file, and then
/// `pnpm generate` in `web`.
#[tokio::test]
async fn the_interface_has_the_current_description() {
    let database = TestDatabase::create(System::Sqlite).await;
    let server = Server::with(database, &[]).await;
    let mut description = server.schema().clone();
    // A new release alone changes nothing for the interface.
    description["info"]["version"] = "0.0.0".into();
    let current = serde_json::to_string_pretty(&description).unwrap() + "\n";

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(COPY);
    if std::env::var_os("DEPAPER_UPDATE_DESCRIPTION").is_some() {
        std::fs::write(&path, current).unwrap();
        return;
    }
    let copy = std::fs::read_to_string(&path).unwrap_or_default();
    // The difference would be too long for the output.
    assert!(
        copy == current,
        "web/api/description.json is out of date. Run this test with \
         DEPAPER_UPDATE_DESCRIPTION=1, then `pnpm generate` in web."
    );
}
