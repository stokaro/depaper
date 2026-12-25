//! One change of many tags, correspondents, document types or storage paths.

use axum::Json;
use depaper_core::{
    Correspondent, DocumentType, Editable, LabelSelection, ManyChanged, SharingInput, SharingWay,
    StoragePath, Tag,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::api::{
    Body, Call, Endpoint, Failure, Fields, Input, Parameter, Permission, Resource, grants,
    read_strictly,
};
use crate::texts::Text;

/// The parameter for more in the answer. It is an addition of Depaper.
const CHANGED_IDS: &str = "changed_ids";

/// The field with everything that a deletion may take. It is an addition too.
const EXPECTED_IDS: &str = "expected_ids";

/// The problems of the whole request.
const GENERAL: &str = "non_field_errors";

#[derive(Clone, Copy)]
enum LabelKind {
    Tags,
    Correspondents,
    DocumentTypes,
    StoragePaths,
}

#[derive(Clone, Copy)]
enum Operation {
    Share,
    Delete,
}

struct BulkObjectsInput {
    kind: Option<LabelKind>,
    operation: Option<Operation>,
    objects: Option<Vec<i64>>,
    expected: Option<Vec<i64>>,
    is_all: bool,
    filters: Option<Map<String, Value>>,
    sharing: SharingInput,
    has_empty_grants: bool,
    way: SharingWay,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "BulkEditResult")]
struct ResultJson {
    /// `OK`
    result: &'static str,
    /// Only with the parameter `changed_ids`: the objects that the request has
    /// changed or deleted, also tags below the selected ones
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Vec<i64>")]
    changed_ids: Option<Vec<i64>>,
    /// Only with the parameter `changed_ids`: the changed objects that you
    /// cannot see anymore
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Vec<i64>")]
    hidden_ids: Option<Vec<i64>>,
}

pub(super) fn endpoint() -> Endpoint<Call> {
    // The body names the kind, so the core checks the right for it.
    Endpoint::new("bulk_edit_objects/", Permission::SignedIn)
        .post("create", act)
        .parameters(vec![Parameter::boolean(
            CHANGED_IDS,
            "Shows `changed_ids` and `hidden_ids` in the answer",
        )])
}

async fn act(call: Call, body: Body<BulkObjectsInput>) -> Result<Json<ResultJson>, Failure> {
    let input = body.read(&call.request).await?;
    if input.has_empty_grants {
        return Err(Failure::invalid(
            GENERAL,
            Text::PermissionsEmpty {
                name: "permissions",
            },
        ));
    }
    // The body has both, see `BulkObjectsInput::read`.
    let operation = input.operation.unwrap_or(Operation::Share);
    if matches!(operation, Operation::Share) && input.expected.is_some() {
        return Err(Failure::invalid(EXPECTED_IDS, Text::ExpectedOnlyDeleted));
    }
    let changed = match (input.kind.unwrap_or(LabelKind::Tags), operation) {
        (LabelKind::Tags, Operation::Delete) => delete::<Tag>(&call, input).await?,
        (LabelKind::Correspondents, Operation::Delete) => {
            delete::<Correspondent>(&call, input).await?
        }
        (LabelKind::DocumentTypes, Operation::Delete) => {
            delete::<DocumentType>(&call, input).await?
        }
        (LabelKind::StoragePaths, Operation::Delete) => {
            return Err(Failure::invalid("operation", Text::StoragePathsStay));
        }
        (LabelKind::Tags, Operation::Share) => share::<Tag>(&call, input).await?,
        (LabelKind::Correspondents, Operation::Share) => {
            share::<Correspondent>(&call, input).await?
        }
        (LabelKind::DocumentTypes, Operation::Share) => share::<DocumentType>(&call, input).await?,
        (LabelKind::StoragePaths, Operation::Share) => share::<StoragePath>(&call, input).await?,
    };
    let is_wanted = call.request.query.is_on(CHANGED_IDS);
    let ManyChanged { ids, hidden } = changed;
    Ok(Json(ResultJson {
        result: "OK",
        changed_ids: is_wanted.then_some(ids),
        hidden_ids: is_wanted.then_some(hidden),
    }))
}

async fn delete<T: Resource + Editable>(
    call: &Call,
    input: BulkObjectsInput,
) -> Result<ManyChanged, Failure> {
    let selection = input.selection::<T>(call)?;
    let archive = &call.request.state.archive;
    let deleted = archive.delete_labels(&call.actor, &selection, input.expected.as_deref());
    Ok(deleted.await?)
}

async fn share<T: Resource>(call: &Call, input: BulkObjectsInput) -> Result<ManyChanged, Failure> {
    let selection = input.selection::<T>(call)?;
    let archive = &call.request.state.archive;
    let changed = archive.share_labels(&call.actor, &selection, &input.sharing, input.way);
    Ok(changed.await?)
}

impl BulkObjectsInput {
    fn selection<T: Resource>(&self, call: &Call) -> Result<LabelSelection<T>, Failure> {
        if !self.is_all {
            // The core refuses an empty list.
            return Ok(LabelSelection::Ids(
                self.objects.clone().unwrap_or_default(),
            ));
        }
        // Without this, `filter` in place of `filters` would delete everything.
        let Some(filters) = &self.filters else {
            return Err(Failure::invalid("filters", Text::FiltersNeeded));
        };
        let zone = &call.request.state.settings.time_zone;
        Ok(LabelSelection::Matching(read_strictly(
            filters,
            zone,
            T::filters,
        )?))
    }
}

impl Input for BulkObjectsInput {
    fn name() -> String {
        "BulkEditObjects".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let kinds = [
            ("tags", LabelKind::Tags),
            ("correspondents", LabelKind::Correspondents),
            ("document_types", LabelKind::DocumentTypes),
            ("storage_paths", LabelKind::StoragePaths),
        ];
        let operations = [
            ("set_permissions", Operation::Share),
            ("delete", Operation::Delete),
        ];
        let of_all = "With `true`, all objects that pass the `filters` are selected, except the \
                      ones that you may not change or delete. Otherwise `objects` has the IDs.";
        let of_filters = "The parameters of the list of these objects. `all` needs them. An empty \
                          object finds everything.";
        let of_merge = "With `true`, the new `permissions` come to the old ones, and `owner` is \
                        only for objects without an owner. With `false`, the new ones take the \
                        place of the old ones.";
        let of_expected = "Only for `delete`: everything that may go, with the tags below the \
                           selected ones. If another object would go too, the answer is 409, and \
                           nothing changes. Only Depaper has it.";
        let all = fields.field("all").about(of_all);
        let is_all = all.boolean().unwrap_or(false);
        let filters = fields.field("filters").about(of_filters).any_object();
        let owner = fields.field("owner").or_null(|field| field.id());
        let mut has_empty_grants = false;
        let grants = fields.field("permissions").object(|fields| {
            has_empty_grants = fields.are_empty();
            grants(fields)
        });
        let merge = fields.field("merge").about(of_merge).boolean();
        Self {
            kind: fields.field("object_type").required().word(&kinds),
            operation: fields.field("operation").required().word(&operations),
            objects: fields.field("objects").ids(),
            expected: fields.field(EXPECTED_IDS).about(of_expected).ids(),
            is_all,
            filters,
            sharing: SharingInput { owner, grants },
            has_empty_grants,
            way: match merge {
                Some(true) => SharingWay::Add,
                _ => SharingWay::Replace,
            },
        }
    }
}
