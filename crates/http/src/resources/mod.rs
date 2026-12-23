//! The paths of the API, one file for each resource.

mod correspondents;
mod document_types;
mod documents;
mod groups;
mod label;
mod tags;
mod token;
mod ui_settings;
mod users;

use std::sync::Arc;

use axum::Router;
use depaper_core::{Correspondent, DocumentType, Group, Tag, User};

use crate::State;
use crate::api::Api;

pub(crate) fn router(state: Arc<State>) -> Router {
    let [documents, document, root] = documents::endpoints();
    Api::new(state)
        .endpoint(token::endpoint())
        .endpoint(ui_settings::endpoint())
        .endpoint(documents)
        .endpoint(document)
        .endpoint(root)
        .resource::<Correspondent>()
        .resource::<DocumentType>()
        .resource::<Tag>()
        .resource::<Group>()
        .resource::<User>()
        .router()
}
