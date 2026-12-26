use axum::Json;
use depaper_core::{Action, Kind, Order, Right, StoragePath, StoragePathInput};
use schemars::JsonSchema;
use serde::Serialize;

use super::label::{self, LabelJson, NAME_FILTERS};
use crate::api::{
    Body, Call, EditableResource, Endpoint, Failure, Fields, Filters, Input, Permission, Resource,
};

/// The parameters to search in the template.
const PATH_FILTERS: [&str; 4] = [
    "path__istartswith",
    "path__iendswith",
    "path__icontains",
    "path__iexact",
];

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "StoragePath")]
pub(crate) struct StoragePathJson {
    #[serde(flatten)]
    label: LabelJson,
    /// The template of the file name
    path: String,
    /// Missing in the answer to a creation.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "i64")]
    document_count: Option<i64>,
}

/// The most characters of a template.
const LONGEST_TEMPLATE: usize = 16_384;

struct TemplateInput {
    path: String,
    document: i64,
}

/// The test of a template, before somebody saves it.
pub(super) fn endpoint() -> Endpoint<Call> {
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    Endpoint::new("storage_paths/test/", permission).post("create", test)
}

/// The name that the first file of the document would get from the template. It
/// is `null` for a template with a mistake, and empty if the file would keep its
/// default name.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "StoragePathTestResult")]
struct TemplateResult(Option<String>);

async fn test(call: Call, body: Body<TemplateInput>) -> Result<Json<TemplateResult>, Failure> {
    let input = body.read(&call.request).await?;
    let imports = &call.request.state.imports;
    let name = imports.try_file_name(&call.actor, &input.path, input.document);
    Ok(Json(TemplateResult(name.await?)))
}

impl Input for TemplateInput {
    fn name() -> String {
        "StoragePathTest".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let path = fields
            .field("path")
            .about("A template for the names of files.");
        let path = path.required().text(LONGEST_TEMPLATE);
        let document = fields.field("document").required().id();
        Self {
            path: path.unwrap_or_default(),
            document: document.unwrap_or_default(),
        }
    }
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

    fn json(self, call: &Call) -> Result<StoragePathJson, Failure> {
        Ok(StoragePathJson {
            label: self.label.into(),
            path: self.path,
            document_count: (!call.is_creation()).then_some(self.document_count),
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        filters.ids();
        filters.name(NAME_FILTERS, Self::with_name);
        filters.name(PATH_FILTERS, Self::with_path);
    }
}

impl EditableResource for StoragePath {
    fn input(fields: &mut Fields<'_>) -> StoragePathInput {
        let path = fields
            .field("path")
            .about("The template of the file name, below the folder of the documents.");
        StoragePathInput {
            path: path.required().text(LONGEST_TEMPLATE),
            label: label::input(fields),
        }
    }
}
