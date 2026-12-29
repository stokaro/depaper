//! An import into tables that are not empty.
//!
//! A record of the export takes the place of the one with the same number, and all others stay.
//! So this happens before the first new row: the parts of the old rows go, and names that only
//! one row can have get free. A deletion of the old rows would be shorter. But then what belongs
//! to a deleted user would have no owner any more, and everybody could see it.

use std::collections::{HashMap, HashSet};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query, SimpleExpr, Value};
use depaper_database::{Snapshot, Transaction};

use crate::Error;
use crate::exported::Mistake;
use crate::old::CONFIGURATION;
use crate::portion::Insert;

/// The numbers in one statement.
const STEP: usize = 10_000;

/// No version has such a high number. While an import runs, the versions that are here already
/// have their number and this one.
const ASIDE: i32 = 1_000_000;

/// A table with rows that others refer to by their number.
pub struct Table {
    old: &'static str,
    pub new: &'static str,
    /// The name in the tables of the rights for single objects.
    object: Option<&'static str>,
    /// A name that no two rows can have, apart from rows of different owners.
    name: Option<Name>,
    /// What belongs to a row: the table, and the column with the number of the row.
    parts: &'static [(&'static str, &'static str)],
    /// The columns that the copy does not write, and what a new row has there.
    rest: &'static [(&'static str, Rest)],
}

#[derive(Clone, Copy)]
struct Name {
    /// The same in both tables.
    column: &'static str,
    has_owner: bool,
}

#[derive(Clone, Copy)]
enum Rest {
    NoNumber,
    NoText,
    No,
}

const ALONE: Option<Name> = Some(Name {
    column: "name",
    has_owner: false,
});
const OF_OWNER: Option<Name> = Some(Name {
    column: "name",
    has_owner: true,
});
const SLUG: Option<Name> = Some(Name {
    column: "slug",
    has_owner: false,
});

const fn table(old: &'static str, new: &'static str) -> Table {
    Table {
        old,
        new,
        object: None,
        name: None,
        parts: &[],
        rest: &[],
    }
}

/// What belongs to a person, and not to the row of a user. It goes when another person gets the
/// number: whoever has the token would be signed in as the new one.
const OF_PERSON: [(&str, &str); 3] = [
    ("depaper_api_tokens", "user_id"),
    ("depaper_object_user_grants", "user_id"),
    ("depaper_upload_keys", "user_id"),
];

/// The same for a group with another name.
const OF_GROUP: [(&str, &str); 2] = [
    ("depaper_object_group_grants", "group_id"),
    ("depaper_user_groups", "group_id"),
];

const FILES: &str = "depaper_document_files";

pub const TABLES: [Table; 19] = [
    Table {
        name: Some(Name {
            column: "username",
            has_owner: false,
        }),
        parts: &[
            ("depaper_second_factors", "user_id"),
            ("depaper_sessions", "user_id"),
            ("depaper_social_accounts", "user_id"),
            ("depaper_user_email_addresses", "user_id"),
            ("depaper_user_groups", "user_id"),
            ("depaper_user_permissions", "user_id"),
            ("depaper_user_preferences", "user_id"),
        ],
        ..table("auth_user", "depaper_users")
    },
    Table {
        name: ALONE,
        parts: &[("depaper_group_permissions", "group_id")],
        ..table("auth_group", "depaper_groups")
    },
    Table {
        object: Some("tag"),
        name: OF_OWNER,
        ..table("documents_tag", "depaper_tags")
    },
    Table {
        object: Some("correspondent"),
        name: OF_OWNER,
        ..table("documents_correspondent", "depaper_correspondents")
    },
    Table {
        object: Some("document_type"),
        name: OF_OWNER,
        ..table("documents_documenttype", "depaper_document_types")
    },
    Table {
        object: Some("storage_path"),
        name: OF_OWNER,
        ..table("documents_storagepath", "depaper_storage_paths")
    },
    Table {
        object: Some("custom_field"),
        name: ALONE,
        ..table("documents_customfield", "depaper_custom_fields")
    },
    Table {
        object: Some("document"),
        parts: &[
            ("depaper_custom_field_values", "document_id"),
            ("depaper_document_links", "document_id"),
            ("depaper_document_tags", "document_id"),
            ("depaper_workflow_deliveries", "document_id"),
        ],
        rest: &[
            ("modified_before_move", Rest::NoNumber),
            ("moved_at", Rest::NoNumber),
        ],
        ..table("documents_document", "depaper_documents")
    },
    // An old version of a document is a row of the same table.
    Table {
        parts: &[
            ("depaper_document_barcodes", "file_id"),
            ("depaper_document_texts", "file_id"),
            ("depaper_file_identities", "file_id"),
        ],
        rest: &[
            ("has_followed_path", Rest::No),
            ("loss_is_known", Rest::No),
            ("lost_files", Rest::NoText),
            ("mail_layout", Rest::NoNumber),
        ],
        ..table("documents_document", FILES)
    },
    Table {
        object: Some("note"),
        ..table("documents_note", "depaper_notes")
    },
    Table {
        object: Some("saved_view"),
        parts: &[("depaper_saved_view_rules", "saved_view_id")],
        ..table("documents_savedview", "depaper_saved_views")
    },
    Table {
        object: Some("ocr_template"),
        name: OF_OWNER,
        parts: &[("depaper_ocr_zones", "template_id")],
        ..table("documents_ocrtemplate", "depaper_ocr_templates")
    },
    table("documents_ocrtemplatezone", "depaper_ocr_zones"),
    Table {
        object: Some("mail_account"),
        name: ALONE,
        ..table("paperless_mail_mailaccount", "depaper_mail_accounts")
    },
    Table {
        object: Some("mail_rule"),
        name: OF_OWNER,
        parts: &[("depaper_mail_rule_tags", "rule_id")],
        ..table("paperless_mail_mailrule", "depaper_mail_rules")
    },
    // Their triggers and actions go too, and the import gives them numbers that are free.
    Table {
        object: Some("workflow"),
        name: ALONE,
        parts: &[
            ("depaper_workflow_actions", "workflow_id"),
            ("depaper_workflow_deliveries", "workflow_id"),
            ("depaper_workflow_triggers", "workflow_id"),
        ],
        ..table("documents_workflow", "depaper_workflows")
    },
    Table {
        object: Some("share_link"),
        name: SLUG,
        ..table("documents_sharelink", "depaper_share_links")
    },
    Table {
        object: Some("share_link_bundle"),
        name: SLUG,
        parts: &[("depaper_share_link_bundle_documents", "bundle_id")],
        ..table("documents_sharelinkbundle", "depaper_share_link_bundles")
    },
    table("auditlog_logentry", "depaper_history_entries"),
];

/// What the tables have beside the records of the export.
#[derive(Default)]
pub struct Others {
    /// The highest number of the views with a name and an owner. Several can have the same name.
    pub views: HashMap<(String, Option<i64>), i64>,
    /// The numbers of the triggers, the actions and their parts, for each table.
    pub numbers: HashMap<&'static str, HashSet<i64>>,
}

/// Makes room for the records of an export.
pub async fn make_room(
    old: &mut Snapshot,
    new: &mut Transaction,
    data_only: bool,
) -> Result<Others, Error> {
    for table in &TABLES {
        // There can be millions of them, and nothing belongs to one.
        if table.new == "depaper_history_entries" {
            continue;
        }
        let sql = format!("SELECT CAST(id AS BIGINT) FROM {} ORDER BY id", table.old);
        let numbers: Vec<(i64,)> = old.all(sql).await?;
        let numbers: HashSet<_> = numbers.into_iter().map(|(id,)| id).collect();
        let here = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(table.new))
            .take();
        let here: Vec<(i64,)> = new.fetch_all(&here).await?;
        if !data_only && matches!(table.new, "depaper_documents" | FILES) && !here.is_empty() {
            return Err(Mistake::NotEmpty.into());
        }
        let mut here: Vec<_> = here.into_iter().map(|(id,)| id).collect();
        here.retain(|id| numbers.contains(id));
        here.sort_unstable();
        if let Some(name) = table.name {
            let others = names(old, new, table, name, &numbers).await?;
            for (part, column) in others.parts {
                delete(new, part, column, &others.numbers).await?;
            }
            for id in &here {
                // A name of a person cannot have this character.
                let free = Expr::value(format!("\u{1}{id}"));
                change(new, table.new, "id", &[*id], &[(name.column, free)]).await?;
            }
        }
        for (part, column) in table.parts {
            delete(new, part, column, &here).await?;
        }
        if let Some(object) = table.object {
            for grants in ["depaper_object_user_grants", "depaper_object_group_grants"] {
                for step in here.chunks(STEP) {
                    let deletion = Query::delete()
                        .from_table(Alias::new(grants))
                        .and_where(Expr::col(Alias::new("object_kind")).eq(object))
                        .and_where(Expr::col(Alias::new("object_id")).is_in(step.iter().copied()))
                        .take();
                    new.execute(&deletion).await?;
                }
            }
        }
        let nothing = || Expr::value(Value::BigInt(None));
        match table.new {
            "depaper_documents" => {
                let number = Expr::col(Alias::new("id")).mul(-1);
                let free = [
                    ("archive_serial_number", nothing()),
                    ("current_file_id", number),
                ];
                change(new, table.new, "id", &here, &free).await?;
                let number = Expr::col(Alias::new("version_number")).add(ASIDE);
                let free = [("version_number", number)];
                change(new, FILES, "document_id", &here, &free).await?;
            }
            FILES => {
                let free = [
                    ("archive_path", Expr::value(Value::String(None))),
                    ("archive_path_key", nothing()),
                    ("original_path", Expr::value(Value::String(None))),
                    ("original_path_key", nothing()),
                ];
                change(new, table.new, "id", &here, &free).await?;
            }
            _ => {}
        }
    }
    others(old, new).await
}

struct OtherPeople {
    parts: &'static [(&'static str, &'static str)],
    numbers: Vec<i64>,
}

/// Compares the names on both sides. A name can be on both, if the numbers are the same.
async fn names(
    old: &mut Snapshot,
    new: &mut Transaction,
    table: &Table,
    name: Name,
    numbers: &HashSet<i64>,
) -> Result<OtherPeople, Error> {
    let owner = match name.has_owner {
        true => "CAST(COALESCE(owner_id, 0) AS BIGINT)",
        false => "CAST(0 AS BIGINT)",
    };
    let sql = format!(
        "SELECT CAST(id AS BIGINT), {}, {owner} FROM {}",
        name.column, table.old
    );
    let exported: Vec<(i64, String, i64)> = old.all(sql).await?;
    let mut here = Query::select();
    here.columns([Alias::new("id"), Alias::new(name.column)])
        .from(Alias::new(table.new));
    let here: Vec<(i64, String, i64)> = if name.has_owner {
        new.fetch_all(here.column(Alias::new("owner_key"))).await?
    } else {
        let here: Vec<(i64, String)> = new.fetch_all(&here).await?;
        here.into_iter().map(|(id, name)| (id, name, 0)).collect()
    };
    let staying = here.iter().filter(|(id, ..)| !numbers.contains(id));
    let staying: HashMap<_, _> = staying
        .map(|(id, name, owner)| ((name.as_str(), *owner), *id))
        .collect();
    let taken = |(id, name, owner): &(i64, String, i64)| {
        let here = *staying.get(&(name.as_str(), *owner))?;
        Some((*id, here))
    };
    if let Some((id, here)) = exported.iter().find_map(taken) {
        let kind = table.new.trim_start_matches("depaper_").replace('_', " ");
        return Err(Mistake::Taken {
            kind,
            column: name.column,
            id,
            here,
        }
        .into());
    }
    let parts: &[_] = match table.new {
        "depaper_users" => &OF_PERSON,
        "depaper_groups" => &OF_GROUP,
        _ => &[],
    };
    let exported: HashMap<_, _> = exported
        .iter()
        .map(|(id, name, _)| (*id, name.as_str()))
        .collect();
    let is_other = |(id, name, _): &&(i64, String, i64)| {
        exported.get(id).is_some_and(|exported| exported != name)
    };
    let numbers = here.iter().filter(is_other).map(|(id, ..)| *id).collect();
    Ok(OtherPeople { parts, numbers })
}

async fn others(old: &mut Snapshot, new: &mut Transaction) -> Result<Others, Error> {
    let sql = format!("SELECT CAST(id AS BIGINT) FROM {}", CONFIGURATION.name);
    if !old.all::<(i64,)>(sql).await?.is_empty() {
        // One record of the export has all settings.
        let settings = CONFIGURATION.columns.iter().map(|column| column.name);
        let deletion = Query::delete()
            .from_table(Alias::new("depaper_configuration"))
            .and_where(Expr::col(Alias::new("name")).is_in(settings))
            .take();
        new.execute(&deletion).await?;
    }
    let mut others = Others::default();
    let numbers: Vec<(i64,)> = old
        .all("SELECT CAST(id AS BIGINT) FROM documents_savedview".into())
        .await?;
    let numbers: HashSet<_> = numbers.into_iter().map(|(id,)| id).collect();
    let views = Query::select()
        .columns(["id", "name", "owner_id", "name_copy"].map(Alias::new))
        .from(Alias::new("depaper_saved_views"))
        .take();
    let views: Vec<(i64, String, Option<i64>, i32)> = new.fetch_all(&views).await?;
    for (id, name, owner, copy) in views {
        if !numbers.contains(&id) {
            let next = others.views.entry((name, owner)).or_default();
            *next = Ord::max(*next, i64::from(copy) + 1);
        }
    }
    // A replaced view gives its place free, whatever number of the same name it had.
    let aside = Expr::col(Alias::new("id")).mul(-1);
    let numbers: Vec<_> = numbers.into_iter().collect();
    let free = [("name_copy", aside)];
    change(new, "depaper_saved_views", "id", &numbers, &free).await?;
    for table in [
        "depaper_workflow_actions",
        "depaper_workflow_emails",
        "depaper_workflow_triggers",
        "depaper_workflow_webhooks",
    ] {
        let numbers = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(table))
            .take();
        let numbers: Vec<(i64,)> = new.fetch_all(&numbers).await?;
        let numbers = numbers.into_iter().map(|(id,)| id).collect();
        others.numbers.insert(table, numbers);
    }
    Ok(others)
}

/// Gives the rows that are there already their new values, and takes them out of `insert`.
pub async fn replace(new: &mut Transaction, insert: &mut Insert) -> Result<(), Error> {
    let Some(table) = TABLES.iter().find(|table| table.new == insert.table) else {
        return Ok(());
    };
    let place = insert.columns.iter().position(|column| *column == "id");
    let place = place.expect("each of these tables has a number");
    let mut there = Vec::new();
    for step in insert.rows.chunks(STEP) {
        let numbers = step.iter().map(|row| row[place].clone());
        let found = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(insert.table))
            .and_where(Expr::col(Alias::new("id")).is_in(numbers))
            .take();
        let found: Vec<(i64,)> = new.fetch_all(&found).await?;
        there.extend(found.into_iter().map(|(id,)| Value::from(id)));
    }
    if there.is_empty() {
        return Ok(());
    }
    let (old, rows): (Vec<_>, Vec<_>) = std::mem::take(&mut insert.rows)
        .into_iter()
        .partition(|row| there.contains(&row[place]));
    insert.rows = rows;
    for row in old {
        let mut update = Query::update();
        update.table(Alias::new(insert.table));
        update.and_where(Expr::col(Alias::new("id")).eq(row[place].clone()));
        // A data-only import keeps the local thumbnail for the same file.
        // Compare before assigning the checksum, also on MariaDB.
        if table.new == FILES {
            let checksum = insert
                .columns
                .iter()
                .position(|name| *name == "checksum")
                .expect("a file has a checksum");
            let same = Expr::col(Alias::new("checksum")).eq(row[checksum].clone());
            let own = Alias::new("has_own_thumbnail");
            update.value(own.clone(), Expr::col(own).eq(true).and(same));
        }
        let values = insert.columns.iter().zip(row);
        for (column, value) in values.filter(|(column, _)| **column != "id") {
            update.value(Alias::new(*column), value);
        }
        for (column, rest) in table.rest {
            let value: Value = match rest {
                Rest::NoNumber => Value::BigInt(None),
                Rest::NoText => Value::String(None),
                Rest::No => false.into(),
            };
            update.value(Alias::new(*column), value);
        }
        new.execute(&update).await?;
    }
    Ok(())
}

/// Versions that only this installation has stay behind those of the export.
pub async fn settle(new: &mut Transaction) -> Result<(), Error> {
    let number = Expr::col(Alias::new("version_number"));
    let aside = Query::select()
        .columns(["id", "document_id", "deleted_at"].map(Alias::new))
        .from(Alias::new(FILES))
        .and_where(number.gte(ASIDE))
        .order_by(
            Alias::new("document_id"),
            depaper_database::sea_query::Order::Asc,
        )
        .order_by(
            Alias::new("version_number"),
            depaper_database::sea_query::Order::Asc,
        )
        .take();
    let aside: Vec<(i64, i64, Option<i64>)> = new.fetch_all(&aside).await?;
    for (file, document, deleted_at) in aside {
        let last = Query::select()
            .column(Alias::new("last_version_number"))
            .from(Alias::new("depaper_documents"))
            .and_where(Expr::col(Alias::new("id")).eq(document))
            .take();
        let (last,): (i32,) = new.fetch_one(&last).await?;
        let mut changes = vec![("last_version_number", Expr::value(last + 1))];
        if deleted_at.is_none() {
            changes.push(("current_file_id", Expr::value(file)));
        }
        change(new, "depaper_documents", "id", &[document], &changes).await?;
        let changes = [("version_number", Expr::value(last + 1))];
        change(new, FILES, "id", &[file], &changes).await?;
    }
    let documents = Alias::new("depaper_documents");
    let without = Query::select()
        .column((documents.clone(), Alias::new("id")))
        .from(documents.clone())
        .and_where(
            Expr::exists(
                Query::select()
                    .expr(Expr::value(1))
                    .from(Alias::new(FILES))
                    .and_where(
                        Expr::col((Alias::new(FILES), Alias::new("id")))
                            .equals((documents.clone(), Alias::new("current_file_id"))),
                    )
                    .and_where(
                        Expr::col((Alias::new(FILES), Alias::new("document_id")))
                            .equals((documents, Alias::new("id"))),
                    )
                    .take(),
            )
            .not(),
        )
        .limit(1)
        .take();
    match new.fetch_optional::<(i64,)>(&without).await? {
        Some((id,)) => Err(Mistake::Version { id }.into()),
        None => Ok(()),
    }
}

async fn delete(
    new: &mut Transaction,
    table: &str,
    column: &str,
    numbers: &[i64],
) -> Result<(), Error> {
    for step in numbers.chunks(STEP) {
        let deletion = Query::delete()
            .from_table(Alias::new(table))
            .and_where(Expr::col(Alias::new(column)).is_in(step.iter().copied()))
            .take();
        new.execute(&deletion).await?;
    }
    Ok(())
}

async fn change(
    new: &mut Transaction,
    table: &str,
    column: &str,
    numbers: &[i64],
    values: &[(&str, SimpleExpr)],
) -> Result<(), Error> {
    for step in numbers.chunks(STEP) {
        let mut update = Query::update();
        update
            .table(Alias::new(table))
            .and_where(Expr::col(Alias::new(column)).is_in(step.iter().copied()));
        for (column, value) in values {
            update.value(Alias::new(*column), value.clone());
        }
        new.execute(&update).await?;
    }
    Ok(())
}
