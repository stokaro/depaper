//! Share links to several documents in one ZIP file. `crate::share` has their public
//! addresses.

use axum::Json;
use depaper_core::{
    Action, BundleInput, BundleStatus, Kind, LinkTime, LinkedFile, Object, Order, Right,
    ShareLinkBundle,
};
use schemars::JsonSchema;
use serde::Serialize;

use super::second_factor::Nothing;
use super::share_links::{DetailsJson, FILE_VERSIONS};
use crate::api::{
    Body, Call, Created, Deleted, Endpoint, Failure, Fields, Filters, Input, Parameter, Permission,
    Query, Resource, Shown, Target, moment_names, readable,
};

/// An addition of Depaper, see `docs/api-resources.md`.
const DETAILS: &str = "bundle_details";

/// More days than anybody lives, and a time that every program can write.
const MOST_DAYS: i64 = 1_000_000;

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "ShareLinkBundle")]
pub(crate) struct BundleJson {
    id: i64,
    #[schemars(extend("format" = "date-time"))]
    created: String,
    /// Null for a link without an end
    #[schemars(extend("format" = "date-time"))]
    expiration: Option<String>,
    /// The last part of the public address, which is `/share/<slug>`
    slug: String,
    /// `archive` or `original`
    file_version: String,
    /// `pending`, `processing`, `ready` or `failed`
    status: &'static str,
    /// Null until the ZIP file is there
    size_bytes: Option<i64>,
    #[schemars(extend("format" = "date-time"))]
    built_at: Option<String>,
    /// Why there is no ZIP file
    last_error: Option<ErrorJson>,
    /// The IDs of the documents, or of the versions that the bundle always has. Those in
    /// the trash are not in the list.
    documents: Vec<i64>,
    document_count: usize,
    /// Only with the parameter `bundle_details`. Only Depaper has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "DetailsJson")]
    bundle_details: Option<DetailsJson>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "ShareLinkBundleError")]
struct ErrorJson {
    bundle_id: Option<i64>,
    /// `FileMissing`, `Interrupted`, `NoDocuments`, `PackingError`, `PermissionDenied`,
    /// `StorageError`, `StorageFull` or `DatabaseError`. A bundle of an old installation
    /// can have another one.
    exception_type: Option<String>,
    /// In English
    message: Option<String>,
    timestamp: Option<String>,
}

impl Resource for ShareLinkBundle {
    const PATHS: [&'static str; 2] = ["share_link_bundles/", "share_link_bundles/{id}/"];
    type Json = BundleJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[
        ("created", Self::BY_CREATION),
        ("expiration", Self::BY_END),
        ("status", Self::BY_STATUS),
    ];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[];

    fn json(self, call: &Call) -> Result<BundleJson, Failure> {
        let text = |value: &serde_json::Value| value.as_str().map(Into::into);
        Ok(BundleJson {
            id: self.id(),
            created: call.local_time(self.created_at),
            expiration: self.expires_at.map(|end| call.local_time(end)),
            file_version: self.file_version().to_owned(),
            status: self.status.name(),
            size_bytes: self.size_bytes,
            built_at: self.built_at.map(|time| call.local_time(time)),
            last_error: self.last_error().map(|error| ErrorJson {
                bundle_id: error["bundle_id"].as_i64(),
                exception_type: text(&error["exception_type"]),
                message: text(&error["message"]),
                timestamp: text(&error["timestamp"]),
            }),
            document_count: self.document_count,
            documents: self.documents,
            slug: self.slug,
            bundle_details: self.details.map(DetailsJson::new),
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        for (what, names, time) in [
            ("creation", moment_names!("created"), LinkTime::Creation),
            ("end", moment_names!("expiration"), LinkTime::End),
        ] {
            let at_part = |part, value, offsets| Self::at_part(time, part, value, offsets);
            filters.moment(what, names, |limits| Self::at(time, limits), at_part);
        }
        let status = BundleStatus::ALL.map(|status| (status.name(), status));
        let text = "What the server has done for the ZIP file";
        filters.choices("status", text, &status, false, Self::with_status);
        let text = "Bundles with one of these documents, with commas";
        filters.numbers("documents", text, Self::with_documents);
    }

    fn details(query: &Query, _: Target) -> Result<bool, Failure> {
        Ok(query.is_on(DETAILS))
    }

    fn parameters(_: Target) -> Vec<Parameter> {
        let text = "Adds `bundle_details`: who made the link, whether it works now, and whether \
                    you may delete it. Only Depaper has it.";
        vec![Parameter::boolean(DETAILS, text)]
    }
}

pub(super) fn endpoints() -> [Endpoint<Call>; 3] {
    let [list, one] = readable::<ShareLinkBundle>();
    let list = list.post("create", create).may_change(Box::new(|call| {
        let right = Right::To(Action::Add, Kind::ShareLinkBundle);
        Box::pin(async move { Ok(call.actor.may(right)) })
    }));
    let one = one.delete("destroy", delete);
    let permission = Permission::ByMethod(Kind::ShareLinkBundle);
    let rebuild =
        Endpoint::new("share_link_bundles/{id}/rebuild/", permission).post("rebuild_create", pack);
    [list, one, rebuild]
}

async fn create(
    call: Call,
    body: Body<BundleInput>,
) -> Result<Created<Shown<ShareLinkBundle>>, Failure> {
    let input = body.read(&call.request).await?;
    let archive = &call.request.state.archive;
    let created = archive.create_share_link_bundle(&call.actor, &input).await;
    Shown::new(created?, &call).map(Created)
}

/// Packs the documents again.
async fn pack(call: Call, _: Body<Nothing>) -> Result<Json<Shown<ShareLinkBundle>>, Failure> {
    let id = call.request.id()?;
    let state = &call.request.state;
    let ordered = state.archive.pack_share_link_bundle(&call.actor, id);
    let ordered = ordered.await?;
    state.trash.remove_bundle_files().await;
    Shown::new(ordered, &call).map(Json)
}

async fn delete(call: Call) -> Result<Deleted, Failure> {
    let id = call.request.id()?;
    let state = &call.request.state;
    let deleted = state.archive.delete_share_link_bundle(&call.actor, id);
    deleted.await?;
    state.trash.remove_bundle_files().await;
    Ok(Deleted)
}

impl Input for BundleInput {
    fn name() -> String {
        "ShareLinkBundleCreate".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let files = fields
            .field("document_ids")
            .required()
            .about("The IDs of documents, or of versions that the bundle always has")
            .ids();
        let linked = fields.field("file_version").word(&FILE_VERSIONS);
        let days = fields
            .field("expiration_days")
            .about("The link ends after these days. Without it, it has no end.")
            .number_or_null(1..=MOST_DAYS);
        Self {
            files: files.unwrap_or_default(),
            linked: linked.unwrap_or(LinkedFile::Archive),
            days: days.flatten(),
        }
    }
}
