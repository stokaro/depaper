//! Each function that changes something in the search index writes a new stamp
//! for the documents, and each one that changes a document writes an event for
//! the live connections. A new table or function makes these tests fail until it
//! is in one of the lists.

mod common;
#[path = "common/files.rs"]
mod files;
#[path = "common/many.rs"]
mod many;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use common::documents::insert;
use common::{NewDocument, NewFile, Test, TestDatabase, named, random_password};
use depaper_core::{
    Actor, BulkInput, Correspondent, CustomField, CustomFieldInput, DataType, Document,
    DocumentInput, DocumentType, Editable, Error, Group, GroupInput, LabelSelection, MailAccount,
    MailAccountInput, MailRule, MailRuleInput, NewPassword, NoteInput, OcrTemplate,
    OcrTemplateInput, SavedView, SavedViewInput, Secret, SharingInput, StoragePath,
    StoragePathInput, Tag, TagInput, User, UserInput, Workflow, WorkflowAction,
    WorkflowActionInput, WorkflowInput, WorkflowTrigger, WorkflowTriggerInput,
};
use depaper_database::System;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Func, Order, Query};
use files::Files;
use serde_json::json;

/// The tables that `search::entries` reads, and the documents of a row.
const IN_THE_INDEX: [(&str, &str); 9] = [
    ("depaper_documents", "SELECT ROW.id"),
    ("depaper_document_files", "SELECT ROW.document_id"),
    (
        "depaper_document_texts",
        "SELECT document_id FROM depaper_document_files WHERE id = ROW.file_id",
    ),
    (
        "depaper_document_barcodes",
        "SELECT document_id FROM depaper_document_files WHERE id = ROW.file_id",
    ),
    ("depaper_document_tags", "SELECT ROW.document_id"),
    (
        "depaper_custom_fields",
        "SELECT document_id FROM depaper_custom_field_values WHERE field_id = ROW.id",
    ),
    ("depaper_custom_field_values", "SELECT ROW.document_id"),
    ("depaper_document_links", "SELECT ROW.document_id"),
    ("depaper_notes", "SELECT ROW.document_id"),
];

/// Columns of these tables that no search depends on. All others count, also
/// new ones.
const NOT_IN_THE_INDEX: [(&str, &str); 2] = [
    // The database decides who sees a document.
    ("depaper_documents", "owner_id"),
    // The index knows only the ID, and each search brings the names. If a user
    // is gone, the ID has no name.
    ("depaper_notes", "author_id"),
];

/// Tables without anything for the index. The names of tags, correspondents,
/// document types, storage paths and users come with each search.
const OTHER_TABLES: &[&str] = &[
    "depaper_api_tokens",
    "depaper_configuration",
    "depaper_correspondents",
    "depaper_document_types",
    "depaper_group_permissions",
    "depaper_file_identities",
    "depaper_folder_files",
    "depaper_groups",
    "depaper_history_entries",
    "depaper_installation",
    "depaper_job_runs",
    "depaper_live_events",
    "depaper_mail_accounts",
    "depaper_mail_rule_tags",
    "depaper_mail_rules",
    "depaper_mails_in_work",
    "depaper_object_group_grants",
    "depaper_object_user_grants",
    "depaper_ocr_templates",
    "depaper_ocr_zones",
    "depaper_processed_mails",
    "depaper_provider_sign_ins",
    "depaper_saved_view_rules",
    "depaper_saved_views",
    "depaper_scan_parts",
    "depaper_scan_sides",
    "depaper_scan_sources",
    // Both belong to Ptah.
    "depaper_schema_migrations",
    "depaper_schema_migrations_log",
    "depaper_search_stamps",
    "depaper_second_factors",
    "depaper_sessions",
    "depaper_share_link_bundle_documents",
    "depaper_share_link_bundles",
    "depaper_share_links",
    "depaper_social_accounts",
    "depaper_storage_paths",
    "depaper_tags",
    "depaper_tasks",
    "depaper_unfinished_bundle_files",
    "depaper_unfinished_imports",
    "depaper_unfinished_moves",
    "depaper_unfinished_removals",
    "depaper_upload_keys",
    "depaper_user_email_addresses",
    "depaper_user_groups",
    "depaper_user_permissions",
    "depaper_user_preferences",
    "depaper_users",
    "depaper_workflow_action_objects",
    "depaper_workflow_actions",
    "depaper_workflow_deliveries",
    "depaper_workflow_emails",
    "depaper_workflow_events",
    "depaper_workflow_runs",
    "depaper_workflow_trigger_objects",
    "depaper_workflow_triggers",
    "depaper_workflow_webhooks",
    "depaper_workflows",
];

/// Public functions that do not write to the tables of the index. The imports of
/// `queue`, the `Moves`, the `Renewals`, the `Restore` and the `WorkflowRuns` need the
/// server program. So `imports.rs`, `moves.rs`, `read_again.rs`, `export_imports.rs`,
/// `workflow_updates.rs` and `workflow_by_hand.rs` in `apps/depaper/tests` check
/// their stamps, including manual and scheduled changes written through `StoredRuns`.
/// The retagger also has a live index test in `apps/depaper/tests/search.rs`.
const OTHER_FUNCTIONS: &[&str] = &[
    "AccountNotice::collect",
    "AccountNotice::language",
    "Actor::require_all",
    "Archive::account_of_link",
    "Archive::acknowledge_tasks",
    "Archive::appearance",
    "Archive::automatic_session",
    "Archive::by_session",
    "Archive::by_token",
    "Archive::cancel_tasks",
    "Archive::change_profile",
    "Archive::check_code",
    "Archive::check_download",
    "Archive::check_media",
    "Archive::check_notes",
    "Archive::check_password",
    "Archive::check_version",
    "Archive::client_second_step",
    "Archive::client_session",
    "Archive::close",
    "Archive::complete_words",
    "Archive::configuration",
    "Archive::confirm_address",
    "Archive::confirmation",
    "Archive::connect_mail",
    "Archive::count_characters",
    "Archive::count_documents",
    "Archive::count_mailboxes",
    "Archive::mail_workflows",
    "Archive::count_selection",
    "Archive::count_task_choices",
    "Archive::count_tasks",
    "Archive::create_administrator",
    "Archive::create_first_administrator",
    "Archive::create_share_link",
    "Archive::create_share_link_bundle",
    "Archive::delete_share_link",
    "Archive::delete_share_link_bundle",
    "Archive::document_for_version",
    "Archive::document_of_file",
    "Archive::documents_for_download",
    "Archive::embedding_status",
    "Archive::end_client_code",
    "Archive::end_client_session",
    "Archive::end_second_step",
    "Archive::end_session",
    "Archive::existing_token",
    "Archive::export",
    "Archive::export_with_names",
    "Archive::finish_client_code",
    "Archive::finish_second_step",
    "Archive::forget_live_events",
    "Archive::forget_mails",
    "Archive::get",
    "Archive::get_details",
    "Archive::has_no_mail_run",
    "Archive::history",
    "Archive::index_embeddings",
    "Archive::is_coming_thumbnail",
    "Archive::is_new",
    "Archive::keep_search_index",
    "Archive::learn_labels",
    "Archive::learn_when_needed",
    "Archive::link_provider",
    "Archive::list",
    "Archive::list_found",
    "Archive::listen",
    "Archive::listen_with_imports",
    "Archive::mail_login",
    "Archive::new_password_links",
    "Archive::newest_version",
    "Archive::next_serial_number",
    "Archive::note_check",
    "Archive::notes",
    "Archive::open",
    "Archive::open_version",
    "Archive::order_waiting_bundles",
    "Archive::original_scan",
    "Archive::own_account",
    "Archive::pack_share_link_bundle",
    "Archive::page_text",
    "Archive::pending_provider_signup",
    "Archive::ping",
    "Archive::plan_embeddings",
    "Archive::plan_training",
    "Archive::preferences",
    "Archive::profile",
    "Archive::provider_sign_in",
    "Archive::proxy_session",
    "Archive::prune_history",
    "Archive::quick_documents",
    "Archive::rebuild_search_index",
    "Archive::record_first_visit",
    "Archive::record_mail",
    "Archive::remove_expired_bundles",
    "Archive::remove_expired_sessions",
    "Archive::renew_password",
    "Archive::renew_token",
    "Archive::renewed",
    "Archive::repair_search_index",
    "Archive::replace_password",
    "Archive::request_mail_fetch",
    "Archive::save_preferences",
    "Archive::seal_configuration",
    "Archive::seal_mail_accounts",
    "Archive::seal_workflows",
    "Archive::search",
    "Archive::similar_documents",
    "Archive::second_step",
    "Archive::share_labels",
    "Archive::share_links_of",
    "Archive::sign_up",
    "Archive::sign_up_with_provider",
    "Archive::start_client_session",
    "Archive::start_provider_signup",
    "Archive::start_provider_step",
    "Archive::start_second_step",
    "Archive::start_session",
    "Archive::statistics",
    "Archive::stop_listening",
    "Archive::stopped_share_links",
    "Archive::stored_version",
    "Archive::summarize_tasks",
    "Archive::tag_named",
    "Archive::take_provider_step",
    "Archive::token_for",
    "Archive::token_for_app",
    "Archive::token_of",
    "Archive::turn_for_document_mail",
    "Archive::turn_off_second_factor",
    "Archive::turn_off_second_factor_of",
    "Archive::turn_on_second_factor",
    "Archive::unlink",
    "Archive::user_named",
    "Archive::usual_mail_schedule",
    "Archive::versions_to_send",
    "Archive::visit_share_link",
    "Archive::wait_for_client_code",
    "Archive::approved_workflows",
    "Archive::waiting_workflows",
    "AutomaticLabels::read",
    "AutomaticLabels::selected",
    "ByHand::check",
    "ByHand::run",
    "Copies::find",
    "Documents::messages",
    "Documents::of",
    "Entries::add",
    "Entries::finish",
    "Entries::next",
    "Entries::read",
    "Event::documents_changed",
    "Event::write",
    "ExportNote::numbers",
    "ExportNote::of",
    "ExportNote::write",
    "Eyes::look",
    "Eyes::may_use",
    "Eyes::of_everybody",
    "Eyes::of_user",
    "FolderFiles::finish",
    "FolderFiles::forget",
    "FolderFiles::offer",
    "FolderFiles::taken",
    "ImportedRow::end",
    "ImportedRow::find",
    "ImportedRow::follow",
    "FieldQuery::fits",
    "Imports::add",
    "Imports::add_for_document",
    "Imports::change_configuration",
    "Imports::change_configuration_with_models",
    "Imports::configuration_in_use",
    "Imports::file_facts",
    "Imports::ocr_page",
    "Imports::properties",
    "Imports::queue",
    "Imports::receive",
    "Imports::remote_ocr_status",
    "Imports::reset_configuration",
    "Imports::run_zone_ocr",
    "Imports::start_job",
    "Imports::start_page_edit",
    "Imports::suggestions",
    "Imports::test_ocr_zone",
    "Imports::try_file_name",
    "Imports::workflows_with_mistakes",
    "InterruptedRestores::remove",
    "InterruptedRestores::verified_originals",
    "Journal::open",
    "Journal::read",
    "Keeper::step",
    "LabelRules::read",
    "LabelRules::selected",
    "Listener::lookup_imports",
    "Listener::next",
    "Looks::find",
    "Made::add",
    "Mailroom::act",
    "Mailroom::fetch",
    "Mailroom::fetch_accounts",
    "Mailroom::fetch_all",
    "Mailroom::follow_up",
    "Mailroom::newest_mail",
    "Match::is_still_there",
    "Match::step",
    "Archive::watch_embeddings",
    "Chat::next_part",
    "Embeddings::check",
    "Embeddings::encode",
    "Models::chat",
    "Models::chat_enabled",
    "Models::embeddings",
    "Models::enabled",
    "Models::suggestions",
    "Reply::read",
    "OcrTemplate::read_zones",
    "Moves::rename_all",
    "Moves::repair",
    "Moves::retag",
    "Moves::run",
    "Naming::of_new",
    "Naming::of_stored",
    "Naming::of_version",
    "NewDocument::subject",
    "NewFile::content",
    "Note::save",
    "Note::write",
    "OldFiles::new",
    "OfMail::add",
    "Passwords::check",
    "Passwords::hash",
    "PlacesById::enter",
    "PlacesById::enter_as",
    "PreparedExport::publish",
    "Queue::slot",
    "Question::better_names",
    "Question::free_archive_name",
    "Question::free_names",
    "Question::holders",
    "Question::holders_by_name",
    "Question::read",
    "Question::recheck",
    "Received::write",
    "Opened::password",
    "Removals::run",
    "Renewals::finish",
    "Renewals::read_all",
    "Renewals::run",
    "Renewals::unread",
    "Renewed::is_written",
    "Renewed::write",
    "Restore::alone",
    "Restore::check",
    "Restore::finish",
    "Restore::has_documents",
    "Restore::store",
    "Retag::preview",
    "Sanity::check",
    "Service::call",
    "Service::prepare",
    "ScheduledRuns::check",
    "ScheduledRuns::preview",
    "Settlement::write",
    "Shares::visit",
    "ShownViews::read",
    "StoredRuns::write",
    "Strangers::read",
    "SystemWatch::status",
    "Trash::count_old",
    "Trash::finish",
    "Trash::list",
    "Trash::remove_bundle_files",
    "Trash::restore_status",
    "Trash::start_restore",
    "Tree::read",
    "Turns::take",
    "WorkflowRuns::deliver_waiting",
    "WorkflowRuns::run",
    "WorkflowRuns::run_waiting",
    "Workflows::read",
    "Workflows::read_one",
    "Workflows::run",
];

/// These work with every type that has `Editable`.
const FOR_EACH_TYPE: [&str; 3] = ["Archive::create", "Opened::save", "Archive::delete"];
const FOR_DOCUMENTS: [&str; 14] = [
    "Imports::start_version_merge",
    "Archive::add_note",
    "Archive::delete_note",
    "Opened::change",
    "Opened::save_if",
    "Archive::start_bulk_edit",
    "Archive::delete_labels",
    "Archive::label_version",
    "Archive::move_version_to_trash",
    "Archive::move_to_trash",
    "Archive::trash_compared",
    "Trash::restore",
    "Trash::empty",
    "Trash::empty_old",
];

fn source_files(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        match path.is_dir() {
            true => source_files(&path, files),
            false => files.push(path),
        }
    }
}

/// The text of each source file of this crate.
fn sources() -> impl Iterator<Item = String> {
    let mut files = Vec::new();
    let folder = std::env::current_dir().unwrap().join("src");
    source_files(&folder, &mut files);
    files
        .into_iter()
        .map(|file| fs::read_to_string(file).unwrap())
}

/// The name at the start of a text.
fn name(text: &str) -> &str {
    let end = text.find(|character: char| !character.is_alphanumeric() && character != '_');
    &text[..end.unwrap_or(text.len())]
}

/// The public functions that return a future, as `Type::name`. A name alone
/// says too little: `add` and `write` are there for several types.
fn functions(source: &str) -> Vec<String> {
    let mut functions = Vec::new();
    let mut of = String::new();
    let mut start = 0;
    for line in source.split_inclusive('\n') {
        let signature = source[start..].split(['{', ';']).next().unwrap();
        start += line.len();
        if let Some(header) = line.strip_prefix("impl") {
            of = format!("{}::", name(behind_generics(header)));
        } else if line.starts_with('}') {
            of.clear();
        }
        let line = line.trim_start();
        let is_async = line.starts_with("pub async fn ");
        let function = line
            .strip_prefix("pub async fn ")
            .or_else(|| line.strip_prefix("pub fn "));
        if let Some(function) = function
            && (is_async || signature.contains("Future"))
        {
            functions.push(format!("{of}{}", name(function)));
        }
    }
    functions
}

/// The rest of the header of an `impl` block. It starts with the type.
fn behind_generics(header: &str) -> &str {
    let mut depth = 0;
    let end = header.find(|character| {
        match character {
            '<' => depth += 1,
            '>' => depth -= 1,
            _ => {}
        }
        depth == 0
    });
    header[end.unwrap_or(0)..].trim_start_matches(['>', ' '])
}

/// Notes in a table of its own which documents get other data.
async fn watch(test: &Test) {
    test.sql("CREATE TABLE changed_documents (id INTEGER)")
        .await;
    test.sql("CREATE TABLE touched_documents (id INTEGER)")
        .await;
    test.sql(
        "CREATE TRIGGER touched BEFORE UPDATE OF modified_at, deleted_at ON depaper_documents \
         BEGIN INSERT INTO touched_documents VALUES (NEW.id); END",
    )
    .await;
    for (table, documents) in IN_THE_INDEX {
        let mut columns = columns(test, table).await;
        columns.retain(|column| !NOT_IN_THE_INDEX.contains(&(table, column)));
        for (event, row) in [
            ("INSERT".to_owned(), "NEW"),
            ("DELETE".to_owned(), "OLD"),
            (format!("UPDATE OF {}", columns.join(", ")), "NEW"),
        ] {
            let name = format!("{table}_{}", &event[..6]);
            let documents = documents.replace("ROW", row);
            test.sql(&format!(
                "CREATE TRIGGER {name} BEFORE {event} ON {table} BEGIN INSERT INTO \
                 changed_documents {documents}; END"
            ))
            .await;
        }
    }
}

type Work<'a> = Pin<Box<dyn Future<Output = ()> + 'a>>;

/// Runs a function that must change these documents, and no other ones.
async fn check(test: &Test, name: &str, work: Work<'_>, expected: &[i64]) {
    for table in [
        "changed_documents",
        "touched_documents",
        "depaper_live_events",
    ] {
        test.sql(&format!("DELETE FROM {table}")).await;
    }
    let before = stamps(test).await;
    work.await;
    let after = stamps(test).await;
    let changed = documents_in(test, "changed_documents").await;
    assert_eq!(changed, expected, "{name}");
    let touched = documents_in(test, "touched_documents").await;
    assert_eq!(
        touched,
        documents_of_events(test).await,
        "{name} changes a document without an event for the live connections"
    );
    for id in changed {
        assert!(
            after.get(&id) > before.get(&id),
            "{name} changes a document without `search::update_later`"
        );
    }
}

async fn documents_in(test: &Test, table: &'static str) -> Vec<i64> {
    let ids = Query::select()
        .distinct()
        .column(Alias::new("id"))
        .from(Alias::new(table))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    let mut connection = test.database.connection().await.unwrap();
    let ids: Vec<(i64,)> = connection.fetch_all(&ids).await.unwrap();
    ids.into_iter().map(|(id,)| id).collect()
}

async fn documents_of_events(test: &Test) -> Vec<i64> {
    let events = Query::select()
        .column(Alias::new("event"))
        .from(Alias::new("depaper_live_events"))
        .take();
    let mut connection = test.database.connection().await.unwrap();
    let events: Vec<(String,)> = connection.fetch_all(&events).await.unwrap();
    let ids = events.iter().flat_map(|(event,)| {
        let event: serde_json::Value = serde_json::from_str(event).unwrap();
        // An event about a task has no list.
        let ids = event["ids"].as_array().cloned().unwrap_or_default();
        ids.into_iter().map(|id| id.as_i64().unwrap())
    });
    ids.collect::<BTreeSet<_>>().into_iter().collect()
}

async fn stamps(test: &Test) -> BTreeMap<i64, i64> {
    let stamps = Query::select()
        .columns(["document_id", "stamp"].map(Alias::new))
        .from(Alias::new("depaper_search_stamps"))
        .take();
    let mut connection = test.database.connection().await.unwrap();
    let stamps: Vec<(i64, i64)> = connection.fetch_all(&stamps).await.unwrap();
    stamps.into_iter().collect()
}

async fn columns(test: &Test, table: &str) -> Vec<String> {
    let columns = Query::select()
        .column(Alias::new("name"))
        .from_function(
            Func::cust(Alias::new("pragma_table_info")).arg(table),
            Alias::new("columns"),
        )
        .take();
    let mut connection = test.database.connection().await.unwrap();
    let columns: Vec<(String,)> = connection.fetch_all(&columns).await.unwrap();
    columns.into_iter().map(|(name,)| name).collect()
}

fn create<'a, T: Editable>(test: &'a Test, input: T::Input) -> Work<'a>
where
    T::Input: 'a,
{
    Box::pin(async { drop(test.create::<T>(input).await) })
}

fn save<'a, T: Editable>(test: &'a Test, id: i64, input: T::Input) -> Work<'a>
where
    T::Input: 'a,
{
    Box::pin(async move { drop(test.change::<T>(id, input).await) })
}

fn delete<T: Editable>(test: &Test, id: i64) -> Work<'_> {
    Box::pin(async move { test.archive.delete::<T>(&test.system, id).await.unwrap() })
}

async fn change(test: &Test, id: i64, field: i64) {
    let input = DocumentInput {
        custom_fields: Some(vec![(field, "two".into())]),
        title: Some("New title".into()),
        content: Some("New text".into()),
        archive_serial_number: Some(Some(17)),
        ..Default::default()
    };
    let sharing = SharingInput::default();
    let document = test.archive.open::<Document>(&test.system, id).await;
    let changed = document
        .unwrap()
        .change(&input, &sharing, Default::default());
    changed.await.unwrap();
}

async fn change_many(test: &Test, administrator: &Actor, documents: &[i64], field: i64, tag: i64) {
    let input = BulkInput {
        add_tags: vec![tag],
        add_custom_fields: vec![(field, Some(documents.into()))],
        ..Default::default()
    };
    let changed = many::change_documents(test, administrator, documents, &input).await;
    changed.unwrap().unwrap();
}

/// A field with these choices. Their IDs are the names in lower case.
fn choices(name: &str, labels: &[(&str, &str)]) -> CustomFieldInput {
    let options = labels.iter();
    let options = options.map(|(id, label)| json!({ "id": id, "label": label }));
    let data = json!({ "select_options": options.collect::<Vec<_>>() });
    CustomFieldInput {
        name: Some(name.into()),
        data_type: Some(DataType::Select),
        extra_data: Some(data),
        ..Default::default()
    }
}

async fn compared_document(test: &Test, id: i64) -> Document {
    use depaper_core::{DocumentDetails, SharingDetails};

    let details = DocumentDetails::all();
    let found = test
        .archive
        .get_details(&test.system, id, SharingDetails::GRANTS, details);
    found.await.unwrap().object
}

/// A document with rows in more tables than a new one has.
async fn document(test: &Test, input: NewDocument, author: i64) -> i64 {
    let id = input.insert(&test.database).await;
    let note = [
        ("document_id", id.into()),
        ("author_id", author.into()),
        ("created_at", 1.into()),
        ("format", "plain".into()),
        ("content", "A note".into()),
    ];
    let mut connection = test.database.connection().await.unwrap();
    insert(&mut connection, "depaper_notes", note).await;
    id
}

/// A storage path without the trial of its template, which needs the server.
async fn storage_path(test: &Test) -> i64 {
    let row = [
        ("id", 1.into()),
        ("name", "Shelf".into()),
        ("name_sort", "shelf".into()),
        ("name_fold", "shelf".into()),
        ("path", "{{ title }}".into()),
        ("match_text", "".into()),
        ("match_algorithm", 0.into()),
        ("match_ignores_case", true.into()),
    ];
    let mut connection = test.database.connection().await.unwrap();
    insert(&mut connection, "depaper_storage_paths", row).await;
    1
}

#[tokio::test]
async fn every_change_of_a_document_has_a_stamp() {
    let mut test = Test::new(TestDatabase::create(System::Sqlite).await).await;
    // The password of a mail account needs it.
    test.archive = test.archive.with_secret_key(&random_password());
    let test = &test;
    let (author, _) = test.user("author", &[]).await;
    let group = test.group("group", &[]).await;
    let bank = test.create::<Correspondent>(named("Bank")).await;
    let bank = bank.object.label.id;
    let template = |name| OcrTemplateInput {
        label: named(name),
        source_width: Some(200),
        source_height: Some(100),
        ..Default::default()
    };
    let form = test
        .create::<OcrTemplate>(template("Form"))
        .await
        .object
        .label
        .id;
    let invoice = test.document_type("Invoice", SharingInput::default()).await;
    let shelf = storage_path(test).await;
    let parent = test.tag("Parent", None).await;
    let child = test.tag("Child", None).await;
    let one = NewDocument {
        correspondent: Some(bank),
        document_type: Some(invoice),
        storage_path: Some(shelf),
        tags: vec![child],
        ..Default::default()
    };
    let one = document(test, one, author).await;
    let other = document(test, NewDocument::default(), author).await;
    let version = NewFile::default().insert_version(&test.database, one).await;
    let state = choices("State", &[("one", "One"), ("two", "Two")]);
    let state = test.create::<CustomField>(state).await.object.id;
    let input = BulkInput {
        add_custom_fields: vec![(state, Some("one".into()))],
        ..Default::default()
    };
    let administrator = &many::administrator(test).await;
    let changed = many::change_documents(test, administrator, &[one], &input).await;
    changed.unwrap().unwrap();
    let links = CustomFieldInput {
        name: Some("Links".into()),
        data_type: Some(DataType::DocumentLink),
        ..Default::default()
    };
    let links = test.create::<CustomField>(links).await.object.id;
    let done = test.tag("Done", None).await;
    let main = document(test, NewDocument::default(), author).await;
    let scan = document(test, NewDocument::default(), author).await;
    watch(test).await;

    let label = named;
    let tag = |name, parent_id| TagInput {
        label: named(name),
        parent_id,
        ..Default::default()
    };
    let user = |name: &str| UserInput {
        username: Some(name.into()),
        password: Some(NewPassword::new(random_password())),
        ..Default::default()
    };
    let group_named = |name: &str| GroupInput {
        name: Some(name.into()),
        ..Default::default()
    };
    let view_named = |name: &str| SavedViewInput {
        name: Some(name.into()),
        rules: Some(Vec::new()),
        ..Default::default()
    };
    let view = test.create::<SavedView>(view_named("view")).await.object.id;
    let account_named = |name: &str| MailAccountInput {
        name: Some(name.into()),
        imap_server: Some("mail.example.org".into()),
        imap_port: Some(993),
        username: Some("ada".into()),
        password: Some(Secret::new(random_password())),
        ..Default::default()
    };
    let account = test.create::<MailAccount>(account_named("account")).await;
    let account = account.object.id;
    let rule_named = |name: &str| MailRuleInput {
        name: Some(name.into()),
        account_id: Some(account),
        ..Default::default()
    };
    let rule = test.create::<MailRule>(rule_named("rule")).await.object.id;
    let workflow_named = |name: &str| WorkflowInput {
        name: Some(name.into()),
        ..WorkflowInput::default()
    };
    let workflow = test.create::<Workflow>(workflow_named("workflow")).await;
    let of_kind = |kind: i32| {
        let mut input = WorkflowTriggerInput::default();
        input.kind = Some(kind);
        input
    };
    let trigger = test.create::<WorkflowTrigger>(of_kind(2)).await.object.id;
    let action = WorkflowActionInput::default;
    let last_action = test.create::<WorkflowAction>(action()).await.object.id;
    let workflow = workflow.object.id;
    let files = Files::new();
    let trash = files.trash(&test.archive);
    // The documents that each function changes.
    let (no_document, first, both) = (&[][..], &[one][..], &[one, other][..]);
    let steps = [
        (
            "Archive::create Correspondent",
            create::<Correspondent>(test, label("a")),
            no_document,
        ),
        (
            "Opened::save Correspondent",
            save::<Correspondent>(test, bank, label("b")),
            no_document,
        ),
        (
            "Archive::delete Correspondent",
            delete::<Correspondent>(test, bank),
            first,
        ),
        (
            "Archive::create DocumentType",
            create::<DocumentType>(test, label("a")),
            no_document,
        ),
        (
            "Opened::save DocumentType",
            save::<DocumentType>(test, invoice, label("b")),
            no_document,
        ),
        (
            "Archive::delete DocumentType",
            delete::<DocumentType>(test, invoice),
            first,
        ),
        // This program is no server, so nobody can try the template.
        // `apps/depaper/tests/storage_paths.rs` creates storage paths.
        (
            "Archive::create StoragePath",
            Box::pin(async {
                let input = StoragePathInput {
                    label: named("a"),
                    path: Some("a".into()),
                };
                let (archive, sharing) = (&test.archive, SharingInput::default());
                let created = archive.create::<StoragePath>(&test.system, input, sharing);
                assert!(created.await.is_err());
            }),
            no_document,
        ),
        // The files move later, and that is another change.
        (
            "Opened::save StoragePath",
            save::<StoragePath>(
                test,
                shelf,
                StoragePathInput {
                    label: label("b"),
                    path: None,
                },
            ),
            no_document,
        ),
        (
            "Archive::delete StoragePath",
            delete::<StoragePath>(test, shelf),
            first,
        ),
        (
            "Archive::create Tag",
            create::<Tag>(test, tag("a", None)),
            no_document,
        ),
        // The documents of the tag get the new parent too.
        (
            "Opened::save Tag",
            save::<Tag>(test, child, tag("b", Some(Some(parent)))),
            first,
        ),
        (
            "Opened::save_if",
            Box::pin(async {
                let before = stamps(test).await;
                let opened = test.archive.open::<Tag>(&test.system, child).await.unwrap();
                let sharing = SharingInput::default();
                let refused = opened
                    .save_if(
                        tag("c", Some(None)),
                        sharing,
                        Default::default(),
                        false,
                        |_| Err(Error::ChangedMeanwhile),
                    )
                    .await;
                assert!(matches!(refused, Err(Error::ChangedMeanwhile)));
                assert_eq!(stamps(test).await, before);
            }),
            no_document,
        ),
        ("Archive::delete Tag", delete::<Tag>(test, parent), first),
        (
            "Archive::create User",
            create::<User>(test, user("a")),
            no_document,
        ),
        (
            "Opened::save User",
            save::<User>(test, author, user("b")),
            no_document,
        ),
        (
            "Archive::delete User",
            delete::<User>(test, author),
            no_document,
        ),
        (
            "Archive::create Group",
            create::<Group>(test, group_named("a")),
            no_document,
        ),
        (
            "Opened::save Group",
            save::<Group>(test, group, group_named("b")),
            no_document,
        ),
        (
            "Archive::delete Group",
            delete::<Group>(test, group),
            no_document,
        ),
        (
            "Archive::create OcrTemplate",
            create::<OcrTemplate>(test, template("New form")),
            no_document,
        ),
        (
            "Opened::save OcrTemplate",
            save::<OcrTemplate>(test, form, template("Changed form")),
            no_document,
        ),
        (
            "Archive::delete OcrTemplate",
            delete::<OcrTemplate>(test, form),
            no_document,
        ),
        (
            "Archive::create Workflow",
            create::<Workflow>(test, workflow_named("a")),
            no_document,
        ),
        (
            "Opened::save Workflow",
            save::<Workflow>(test, workflow, workflow_named("b")),
            no_document,
        ),
        (
            "Archive::delete Workflow",
            delete::<Workflow>(test, workflow),
            no_document,
        ),
        (
            "Archive::create WorkflowTrigger",
            create::<WorkflowTrigger>(test, of_kind(3)),
            no_document,
        ),
        (
            "Opened::save WorkflowTrigger",
            save::<WorkflowTrigger>(test, trigger, of_kind(3)),
            no_document,
        ),
        (
            "Archive::delete WorkflowTrigger",
            delete::<WorkflowTrigger>(test, trigger),
            no_document,
        ),
        (
            "Archive::create WorkflowAction",
            create::<WorkflowAction>(test, action()),
            no_document,
        ),
        (
            "Opened::save WorkflowAction",
            save::<WorkflowAction>(test, last_action, action()),
            no_document,
        ),
        (
            "Archive::delete WorkflowAction",
            delete::<WorkflowAction>(test, last_action),
            no_document,
        ),
        (
            "Archive::create SavedView",
            create::<SavedView>(test, view_named("a")),
            no_document,
        ),
        (
            "Opened::save SavedView",
            save::<SavedView>(test, view, view_named("b")),
            no_document,
        ),
        (
            "Archive::delete SavedView",
            delete::<SavedView>(test, view),
            no_document,
        ),
        (
            "Archive::create MailAccount",
            create::<MailAccount>(test, account_named("a")),
            no_document,
        ),
        (
            "Opened::save MailAccount",
            save::<MailAccount>(test, account, account_named("b")),
            no_document,
        ),
        (
            "Archive::create MailRule",
            create::<MailRule>(test, rule_named("a")),
            no_document,
        ),
        (
            "Opened::save MailRule",
            save::<MailRule>(test, rule, rule_named("b")),
            no_document,
        ),
        (
            "Archive::delete MailRule",
            delete::<MailRule>(test, rule),
            no_document,
        ),
        (
            "Archive::delete MailAccount",
            delete::<MailAccount>(test, account),
            no_document,
        ),
        (
            "Archive::create CustomField",
            create::<CustomField>(test, choices("a", &[("one", "One")])),
            no_document,
        ),
        (
            "Archive::start_bulk_edit",
            Box::pin(change_many(test, administrator, both, links, done)),
            both,
        ),
        (
            "Archive::delete_labels",
            Box::pin(async move {
                let selection = LabelSelection::<Tag>::Ids(vec![done]);
                let deleted = test
                    .archive
                    .delete_labels(&test.system, &selection, None)
                    .await;
                deleted.unwrap();
            }),
            both,
        ),
        // A new name of a choice.
        (
            "Opened::save CustomField",
            save::<CustomField>(test, state, choices("b", &[("one", "Uno"), ("two", "Two")])),
            first,
        ),
        // The other document loses its link to the first one.
        ("Opened::change", Box::pin(change(test, one, state)), both),
        // A choice goes away.
        (
            "Opened::save CustomField",
            save::<CustomField>(test, state, choices("b", &[("one", "Uno")])),
            first,
        ),
        (
            "Archive::delete CustomField",
            delete::<CustomField>(test, state),
            first,
        ),
        (
            "Archive::add_note",
            Box::pin(async {
                let note = NoteInput {
                    content: "a".into(),
                    ..Default::default()
                };
                let added = test.archive.add_note(&test.system, one, &note);
                added.await.unwrap();
            }),
            first,
        ),
        (
            "Archive::delete_note",
            Box::pin(async {
                let archive = &test.archive;
                let notes = archive.notes(&test.system, one).await.unwrap();
                let deleted = archive.delete_note(&test.system, one, notes[0].id);
                deleted.await.unwrap();
            }),
            first,
        ),
        (
            "Archive::label_version",
            Box::pin(async {
                let label = test
                    .archive
                    .label_version(&test.system, one, version, Some("x"));
                label.await.unwrap();
            }),
            first,
        ),
        (
            "Archive::move_version_to_trash",
            Box::pin(async {
                let newest = test
                    .archive
                    .move_version_to_trash(&test.system, one, version);
                assert_eq!(newest.await.unwrap(), one);
            }),
            first,
        ),
        (
            "Imports::start_version_merge",
            Box::pin(async {
                let joined = many::join_documents(test, administrator, main, &[scan], None).await;
                joined.unwrap().unwrap();
            }),
            &[main, scan],
        ),
        (
            "Archive::move_to_trash",
            Box::pin(async { test.archive.move_to_trash(&test.system, one).await.unwrap() }),
            first,
        ),
        (
            "Trash::restore",
            Box::pin(async { trash.restore(&test.system, &[one]).await.unwrap() }),
            first,
        ),
        (
            "Archive::trash_compared",
            Box::pin(async {
                let a = compared_document(test, one).await;
                let b = compared_document(test, other).await;
                let compared = BTreeMap::from([
                    (one, (a.modified_at, a.content.as_str())),
                    (other, (b.modified_at, b.content.as_str())),
                ]);
                let remove = BTreeSet::from([one]);
                let moved = test
                    .archive
                    .trash_compared(&test.system, &compared, &remove);
                assert!(moved.await.unwrap());
            }),
            first,
        ),
        (
            "Trash::empty",
            Box::pin(async {
                trash.empty(&test.system, None).await.unwrap();
            }),
            first,
        ),
        (
            "Trash::empty_old",
            Box::pin(async {
                test.archive
                    .move_to_trash(&test.system, other)
                    .await
                    .unwrap();
                trash.empty_old(0).await.unwrap();
            }),
            &[other],
        ),
    ];
    let mut names = BTreeSet::new();
    for (name, work, expected) in steps {
        check(test, name, work, expected).await;
        names.insert(name.to_owned());
    }

    let sources: Vec<_> = sources().collect();
    let lines = sources.iter().flat_map(|source| source.lines());
    let types = lines.filter_map(|line| line.strip_prefix("impl Editable for "));
    let types: BTreeSet<_> = types.map(name).collect();
    let for_types = FOR_EACH_TYPE.iter();
    let for_types = for_types.flat_map(|name| types.iter().map(move |of| format!("{name} {of}")));
    let expected: BTreeSet<_> = for_types.chain(FOR_DOCUMENTS.map(String::from)).collect();
    assert_eq!(names, expected);
}

#[test]
fn every_function_is_in_a_list() {
    let known = FOR_EACH_TYPE
        .iter()
        .chain(&FOR_DOCUMENTS)
        .chain(OTHER_FUNCTIONS);
    let known: BTreeSet<_> = known.copied().map(String::from).collect();
    let functions: BTreeSet<_> = sources().flat_map(|source| functions(&source)).collect();
    assert_eq!(functions, known);
}

#[test]
fn a_function_is_known_by_its_type_in_each_form() {
    let source = "\
impl Notes {
    pub async fn add(&self) {}
    pub fn len(&self) -> usize {
        0
    }
    pub fn write(
        &self,
        text: &str,
    ) -> impl Future<Output = ()> + Send {
        async {}
    }
}

impl<'a, T: Into<Vec<u8>>> Opened<'a, T> {
    pub fn close(self) -> Pin<Box<dyn Future<Output = ()> + 'a>> {}
}

pub async fn add() {}
";
    let expected = ["Notes::add", "Notes::write", "Opened::close", "add"];
    assert_eq!(functions(source), expected);
}

#[tokio::test]
async fn every_table_is_in_a_list() {
    let test = Test::new(TestDatabase::create(System::Sqlite).await).await;
    let tables = Query::select()
        .column(Alias::new("name"))
        .from(Alias::new("sqlite_master"))
        .and_where(Expr::col(Alias::new("type")).eq("table"))
        .and_where(Expr::col(Alias::new("name")).like("depaper_%"))
        .take();
    let mut connection = test.database.connection().await.unwrap();
    let tables: Vec<(String,)> = connection.fetch_all(&tables).await.unwrap();
    let tables: BTreeSet<_> = tables.into_iter().map(|(name,)| name).collect();
    let known = IN_THE_INDEX.map(|(table, _)| table).into_iter();
    let known: BTreeSet<_> = known
        .chain(OTHER_TABLES.iter().copied())
        .map(String::from)
        .collect();
    assert_eq!(tables, known);
}
