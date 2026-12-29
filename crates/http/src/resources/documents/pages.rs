//! Changes of the pages of PDF files, and the ways to join documents. The answer
//! comes before the work, as for `bulk_edit`. The new files go through the
//! import, and its tasks have the results.

pub(super) mod legacy;

use std::collections::BTreeMap;

use axum::Json;
use depaper_core::{
    Action, DocumentSelection, FilePassword, Kind, Merge, PageChoice, PageEdit, PageOutput,
    PageRequest, Right, SourceMode, Trigger, Version, VersionMerge,
};

use super::bulk::{StartedJson, trigger};
use super::selection::TargetRequest;
use crate::api::{Body, Call, Endpoint, Failure, Fields, Input, Permission};
use crate::texts::Text;

const OPERATIONS: &str = "operations";

fn source_mode(fields: &mut Fields<'_>) -> SourceMode {
    let about = "Which file is read. `latest_version`: the newest one of the document. \
                 `explicit_selection`: exactly the one with this ID. It can be the ID of an older \
                 version, and the ID of a document is also the one of its first file. \
                 `latest_version` if it is missing.";
    let modes = [
        ("latest_version", SourceMode::LatestVersion),
        ("explicit_selection", SourceMode::ExplicitSelection),
    ];
    let mode = fields.field("source_mode").about(about).word(&modes);
    mode.unwrap_or_default()
}

/// The IDs, for an operation that knows no `all`.
fn documents(fields: &mut Fields<'_>) -> Vec<i64> {
    let ids = fields.field("documents").required().ids();
    ids.unwrap_or_default()
}

fn output(fields: &mut Fields<'_>) -> PageOutput {
    let of_version = "With `true`, the result is a new version of the document. Otherwise it is a \
                      new document.";
    let of_metadata = "Whether a new document gets the title, the date, the correspondent, the \
                       type, the storage path, the tags, the custom fields and the permissions of \
                       the old one. `true` if it is missing.";
    let of_deletion = "Whether the old document goes to the trash after all new ones are there. A \
                       single new document gets its archive serial number. It has no meaning with \
                       `update_document`.";
    let mut on = |name, about, usual| {
        let value = fields.field(name).about(about).boolean();
        value.unwrap_or(usual)
    };
    PageOutput {
        is_version: on("update_document", of_version, false),
        has_metadata: on("include_metadata", of_metadata, true),
        deletes_original: on("delete_original", of_deletion, false),
    }
}

/// A multiple of a quarter turn.
fn quarter_turns(degrees: i64) -> Result<i32, Text> {
    match i32::try_from(degrees) {
        Ok(degrees) if degrees % 90 == 0 => Ok(degrees),
        _ => Err(Text::NoQuarterTurn),
    }
}

struct RotateRequest {
    target: TargetRequest,
    degrees: i32,
    mode: SourceMode,
    trigger: Trigger,
}

impl Input for RotateRequest {
    const IS_JSON_ONLY: bool = true;

    fn name() -> String {
        "RotateDocuments".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let about = "A multiple of 90. All pages turn to the right by it, or to the left if it is \
                     negative. With 0 nothing happens.";
        let degrees = fields.field("degrees").required().about(about);
        Self {
            degrees: degrees.number(quarter_turns).unwrap_or_default(),
            target: TargetRequest::read(fields),
            mode: source_mode(fields),
            trigger: trigger(fields),
        }
    }
}

/// Older servers ignore unknown fields. Give the editor its own paths so
/// they cannot accept an edit without checking the displayed document.
fn newest(fields: &mut Fields<'_>, guarded: bool) -> Option<i64> {
    if !guarded {
        return None;
    }
    fields
        .field("current_version_id")
        .required()
        .about("The latest file when the editor opened, even when editing an older one. Use explicit_selection.")
        .id()
}

fn file_mode(fields: &mut Fields<'_>, guarded: bool) -> SourceMode {
    if !guarded {
        return source_mode(fields);
    }
    let exact = SourceMode::ExplicitSelection;
    fields
        .field("source_mode")
        .required()
        .about("Use explicit_selection and give the ID of the file in documents.")
        .word(&[("explicit_selection", exact)])
        .unwrap_or(exact)
}

fn editor_mode(call: &Call, mode: SourceMode, newest: Option<i64>) -> Result<SourceMode, Failure> {
    let Some(newest) = newest else {
        return Ok(mode);
    };
    Ok(SourceMode::Displayed {
        document: call.request.id()?,
        newest,
    })
}

struct EditRequest<const GUARDED: bool> {
    documents: Vec<i64>,
    pages: Vec<PageOperation>,
    output: PageOutput,
    mode: SourceMode,
    newest: Option<i64>,
    trigger: Trigger,
}

struct PageOperation {
    choice: PageChoice,
    result: i64,
}

impl<const GUARDED: bool> Input for EditRequest<GUARDED> {
    const IS_JSON_ONLY: bool = true;

    fn name() -> String {
        if GUARDED {
            "DocumentEditPdf".into()
        } else {
            "EditPdf".into()
        }
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            documents: documents(fields),
            pages: operations(fields, true).unwrap_or_default(),
            output: output(fields),
            mode: file_mode(fields, GUARDED),
            newest: newest(fields, GUARDED),
            trigger: trigger(fields),
        }
    }
}

fn operations(fields: &mut Fields<'_>, required: bool) -> Option<Vec<PageOperation>> {
    let about = "The pages of the result in their new order. A page that is not here is left \
                     out.";
    let pages = fields.field(OPERATIONS).about(about);
    let pages = if required { pages.required() } else { pages };
    pages.objects(|fields| {
        let of_page = "The number of the page, from 1";
        let of_turn = "A multiple of 90. The page turns to the right by it, in addition to \
                           the turn that it has.";
        let of_result = "The new file that gets the page, from 0. Each number up to the \
                             highest one needs a page.";
        let from = |first| {
            move |number| match u32::try_from(number) {
                Ok(number) if number >= first => Ok(number),
                _ => Err(Text::NumberTooSmall {
                    first: first.into(),
                }),
            }
        };
        let page = fields.field("page").required().about(of_page);
        let page = page.number(from(1)).unwrap_or(1);
        let turn = fields.field("rotate").about(of_turn);
        let turn = turn.number(quarter_turns).unwrap_or_default();
        let result = fields.field("doc").about(of_result);
        let result = result.number(from(0)).unwrap_or_default();
        PageOperation {
            choice: PageChoice { page, turn },
            result: result.into(),
        }
    })
}

/// The pages of each new file.
fn results(pages: &[PageOperation]) -> Result<Vec<Vec<PageChoice>>, Failure> {
    if pages.is_empty() {
        return Err(Failure::invalid(OPERATIONS, Text::PagesMissing));
    }
    let mut results: BTreeMap<i64, Vec<PageChoice>> = BTreeMap::new();
    for page in pages {
        results.entry(page.result).or_default().push(page.choice);
    }
    // A number without a page would be an empty file.
    let numbers = results.keys().copied();
    let missing = (0..).zip(numbers).find(|(wanted, number)| wanted != number);
    match missing {
        Some((doc, _)) => Err(Failure::invalid(
            "non_field_errors",
            Text::FileWithoutPages { doc },
        )),
        None => Ok(results.into_values().collect()),
    }
}

struct PasswordRequest<const GUARDED: bool> {
    documents: Vec<i64>,
    password: String,
    output: PageOutput,
    mode: SourceMode,
    newest: Option<i64>,
    trigger: Trigger,
}

impl<const GUARDED: bool> Input for PasswordRequest<GUARDED> {
    const IS_JSON_ONLY: bool = true;

    fn name() -> String {
        if GUARDED {
            "DocumentRemovePdfPassword".into()
        } else {
            "RemovePdfPassword".into()
        }
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let about = "The password that opens the files. Depaper keeps it nowhere.";
        let password = fields.field("password").required().about(about).secret();
        Self {
            password: password.unwrap_or_default(),
            documents: documents(fields),
            output: output(fields),
            mode: file_mode(fields, GUARDED),
            newest: newest(fields, GUARDED),
            trigger: trigger(fields),
        }
    }
}

struct MergeRequest {
    documents: Vec<i64>,
    merge: Merge,
    mode: SourceMode,
    trigger: Trigger,
}

impl Input for MergeRequest {
    const IS_JSON_ONLY: bool = true;

    fn name() -> String {
        "MergeDocuments".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            merge: merge_options(fields),
            documents: documents(fields),
            mode: source_mode(fields),
            trigger: trigger(fields),
        }
    }
}

fn merge_options(fields: &mut Fields<'_>) -> Merge {
    let of_metadata = "The document that gives its values to the new one. It is one of \
                           `documents`. The title gets the addition ` (merged)`.";
    let of_deletion = "Whether the documents whose pages are in the new one go to the trash \
                           after it is there. The new one gets an archive serial number of them \
                           then: the one of `metadata_document_id`, or else the first.";
    let of_archive = "Whether a document whose original is no PDF is there with its archive \
                          file. Otherwise it is left out.";
    let metadata = fields.field("metadata_document_id").about(of_metadata);
    let metadata = metadata.or_null(|field| field.id());
    let deletes = fields.field("delete_originals").about(of_deletion);
    let deletes = deletes.boolean();
    let archive = fields.field("archive_fallback").about(of_archive).boolean();
    Merge {
        metadata_from: metadata.flatten(),
        deletes_originals: deletes == Some(true),
        takes_archive_files: archive == Some(true),
    }
}

struct VersionsRequest(VersionMerge);

impl Input for VersionsRequest {
    const IS_JSON_ONLY: bool = true;

    fn name() -> String {
        "MergeDocumentsAsVersions".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let of_root = "The one of `documents` that stays, with all its values. The others become \
                       versions of it, in the order of the list.";
        let of_label = "Only if exactly one document becomes a version";
        let root = fields.field("root_document_id").required().about(of_root);
        let root = root.id();
        let label = fields.field("version_label").about(of_label);
        let label = label.text_or_empty(Version::LONGEST_LABEL);
        Self(VersionMerge {
            root: root.unwrap_or_default(),
            label,
            documents: documents(fields),
            trigger: trigger(fields),
        })
    }
}

pub(super) fn endpoints() -> [Endpoint<Call>; 7] {
    // An operation can need more rights. The answer depends on the request.
    let permission = Permission::Always(Right::To(Action::Change, Kind::Document));
    let new = |path| Endpoint::new(path, permission);
    [
        new("documents/rotate/").post("rotate", rotate),
        new("documents/edit_pdf/").post("edit_pdf", edit::<false>),
        new("documents/remove_password/").post("remove_password", remove_password::<false>),
        new("documents/{id}/edit_pdf/").post("edit_file", edit::<true>),
        new("documents/{id}/remove_password/").post("unlock_file", remove_password::<true>),
        new("documents/merge/").post("merge", merge),
        new("documents/merge_as_versions/").post("merge_as_versions", merge_as_versions),
    ]
}

async fn rotate(call: Call, body: Body<RotateRequest>) -> Result<Json<StartedJson>, Failure> {
    let request = body.read(&call.request).await?;
    let edit = PageEdit::Turn {
        degrees: request.degrees,
    };
    let selection = request.target.selection(&call).await?;
    start(&call, &selection, edit, request.mode, request.trigger).await
}

async fn edit<const GUARDED: bool>(
    call: Call,
    body: Body<EditRequest<GUARDED>>,
) -> Result<Json<StartedJson>, Failure> {
    let request = body.read(&call.request).await?;
    let edit = PageEdit::Choose {
        results: results(&request.pages)?,
        output: request.output,
    };
    let selection = DocumentSelection::Ids(request.documents);
    let mode = editor_mode(&call, request.mode, request.newest)?;
    start(&call, &selection, edit, mode, request.trigger).await
}

async fn remove_password<const GUARDED: bool>(
    call: Call,
    body: Body<PasswordRequest<GUARDED>>,
) -> Result<Json<StartedJson>, Failure> {
    let request = body.read(&call.request).await?;
    // Spaces are a part of a password, but nobody has one of spaces only.
    if request.password.trim().is_empty() {
        return Err(Failure::invalid("password", Text::FieldEmpty));
    }
    let edit = PageEdit::RemovePassword {
        password: FilePassword(request.password),
        output: request.output,
    };
    let selection = DocumentSelection::Ids(request.documents);
    let mode = editor_mode(&call, request.mode, request.newest)?;
    start(&call, &selection, edit, mode, request.trigger).await
}

async fn merge(call: Call, body: Body<MergeRequest>) -> Result<Json<StartedJson>, Failure> {
    let request = body.read(&call.request).await?;
    let selection = DocumentSelection::Ids(request.documents);
    let edit = PageEdit::Merge(request.merge);
    start(&call, &selection, edit, request.mode, request.trigger).await
}

pub(super) async fn start(
    call: &Call,
    selection: &DocumentSelection,
    edit: PageEdit,
    mode: SourceMode,
    trigger: Trigger,
) -> Result<Json<StartedJson>, Failure> {
    let request = PageRequest {
        edit,
        mode,
        trigger,
    };
    let imports = &call.request.state.imports;
    let task = imports.start_page_edit(&call.actor, selection, &request);
    Ok(Json(StartedJson::new(task.await?)))
}

async fn merge_as_versions(
    call: Call,
    body: Body<VersionsRequest>,
) -> Result<Json<StartedJson>, Failure> {
    let VersionsRequest(merge) = body.read(&call.request).await?;
    let imports = &call.request.state.imports;
    let task = imports.start_version_merge(&call.actor, &merge).await?;
    Ok(Json(StartedJson::new(task)))
}
