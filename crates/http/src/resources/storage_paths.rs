use depaper_core::{Order, StoragePath};
use schemars::JsonSchema;
use serde::Serialize;

use super::label::{LabelJson, NAME_FILTERS};
use crate::api::{Call, Endpoint, Failure, Filters, Resource, readable};

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "StoragePath")]
pub(crate) struct StoragePathJson {
    #[serde(flatten)]
    label: LabelJson,
    /// The template of the file name
    path: String,
    document_count: i64,
}

/// Only `GET`. A change moves files, so it comes with #98.
pub(super) fn endpoints() -> [Endpoint<Call>; 2] {
    readable::<StoragePath>()
}

impl Resource for StoragePath {
    const PATHS: [&'static str; 2] = ["storage_paths/", "storage_paths/{id}/"];
    type Json = StoragePathJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[
        ("name", Self::BY_NAME),
        ("path", Self::BY_PATH),
        ("matching_algorithm", Self::BY_MATCH_ALGORITHM),
        ("match", Self::BY_MATCH_TEXT),
        ("document_count", Self::BY_DOCUMENT_COUNT),
    ];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_NAME];

    fn json(self, _: &Call) -> Result<StoragePathJson, Failure> {
        Ok(StoragePathJson {
            label: self.label.into(),
            path: self.path,
            document_count: self.document_count,
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        filters.ids();
        filters.name(NAME_FILTERS, Self::with_name);
    }
}
