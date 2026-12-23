//! What all resources have in common: lists with pages, single objects, and
//! their changes. `docs/api-resources.md` explains how to add one.

use std::borrow::Cow;
use std::marker::PhantomData;

use axum::Json;
use axum::http::Method;
use depaper_core::{
    Action, Error, Found, Grants, GrantsInput, Holders, HoldersInput, Object, Order, Page, Right,
    Selection, SharingInput, Written,
};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Serialize, Serializer};
use serde_json::{Value, json};

use super::endpoint::{Created, Deleted, Endpoint, Permission};
use super::fields::Fields;
use super::filters::{Filters, Parameter};
use super::request::{Body, Call, Input};
use super::{Failure, Query, Version};

const PAGE_SIZE: u64 = 25;
const LARGEST_PAGE: u64 = 100_000;

/// How the API shows one kind of objects. The rules and the permissions are in
/// `Object`, and nothing here can go around them.
pub(crate) trait Resource: Object {
    /// The paths of the list and of one object. The second one is the first
    /// one with `{id}/`.
    const PATHS: [&'static str; 2];

    /// What a client gets, without `owner`, `user_can_change` and
    /// `permissions`. They come by themselves if the objects have an owner. The
    /// name of the type is the name in the schema.
    type Json: Serialize + JsonSchema;

    /// The names for the parameter `ordering`.
    const ORDERS: &'static [(&'static str, Order<Self>)];

    /// The order without that parameter.
    const DEFAULT_ORDER: Order<Self>;

    fn json(self, call: &Call) -> Self::Json;

    /// Reads what a client can change, without `owner` and `set_permissions`.
    fn input(fields: &mut Fields<'_>) -> Self::Input;

    fn filters(filters: &mut Filters<'_, Self>);
}

/// The paths of a resource with all of their methods.
pub(super) fn endpoints<T: Resource>() -> [Endpoint<Call>; 2] {
    let permission = Permission::ByMethod(T::KIND);
    let list = Endpoint::new(T::PATHS[0], permission)
        .get("list", list::<T>)
        .parameters(list_parameters::<T>())
        .post("create", create::<T>)
        .may_change(Box::new(|call| {
            Box::pin(async move { Ok(call.actor.may(Right::To(Action::Add, T::KIND))) })
        }));
    let one = Endpoint::new(T::PATHS[1], permission)
        .get("retrieve", retrieve::<T>)
        .parameters(match T::KIND.has_owner() {
            true => vec![full_permissions()],
            false => Vec::new(),
        })
        .put("update", update::<T>)
        .patch("partial_update", update::<T>)
        .delete("destroy", destroy::<T>)
        .may_change(Box::new(|call| Box::pin(may_change::<T>(call))));
    [list, one]
}

async fn list<T: Resource>(call: Call) -> Result<Json<PageOf<T>>, Failure> {
    let query = &call.request.query;
    let page_size = query
        .get("page_size")
        .and_then(|size| size.trim().parse().ok());
    let selection = Selection {
        filters: Filters::read(query, T::filters)?,
        order: order(query),
        page: page(query)?,
        page_size: match page_size {
            None | Some(0) => PAGE_SIZE,
            Some(size) => Ord::min(size, LARGEST_PAGE),
        },
        with_all_ids: call.request.version < Version::V10,
        with_grants: query.is_on("full_perms"),
    };
    let archive = &call.request.state.archive;
    let list = archive.list(&call.actor, selection).await?;
    let has = |page: u64| (1..=list.last_page).contains(&page);
    let link = |page: u64| match has(page) {
        true => link(&call, page).map(Some),
        false => Ok(None),
    };
    Ok(Json(PageOf {
        count: list.count,
        next: link(list.page + 1)?,
        previous: link(list.page - 1)?,
        all: list.all_ids,
        results: list
            .objects
            .into_iter()
            .map(|found| Shown::new(found, &call))
            .collect::<Result<_, _>>()?,
    }))
}

async fn retrieve<T: Resource>(call: Call) -> Result<Json<Shown<T>>, Failure> {
    let id = call.request.id()?;
    let with_grants = call.request.query.is_on("full_perms");
    let archive = &call.request.state.archive;
    let found = archive.get::<T>(&call.actor, id, with_grants).await?;
    Shown::new(found, &call).map(Json)
}

async fn create<T: Resource>(
    call: Call,
    body: Body<ResourceInput<T>>,
) -> Result<Created<Changed<T>>, Failure> {
    let input = body.read(&call.request).await?;
    let archive = &call.request.state.archive;
    let written = archive.create::<T>(&call.actor, input.input, input.sharing);
    Changed::new(written.await?, &call).map(Created)
}

async fn update<T: Resource>(
    call: Call,
    body: Body<ResourceInput<T>>,
) -> Result<Json<Changed<T>>, Failure> {
    let id = call.request.id()?;
    let archive = &call.request.state.archive;
    let opened = archive.open::<T>(&call.actor, id).await?;
    let mut input = body.read(&call.request).await?;
    // Other fields that are missing keep their value.
    if call.request.parts.method == Method::PUT {
        input.sharing.owner.get_or_insert(None);
    }
    let with_grants = call.request.query.is_on("full_perms");
    let written = opened.save(input.input, input.sharing, with_grants).await?;
    Changed::new(written, &call).map(Json)
}

async fn destroy<T: Resource>(call: Call) -> Result<Deleted, Failure> {
    let id = call.request.id()?;
    call.request
        .state
        .archive
        .delete::<T>(&call.actor, id)
        .await?;
    Ok(Deleted)
}

/// A missing object is not an error here, and looks like one that the actor
/// cannot change.
async fn may_change<T: Resource>(call: Call) -> Result<bool, Failure> {
    let Ok(id) = call.request.id() else {
        return Ok(false);
    };
    match call.request.state.archive.open::<T>(&call.actor, id).await {
        Ok(_) => Ok(true),
        Err(Error::NotFound | Error::Forbidden(_)) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn page(query: &Query) -> Result<Page, Failure> {
    match query.get("page").map(str::trim) {
        None | Some("") => Ok(Page::Number(1)),
        Some("last") => Ok(Page::Last),
        Some(page) => page
            .parse()
            .map(Page::Number)
            .map_err(|_| Failure::not_found()),
    }
}

fn order<T: Resource>(query: &Query) -> Vec<Order<T>> {
    let names = query.get("ordering").unwrap_or_default().split(',');
    let orders = names.filter_map(|name| {
        let name = name.trim();
        let (name, is_descending) = match name.strip_prefix('-') {
            Some(name) => (name, true),
            None => (name, false),
        };
        let (_, order) = T::ORDERS.iter().find(|(known, _)| *known == name)?;
        Some(match is_descending {
            true => order.descending(),
            false => *order,
        })
    });
    let orders: Vec<_> = orders.collect();
    match orders.is_empty() {
        true => vec![T::DEFAULT_ORDER],
        false => orders,
    }
}

/// The address of another page of the same list, with all parameters.
fn link(call: &Call, page: u64) -> Result<String, Failure> {
    let mut pairs = call.request.query.0.clone();
    pairs.retain(|(name, _)| name != "page");
    if page > 1 {
        pairs.push(("page".into(), page.to_string()));
    }
    // The same list has the same link, whatever order a client uses.
    pairs.sort_by(|(one, _), (other, _)| one.cmp(other));
    let address = format!(
        "{}{}",
        call.request.origin()?,
        call.request.parts.uri.path()
    );
    if pairs.is_empty() {
        return Ok(address);
    }
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish();
    Ok(format!("{address}?{query}"))
}

fn full_permissions() -> Parameter {
    let text = "Shows `permissions` in place of `user_can_change`";
    Parameter::boolean("full_perms", text)
}

fn list_parameters<T: Resource>() -> Vec<Parameter> {
    let orders: Vec<_> = T::ORDERS.iter().map(|(name, _)| *name).collect();
    let orders = format!(
        "One or more of {}, with commas. A minus in front reverses the order.",
        orders.join(", ")
    );
    let mut parameters = vec![
        Parameter::text("page", "A number from 1, or `last`"),
        Parameter::number("page_size", "Objects on one page, 25 without it"),
        Parameter::text("ordering", orders),
    ];
    if T::KIND.has_owner() {
        parameters.push(full_permissions());
    }
    parameters.extend(Filters::<T>::describe(T::filters));
    parameters
}

/// A page of a list.
#[derive(Serialize)]
#[serde(bound = "")]
struct PageOf<T> {
    count: u64,
    next: Option<String>,
    previous: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    all: Option<Vec<i64>>,
    results: Vec<Shown<T>>,
}

impl<T: Resource> JsonSchema for PageOf<T> {
    fn schema_name() -> Cow<'static, str> {
        format!("Paginated{}List", T::Json::schema_name()).into()
    }

    fn json_schema(schemas: &mut SchemaGenerator) -> Schema {
        let link = json!({ "type": "string", "format": "uri", "nullable": true });
        let result = schemas.subschema_for::<Shown<T>>().to_value();
        object_schema(json!({
            "type": "object",
            "required": ["count", "next", "previous", "results"],
            "properties": {
                "count": { "type": "integer" },
                "next": link,
                "previous": link,
                "all": {
                    "type": "array",
                    "items": { "type": "integer" },
                    "description": "The IDs of all pages, in version 9 only",
                },
                "results": { "type": "array", "items": result },
            },
        }))
    }
}

/// An object as the client gets it.
struct Shown<T> {
    json: Value,
    object: PhantomData<fn() -> T>,
}

impl<T: Resource> Shown<T> {
    fn new(found: Found<T>, call: &Call) -> Result<Self, Failure> {
        let mut json = serde_json::to_value(found.object.json(call)).map_err(|error| {
            tracing::error!(%error, "an object has no JSON");
            Failure::Refused(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "The server has a problem. Its log has the reason.".into(),
            )
        })?;
        if let Some(sharing) = found.sharing {
            json["owner"] = sharing.owner.into();
            match sharing.grants {
                Some(grants) => json["permissions"] = grants_json(grants),
                None => json["user_can_change"] = sharing.may_change.into(),
            }
        }
        Ok(Self {
            json,
            object: PhantomData,
        })
    }
}

fn grants_json(grants: Grants) -> Value {
    let json = |Holders { users, groups }| json!({ "users": users, "groups": groups });
    json!({ "view": json(grants.view), "change": json(grants.change) })
}

impl<T> Serialize for Shown<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.json.serialize(serializer)
    }
}

impl<T: Resource> JsonSchema for Shown<T> {
    fn schema_name() -> Cow<'static, str> {
        T::Json::schema_name()
    }

    fn json_schema(schemas: &mut SchemaGenerator) -> Schema {
        let mut schema = T::Json::json_schema(schemas).to_value();
        if T::KIND.has_owner() {
            let ids = json!({ "type": "array", "items": { "type": "integer" } });
            let holders = json!({
                "type": "object",
                "required": ["users", "groups"],
                "properties": { "users": ids, "groups": ids },
            });
            schema["properties"]["owner"] = json!({ "type": "integer", "nullable": true });
            schema["properties"]["user_can_change"] = json!({
                "type": "boolean",
                "description": "Missing with `full_perms`",
            });
            schema["properties"]["permissions"] = json!({
                "type": "object",
                "description": "Only with `full_perms`",
                "required": ["view", "change"],
                "properties": { "view": holders, "change": holders },
            });
            if let Some(Value::Array(required)) = schema.get_mut("required") {
                required.push("owner".into());
            }
        }
        object_schema(schema)
    }
}

/// The answer to a creation or a change. A user without the permission to view
/// these objects learns only that it happened.
#[derive(Serialize)]
#[serde(untagged, bound = "")]
enum Changed<T: Resource> {
    Shown(Shown<T>),
    Hidden { id: i64 },
}

impl<T: Resource> Changed<T> {
    fn new(written: Written<T>, call: &Call) -> Result<Self, Failure> {
        Ok(match written {
            Written::Shown(found) => Self::Shown(Shown::new(found, call)?),
            Written::Hidden(id) => Self::Hidden { id },
        })
    }
}

impl<T: Resource> JsonSchema for Changed<T> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        format!("Changed{}", T::Json::schema_name()).into()
    }

    fn json_schema(schemas: &mut SchemaGenerator) -> Schema {
        let shown = schemas.subschema_for::<Shown<T>>().to_value();
        let hidden = json!({
            "type": "object",
            "description": "For a user without the permission to view these objects",
            "required": ["id"],
            "properties": { "id": { "type": "integer" } },
            "additionalProperties": false,
        });
        object_schema(json!({ "anyOf": [shown, hidden] }))
    }
}

fn object_schema(schema: Value) -> Schema {
    Schema::try_from(schema).unwrap_or_default()
}

/// The fields of a resource, with the ones that all objects with an owner
/// have.
struct ResourceInput<T: Resource> {
    input: T::Input,
    sharing: SharingInput,
}

impl<T: Resource> Input for ResourceInput<T> {
    fn name() -> String {
        T::Json::schema_name().into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            input: T::input(fields),
            sharing: match T::KIND.has_owner() {
                true => sharing(fields),
                false => SharingInput::default(),
            },
        }
    }
}

fn sharing(fields: &mut Fields<'_>) -> SharingInput {
    let owner = fields.field("owner").or_null(|field| field.id());
    let grants = fields.field("set_permissions").object(|fields| {
        let mut holders = |name| {
            let holders = fields.field(name).object(|fields| {
                let users = fields.field("users").or_null(|field| field.ids());
                let groups = fields.field("groups").or_null(|field| field.ids());
                // `null` is the same as an empty list.
                HoldersInput {
                    users: users.map(Option::unwrap_or_default),
                    groups: groups.map(Option::unwrap_or_default),
                }
            });
            holders.unwrap_or_default()
        };
        let grants = GrantsInput {
            view: holders("view"),
            change: holders("change"),
        };
        // A typing mistake must not look like success.
        fields.refuse_others();
        grants
    });
    SharingInput { owner, grants }
}
