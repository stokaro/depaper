//! The third level of the permissions (#64): a user with every global right and without a
//! right on the object. `hidden_objects.rs` of `depaper-http` has the first two levels, the
//! visitor and the account without a right.
//!
//! Each operation in the description of the API that names an object, in its address or in
//! its content, gets the same request three times: about an object that the user cannot see,
//! about one that the user may only view, and about an own one. The last one has to work.
//! Otherwise the refusals could have another reason.
//!
//! A new operation is in this test by itself. If it fails for yours, the message says what the
//! test has to know. The test is here because an upload needs the program of the server.

#[path = "../../../crates/http/tests/common/mod.rs"]
mod common;

use std::collections::BTreeSet;

use common::description::{NEW, object_path, required, resolve};
use common::worlds::{Accounts, HIDDEN, VIEWED, VISIBLE, World};
use common::{Answer, Call, NewDocument, Part, User, text};
use serde_json::{Map, Value, json};

/// What a number in a request means.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Meaning {
    /// The operation reads or changes this object.
    Target,
    /// Another object refers to this one. The right to view it is enough for that.
    Reference,
    /// Everybody with the global right can use each of them, see [`FOR_EVERYBODY`].
    ForEverybody,
    /// No object, or one that the request only leaves out, compares or counts.
    Nothing,
}

/// The meaning of each place with a number, or with a value of any type. Somebody has to
/// decide it for a new field. A wrong `Nothing` hides a missing check.
fn meaning(operation: &str, place: &str) -> Option<Meaning> {
    use Meaning::{ForEverybody, Nothing, Reference, Target};
    let name = place.rsplit('.').next().unwrap_or(place);
    Some(match name {
        "id" if operation == "POST /api/mail_accounts/test/" => Target,
        "id" if operation == "POST /api/profile/disconnect_social_account/" => Target,
        // A trigger or an action of a workflow.
        "id" if operation.contains(" /api/workflows/") => ForEverybody,
        "document"
        | "document_id"
        | "document_ids[]"
        | "documents[]"
        | "mail_ids[]"
        | "metadata_document_id"
        | "objects[]"
        | "root_document_id"
        | "tasks[]" => Target,
        // The value of a custom field can be a list of documents.
        "add_custom_fields" | "value" => Target,
        "account"
        | "add_tags[]"
        | "assign_correspondent"
        | "assign_document_type"
        | "assign_storage_path"
        | "assign_tags[]"
        | "correspondent"
        | "document_type"
        | "filter_has_all_tags[]"
        | "filter_has_any_correspondents[]"
        | "filter_has_any_document_types[]"
        | "filter_has_any_storage_paths[]"
        | "filter_has_correspondent"
        | "filter_has_document_type"
        | "filter_has_not_correspondents[]"
        | "filter_has_not_document_types[]"
        | "filter_has_not_storage_paths[]"
        | "filter_has_not_tags[]"
        | "filter_has_storage_path"
        | "filter_has_tags[]"
        | "filter_mailrule"
        | "parent"
        | "remove_correspondents[]"
        | "remove_document_types[]"
        | "remove_storage_paths[]"
        | "remove_tags[]"
        | "sample_document"
        | "storage_path"
        | "tag"
        | "tags[]"
        | "template" => Reference,
        // Nobody looks at these values before the workflow runs, and it acts for the whole
        // archive.
        "assign_custom_fields_values" => ForEverybody,
        "assign_change_groups[]"
        | "assign_change_users[]"
        | "assign_custom_fields[]"
        | "assign_owner"
        | "assign_view_groups[]"
        | "assign_view_users[]"
        | "custom_field"
        | "field"
        | "groups[]"
        | "owner"
        | "remove_change_groups[]"
        | "remove_change_users[]"
        | "remove_custom_fields[]"
        | "remove_owners[]"
        | "remove_view_groups[]"
        | "remove_view_users[]"
        | "schedule_date_custom_field"
        | "users[]"
        | "workflow" => ForEverybody,
        // What the client has seen before. The server compares it with the documents that the
        // user can see, and hidden_objects.rs shows that the answer tells nothing else.
        "current_version_id" | "expected_ids[]" | "expected_removed_tags[]" => Nothing,
        // A selection never has a hidden document, so leaving it out changes nothing.
        "excluded_documents[]" => Nothing,
        "account_type"
        | "action"
        | "ai_suggestion_fields"
        | "archive_serial_number"
        | "assign_correspondent_from"
        | "assign_title_from"
        | "attachment_type"
        | "barcode_dpi"
        | "barcode_max_pages"
        | "consumption_scope"
        | "degrees"
        | "doc"
        | "expected_count"
        | "expiration_days"
        | "file_size"
        | "headers"
        | "height"
        | "image_dpi"
        | "imap_port"
        | "imap_security"
        | "llm_context_size"
        | "llm_embedding_chunk_size"
        | "llm_request_timeout"
        | "matching_algorithm"
        | "maximum_age"
        | "order"
        | "page"
        | "page_size"
        | "pages"
        | "params"
        | "passwords"
        | "pdf_layout"
        | "rotate"
        | "rule_type"
        | "schedule_offset_days"
        | "schedule_recurring_interval_days"
        | "source_height"
        | "source_width"
        | "sources[]"
        | "type"
        | "width"
        | "x"
        | "y"
        | "zone_source_height"
        | "zone_source_width" => Nothing,
        _ => return None,
    })
}

/// Addresses of objects on which nobody has a right of their own. The global right or the
/// role of the user decides, and `hidden_objects.rs` of `depaper-http` checks it.
const FOR_EVERYBODY: [(&str, &str); 9] = [
    (
        "/api/config/{id}/",
        "the installation has one configuration",
    ),
    (
        "/api/custom_fields/{id}/",
        "they belong to all documents (#36)",
    ),
    (
        "/api/groups/{id}/",
        "only those who manage accounts have this right",
    ),
    ("/api/logs/{id}/", "only staff reads the logs (#489)"),
    (
        "/api/users/{id}/",
        "only those who manage accounts have this right",
    ),
    (
        "/api/users/{id}/deactivate_totp/",
        "only a superuser can do it (#76)",
    ),
    (
        "/api/workflow_actions/{id}/",
        "a workflow acts for the whole archive",
    ),
    (
        "/api/workflow_triggers/{id}/",
        "a workflow acts for the whole archive",
    ),
    (
        "/api/workflows/{id}/",
        "a workflow acts for the whole archive",
    ),
];

/// An operation that does not refuse what the test expects, or that cannot work here.
struct Exception {
    operation: &'static str,
    /// The place of the object in the content, or nothing for the one in the address.
    place: &'static str,
    kind: Kind,
    because: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// The right to view the object is enough for this operation.
    ViewIsEnough,
    /// The server says the same about a hidden object as about a missing one, and does nothing
    /// with either of them.
    LeavesOut,
    /// An own object gets an error with this text, which comes after the check of the right.
    FailsLater(&'static str),
    /// Both of it: the right to view is enough, and then comes the error.
    ViewFailsLater(&'static str),
    /// This test in this file covers the operation.
    Elsewhere(&'static str, &'static str),
}

const fn exception(
    operation: &'static str,
    place: &'static str,
    kind: Kind,
    because: &'static str,
) -> Exception {
    Exception {
        operation,
        place,
        kind,
        because,
    }
}

const EXCEPTIONS: &[Exception] = {
    use Kind::{Elsewhere, FailsLater, LeavesOut, ViewFailsLater, ViewIsEnough};
    const SUGGESTIONS: &str = "crates/http/tests/suggestions.rs";
    &[
        exception(
            "GET /api/documents/{id}/ai_suggestions/",
            "",
            Elsewhere(
                SUGGESTIONS,
                "a_request_cannot_send_a_hidden_letter_or_use_another_users_cache",
            ),
            "it needs a language model",
        ),
        exception(
            "POST /api/documents/chat/",
            "document_id",
            Elsewhere(
                "crates/http/tests/suggestions/chat.rs",
                "chat_filters_the_prompt_and_the_final_references",
            ),
            "it needs a language model",
        ),
        exception(
            "POST /api/profile/disconnect_social_account/",
            "id",
            Elsewhere(
                "crates/http/tests/profile.rs",
                "a_user_removes_only_the_own_links",
            ),
            "it needs an account at an identity provider",
        ),
        exception(
            "GET /api/tasks/{id}/original/",
            "",
            Elsewhere(
                "crates/http/tests/tasks.rs",
                "only_the_scan_sender_and_admin_can_download_an_original",
            ),
            "it needs a scan that could not be imported",
        ),
        exception(
            "GET /api/ocr_templates/document-page-image/{doc_id}/{page}/",
            "",
            Elsewhere(
                "crates/http/tests/ocr_templates.rs",
                "a_preview_needs_both_rights_and_hides_other_peoples_documents",
            ),
            "it needs PDFium",
        ),
        exception(
            "POST /api/trash/restore/",
            "documents[]",
            Elsewhere(
                "apps/depaper/tests/bulk_edits.rs",
                "a_restore_leaves_out_what_somebody_else_has_deleted",
            ),
            "a task checks the rights, and its result has what it has left out",
        ),
        exception(
            "GET /api/documents/{id}/thumb/",
            "",
            FailsLater("The file of this document is missing"),
            "the documents of this test have no thumbnail",
        ),
        exception(
            "DELETE /api/documents/{id}/versions/{version_id}/",
            "",
            FailsLater("The first file goes only together with its document"),
            "the documents of this test have one file",
        ),
        exception(
            "DELETE /api/documents/{id}/notes/",
            "",
            FailsLater("Not found."),
            "the notes of this test belong to other documents, and a refusal says another thing",
        ),
        exception(
            "POST /api/documents/email/",
            "documents[]",
            ViewFailsLater("The mail was not sent"),
            "whoever can view a document can send it (#90), and this test has no mail server",
        ),
        exception(
            "POST /api/documents/{id}/email/",
            "",
            ViewFailsLater("The mail was not sent"),
            "whoever can view a document can send it (#90), and this test has no mail server",
        ),
        exception(
            "POST /api/mail_accounts/test/",
            "id",
            FailsLater("cannot sign in to this mail server"),
            "this test has no mail server",
        ),
        exception(
            "POST /api/documents/bulk_download/",
            "documents[]",
            ViewIsEnough,
            "whoever can view a document can download it (#95)",
        ),
        exception(
            "POST /api/documents/selection_data/",
            "documents[]",
            ViewIsEnough,
            "it only counts labels (#91)",
        ),
        exception(
            "POST /api/documents/{id}/share_links/create/",
            "",
            ViewIsEnough,
            "a link gives no more than its creator can open, see docs/share-links.md",
        ),
        exception(
            "POST /api/share_links/",
            "document",
            ViewIsEnough,
            "a link gives no more than its creator can open, see docs/share-links.md",
        ),
        exception(
            "POST /api/share_link_bundles/",
            "document_ids[]",
            ViewIsEnough,
            "a bundle has only what its creator can open, see docs/share-links.md",
        ),
        exception(
            "POST /api/storage_paths/test/",
            "document",
            ViewIsEnough,
            "it shows the name that a file would get, and moves nothing (#33)",
        ),
        exception(
            "POST /api/ocr_templates/test-zone/",
            "document",
            ViewIsEnough,
            "it reads a part of a page, and stores nothing (#203)",
        ),
        exception(
            "PATCH /api/documents/{id}/",
            "remove_tags[]",
            LeavesOut,
            "a tag that is not on the document has nothing to lose",
        ),
        exception(
            "PUT /api/documents/{id}/",
            "remove_tags[]",
            LeavesOut,
            "a tag that is not on the document has nothing to lose",
        ),
        exception(
            "POST /api/tasks/cancel/",
            "tasks[]",
            LeavesOut,
            "the answer has the number of canceled tasks",
        ),
    ]
};

/// The IDs that one question uses.
#[derive(Clone, Copy, Debug)]
struct Ids {
    hidden: i64,
    /// Not all kinds of objects can be shared.
    viewed: Option<i64>,
    own: i64,
}

/// One object of an operation.
struct Question {
    operation: String,
    method: String,
    path: String,
    /// The place in the content, or nothing for the address.
    place: Option<String>,
    meaning: Meaning,
    /// The fields that the description asks for.
    required: Map<String, Value>,
    is_form: bool,
}

impl Question {
    fn exception(&self) -> Option<&'static Exception> {
        EXCEPTIONS.iter().find(|exception| {
            exception.operation == self.operation
                && exception.place == self.place.as_deref().unwrap_or_default()
        })
    }

    fn name(&self) -> String {
        match &self.place {
            Some(place) => format!("{} with `{place}`", self.operation),
            None => self.operation.clone(),
        }
    }

    /// A content that works if the user may use the object.
    fn content(&self, id: i64, field: i64, number: usize) -> Value {
        let place = self.place.as_deref();
        let mut content = special_content(&self.operation, place, id)
            .unwrap_or_else(|| self.required.clone().into());
        if let Some(place) = place {
            let value = match place.rsplit('.').next() {
                Some("value") => json!([id]),
                Some("add_custom_fields") => json!({ field.to_string(): [id] }),
                _ => id.into(),
            };
            put(&mut content, place, &value);
            if place == "custom_fields[].value" {
                content["custom_fields"][0]["field"] = field.into();
            }
        }
        // One owner cannot have two objects with the same name.
        for value in content
            .as_object_mut()
            .into_iter()
            .flat_map(Map::values_mut)
        {
            if value == NEW {
                *value = format!("{NEW} {number}").into();
            }
        }
        content
    }

    async fn ask(&self, user: &User<'_>, id: i64, field: i64, number: usize) -> Answer {
        // A reference from an own object, and this one is not the object that it names.
        let target = if self.place.is_some() { VISIBLE[1] } else { id };
        let mut path = object_path(&self.path, target);
        if self.operation == "DELETE /api/documents/{id}/notes/" {
            // It refuses a request without the number of a note.
            path += &format!("?id={id}");
        }
        let call = user.request(&self.method, &path);
        let content = self.content(id, field, number);
        let call = match self.method.as_str() {
            "GET" | "DELETE" => call,
            _ if self.is_form => form(call, &content),
            _ => call.json(&content),
        };
        call.send().await
    }
}

/// Contents that the description alone cannot give. The object of the question comes into its
/// place later, if it has one in the content.
fn special_content(operation: &str, place: Option<&str>, id: i64) -> Option<Value> {
    let [_, document] = VISIBLE;
    let pages = json!([{ "page": 1 }]);
    let (method, path) = operation.split_once(' ')?;
    let place = place.unwrap_or_default();
    let name = place.rsplit('.').next().unwrap_or_default();
    // A filter for the name of a file is necessary for a trigger that runs before the import.
    let trigger = json!({ "type": if name == "filter_mailrule" { 1 } else { 2 } });
    Some(match (path, place) {
        ("/api/documents/bulk_edit/", "documents[]") => {
            json!({ "method": "set_correspondent", "parameters": { "correspondent": null } })
        }
        ("/api/documents/bulk_edit/", _) => {
            let (method, parameters) = match name {
                "correspondent" => ("set_correspondent", json!({})),
                "document_type" => ("set_document_type", json!({})),
                "storage_path" => ("set_storage_path", json!({})),
                "tag" => ("add_tag", json!({})),
                "add_tags[]" => ("modify_tags", json!({ "remove_tags": [] })),
                "remove_tags[]" => ("modify_tags", json!({ "add_tags": [] })),
                "add_custom_fields" => (
                    "modify_custom_fields",
                    json!({ "remove_custom_fields": [] }),
                ),
                "metadata_document_id" => ("merge", json!({})),
                _ => return None,
            };
            let documents = match name {
                "metadata_document_id" => json!([id, document]),
                _ => json!([document]),
            };
            json!({ "documents": documents, "method": method, "parameters": parameters })
        }
        ("/api/documents/email/", _) | ("/api/documents/{id}/email/", _) => {
            json!({ "addresses": "ada@example.test", "subject": "A letter", "message": "Here it is" })
        }
        ("/api/documents/edit_pdf/", _) => json!({ "operations": pages }),
        ("/api/documents/{id}/edit_pdf/" | "/api/documents/{id}/remove_password/", _) => json!({
            "current_version_id": if place.is_empty() { id } else { document },
            "documents": [id],
            "operations": pages,
            "password": "a password",
            "source_mode": "explicit_selection",
        }),
        ("/api/documents/merge_as_versions/", _) => {
            json!({ "documents": [id, document], "root_document_id": id })
        }
        ("/api/documents/merge/", "metadata_document_id") => {
            json!({ "documents": [id, document] })
        }
        ("/api/documents/rotate/", _) => json!({ "degrees": 90 }),
        ("/api/documents/run_zone_ocr/", "template") => json!({ "documents": [document] }),
        ("/api/documents/{id}/versions/{version_id}/", _) if method == "PATCH" => {
            json!({ "version_label": "Signed" })
        }
        ("/api/ocr_templates/test-zone/", _) => json!({ "zone": { "width": 2, "height": 3 } }),
        ("/api/workflow_triggers/" | "/api/workflow_triggers/{id}/", _) => trigger,
        ("/api/workflows/schedule_preview/", _) => json!({ "triggers": [trigger] }),
        ("/api/workflows/" | "/api/workflows/{id}/", _) => {
            json!({ "name": NEW, "triggers": [trigger], "actions": [{ "type": 1 }] })
        }
        _ => return None,
    })
}

/// Puts the value at this place, for example at `parameters.add_tags[]`.
fn put(content: &mut Value, place: &str, value: &Value) {
    let (name, rest) = match place.split_once('.') {
        Some((name, rest)) => (name, Some(rest)),
        None => (place, None),
    };
    let field = match name.strip_suffix("[]") {
        Some(name) if !content[name][0].is_null() => &mut content[name][0],
        Some(name) => {
            content[name] = json!([null]);
            &mut content[name][0]
        }
        None => &mut content[name],
    };
    match rest {
        Some(rest) => put(field, rest, value),
        None => *field = value.clone(),
    }
}

/// The places of numbers and of values of any type in a content.
fn places(root: &Value, schema: &Value, before: &str, found: &mut Vec<String>) {
    let schema = resolve(root, schema);
    for (name, field) in schema["properties"].as_object().into_iter().flatten() {
        let mut path = format!("{before}{name}");
        let mut value = resolve(root, field);
        while value["items"].is_object() {
            path.push_str("[]");
            value = resolve(root, &value["items"]);
        }
        let has_number = match &value["type"] {
            Value::Array(kinds) => kinds.iter().any(|kind| kind == "integer"),
            Value::Null => true,
            kind => kind == "integer",
        };
        match has_number {
            true => found.push(path),
            false => places(root, value, &format!("{path}."), found),
        }
    }
}

/// The content as a browser sends it, with a file.
fn form<'a>(call: Call<'a>, content: &Value) -> Call<'a> {
    let fields = content.as_object().into_iter().flatten();
    let fields: Vec<_> = fields
        .flat_map(|(name, value)| match value {
            Value::Array(all) => all.iter().map(|one| (name, one.to_string())).collect(),
            one => vec![(name, one.to_string())],
        })
        .collect();
    let mut parts: Vec<_> = fields
        .iter()
        .map(|(name, value)| text(name, value))
        .collect();
    parts.push(Part {
        name: "document",
        file: Some("letter.txt"),
        content: b"The text of a letter",
    });
    call.parts(&parts)
}

/// Every object that the API can name, and each problem with the list of numbers.
fn questions(schema: &Value, problems: &mut Vec<String>) -> Vec<Question> {
    const FORM: &str = "multipart/form-data";
    let mut questions = Vec::new();
    for (path, operations) in schema["paths"].as_object().unwrap() {
        for (verb, description) in operations.as_object().unwrap() {
            let method = verb.to_ascii_uppercase();
            let operation = format!("{method} {path}");
            let contents = &description["requestBody"]["content"];
            let is_form = contents["application/json"].is_null() && !contents[FORM].is_null();
            let kind = if is_form { FORM } else { "application/json" };
            let content = resolve(schema, &contents[kind]["schema"]);
            let mut asked = Vec::new();
            let is_open = FOR_EVERYBODY.iter().any(|(open, _)| open == path);
            if path.contains('{') && !is_open {
                asked.push((None, Meaning::Target));
            }
            let mut numbers = Vec::new();
            places(schema, content, "", &mut numbers);
            for place in numbers {
                match meaning(&operation, &place) {
                    Some(meaning @ (Meaning::Target | Meaning::Reference)) => {
                        asked.push((Some(place), meaning));
                    }
                    Some(Meaning::ForEverybody | Meaning::Nothing) => {}
                    None => problems.push(format!(
                        "{operation} has the new field `{place}`. Say in `meaning` whether it \
                         names an object that can belong to somebody."
                    )),
                }
            }
            questions.extend(asked.into_iter().map(|(place, meaning)| Question {
                operation: operation.clone(),
                method: method.clone(),
                path: path.clone(),
                place,
                meaning,
                required: required(content, VISIBLE[0]),
                is_form,
            }));
        }
    }
    questions
}

/// An archive with objects of several users, and a custom field for a list of documents.
struct Archive<'a> {
    world: &'a World,
    accounts: Accounts<'a>,
    field: i64,
}

impl<'a> Archive<'a> {
    async fn new(world: &'a World) -> Self {
        let accounts = world.accounts().await;
        let field = json!({ "name": "Links", "data_type": "documentlink" });
        let field = accounts.reader.create("/api/custom_fields/", field).await;
        Self {
            world,
            accounts,
            field: field["id"].as_i64().unwrap(),
        }
    }

    /// A new document of this user.
    async fn document(&self, user: &User<'_>) -> i64 {
        let new = NewDocument {
            owner: Some(user.id),
            ..NewDocument::default()
        };
        new.insert(&self.world.server.test.database).await
    }

    async fn in_trash(&self, user: &User<'_>) -> i64 {
        let id = self.document(user).await;
        let path = format!("/api/documents/{id}/");
        assert_eq!(user.delete(&path).await.status, 204);
        id
    }

    /// The return of a document from the trash, as this user has started it.
    async fn restore(&self, user: &User<'_>) -> i64 {
        let trashed = json!({ "documents": [self.in_trash(user).await] });
        let started = user.send("POST", "/api/trash/restore/", trashed).await;
        started.ok()["id"].as_i64().unwrap()
    }

    /// The objects for a question. Most of them are there already, and some questions need an
    /// object in another state, or one that nobody misses after the operation.
    async fn ids(&self, question: &Question) -> Ids {
        let Accounts { reader, other, .. } = &self.accounts;
        let usual = Ids {
            hidden: HIDDEN[0],
            viewed: Some(VIEWED),
            own: VISIBLE[0],
        };
        match (&*question.operation, question.place.as_deref()) {
            ("POST /api/trash/" | "POST /api/trash/restore/", _) => Ids {
                hidden: self.in_trash(other).await,
                viewed: None,
                own: self.in_trash(reader).await,
            },
            ("GET /api/trash/restore/{id}/", _) => Ids {
                hidden: self.restore(other).await,
                viewed: None,
                own: self.restore(reader).await,
            },
            ("POST /api/documents/merge_as_versions/", _) => Ids {
                own: self.document(reader).await,
                ..usual
            },
            // The file has to belong to the document in the address.
            (
                "POST /api/documents/{id}/edit_pdf/" | "POST /api/documents/{id}/remove_password/",
                Some(_),
            ) => Ids {
                own: VISIBLE[1],
                ..usual
            },
            // Tags of others are below the usual one.
            ("DELETE /api/tags/{id}/", _) => {
                let tag = reader
                    .create("/api/tags/", json!({ "name": "Alone" }))
                    .await;
                Ids {
                    own: tag["id"].as_i64().unwrap(),
                    ..usual
                }
            }
            _ => usual,
        }
    }
}

fn is_refused(answer: &Answer) -> bool {
    matches!(answer.status.as_u16(), 400 | 403 | 404)
}

/// The status and the start of the text.
fn shown(answer: &Answer) -> String {
    let text: String = answer.text.chars().take(300).collect();
    format!("{} {text}", answer.status.as_u16())
}

/// Nobody has an object with this number.
const MISSING: i64 = 99_999;

#[tokio::test]
async fn each_operation_needs_a_right_on_its_object() {
    let mut problems = Vec::new();
    let mut world = World::new("amber", true).await;
    let before = world.rows_of_others().await;
    let questions = questions(world.server.schema(), &mut problems);
    let kind = |question: &Question| question.exception().map(|exception| exception.kind);
    let (archive, mut number) = (Archive::new(&world).await, 0);
    for question in &questions {
        let (name, kind) = (question.name(), kind(question));
        if matches!(kind, Some(Kind::Elsewhere(..))) {
            continue;
        }
        let ids = archive.ids(question).await;
        let mut ask = async |id| {
            number += 1;
            let reader = &archive.accounts.reader;
            question.ask(reader, id, archive.field, number).await
        };
        let hidden = ask(ids.hidden).await;
        let is_right = match kind {
            Some(Kind::LeavesOut) => hidden.status == ask(MISSING).await.status,
            Some(Kind::FailsLater(text) | Kind::ViewFailsLater(text)) => {
                is_refused(&hidden) && !hidden.text.contains(text)
            }
            _ => is_refused(&hidden),
        };
        if !is_right {
            problems.push(format!(
                "{name} does not refuse an object that the user cannot see. Check the right on \
                 the object in depaper-core, see docs/api-resources.md. The answer: {}",
                shown(&hidden)
            ));
        }
        // To read an object, or to refer to it, the right to view it is enough.
        let changes = question.method != "GET" && question.meaning == Meaning::Target;
        let Some(viewed) = ids.viewed.filter(|_| changes) else {
            continue;
        };
        let viewed = ask(viewed).await;
        let is_right = match kind {
            Some(Kind::ViewIsEnough) => viewed.status.is_success(),
            Some(Kind::ViewFailsLater(text)) => viewed.text.contains(text),
            Some(Kind::LeavesOut) => viewed.status == hidden.status,
            Some(Kind::FailsLater(text)) => is_refused(&viewed) && !viewed.text.contains(text),
            _ => is_refused(&viewed),
        };
        if !is_right {
            problems.push(format!(
                "{name} gives this answer for an object that the user may only view: {}. Check \
                 the right to change or to delete it. If the task says that the right to view is \
                 enough, add the operation to `EXCEPTIONS` as `ViewIsEnough`, with the reason.",
                shown(&viewed)
            ));
        }
    }
    drop(archive);
    let after = world.rows_of_others().await;
    if before != after {
        let mut rows = before.iter().zip(&after);
        let changed = rows.find(|(before, after)| before != after);
        problems.push(format!(
            "the user changed an object of somebody else. Before and after: {changed:?}"
        ));
    }

    // The same requests work for own objects, in an archive where nothing has happened yet.
    // What removes an object comes after everything that needs one.
    let world = World::new("amber", true).await;
    let archive = Archive::new(&world).await;
    let mut in_order: Vec<_> = questions.iter().collect();
    in_order.sort_by_key(|question| {
        let removes = question.operation.contains("_delete/") || question.method == "DELETE";
        let owns_others =
            question.path.contains("accounts") || question.path == "/api/documents/{id}/";
        (question.method != "GET", removes, removes && owns_others)
    });
    for question in in_order {
        let kind = kind(question);
        if matches!(kind, Some(Kind::Elsewhere(..))) {
            continue;
        }
        let ids = archive.ids(question).await;
        number += 1;
        let reader = &archive.accounts.reader;
        let own = question.ask(reader, ids.own, archive.field, number).await;
        let is_right = match kind {
            Some(Kind::FailsLater(text) | Kind::ViewFailsLater(text)) => own.text.contains(text),
            _ => own.status.is_success(),
        };
        if !is_right {
            problems.push(format!(
                "{} does not work for an own object, so this test cannot say why it refuses the \
                 others. Add a content that works to `special_content`, or an object in the right \
                 state to `Archive::ids`. If it cannot work in this test, add it to `EXCEPTIONS`. \
                 The request: {}. The answer: {}",
                question.name(),
                question.content(ids.own, archive.field, number),
                shown(&own)
            ));
        }
    }
    check_exceptions(&questions, &mut problems);
    let count = problems.len();
    assert!(count == 0, "{count} problems:\n{}", problems.join("\n"));
}

/// An exception without its operation or its test hides what comes next.
fn check_exceptions(questions: &[Question], problems: &mut Vec<String>) {
    for exception in EXCEPTIONS {
        let Exception {
            operation, because, ..
        } = exception;
        let mut found = questions.iter().filter_map(Question::exception);
        if !found.any(|found| std::ptr::eq(found, exception)) {
            problems.push(format!(
                "{operation} is not there, so remove its exception: {because}"
            ));
        }
        if let Kind::Elsewhere(file, test) = exception.kind {
            let text = std::fs::read_to_string(format!("../../{file}")).unwrap_or_default();
            if !text.contains(&format!("async fn {test}(")) {
                problems.push(format!(
                    "{file} has no test {test}, which covers {operation}"
                ));
            }
        }
    }
    let paths: BTreeSet<_> = questions.iter().map(|question| &*question.path).collect();
    for (path, because) in FOR_EVERYBODY {
        // Their contents can still name objects of users, but the address never does.
        let asks = |question: &Question| question.path == path && question.place.is_none();
        assert!(!questions.iter().any(asks), "{path}: {because}");
    }
    assert!(
        paths.len() > 50,
        "the description has only {} paths",
        paths.len()
    );
}
