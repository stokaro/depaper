//! One change of many documents. The answer comes before the work: a task does
//! it, and the live connection tells the user about its end.

use axum::Json;
use depaper_core::{
    Action, BulkEdit, BulkInput, GrantsInput, Kind, Right, SharingInput, SharingWay, Trigger,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::selection::SelectionRequest;
use crate::api::{Body, Call, Endpoint, Failure, Fields, Input, Permission, grants};
use crate::texts::Text;

/// The name for problems with the whole request, also with the parameters.
const GENERAL: &str = "non_field_errors";

#[derive(Clone, Copy)]
enum Method {
    SetCorrespondent,
    SetDocumentType,
    SetStoragePath,
    AddTag,
    RemoveTag,
    ModifyTags,
    ModifyCustomFields,
    SetPermissions,
    RunWorkflow,
}

impl Method {
    const ALL: [(&'static str, Self); 9] = [
        ("set_correspondent", Self::SetCorrespondent),
        ("set_document_type", Self::SetDocumentType),
        ("set_storage_path", Self::SetStoragePath),
        ("add_tag", Self::AddTag),
        ("remove_tag", Self::RemoveTag),
        ("modify_tags", Self::ModifyTags),
        ("modify_custom_fields", Self::ModifyCustomFields),
        ("set_permissions", Self::SetPermissions),
        ("run_workflow", Self::RunWorkflow),
    ];
}

/// The fields of all operations. Each needs some of them, and ignores the rest.
#[derive(Default)]
struct Parameters {
    correspondent: Option<Option<i64>>,
    document_type: Option<Option<i64>>,
    storage_path: Option<Option<i64>>,
    tag: Option<i64>,
    add_tags: Option<Vec<i64>>,
    remove_tags: Option<Vec<i64>>,
    add_custom_fields: Option<Vec<(i64, Option<Value>)>>,
    remove_custom_fields: Option<Vec<i64>>,
    owner: Option<Option<i64>>,
    grants: Option<GrantsInput>,
    has_empty_grants: bool,
    merges: bool,
}

impl Parameters {
    fn read(fields: &mut Fields<'_>) -> Self {
        let of_reference = "For the operation with this name. Null takes it away.";
        let of_tag = "For `add_tag` and `remove_tag`";
        let of_tags = "For `modify_tags`, which needs `add_tags` and `remove_tags`";
        let of_added = "For `modify_custom_fields`, which needs `remove_custom_fields` too. A \
                        list of IDs, or an object with the ID and the new value of each field. \
                        With a list, a document that has the field keeps its value.";
        let of_removed = "For `modify_custom_fields`";
        let of_grants = "For `set_permissions`, which needs this, `owner` or both. A list that is \
                         missing here stays as it is.";
        let of_owner = "For `set_permissions`. Null takes the owner away. Without this field, \
                        each document keeps its owner.";
        let of_merge = "For `set_permissions`. With `true`, the new permissions come to the old \
                        ones, and `owner` is only for documents without an owner. With `false`, \
                        the new ones take the place of the old ones.";
        let mut has_empty_grants = false;
        let mut reference = |name| {
            let field = fields.field(name).about(of_reference);
            field.or_null(|field| field.id())
        };
        Self {
            correspondent: reference("correspondent"),
            document_type: reference("document_type"),
            storage_path: reference("storage_path"),
            tag: fields.field("tag").about(of_tag).id(),
            add_tags: fields.field("add_tags").about(of_tags).ids(),
            remove_tags: fields.field("remove_tags").about(of_tags).ids(),
            add_custom_fields: fields
                .field("add_custom_fields")
                .about(of_added)
                .ids_with_values(Text::FieldsToAddWrong),
            remove_custom_fields: fields.field("remove_custom_fields").about(of_removed).ids(),
            grants: fields
                .field("set_permissions")
                .about(of_grants)
                .object(|fields| {
                    has_empty_grants = fields.are_empty();
                    grants(fields)
                }),
            owner: fields
                .field("owner")
                .about(of_owner)
                .or_null(|field| field.id()),
            merges: fields.field("merge").about(of_merge).boolean() == Some(true),
            has_empty_grants,
        }
    }

    /// The change, or the problem that something is missing for it.
    fn input(self, method: &'static str, operation: Method) -> Result<BulkInput, Text> {
        fn needed<T>(
            method: &'static str,
            name: &'static str,
            value: Option<T>,
        ) -> Result<T, Text> {
            value.ok_or(Text::ParameterMissing { method, name })
        }
        let mut input = BulkInput::default();
        match operation {
            Method::SetCorrespondent => {
                let new = needed(method, "correspondent", self.correspondent)?;
                input.correspondent_id = Some(new);
            }
            Method::SetDocumentType => {
                let new = needed(method, "document_type", self.document_type)?;
                input.document_type_id = Some(new);
            }
            Method::SetStoragePath => {
                let new = needed(method, "storage_path", self.storage_path)?;
                input.storage_path_id = Some(new);
            }
            Method::AddTag => input.add_tags = vec![needed(method, "tag", self.tag)?],
            Method::RemoveTag => input.remove_tags = vec![needed(method, "tag", self.tag)?],
            Method::ModifyTags => {
                input.add_tags = needed(method, "add_tags", self.add_tags)?;
                input.remove_tags = needed(method, "remove_tags", self.remove_tags)?;
            }
            Method::ModifyCustomFields => {
                let removed = self.remove_custom_fields;
                let added = self.add_custom_fields;
                input.add_custom_fields = needed(method, "add_custom_fields", added)?;
                input.remove_custom_fields = needed(method, "remove_custom_fields", removed)?;
            }
            Method::SetPermissions => {
                if self.has_empty_grants {
                    return Err(Text::PermissionsEmpty {
                        name: "set_permissions",
                    });
                }
                input.sharing = SharingInput {
                    owner: self.owner,
                    grants: self.grants,
                };
                if input.sharing == SharingInput::default() {
                    return Err(Text::PermissionsOrOwner);
                }
                if self.merges {
                    input.way = SharingWay::Add;
                }
            }
            Method::RunWorkflow => return Err(Text::WorkflowsNotYet),
        }
        Ok(input)
    }
}

struct BulkRequest {
    selection: SelectionRequest,
    expected_count: Option<i64>,
    is_from_web: bool,
    method: Option<(&'static str, Method)>,
    parameters: Parameters,
}

impl Input for BulkRequest {
    fn name() -> String {
        "BulkEditDocuments".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let of_expected = "Only with `all`: the number of documents that the user has seen in the \
                           selection. If the selection has another number now, the answer is 409, \
                           and nothing changes. Only Depaper has it.";
        let of_web = "Whether a user has started this in the web interface. The record of the task \
                      shows it.";
        let methods = Method::ALL.map(|(name, method)| (name, (name, method)));
        let expected = fields.field("expected_count").about(of_expected);
        let expected = expected.number_or_null(0..=i64::MAX);
        let is_from_web = fields.field("from_webui").about(of_web).boolean();
        let parameters = fields.field("parameters").object(Parameters::read);
        Self {
            selection: SelectionRequest::read(fields),
            expected_count: expected.flatten(),
            is_from_web: is_from_web == Some(true),
            method: fields.field("method").required().word(&methods),
            parameters: parameters.unwrap_or_default(),
        }
    }
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "BulkEditStarted")]
pub(super) struct StartedJson {
    /// `OK`
    result: &'static str,
    /// The task that does the work. It is over when the task is
    task_id: String,
}

impl StartedJson {
    pub fn new(task_id: String) -> Self {
        Self {
            result: "OK",
            task_id,
        }
    }
}

pub(super) fn endpoint() -> Endpoint<Call> {
    // The operations need the right to change documents, and none to add one.
    let permission = Permission::Always(Right::To(Action::Change, Kind::Document));
    Endpoint::new("documents/bulk_edit/", permission).post("bulk_edit", start)
}

async fn start(call: Call, body: Body<BulkRequest>) -> Result<Json<StartedJson>, Failure> {
    let request = body.read(&call.request).await?;
    let wrong = |problem| Failure::invalid(GENERAL, problem);
    if request.expected_count.is_some() && !request.selection.is_all() {
        return Err(wrong(Text::ExpectedWithoutAll));
    }
    // The body has a method, see `BulkRequest::read`.
    let (method, operation) = request.method.unwrap_or(Method::ALL[0]);
    let input = request.parameters.input(method, operation).map_err(wrong)?;
    let edit = BulkEdit {
        method,
        input,
        expected_count: request.expected_count,
        trigger: match request.is_from_web {
            true => Trigger::WebUi,
            false => Trigger::ApiUpload,
        },
    };
    let selection = request.selection.selection(&call).await?;
    let archive = &call.request.state.archive;
    let task_id = archive
        .start_bulk_edit(&call.actor, &selection, &edit)
        .await?;
    Ok(Json(StartedJson::new(task_id)))
}
