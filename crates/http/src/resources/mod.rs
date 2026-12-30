//! The paths of the API, one file for each resource.

mod bulk_objects;
mod configuration;
mod correspondents;
mod custom_fields;
mod document_types;
pub(crate) mod documents;
mod groups;
mod label;
mod logs;
pub(crate) mod mail_accounts;
mod mail_rules;
mod ocr_preview;
mod ocr_templates;
mod processed_mails;
mod profile;
pub(crate) mod releases;
mod saved_views;
mod search;
mod second_factor;
mod share_link_bundles;
mod share_links;
mod statistics;
pub(crate) mod status;
mod storage_paths;
mod tags;
mod tasks;
mod token;
mod trash;
mod ui_settings;
mod upload;
mod users;
mod workflows;

use std::sync::Arc;

use axum::Router;
use depaper_core::{
    Correspondent, CustomField, DocumentType, Group, MailAccount, MailRule, OcrTemplate, SavedView,
    StoragePath, Tag, User, Workflow, WorkflowAction, WorkflowTrigger,
};

use crate::State;
use crate::api::Api;

pub(crate) fn router(state: Arc<State>) -> Router {
    let endpoints = documents::endpoints().into_iter();
    endpoints
        .chain(tasks::endpoints())
        .chain(search::endpoints())
        .chain(trash::restore_endpoints())
        .chain(second_factor::endpoints())
        .chain(profile::endpoints())
        .chain(releases::endpoints())
        .chain(configuration::endpoints())
        .chain(mail_accounts::endpoints())
        .chain(ocr_preview::endpoints())
        .chain(processed_mails::endpoints())
        .chain(upload::endpoints())
        .chain(share_links::endpoints())
        .chain(logs::endpoints())
        .chain(share_link_bundles::endpoints())
        .fold(Api::new(state), Api::endpoint)
        .endpoint(bulk_objects::endpoint())
        .endpoint(statistics::endpoint())
        .endpoint(status::endpoint())
        .endpoint(storage_paths::endpoint())
        .endpoint(token::endpoint())
        .endpoint(trash::endpoint())
        .endpoint(ui_settings::endpoint())
        .endpoint(ui_settings::first_visit())
        .endpoint(crate::mail_oauth::endpoint())
        .endpoint(workflows::preview_endpoint())
        .resource::<Correspondent>()
        .resource::<DocumentType>()
        .resource::<StoragePath>()
        .resource::<Tag>()
        .resource::<CustomField>()
        .resource::<SavedView>()
        .resource::<MailAccount>()
        .resource::<MailRule>()
        .resource::<OcrTemplate>()
        .resource::<Workflow>()
        .resource::<WorkflowTrigger>()
        .resource::<WorkflowAction>()
        .resource::<Group>()
        .resource::<User>()
        .router()
}
