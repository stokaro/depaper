//! The links that show a file to people without an account. `crate::share` has
//! their public addresses.

use axum::Json;
use depaper_core::{
    Action, Kind, LinkDetails, LinkState, LinkTime, LinkedFile, Object, Order, Right, ShareLink,
    ShareLinkInput,
};
use schemars::JsonSchema;
use serde::Serialize;

use crate::api::{
    Body, Call, Created, Deleted, Endpoint, Failure, Fields, Filters, Input, Parameter, Permission,
    Query, Resource, Shown, Target, moment_names, readable,
};

/// An addition of Depaper, see `docs/api-resources.md`.
const DETAILS: &str = "link_details";

pub(super) const FILE_VERSIONS: [(&str, LinkedFile); 2] = [
    ("archive", LinkedFile::Archive),
    ("original", LinkedFile::Original),
];

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "ShareLink")]
pub(crate) struct ShareLinkJson {
    id: i64,
    #[schemars(extend("format" = "date-time"))]
    created: String,
    /// Null for a link without an end
    #[schemars(extend("format" = "date-time"))]
    expiration: Option<String>,
    /// The last part of the public address, which is `/share/<slug>`
    slug: String,
    /// The ID of the document, or of the version that the link always sends
    document: i64,
    /// Empty if you cannot see the document
    document_title: String,
    /// `archive` or `original`
    file_version: String,
    /// Only with the parameter `link_details`. Only Depaper has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "DetailsJson")]
    link_details: Option<DetailsJson>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "ShareLinkDetails")]
pub(super) struct DetailsJson {
    /// `works`, `expired`, `creator_without_right`, or `file_missing` for one document,
    /// and `waiting` or `failed` for the ZIP file of a bundle. With
    /// `creator_without_right`, the account of the creator is gone or inactive, or it
    /// cannot open a document anymore.
    state: &'static str,
    /// Null if the account is gone, or if you may not see it
    creator: Option<CreatorJson>,
    /// Whether you may delete the link
    can_be_deleted: bool,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "ShareLinkCreator")]
struct CreatorJson {
    id: i64,
    username: String,
}

impl DetailsJson {
    pub fn new(details: LinkDetails) -> Self {
        let creator = details.creator;
        Self {
            state: match details.state {
                LinkState::Works => "works",
                LinkState::Expired => "expired",
                LinkState::CreatorWithoutRight => "creator_without_right",
                LinkState::FileMissing => "file_missing",
                LinkState::Waiting => "waiting",
                LinkState::Failed => "failed",
            },
            creator: creator.map(|(id, username)| CreatorJson { id, username }),
            can_be_deleted: details.can_be_deleted,
        }
    }
}

impl Resource for ShareLink {
    const PATHS: [&'static str; 2] = ["share_links/", "share_links/{id}/"];
    type Json = ShareLinkJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[
        ("created", Self::BY_CREATION),
        ("expiration", Self::BY_END),
        ("document__title", Self::BY_TITLE),
    ];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[];

    fn json(self, call: &Call) -> Result<ShareLinkJson, Failure> {
        Ok(ShareLinkJson {
            id: self.id(),
            created: call.local_time(self.created_at),
            expiration: self.expires_at().map(|end| call.local_time(end)),
            document: self.file(),
            file_version: self.file_version().to_owned(),
            slug: self.slug,
            document_title: self.document_title,
            link_details: self.details.map(DetailsJson::new),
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
    }

    fn details(query: &Query, _: Target) -> Result<bool, Failure> {
        Ok(query.is_on(DETAILS))
    }

    fn parameters(_: Target) -> Vec<Parameter> {
        vec![details_parameter()]
    }
}

fn details_parameter() -> Parameter {
    let text = "Adds `link_details`: who made the link, whether it works now, and whether you may \
                delete it. Only Depaper has it.";
    Parameter::boolean(DETAILS, text)
}

pub(super) fn endpoints() -> [Endpoint<Call>; 3] {
    let [list, one] = readable::<ShareLink>();
    let list = list.post("create", create).may_change(Box::new(|call| {
        Box::pin(async move { Ok(call.actor.may(Right::To(Action::Add, Kind::ShareLink))) })
    }));
    let one = one.delete("destroy", delete);
    let permission = Permission::Always(Right::To(Action::View, Kind::ShareLink));
    let of_document = Endpoint::new("documents/{id}/share_links/", permission)
        .get("list", of_document)
        .parameters(vec![details_parameter()]);
    [list, one, of_document]
}

async fn create(
    call: Call,
    body: Body<ShareLinkInput>,
) -> Result<Created<Shown<ShareLink>>, Failure> {
    let input = body.read(&call.request).await?;
    let archive = &call.request.state.archive;
    let link = archive.create_share_link(&call.actor, &input).await?;
    Shown::new(link, &call).map(Created)
}

async fn delete(call: Call) -> Result<Deleted, Failure> {
    let id = call.request.id()?;
    let archive = &call.request.state.archive;
    archive.delete_share_link(&call.actor, id).await?;
    Ok(Deleted)
}

/// The links of all users that have not ended. In place of pages, the answer has
/// all of them.
async fn of_document(call: Call) -> Result<Json<Vec<Shown<ShareLink>>>, Failure> {
    let id = call.request.id()?;
    let archive = &call.request.state.archive;
    let with_details = call.request.query.is_on(DETAILS);
    let links = archive.share_links_of(&call.actor, id, with_details);
    let links = links.await?.into_iter();
    let links = links.map(|link| Shown::new(link, &call));
    links.collect::<Result<_, _>>().map(Json)
}

impl Input for ShareLinkInput {
    fn name() -> String {
        "ShareLinkCreate".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let file = fields
            .field("document")
            .required()
            .about("The ID of a document, or of a version that the link always sends")
            .id();
        let linked = fields.field("file_version").word(&FILE_VERSIONS);
        let end = fields.field("expiration").time_or_null();
        Self {
            file: file.unwrap_or_default(),
            linked: linked.unwrap_or_default(),
            expires_at: end.flatten(),
        }
    }
}
