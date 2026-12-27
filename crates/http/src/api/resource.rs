//! What all resources have in common: lists with pages, single objects, and
//! their changes. `docs/api-resources.md` explains how to add one.

use std::borrow::Cow;
use std::marker::PhantomData;

use axum::Json;
use axum::http::Method;
use depaper_core::{
    Action, Editable, Error, Found, Grants, GrantsInput, Holders, HoldersInput, List, Object,
    Order, Page, Right, Selection, SharingDetails, SharingInput, Written,
};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Serialize, Serializer};
use serde_json::{Map, Value, json};

use super::endpoint::{Created, Deleted, Endpoint, Permission};
use super::fields::Fields;
use super::filters::{Filters, Parameter};
use super::request::{Body, Call, Input};
use super::{Failure, Query, Version};
use crate::texts::Text;

const PAGE_SIZE: u64 = 25;
const LARGEST_PAGE: u64 = 100_000;

/// How the API shows one kind of objects, and how a client selects them. The
/// rules and the permissions are in `Object`, and nothing here can go around
/// them.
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

    /// More names for the documentation, with a part that changes. `other_order` reads them.
    const MORE_ORDERS: &'static [&'static str] = &[];

    /// The order for a name that is not in `ORDERS`. A name that nobody knows does nothing.
    fn other_order(name: &str) -> Result<Option<Order<Self>>, Text> {
        let _ = name;
        Ok(None)
    }

    /// The order without that parameter.
    const DEFAULT_ORDER: &'static [Order<Self>];

    /// Whether the parameter `fields` selects the fields of the answer.
    const SELECTS_FIELDS: bool = false;

    /// A field that stays in the answer without its name in `fields`.
    const FIXED_FIELD: Option<&'static str> = None;

    fn json(self, call: &Call) -> Result<Self::Json, Failure>;

    fn filters(filters: &mut Filters<'_, Self>);

    /// Which parts of the objects this request needs. The common functions
    /// apply the parameters that all resources have.
    fn details(_: &Query, _: Target) -> Result<Self::Details, Failure> {
        Ok(Self::Details::default())
    }

    /// The parameters of `GET` that `details` and `json` read.
    fn parameters(_: Target) -> Vec<Parameter> {
        Vec::new()
    }
}

/// A resource whose objects a client can create, change and delete by the common
/// rules of `Editable`.
pub(crate) trait EditableResource: Resource + Editable + Clone {
    /// Whether an object loses its owner by a `PUT` without one. Everybody can
    /// see it then.
    const PUT_REMOVES_OWNER: bool = true;

    /// Whether [`Self::leave_out_same`] does something.
    const LEAVES_OUT_SAME: bool = false;

    /// Takes the fields out of a request that the client sends back as it has read them.
    /// `current` is the object in the form of the API. A missing field keeps its value, so
    /// an old value stays as it is, also if nobody could enter it today.
    fn leave_out_same(sent: &mut Map<String, Value>, current: &Value) {
        let _ = (sent, current);
    }

    /// Reads what a client can change, without `owner` and `set_permissions`.
    fn input(fields: &mut Fields<'_>) -> Self::Input;

    const CHECKS_CHANGES: bool = false;

    /// The fields that a client can compare before changing this object.
    fn expected_fields(&self) -> Map<String, Value> {
        Map::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    List,
    One,
}

/// The paths of a resource with all of their methods.
pub(super) fn endpoints<T: EditableResource>() -> [Endpoint<Call>; 2] {
    let [list, one] = readable::<T>();
    let list = list
        .post("create", create::<T>)
        .may_change(Box::new(|call| {
            Box::pin(async move { Ok(call.actor.may(Right::To(Action::Add, T::KIND))) })
        }));
    let one = one
        .put("update", update::<T>)
        .patch("partial_update", update::<T>)
        .delete("destroy", destroy::<T>);
    [list, one]
}

/// The paths of a resource with `GET` only. The caller adds the other methods.
pub(crate) fn readable<T: Resource>() -> [Endpoint<Call>; 2] {
    let permission = Permission::ByMethod(T::KIND);
    let list = Endpoint::new(T::PATHS[0], permission)
        .get("list", list::<T>)
        .parameters(list_parameters::<T>());
    let one = Endpoint::new(T::PATHS[1], permission)
        .get("retrieve", retrieve::<T>)
        .parameters(common_parameters::<T>(Target::One))
        .may_change(Box::new(|call| Box::pin(may_change::<T>(call))));
    [list, one]
}

async fn list<T: Resource>(call: Call) -> Result<Json<PageOf<T>>, Failure> {
    page_of(&call).await.map(Json)
}

/// An addition of Depaper for the list of a tree, see `docs/api-resources.md`.
const IS_TOP: &str = "is_top";

/// The page of a list that the client asks for.
pub(crate) async fn page_of<T: Resource>(call: &Call) -> Result<PageOf<T>, Failure> {
    let selection = list_selection::<T>(call)?;
    let archive = &call.request.state.archive;
    let list = archive.list(&call.actor, selection).await?;
    PageOf::new(list, call)
}

/// What the client asks for with the parameters of a list.
pub(crate) fn list_selection<T: Resource>(call: &Call) -> Result<Selection<T>, Failure> {
    let query = &call.request.query;
    Ok(Selection {
        filters: Filters::read(&call.request, T::filters)?,
        order: order(query)?,
        page: page(query)?,
        page_size: page_size(query),
        with_all_ids: call.request.version < Version::V10,
        is_top: T::IS_TREE && query.is_on(IS_TOP),
        sharing: sharing_details(query),
        details: T::details(query, Target::List)?,
    })
}

/// A list without pages, as a few paths have it in version 9. Only the first
/// 100,000 objects are in it.
pub(crate) async fn whole_list<T: Resource>(
    call: &Call,
    details: T::Details,
) -> Result<Vec<Found<T>>, Failure> {
    let selection = Selection {
        filters: Filters::read(&call.request, T::filters)?,
        order: order(&call.request.query)?,
        page: Page::Number(1),
        page_size: LARGEST_PAGE,
        with_all_ids: false,
        is_top: false,
        sharing: SharingDetails::default(),
        details,
    };
    let archive = &call.request.state.archive;
    Ok(archive.list(&call.actor, selection).await?.objects)
}

async fn retrieve<T: Resource>(call: Call) -> Result<Json<Shown<T>>, Failure> {
    let id = call.request.id()?;
    let sharing = sharing_details(&call.request.query);
    let details = T::details(&call.request.query, Target::One)?;
    let archive = &call.request.state.archive;
    let found = archive.get_details::<T>(&call.actor, id, sharing, details);
    Shown::new(found.await?, &call).map(Json)
}

async fn create<T: EditableResource>(
    call: Call,
    body: Body<ResourceInput<T>>,
) -> Result<Created<Changed<T>>, Failure> {
    let input = body.read(&call.request).await?;
    let archive = &call.request.state.archive;
    let written = archive.create::<T>(&call.actor, input.input, input.sharing);
    Changed::new(written.await?, &call).map(Created)
}

async fn update<T: EditableResource>(
    call: Call,
    body: Body<ResourceInput<T>>,
) -> Result<Json<Changed<T>>, Failure> {
    let id = call.request.id()?;
    let archive = &call.request.state.archive;
    let opened = archive.open::<T>(&call.actor, id).await?;
    let mut input = if T::LEAVES_OUT_SAME {
        let current = Shown::new(opened.current().clone(), &call)?.json;
        let change = |sent: &mut Map<_, _>| T::leave_out_same(sent, &current);
        body.read_after(&call.request, change).await?
    } else {
        body.read(&call.request).await?
    };
    // Other fields that are missing keep their value.
    if T::PUT_REMOVES_OWNER && call.request.parts.method == Method::PUT {
        input.sharing.owner.get_or_insert(None);
    }
    let shown = sharing_details(&call.request.query);
    let written = match input.expected {
        Some(expected) => {
            let grants = expected.contains_key("set_permissions");
            opened
                .save_if(input.input, input.sharing, shown, grants, |old| {
                    let mut current = old.object.expected_fields();
                    if let Some(sharing) = &old.sharing {
                        current.insert("owner".into(), sharing.owner.into());
                        if let Some(grants) = &sharing.grants {
                            current.insert("set_permissions".into(), grants_json(grants.clone()));
                        }
                    }
                    matches_expected(&current, &expected)
                })
                .await?
        }
        None => opened.save(input.input, input.sharing, shown).await?,
    };
    Changed::new(written, &call).map(Json)
}

fn matches_expected(
    current: &Map<String, Value>,
    expected: &Map<String, Value>,
) -> Result<(), Error> {
    for (name, value) in expected {
        let Some(stored) = current.get(name) else {
            return Err(depaper_core::Problems::one("expected", Text::FieldUnknown).into());
        };
        match (stored, value) {
            (Value::Object(stored), Value::Object(expected)) => matches_expected(stored, expected)?,
            (stored, expected) if stored == expected => {}
            _ => return Err(Error::ChangedMeanwhile),
        }
    }
    Ok(())
}

async fn destroy<T: EditableResource>(call: Call) -> Result<Deleted, Failure> {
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

pub(crate) fn page_size(query: &Query) -> u64 {
    let size = query.get("page_size");
    match size.and_then(|size| size.trim().parse().ok()) {
        None | Some(0) => PAGE_SIZE,
        Some(size) => Ord::min(size, LARGEST_PAGE),
    }
}

pub(crate) fn page(query: &Query) -> Result<Page, Failure> {
    match query.get("page").map(str::trim) {
        None | Some("") => Ok(Page::Number(1)),
        Some("last") => Ok(Page::Last),
        Some(page) => page
            .parse()
            .map(Page::Number)
            .map_err(|_| Failure::not_found()),
    }
}

fn order<T: Resource>(query: &Query) -> Result<Vec<Order<T>>, Failure> {
    let mut orders = Vec::new();
    for name in query.get("ordering").unwrap_or_default().split(',') {
        let name = name.trim();
        let (name, is_descending) = match name.strip_prefix('-') {
            Some(name) => (name, true),
            None => (name, false),
        };
        let known = T::ORDERS.iter().find(|(known, _)| *known == name);
        let order = match known {
            Some((_, order)) => Some(*order),
            None => T::other_order(name).map_err(|text| Failure::invalid("ordering", text))?,
        };
        orders.extend(order.map(|order| match is_descending {
            true => order.descending(),
            false => order,
        }));
    }
    if orders.is_empty() {
        orders = T::DEFAULT_ORDER.to_vec();
    }
    Ok(orders)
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

/// Which parts of the rights for each object the client asks for.
pub(crate) fn sharing_details(query: &Query) -> SharingDetails {
    SharingDetails {
        grants: query.is_on("full_perms"),
        access: query.is_on("user_access"),
    }
}

/// The parameters that a list and a single object have.
pub(crate) fn common_parameters<T: Resource>(target: Target) -> Vec<Parameter> {
    let mut parameters = Vec::new();
    if T::KIND.has_owner() {
        let text = "Shows `permissions` in place of `user_can_change`";
        parameters.push(Parameter::boolean("full_perms", text));
        let text = "Adds `user_access`. Only Depaper has it.";
        parameters.push(Parameter::boolean("user_access", text));
    }
    if T::SELECTS_FIELDS {
        let text = "Names of fields with commas. The answer has only these fields.";
        parameters.push(Parameter::text("fields", text));
    }
    parameters.extend(T::parameters(target));
    parameters
}

pub(crate) fn list_parameters<T: Resource>() -> Vec<Parameter> {
    let mut parameters = vec![
        Parameter::text("page", "A number from 1, or `last`"),
        Parameter::number("page_size", "Objects on one page, 25 without it"),
    ];
    if !T::ORDERS.is_empty() {
        let names = T::ORDERS.iter().map(|(name, _)| name);
        let orders: Vec<_> = names.chain(T::MORE_ORDERS).copied().collect();
        let orders = format!(
            "One or more of {}, with commas. A minus in front reverses the order.",
            orders.join(", ")
        );
        parameters.push(Parameter::text("ordering", orders));
    }
    if T::IS_TREE {
        let text = "Only the found objects without another found one above them. The others are in \
                    `children`, so each object is in the list once";
        parameters.push(Parameter::boolean(IS_TOP, text));
    }
    parameters.extend(common_parameters::<T>(Target::List));
    parameters.extend(Filters::<T>::describe(T::filters));
    parameters
}

/// Whether the answer has this field, or the parameter `fields` leaves it out.
pub(crate) fn is_wanted(query: &Query, field: &str) -> bool {
    match query.get("fields") {
        None | Some("") => true,
        Some(fields) => fields.split(',').any(|name| name.trim() == field),
    }
}

/// A page of a list.
#[derive(Serialize)]
#[serde(bound = "")]
pub(crate) struct PageOf<T> {
    count: u64,
    next: Option<String>,
    previous: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    display_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    all: Option<Vec<i64>>,
    results: Vec<Shown<T>>,
}

impl<T: Resource> PageOf<T> {
    pub fn new(list: List<T>, call: &Call) -> Result<Self, Failure> {
        let has = |page: u64| (1..=list.last_page).contains(&page);
        let link = |page: u64| match has(page) {
            true => link(call, page).map(Some),
            false => Ok(None),
        };
        Ok(Self {
            count: list.count,
            next: link(list.page + 1)?,
            previous: link(list.page - 1)?,
            display_count: list.count_with_descendants,
            all: list.all_ids,
            results: list
                .objects
                .into_iter()
                .map(|found| Shown::new(found, call))
                .collect::<Result<_, _>>()?,
        })
    }
}

impl<T: Resource> JsonSchema for PageOf<T> {
    fn schema_name() -> Cow<'static, str> {
        format!("Paginated{}List", T::Json::schema_name()).into()
    }

    fn json_schema(schemas: &mut SchemaGenerator) -> Schema {
        let link = json!({ "type": "string", "format": "uri", "nullable": true });
        let result = schemas.subschema_for::<Shown<T>>().to_value();
        let mut schema = json!({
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
        });
        if T::IS_TREE {
            schema["properties"]["display_count"] = json!({
                "type": "integer",
                "description": "The objects of all pages with everything below them",
            });
        }
        object_schema(schema)
    }
}

/// An object as the client gets it.
pub(crate) struct Shown<T> {
    json: Value,
    object: PhantomData<fn() -> T>,
}

impl<T: Resource> Shown<T> {
    pub fn new(found: Found<T>, call: &Call) -> Result<Self, Failure> {
        let mut json = serde_json::to_value(found.object.json(call)?).map_err(|error| {
            tracing::error!(%error, "an object has no JSON");
            Failure::Refused(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Text::ServerProblem,
            )
        })?;
        if let Some(sharing) = found.sharing {
            json["owner"] = sharing.owner.into();
            match sharing.grants {
                Some(grants) => json["permissions"] = grants_json(grants),
                None => json["user_can_change"] = sharing.may_change.into(),
            }
            if let Some(access) = sharing.access {
                json["user_access"] = json!({
                    "view": access.see,
                    "change": access.change,
                    "delete": access.delete,
                    "share": access.share,
                });
            }
        }
        if let (true, Some(fields)) = (T::SELECTS_FIELDS, json.as_object_mut()) {
            fields.retain(|name, _| {
                T::FIXED_FIELD == Some(name) || is_wanted(&call.request.query, name)
            });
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
            let is_allowed = json!({ "type": "boolean" });
            schema["properties"]["user_access"] = json!({
                "type": "object",
                "description": "Only with the parameter `user_access`. What the user may do with \
                                this object: see it, change it, delete it, and give it another \
                                owner or share it. The rights for the kind count too. `view` is \
                                false only in the answer to a change that took the own access \
                                away.",
                "required": ["view", "change", "delete", "share"],
                "properties": {
                    "view": is_allowed,
                    "change": is_allowed,
                    "delete": is_allowed,
                    "share": is_allowed,
                },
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
pub(crate) enum Changed<T: Resource> {
    Shown(Shown<T>),
    Hidden { id: i64 },
}

impl<T: Resource> Changed<T> {
    pub fn new(written: Written<T>, call: &Call) -> Result<Self, Failure> {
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
        changed_schema(&schemas.subschema_for::<Shown<T>>())
    }
}

/// The schema of an answer to a change: the object, or only its ID.
pub(crate) fn changed_schema(shown: &Schema) -> Schema {
    let hidden = json!({
        "type": "object",
        "description": "For a user without the permission to view these objects",
        "required": ["id"],
        "properties": { "id": { "type": "integer" } },
        "additionalProperties": false,
    });
    object_schema(json!({ "anyOf": [shown, hidden] }))
}

fn object_schema(schema: Value) -> Schema {
    Schema::try_from(schema).unwrap_or_default()
}

/// The fields of a resource, with the ones that all objects with an owner
/// have.
struct ResourceInput<T: EditableResource> {
    input: T::Input,
    sharing: SharingInput,
    expected: Option<Map<String, Value>>,
}

impl<T: EditableResource> Input for ResourceInput<T> {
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
            expected: if T::CHECKS_CHANGES {
                fields
                    .field("expected")
                    .about("Old values to compare with the current values before saving")
                    .any_object()
            } else {
                None
            },
        }
    }
}

/// Reads `owner` and `set_permissions`.
pub(crate) fn sharing(fields: &mut Fields<'_>) -> SharingInput {
    let owner = fields.field("owner").or_null(|field| field.id());
    let grants = fields.field("set_permissions").object(grants);
    SharingInput { owner, grants }
}

/// Reads the users and groups with a right for an object.
pub(crate) fn grants(fields: &mut Fields<'_>) -> GrantsInput {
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
}
