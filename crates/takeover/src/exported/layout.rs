//! What each record of an export has, and where it goes in a table of the old database.
//!
//! The takeover knows the old tables already, so this only adds the names of the records, and the
//! fields that nobody needs. A field that is not here stops an import: it could be from a newer
//! version, and something would get lost without a word.

use std::collections::BTreeMap;

use crate::old::{ACTION_OBJECTS, CONFIGURATION, Column, Kind, Link, TABLES, TRIGGER_OBJECTS};

/// A type of records.
pub struct Model {
    pub table: &'static str,
    /// By the name of the field.
    pub columns: BTreeMap<&'static str, &'static Column>,
    /// Lists of references. Each has a table of its own.
    pub lists: BTreeMap<&'static str, List>,
    /// Fields that Depaper does not need.
    pub unused: &'static [&'static str],
    /// The program that has made the export decides what is in these records, and Depaper reads
    /// nothing of them.
    pub is_ignored: bool,
}

/// A list of references, such as the tags of a document.
pub struct List {
    pub table: String,
    pub own_column: &'static str,
    pub other_column: &'static str,
}

/// The names of the records, with their tables and the fields that Depaper does not need.
#[rustfmt::skip]
const MODELS: &[(&str, &str, &[&str])] = &[
    ("account.emailaddress", "account_emailaddress", &[]),
    ("auditlog.logentry", "auditlog_logentry", &[
        "object_id", "serialized_data", "changes_text", "cid", "remote_port", "additional_data", "actor_email",
    ]),
    ("auth.group", "auth_group", &[]),
    ("auth.permission", "auth_permission", &["name"]),
    ("auth.user", "auth_user", &[]),
    ("contenttypes.contenttype", "django_content_type", &[]),
    ("documents.correspondent", "documents_correspondent", &[]),
    ("documents.customfield", "documents_customfield", &[]),
    ("documents.customfieldinstance", "documents_customfieldinstance", &["restored_at", "value_monetary_amount"]),
    ("documents.document", "documents_document", &["restored_at", "content_length"]),
    ("documents.documentbarcode", "documents_documentbarcode", &[]),
    ("documents.documenttype", "documents_documenttype", &[]),
    ("documents.note", "documents_note", &["restored_at"]),
    ("documents.ocrtemplate", "documents_ocrtemplate", &[]),
    ("documents.ocrtemplatezone", "documents_ocrtemplatezone", &[]),
    ("documents.savedview", "documents_savedview", &[]),
    ("documents.savedviewfilterrule", "documents_savedviewfilterrule", &[]),
    ("documents.sharelink", "documents_sharelink", &["restored_at"]),
    ("documents.sharelinkbundle", "documents_sharelinkbundle", &[]),
    ("documents.storagepath", "documents_storagepath", &[]),
    ("documents.tag", "documents_tag", &[]),
    ("documents.uisettings", "documents_uisettings", &[]),
    ("documents.workflow", "documents_workflow", &[]),
    ("documents.workflowaction", "documents_workflowaction", &[]),
    ("documents.workflowactionemail", "documents_workflowactionemail", &[]),
    ("documents.workflowactionwebhook", "documents_workflowactionwebhook", &[]),
    ("documents.workflowtrigger", "documents_workflowtrigger", &[]),
    ("guardian.groupobjectpermission", "guardian_groupobjectpermission", &[]),
    ("guardian.userobjectpermission", "guardian_userobjectpermission", &[]),
    ("mfa.authenticator", "mfa_authenticator", &[]),
    ("paperless.applicationconfiguration", "paperless_applicationconfiguration", &[]),
    ("paperless_mail.mailaccount", "paperless_mail_mailaccount", &[]),
    ("paperless_mail.mailrule", "paperless_mail_mailrule", &[]),
    ("socialaccount.socialaccount", "socialaccount_socialaccount", &[]),
];

/// The providers for the sign-in are in the settings of Depaper, and it keeps none of their tokens.
const IGNORED: [(&str, &str); 2] = [
    ("socialaccount.socialapp", "socialaccount_socialapp"),
    ("socialaccount.socialtoken", "socialaccount_socialtoken"),
];

const fn column(name: &'static str, kind: Kind) -> Column {
    Column::new(name, kind)
}

/// Queries of their own read these tables, so `TABLES` does not have them.
static OTHERS: [(&str, &[Column]); 5] = [
    (
        "auditlog_logentry",
        &[
            column("content_type_id", Kind::Int),
            column("object_pk", Kind::Text),
            column("object_repr", Kind::Text),
            column("action", Kind::Int),
            column("changes", Kind::Json).or_empty(),
            column("actor_id", Kind::Int).or_empty(),
            column("remote_addr", Kind::Address).or_empty(),
            column("timestamp", Kind::Time),
        ],
    ),
    (
        "auth_permission",
        &[
            column("codename", Kind::Text),
            column("content_type_id", Kind::Int),
        ],
    ),
    (
        "django_content_type",
        &[column("app_label", Kind::Text), column("model", Kind::Text)],
    ),
    ("guardian_groupobjectpermission", GROUP_RIGHTS),
    ("guardian_userobjectpermission", USER_RIGHTS),
];

const GROUP_RIGHTS: &[Column] = &[
    column("object_pk", Kind::Text),
    column("content_type_id", Kind::Int),
    column("permission_id", Kind::Int),
    column("group_id", Kind::Int),
];
const USER_RIGHTS: &[Column] = &[
    column("object_pk", Kind::Text),
    column("content_type_id", Kind::Int),
    column("permission_id", Kind::Int),
    column("user_id", Kind::Int),
];

/// The record, the field, and the table with its two columns.
#[rustfmt::skip]
const LISTS: [(&str, &str, &str, &str, &str); 8] = [
    ("auth.group", "permissions", "auth_group_permissions", "group_id", "permission_id"),
    ("auth.user", "groups", "auth_user_groups", "user_id", "group_id"),
    ("auth.user", "user_permissions", "auth_user_user_permissions", "user_id", "permission_id"),
    ("documents.document", "tags", "documents_document_tags", "document_id", "tag_id"),
    ("documents.sharelinkbundle", "documents", "documents_sharelinkbundle_documents", "sharelinkbundle_id", "document_id"),
    ("documents.workflow", "triggers", "documents_workflow_triggers", "workflow_id", "workflowtrigger_id"),
    ("documents.workflow", "actions", "documents_workflow_actions", "workflow_id", "workflowaction_id"),
    ("paperless_mail.mailrule", "assign_tags", "paperless_mail_mailrule_assign_tags", "mailrule_id", "tag_id"),
];

/// All records that an export can have, by their names.
pub fn models() -> BTreeMap<&'static str, Model> {
    let mut models = BTreeMap::new();
    for &(name, table, unused) in MODELS {
        let typed = TABLES.iter().chain([&CONFIGURATION]);
        let typed = typed.map(|table| (table.name, table.columns));
        let columns = typed.chain(OTHERS).filter(|(own, _)| *own == table);
        let columns = columns.flat_map(|(_, columns)| columns);
        let columns = columns.map(|column| (field(column), column));
        let model = Model {
            table,
            columns: columns.filter(|(name, _)| *name != "id").collect(),
            lists: lists_of(name),
            unused,
            is_ignored: false,
        };
        models.insert(name, model);
    }
    for (name, table) in IGNORED {
        let model = Model {
            table,
            columns: BTreeMap::new(),
            lists: BTreeMap::new(),
            unused: &[],
            is_ignored: true,
        };
        models.insert(name, model);
    }
    models
}

/// The name of the field for a column. One that refers to another record has the name without
/// `_id`.
fn field(column: &Column) -> &'static str {
    let reference = column.name.strip_suffix("_id");
    match reference.filter(|_| column.kind == Kind::Int) {
        Some(name) => name,
        None => column.name,
    }
}

/// The table that a reference leads to. Each name of a column means the same everywhere.
pub fn target(column: &str) -> Option<&'static str> {
    Some(match column {
        "account_id" => "paperless_mail_mailaccount",
        "actor_id" | "assign_owner_id" | "owner_id" | "user_id" => "auth_user",
        "assign_correspondent_id" | "correspondent_id" | "filter_has_correspondent_id" => {
            "documents_correspondent"
        }
        "assign_document_type_id"
        | "document_type_id"
        | "documenttype_id"
        | "filter_has_document_type_id" => "documents_documenttype",
        "assign_storage_path_id"
        | "filter_has_storage_path_id"
        | "storage_path_id"
        | "storagepath_id" => "documents_storagepath",
        "content_type_id" => "django_content_type",
        "custom_field_id" | "customfield_id" | "field_id" | "schedule_date_custom_field_id" => {
            "documents_customfield"
        }
        "document_id" | "root_document_id" | "sample_document_id" => "documents_document",
        "email_id" => "documents_workflowactionemail",
        "filter_mailrule_id" | "mailrule_id" | "rule_id" => "paperless_mail_mailrule",
        "group_id" => "auth_group",
        "permission_id" => "auth_permission",
        "saved_view_id" => "documents_savedview",
        "sharelinkbundle_id" => "documents_sharelinkbundle",
        "tag_id" | "tn_parent_id" => "documents_tag",
        "template_id" => "documents_ocrtemplate",
        "webhook_id" => "documents_workflowactionwebhook",
        "workflow_id" => "documents_workflow",
        "workflowaction_id" => "documents_workflowaction",
        "workflowtrigger_id" => "documents_workflowtrigger",
        _ => return None,
    })
}

/// A name from the export for a message. It could be anything.
pub fn shown(name: &str) -> String {
    let usual = name.chars().filter(char::is_ascii_graphic);
    usual.take(60).collect()
}

fn lists_of(model: &str) -> BTreeMap<&'static str, List> {
    let lists = LISTS.iter().filter(|(own, ..)| *own == model);
    let lists = lists.map(|&(_, field, table, own_column, other_column)| {
        let list = List {
            table: table.to_owned(),
            own_column,
            other_column,
        };
        (field, list)
    });
    let links: &[Link] = match model {
        "documents.workflowtrigger" => TRIGGER_OBJECTS,
        "documents.workflowaction" => ACTION_OBJECTS,
        _ => &[],
    };
    let links = links.iter().map(|link| {
        let list = List {
            table: link.table(),
            own_column: link.own_column,
            other_column: link.object_column,
        };
        (link.role, list)
    });
    lists.chain(links).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// The tables that a running installation of v3.6.3 has, with their columns.
    const REFERENCE: &str = include_str!("../../tests/data/sqlite.sql");

    /// The names in the statement that makes a table.
    fn columns_of(table: &str) -> BTreeSet<String> {
        let start = format!("CREATE TABLE \"{table}\" (");
        let (_, rest) = REFERENCE
            .split_once(&start)
            .unwrap_or_else(|| panic!("{table}"));
        let (columns, _) = rest.split_once(";\n").unwrap();
        // The name of a column stands at the start, or behind a comma.
        let parts = columns.split(", ");
        let names = parts.filter_map(|part| part.strip_prefix('"')?.split_once("\" "));
        names.map(|(name, _)| name.to_owned()).collect()
    }

    /// Whoever adds a column to the takeover does not have to think of the export.
    #[test]
    fn each_column_of_the_reference_has_a_place() {
        for (name, model) in models() {
            if model.is_ignored {
                continue;
            }
            let columns = model.columns.values().map(|column| column.name);
            // A reference has the name of its column here.
            let unused = model.unused.iter().copied();
            let mut known: BTreeSet<_> = columns.chain(unused).map(str::to_owned).collect();
            known.insert("id".into());
            assert_eq!(known, columns_of(model.table), "{name}");
            for (field, list) in model.lists {
                let known = ["id", list.own_column, list.other_column];
                let known = known.map(str::to_owned).into();
                assert_eq!(columns_of(&list.table), known, "{name}.{field}");
            }
        }
    }

    /// Without this, a reference to nothing would only show in the finished archive.
    #[test]
    fn each_reference_leads_to_the_table_of_the_reference() {
        let models = models();
        let mut count = 0;
        for model in models.values().filter(|model| !model.is_ignored) {
            let own = model.columns.values().map(|it| (model.table, it.name));
            let lists = model.lists.values();
            let lists = lists.flat_map(|it| {
                [it.own_column, it.other_column].map(|column| (it.table.as_str(), column))
            });
            for (table, column) in own.chain(lists) {
                let start = format!("CREATE TABLE \"{table}\" (");
                let (_, rest) = REFERENCE.split_once(&start).unwrap();
                let (columns, _) = rest.split_once(";\n").unwrap();
                let start = format!("\"{column}\" ");
                let of_column = columns.split(", ").find(|part| part.starts_with(&start));
                let wanted = of_column.unwrap().split_once("REFERENCES \"");
                let wanted = wanted.map(|(_, rest)| rest.split_once('"').unwrap().0);
                assert_eq!(target(column), wanted, "{table}.{column}");
                count += usize::from(wanted.is_some());
            }
        }
        assert!(count > 80, "{count}");
    }

    #[test]
    fn a_reference_has_the_name_of_its_object() {
        let models = models();
        let document = &models["documents.document"];
        for name in ["owner", "correspondent", "root_document", "transaction_id"] {
            assert!(document.columns.contains_key(name), "{name}");
        }
        assert!(document.lists.contains_key("tags"));
        assert_eq!(
            models["documents.tag"].columns["tn_parent"].name,
            "tn_parent_id"
        );
        assert!(
            models["documents.workflowaction"]
                .lists
                .contains_key("remove_owners")
        );
    }
}
