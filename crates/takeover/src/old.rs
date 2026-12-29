//! The tables of paperless-ngx v3.6.3, as an outside look at the database of a
//! running instance shows them. Only columns that the takeover reads are here.
//!
//! The systems store times, dates and JSON values in different ways. The
//! queries convert them, so that the rest of the crate sees the same types.

use depaper_database::System;

/// How the old database stores the values of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Int,
    Bool,
    Float,
    Text,
    Json,
    /// Becomes a text such as 2026-12-22.
    Date,
    /// Becomes microseconds since 1970 in UTC.
    Time,
    /// Becomes the text of an IP address without a mask.
    Address,
    /// A number of 128 bits. Two of them are the same only if both come from the
    /// same database, because each system writes them in another way.
    Uuid,
}

/// The expression that gives the column in the form that `Kind` describes.
pub fn expression(system: System, column: &str, kind: Kind) -> String {
    let column = quoted(system, column);
    match (system, kind) {
        (System::Postgres, Kind::Int) => format!("{column}::bigint"),
        (System::Postgres, Kind::Float) => format!("{column}::float8"),
        (System::Postgres, Kind::Text | Kind::Json | Kind::Date | Kind::Uuid) => {
            format!("{column}::text")
        }
        (System::Postgres, Kind::Address) => format!("host({column})"),
        (System::Postgres, Kind::Time) => {
            format!("(extract(epoch FROM {column}) * 1000000)::bigint")
        }
        // The text of a time has up to six digits after the seconds, or no
        // fraction at all.
        (System::Sqlite, Kind::Time) => format!(
            "CAST(strftime('%s', substr({column}, 1, 19)) AS INTEGER) * 1000000 \
             + CAST(substr(substr({column}, 21) || '000000', 1, 6) AS INTEGER)"
        ),
        // Without a cast, the declared type of the column counts and not the
        // one of the value.
        (System::Sqlite, Kind::Int | Kind::Bool) => format!("CAST({column} AS INTEGER)"),
        (System::Sqlite, Kind::Float) => format!("CAST({column} AS REAL)"),
        (System::Sqlite, _) => format!("CAST({column} AS TEXT)"),
        (System::Postgres, Kind::Bool) => column,
        (System::MariaDb, Kind::Int) => format!("CAST({column} AS SIGNED)"),
        (System::MariaDb, Kind::Float) => format!("CAST({column} AS DOUBLE)"),
        (System::MariaDb, Kind::Date) => format!("CAST({column} AS CHAR)"),
        // This needs neither the time zone of the server nor its tables for time
        // zones.
        (System::MariaDb, Kind::Time) => {
            format!("TIMESTAMPDIFF(MICROSECOND, '1970-01-01', {column})")
        }
        // The column is a text of 32 characters, or it has the type UUID, which
        // shows hyphens. One database can have both.
        (System::MariaDb, Kind::Uuid) => format!("REPLACE(CAST({column} AS CHAR), '-', '')"),
        // A function gives NULL for a text that is larger than
        // `max_allowed_packet`.
        (System::MariaDb, Kind::Bool | Kind::Text | Kind::Json | Kind::Address) => column,
    }
}

pub fn quoted(system: System, name: &str) -> String {
    match system {
        System::MariaDb => format!("`{name}`"),
        System::Sqlite | System::Postgres => format!("\"{name}\""),
    }
}

/// A table of the old database.
pub struct Table {
    pub name: &'static str,
    pub columns: &'static [Column],
}

pub struct Column {
    pub name: &'static str,
    pub kind: Kind,
    /// Whether a row can have no value here.
    pub can_be_empty: bool,
}

impl Column {
    pub const fn new(name: &'static str, kind: Kind) -> Self {
        Self {
            name,
            kind,
            can_be_empty: false,
        }
    }

    pub const fn or_empty(mut self) -> Self {
        self.can_be_empty = true;
        self
    }
}

/// One row of a table of the old database.
pub trait Row: depaper_database::Record + 'static {
    const TABLE: Table;

    /// `rest` can have conditions and an order.
    fn query(system: System, rest: &str) -> String {
        let columns: Vec<_> = Self::TABLE
            .columns
            .iter()
            .map(|column| {
                let expression = expression(system, column.name, column.kind);
                format!("{expression} AS {}", quoted(system, column.name))
            })
            .collect();
        let table = quoted(system, Self::TABLE.name);
        format!("SELECT {} FROM {table} {rest}", columns.join(", "))
    }
}

macro_rules! kind {
    (int) => {
        Kind::Int
    };
    (bool) => {
        Kind::Bool
    };
    (float) => {
        Kind::Float
    };
    (text) => {
        Kind::Text
    };
    (json) => {
        Kind::Json
    };
    (date) => {
        Kind::Date
    };
    (time) => {
        Kind::Time
    };
    (address) => {
        Kind::Address
    };
    (uuid) => {
        Kind::Uuid
    };
}

macro_rules! value {
    (int) => { i64 };
    (time) => { i64 };
    (bool) => { bool };
    (float) => { f64 };
    (text) => { String };
    (json) => { String };
    (date) => { String };
    (address) => { String };
    (uuid) => { String };
    ($kind:ident null) => { Option<value!($kind)> };
}

/// Describes each table once: as a type for its rows, and as a list of columns
/// for the queries and for the check. `null` marks a column without a value in
/// some rows.
macro_rules! tables {
    ($($row:ident = $table:literal {
        $($name:ident $(= $column:literal)?: $kind:ident $($null:ident)?,)*
    })*) => {
        $(
            #[derive(sqlx::FromRow)]
            pub struct $row {
                $($(#[sqlx(rename = $column)])? pub $name: value!($kind $($null)?),)*
            }

            impl Row for $row {
                const TABLE: Table = Table {
                    name: $table,
                    columns: &[$(
                        tables!(@column tables!(@name $name $($column)?), kind!($kind), $($null)?),
                    )*],
                };
            }
        )*

        /// Every table that the takeover reads by a type of this module.
        pub const TABLES: &[Table] = &[$(<$row as Row>::TABLE),*];
    };
    (@name $name:ident) => { stringify!($name) };
    (@name $name:ident $column:literal) => { $column };
    (@column $name:expr, $kind:expr,) => { Column::new($name, $kind) };
    (@column $name:expr, $kind:expr, null) => { Column::new($name, $kind).or_empty() };
}

tables! {
    User = "auth_user" {
        id: int, username: text, password: text, email: text, first_name: text, last_name: text,
        is_active: bool, is_staff: bool, is_superuser: bool, date_joined: time, last_login: time null,
    }
    Group = "auth_group" { id: int, name: text, }
    Membership = "auth_user_groups" { user_id: int, group_id: int, }
    Preferences = "documents_uisettings" { user_id: int, settings: json null, }
    EmailAddress = "account_emailaddress" { user_id: int, email: text, primary: bool, verified: bool, }
    Token = "authtoken_token" { user_id: int, key: text, created: time, }
    Authenticator = "mfa_authenticator" {
        id: int, user_id: int, kind = "type": text, data: json, created_at: time, last_used_at: time null,
    }
    SocialAccount = "socialaccount_socialaccount" {
        id: int, user_id: int, provider: text, uid: text, extra_data: json, date_joined: time,
        last_login: time null,
    }

    Correspondent = "documents_correspondent" {
        id: int, name: text, matching = "match": text, matching_algorithm: int, is_insensitive: bool,
        owner_id: int null,
    }
    DocumentType = "documents_documenttype" {
        id: int, name: text, matching = "match": text, matching_algorithm: int, is_insensitive: bool,
        owner_id: int null,
    }
    StoragePath = "documents_storagepath" {
        id: int, name: text, path: text, matching = "match": text, matching_algorithm: int,
        is_insensitive: bool, owner_id: int null,
    }
    Tag = "documents_tag" {
        id: int, name: text, color: text, is_inbox_tag: bool, parent_id = "tn_parent_id": int null,
        matching = "match": text, matching_algorithm: int, is_insensitive: bool, owner_id: int null,
    }
    CustomField = "documents_customfield" {
        id: int, name: text, data_type: text, extra_data: json null, created: time,
    }

    // One old table has the documents, their versions and their texts. Three
    // types read it, because the texts are large.
    Version = "documents_document" {
        id: int, root_document_id: int null, version_index: int null, deleted_at: time null,
        transaction_id: uuid null,
    }
    Document = "documents_document" {
        id: int, title: text, created: date, modified: time, added: time, deleted_at: time null,
        archive_serial_number: int null, correspondent_id: int null, document_type_id: int null,
        storage_path_id: int null, owner_id: int null,
    }
    File = "documents_document" {
        id: int, content: text, mime_type: text, checksum: text, archive_checksum: text null,
        page_count: int null, added: time, filename: text null, archive_filename: text null,
        original_filename: text null, version_label: text null,
    }
    DocumentTag = "documents_document_tags" { document_id: int, tag_id: int, }
    Barcode = "documents_documentbarcode" { document_id: int, page: int, value: text, format: text, }
    FieldValue = "documents_customfieldinstance" {
        id: int, document_id: int, field_id: int, created: time, deleted_at: time null,
        transaction_id: uuid null, value_text: text null, value_long_text: text null, value_url: text null, value_date: date null,
        value_bool: bool null, value_int: int null, value_float: float null, value_monetary: text null,
        value_select: text null, value_document_ids: json null,
    }
    Note = "documents_note" {
        id: int, document_id: int null, user_id: int null, note: text, format: text, created: time,
        deleted_at: time null, transaction_id: uuid null,
    }
    ShareLink = "documents_sharelink" {
        id: int, document_id: int, owner_id: int null, slug: text, file_version: text, created: time,
        expiration: time null, deleted_at: time null, transaction_id: uuid null,
    }
    Bundle = "documents_sharelinkbundle" {
        id: int, owner_id: int null, slug: text, file_version: text, created: time, expiration: time null,
        status: text, size_bytes: int null, last_error: json null, file_path: text, built_at: time null,
    }
    BundleDocument = "documents_sharelinkbundle_documents" { bundle_id = "sharelinkbundle_id": int, document_id: int, }

    SavedView = "documents_savedview" {
        id: int, name: text, icon: text, sort_field: text null, sort_reverse: bool, page_size: int null,
        display_mode: text null, display_fields: json null, owner_id: int null,
    }
    FilterRule = "documents_savedviewfilterrule" { saved_view_id: int, rule_type: int, value: text null, }
    OcrTemplate = "documents_ocrtemplate" {
        id: int, name: text, matching = "match": text, matching_algorithm: int, is_insensitive: bool,
        source_width: int, source_height: int, sample_document_id: int null, enabled: bool,
        combine_formats: json, created: time, updated: time, owner_id: int null,
    }
    OcrZone = "documents_ocrtemplatezone" {
        id: int, template_id: int, name: text, target: text, custom_field_id: int null, page: int null,
        x: int, y: int, width: int, height: int, zone_source_width: int null, zone_source_height: int null,
        ocr_language: text, transform: text, date_format: text, validation_regex: text, order: int,
    }

    MailAccount = "paperless_mail_mailaccount" {
        id: int, name: text, imap_server: text, imap_port: int null, imap_security: int, username: text,
        password: text, is_token: bool, refresh_token: text null, expiration: time null, character_set: text,
        account_type: int, owner_id: int null,
    }
    MailRule = "paperless_mail_mailrule" {
        id: int, account_id: int, name: text, order: int, enabled: bool, folder: text, filter_from: text null,
        filter_to: text null, filter_subject: text null, filter_body: text null,
        filter_attachment_filename_include: text null, filter_attachment_filename_exclude: text null,
        maximum_age: int, attachment_type: int, consumption_scope: int, pdf_layout: int, action: int,
        action_parameter: text null, assign_title_from: int, assign_correspondent_from: int,
        assign_correspondent_id: int null, assign_document_type_id: int null, assign_owner_from_rule: bool,
        stop_processing: bool, owner_id: int null,
    }
    MailRuleTag = "paperless_mail_mailrule_assign_tags" { rule_id = "mailrule_id": int, tag_id: int, }
    ProcessedMail = "paperless_mail_processedmail" {
        id: int, rule_id: int, folder: text, uid: text, uid_validity: text null, subject: text,
        received: time, processed: time, status: text, error: text null, owner_id: int null,
    }

    Workflow = "documents_workflow" { id: int, name: text, order: int, enabled: bool, }
    WorkflowTrigger = "documents_workflow_triggers" { workflow_id: int, trigger_id = "workflowtrigger_id": int, }
    WorkflowAction = "documents_workflow_actions" { workflow_id: int, action_id = "workflowaction_id": int, }
    Trigger = "documents_workflowtrigger" {
        id: int, kind = "type": int, sources: text, filter_path: text null, filter_filename: text null,
        matching = "match": text, matching_algorithm: int, is_insensitive: bool,
        filter_custom_field_query: text null, schedule_offset_days: int, schedule_is_recurring: bool,
        schedule_recurring_interval_days: int, schedule_date_field: text, filter_mailrule_id: int null,
        filter_has_correspondent_id: int null, filter_has_document_type_id: int null,
        filter_has_storage_path_id: int null, schedule_date_custom_field_id: int null,
    }
    Action = "documents_workflowaction" {
        id: int, kind = "type": int, order: int, assign_title: text null, assign_custom_fields_values: json null,
        remove_all_tags: bool, remove_all_correspondents: bool, remove_all_document_types: bool,
        remove_all_storage_paths: bool, remove_all_custom_fields: bool, remove_all_owners: bool,
        remove_all_permissions: bool, passwords: json null, ai_suggestion_fields: json null,
        ai_create_missing: bool, ai_overwrite_existing: bool, assign_correspondent_id: int null,
        assign_document_type_id: int null, assign_storage_path_id: int null, assign_owner_id: int null,
        email_id: int null, webhook_id: int null,
    }
    Email = "documents_workflowactionemail" { id: int, subject: text, body: text, to: text, include_document: bool, }
    Webhook = "documents_workflowactionwebhook" {
        id: int, url: text, use_params: bool, as_json: bool, params: json null, body: text null,
        headers: json null, include_document: bool,
    }
    WorkflowRun = "documents_workflowrun" {
        id: int, workflow_id: int, document_id: int null, kind = "type": int null, run_at: time,
        deleted_at: time null, transaction_id: uuid null,
    }

    Task = "documents_paperlesstask" {
        id: int, task_id: text, task_type: text, trigger_source: text, status: text, date_created: time,
        date_started: time null, date_done: time null, duration_seconds: float null,
        wait_time_seconds: float null, input_data: json, result_data: json null, acknowledged: bool,
        owner_id: int null,
    }
}

/// A table that links a trigger or an action to objects.
pub struct Link {
    /// The name of the field in the API.
    pub role: &'static str,
    /// The kind of the object, as in the tables of Depaper.
    pub kind: &'static str,
    owner: &'static str,
    pub own_column: &'static str,
    pub object_column: &'static str,
}

impl Link {
    pub fn table(&self) -> String {
        format!("{}_{}", self.owner, self.role)
    }
}

const fn trigger(role: &'static str, kind: &'static str, object_column: &'static str) -> Link {
    Link {
        role,
        kind,
        owner: "documents_workflowtrigger",
        own_column: "workflowtrigger_id",
        object_column,
    }
}

const fn action(role: &'static str, kind: &'static str, object_column: &'static str) -> Link {
    Link {
        role,
        kind,
        owner: "documents_workflowaction",
        own_column: "workflowaction_id",
        object_column,
    }
}

pub const TRIGGER_OBJECTS: &[Link] = &[
    trigger("filter_has_tags", "tag", "tag_id"),
    trigger("filter_has_all_tags", "tag", "tag_id"),
    trigger("filter_has_not_tags", "tag", "tag_id"),
    trigger(
        "filter_has_any_correspondents",
        "correspondent",
        "correspondent_id",
    ),
    trigger(
        "filter_has_not_correspondents",
        "correspondent",
        "correspondent_id",
    ),
    trigger(
        "filter_has_any_document_types",
        "document_type",
        "documenttype_id",
    ),
    trigger(
        "filter_has_not_document_types",
        "document_type",
        "documenttype_id",
    ),
    trigger(
        "filter_has_any_storage_paths",
        "storage_path",
        "storagepath_id",
    ),
    trigger(
        "filter_has_not_storage_paths",
        "storage_path",
        "storagepath_id",
    ),
];

pub const ACTION_OBJECTS: &[Link] = &[
    action("assign_tags", "tag", "tag_id"),
    action("assign_custom_fields", "custom_field", "customfield_id"),
    action("assign_view_users", "user", "user_id"),
    action("assign_view_groups", "group", "group_id"),
    action("assign_change_users", "user", "user_id"),
    action("assign_change_groups", "group", "group_id"),
    action("remove_tags", "tag", "tag_id"),
    action("remove_correspondents", "correspondent", "correspondent_id"),
    action("remove_document_types", "document_type", "documenttype_id"),
    action("remove_storage_paths", "storage_path", "storagepath_id"),
    action("remove_custom_fields", "custom_field", "customfield_id"),
    action("remove_owners", "user", "user_id"),
    action("remove_view_users", "user", "user_id"),
    action("remove_view_groups", "group", "group_id"),
    action("remove_change_users", "user", "user_id"),
    action("remove_change_groups", "group", "group_id"),
];

const fn setting(name: &'static str, kind: Kind) -> Column {
    Column::new(name, kind).or_empty()
}

/// The settings that an administrator saved in the web interface. The names of
/// the columns are the names of the API.
pub const CONFIGURATION: Table = Table {
    name: "paperless_applicationconfiguration",
    columns: &[
        setting("output_type", Kind::Text),
        setting("pages", Kind::Int),
        setting("language", Kind::Text),
        setting("mode", Kind::Text),
        setting("archive_file_generation", Kind::Text),
        setting("image_dpi", Kind::Int),
        setting("unpaper_clean", Kind::Text),
        setting("deskew", Kind::Bool),
        setting("rotate_pages", Kind::Bool),
        setting("rotate_pages_threshold", Kind::Float),
        setting("max_image_pixels", Kind::Float),
        setting("color_conversion_strategy", Kind::Text),
        setting("user_args", Kind::Json),
        setting("app_title", Kind::Text),
        setting("app_logo", Kind::Text),
        setting("barcodes_enabled", Kind::Bool),
        setting("barcode_enable_tiff_support", Kind::Bool),
        setting("barcode_string", Kind::Text),
        setting("barcode_retain_split_pages", Kind::Bool),
        setting("barcode_enable_asn", Kind::Bool),
        setting("barcode_asn_prefix", Kind::Text),
        setting("barcode_upscale", Kind::Float),
        setting("barcode_dpi", Kind::Int),
        setting("barcode_max_pages", Kind::Int),
        setting("barcode_enable_tag", Kind::Bool),
        setting("barcode_tag_mapping", Kind::Json),
        setting("barcode_tag_split", Kind::Bool),
        setting("barcode_store_values", Kind::Bool),
        setting("ai_enabled", Kind::Bool),
        setting("llm_backend", Kind::Text),
        setting("llm_model", Kind::Text),
        setting("llm_api_key", Kind::Text),
        setting("llm_endpoint", Kind::Text),
        setting("llm_context_size", Kind::Int),
        setting("llm_output_language", Kind::Text),
        setting("llm_request_timeout", Kind::Int),
        setting("llm_embedding_backend", Kind::Text),
        setting("llm_embedding_model", Kind::Text),
        setting("llm_embedding_endpoint", Kind::Text),
        setting("llm_embedding_api_key", Kind::Text),
        setting("llm_embedding_chunk_size", Kind::Int),
        setting("remote_ocr_engine", Kind::Text),
        setting("remote_ocr_mode", Kind::Text),
        setting("remote_ocr_endpoint", Kind::Text),
        setting("remote_ocr_api_key", Kind::Text),
    ],
};

/// Tables that only the queries in `convert` read.
pub const OTHER_TABLES: &[(&str, &[&str])] = &[
    ("django_migrations", &["id", "app", "name"]),
    ("django_content_type", &["id", "app_label", "model"]),
    ("auth_permission", &["id", "codename", "content_type_id"]),
    ("auth_user_user_permissions", &["user_id", "permission_id"]),
    ("auth_group_permissions", &["group_id", "permission_id"]),
    (
        "guardian_userobjectpermission",
        &["object_pk", "content_type_id", "permission_id", "user_id"],
    ),
    (
        "guardian_groupobjectpermission",
        &["object_pk", "content_type_id", "permission_id", "group_id"],
    ),
    (
        "auditlog_logentry",
        &[
            "id",
            "object_pk",
            "object_repr",
            "content_type_id",
            "action",
            "timestamp",
            "actor_id",
            "remote_addr",
            "changes",
        ],
    ),
    ("socialaccount_socialapp", &["id"]),
];
