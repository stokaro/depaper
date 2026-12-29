//! One operation for many documents. The answer comes before the work: a task does
//! it, and the live connection tells the user about its end.

use axum::Json;
use depaper_core::{
    Action, BulkAction, BulkEdit, BulkInput, GrantsInput, Kind, Right, SharingInput, SharingWay,
    Trigger,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::pages::{self, legacy};
use super::selection::TargetRequest;
use crate::api::{Body, Call, Endpoint, Failure, FieldKind, Fields, Input, Permission, grants};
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
    Delete,
    Reprocess,
    Pages(legacy::Method),
}

impl Method {
    const ALL: [(&'static str, Self); 17] = [
        ("set_correspondent", Self::SetCorrespondent),
        ("set_document_type", Self::SetDocumentType),
        ("set_storage_path", Self::SetStoragePath),
        ("add_tag", Self::AddTag),
        ("remove_tag", Self::RemoveTag),
        ("modify_tags", Self::ModifyTags),
        ("modify_custom_fields", Self::ModifyCustomFields),
        ("set_permissions", Self::SetPermissions),
        ("run_workflow", Self::RunWorkflow),
        ("delete", Self::Delete),
        ("reprocess", Self::Reprocess),
        ("rotate", Self::Pages(legacy::Method::Rotate)),
        ("merge", Self::Pages(legacy::Method::Merge)),
        ("edit_pdf", Self::Pages(legacy::Method::Edit)),
        ("remove_password", Self::Pages(legacy::Method::Unlock)),
        ("split", Self::Pages(legacy::Method::Split)),
        ("delete_pages", Self::Pages(legacy::Method::DeletePages)),
    ];

    fn replacement(self) -> Option<&'static str> {
        match self {
            Self::Delete => Some("delete"),
            Self::Reprocess => Some("reprocess"),
            Self::Pages(method) => Some(method.replacement()),
            _ => None,
        }
    }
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
    expected_removed_tags: Option<Vec<i64>>,
    add_custom_fields: Option<Vec<(i64, Option<Value>)>>,
    remove_custom_fields: Option<Vec<i64>>,
    owner: Option<Option<i64>>,
    grants: Option<GrantsInput>,
    has_empty_grants: bool,
    merges: bool,
    workflow: Option<i64>,
    filter_documents: Option<Value>,
    wants_remote: bool,
    pages: legacy::Parameters,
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
        let of_workflow = "For `run_workflow`. The workflow must be turned on and have a trigger of \
                           type 5.";
        let of_filters = "For `run_workflow`. With `false`, the workflow runs for all of the \
                          documents, and not only for the ones that fit such a trigger.";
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
            expected_removed_tags: fields.field("expected_removed_tags")
                .about("For remove_tag and modify_tags. Only these tags may be removed, including descendants. A further removal returns 409 before queuing or stops the task.")
                .ids(),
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
            workflow: fields.field("workflow").about(of_workflow).id(),
            filter_documents: fields
                .field("filter_documents")
                .about(of_filters)
                .argument(FieldKind::Boolean),
            has_empty_grants,
            ..Self::default()
        }
    }

    /// What happens to the documents, or the problem that something is missing for it.
    fn action(self, method: &'static str, operation: Method) -> Result<BulkAction, Text> {
        if let Method::Delete = operation {
            return Ok(BulkAction::Delete);
        }
        if let Method::Reprocess = operation {
            return Ok(reprocess_action(self.wants_remote));
        }
        if let Method::RunWorkflow = operation {
            let name = "workflow";
            return Ok(BulkAction::RunWorkflow {
                workflow: self
                    .workflow
                    .ok_or(Text::ParameterMissing { method, name })?,
                uses_filters: match self.filter_documents {
                    Some(value) => value.as_bool().ok_or(Text::NoBoolean)?,
                    None => true,
                },
            });
        }
        let input = self.input(method, operation)?;
        Ok(BulkAction::Change(Box::new(input)))
    }

    fn input(self, method: &'static str, operation: Method) -> Result<BulkInput, Text> {
        fn needed<T>(
            method: &'static str,
            name: &'static str,
            value: Option<T>,
        ) -> Result<T, Text> {
            value.ok_or(Text::ParameterMissing { method, name })
        }
        let mut input = BulkInput::default();
        if matches!(operation, Method::RemoveTag | Method::ModifyTags) {
            input.expected_removed_tags = self
                .expected_removed_tags
                .map(|ids| ids.into_iter().collect());
        }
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
            Method::RunWorkflow | Method::Delete | Method::Reprocess | Method::Pages(_) => {
                unreachable!("only metadata edits use BulkInput")
            }
        }
        Ok(input)
    }
}

struct BulkRequest {
    target: TargetRequest,
    trigger: Trigger,
    method: Option<(&'static str, Method)>,
    parameters: Parameters,
}

impl Input for BulkRequest {
    fn name() -> String {
        "BulkEditDocuments".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let methods = Method::ALL.map(|(name, method)| (name, (name, method)));
        let method = fields.field("method").required().word(&methods);
        let old = method.and_then(|(name, operation)| {
            let replacement = operation.replacement()?;
            tracing::warn!(
                "bulk_edit method {name} is deprecated. Use /api/documents/{replacement}/"
            );
            Some(operation)
        });
        let parameters = fields.field("parameters").object(|fields| {
            match old {
                Some(Method::Pages(edit)) => Parameters {
                    pages: legacy::Parameters::read(fields, Some(edit)),
                    ..Parameters::default()
                },
                Some(Method::Reprocess) => Parameters {
                    wants_remote: remote_ocr(fields),
                    ..Parameters::default()
                },
                Some(Method::Delete) => Parameters::default(),
                _ => {
                    // Describe the optional fields of every method.
                    if method.is_none() {
                        legacy::Parameters::read(fields, None);
                        remote_ocr(fields);
                    }
                    Parameters::read(fields)
                }
            }
        });
        if old.is_some() {
            fields.report_together("parameters", GENERAL, &["operations"]);
        }
        Self {
            target: TargetRequest::read(fields),
            trigger: trigger(fields),
            method,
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

pub(super) fn endpoints() -> [Endpoint<Call>; 3] {
    // Every operation checks its additional rights before writing a task.
    let permission = Permission::Always(Right::To(Action::Change, Kind::Document));
    let new = |path| Endpoint::new(path, permission);
    [
        new("documents/bulk_edit/").post("bulk_edit", start),
        new("documents/delete/").post("delete_documents", delete),
        new("documents/reprocess/").post("reprocess_documents", reprocess),
    ]
}

/// Where the request comes from, for the record of the task.
pub(super) fn trigger(fields: &mut Fields<'_>) -> Trigger {
    let about = "Whether a user has started this in the web interface. The record of the task \
                 shows it.";
    let is_from_web = fields.field("from_webui").about(about).boolean();
    match is_from_web {
        Some(true) => Trigger::WebUi,
        _ => Trigger::ApiUpload,
    }
}

async fn start(call: Call, body: Body<BulkRequest>) -> Result<Json<StartedJson>, Failure> {
    let request = body.read(&call.request).await?;
    let wrong = |problem| Failure::invalid(GENERAL, problem);
    request.target.check()?;
    // The body has a method, see `BulkRequest::read`.
    let (method, operation) = request.method.unwrap_or(Method::ALL[0]);
    if let Method::Pages(operation) = operation {
        if request.target.is_all() && operation != legacy::Method::Rotate {
            return Err(wrong(Text::ExplicitDocumentsNeeded));
        }
        let parameters = request.parameters.pages;
        let mode = parameters.mode;
        let edit = parameters.edit(operation)?;
        let selection = request.target.selection(&call).await?;
        let result = pages::start(&call, &selection, edit, mode, request.trigger).await;
        return result.map_err(|mut failure| {
            if let Failure::Invalid(fields) = &mut failure
                && let Some(problem) = fields.remove("metadata_document_id")
            {
                fields.insert(GENERAL.into(), problem);
            }
            failure
        });
    }
    let action = request
        .parameters
        .action(method, operation)
        .map_err(wrong)?;
    let edit = BulkEdit {
        method,
        action,
        trigger: request.trigger,
    };
    run(&call, request.target, &edit).await
}

async fn run(
    call: &Call,
    target: TargetRequest,
    edit: &BulkEdit,
) -> Result<Json<StartedJson>, Failure> {
    let selection = target.selection(call).await?;
    let archive = &call.request.state.archive;
    let task = archive.start_bulk_edit(&call.actor, &selection, edit);
    Ok(Json(StartedJson::new(task.await?)))
}

struct DeleteRequest {
    target: TargetRequest,
    trigger: Trigger,
}

impl Input for DeleteRequest {
    const IS_JSON_ONLY: bool = true;

    fn name() -> String {
        "DeleteDocuments".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            target: TargetRequest::read(fields),
            trigger: trigger(fields),
        }
    }
}

async fn delete(call: Call, body: Body<DeleteRequest>) -> Result<Json<StartedJson>, Failure> {
    let request = body.read(&call.request).await?;
    let edit = BulkEdit {
        method: "delete",
        action: BulkAction::Delete,
        trigger: request.trigger,
    };
    run(&call, request.target, &edit).await
}

struct ReprocessRequest {
    target: TargetRequest,
    wants_remote: bool,
    trigger: Trigger,
}

impl Input for ReprocessRequest {
    const IS_JSON_ONLY: bool = true;

    fn name() -> String {
        "ReprocessDocuments".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            wants_remote: remote_ocr(fields),
            target: TargetRequest::read(fields),
            trigger: trigger(fields),
        }
    }
}

fn remote_ocr(fields: &mut Fields<'_>) -> bool {
    let about = "Whether a service outside of this server reads the scans. Depaper has none \
                 yet, so its own engine does the work, and the log says so.";
    fields.field("remote_ocr").about(about).boolean() == Some(true)
}

fn reprocess_action(wants_remote: bool) -> BulkAction {
    if wants_remote {
        tracing::warn!(
            "a client wants another service to read documents again, but Depaper has none yet, so \
             it reads them itself"
        );
    }
    BulkAction::ReadAgain
}

async fn reprocess(call: Call, body: Body<ReprocessRequest>) -> Result<Json<StartedJson>, Failure> {
    let request = body.read(&call.request).await?;
    let edit = BulkEdit {
        method: "reprocess",
        action: reprocess_action(request.wants_remote),
        trigger: request.trigger,
    };
    run(&call, request.target, &edit).await
}
