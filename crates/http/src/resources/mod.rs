//! The paths of the API, one file for each resource.

mod document_types;
mod groups;
mod label;
mod token;
mod ui_settings;
mod users;

use std::sync::Arc;

use axum::Router;
use depaper_core::{DocumentType, Group, User};

use crate::State;
use crate::api::Api;

pub(crate) fn router(state: Arc<State>) -> Router {
    Api::new(state)
        .endpoint(token::endpoint())
        .endpoint(ui_settings::endpoint())
        .resource::<DocumentType>()
        .resource::<Group>()
        .resource::<User>()
        .router()
}
