//! Reads the old tables and writes the new ones. The order of the steps follows
//! the foreign keys of the new tables.

mod accounts;
mod documents;
mod labels;
mod mail;
mod names;
mod own;
mod records;
mod secrets;
mod workflows;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use depaper_database::{Snapshot, System, escaped};
use futures_util::TryStreamExt;

use crate::Error;
use crate::check::{OldDatabase, first};
use crate::exported::Credentials;
use crate::old::Row;
use crate::portion::{Portion, Writer};

/// The time between two messages about the progress.
const PROGRESS: Duration = Duration::from_secs(30);

pub async fn copy(
    old: OldDatabase,
    writer: &mut Writer<'_>,
    credentials: &Credentials,
) -> Result<(), Error> {
    let mut copy = Copy {
        credentials,
        old: old.snapshot,
        is_own: old.is_own,
        writer,
        known: Known::default(),
        last_message: Instant::now(),
    };
    copy.accounts().await?;
    copy.labels().await?;
    copy.documents().await?;
    copy.saved_views().await?;
    copy.ocr_templates().await?;
    copy.mail(matches!(
        credentials,
        Credentials::Mail | Credentials::Protected(_)
    ))
    .await?;
    copy.workflows().await?;
    copy.share_links().await?;
    copy.grants().await?;
    copy.records().await?;
    copy.own_values().await?;
    copy.counters().await?;
    copy.report();
    Ok(())
}

struct Copy<'a, 'b> {
    credentials: &'a Credentials,
    old: Snapshot,
    /// Whether the records are from an export of Depaper. Then they say more, and the history has
    /// the form of Depaper already.
    is_own: bool,
    writer: &'a mut Writer<'b>,
    known: Known,
    last_message: Instant,
}

impl Copy<'_, '_> {
    /// Calls `convert` for every row of an old table, and writes the new rows
    /// that it adds. `rest` has the conditions and the order of the query.
    async fn each<T: Row>(
        &mut self,
        rest: &str,
        convert: impl FnMut(&mut Known, &mut Portion, T) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let sql = T::query(self.old.system(), rest);
        self.each_of(sql, convert).await
    }

    /// The same for any query.
    async fn each_of<T: depaper_database::Record + 'static>(
        &mut self,
        sql: String,
        mut convert: impl FnMut(&mut Known, &mut Portion, T) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mut rows = self.old.rows::<T>(sql);
        let mut portion = Portion::default();
        while let Some(row) = rows.try_next().await? {
            convert(&mut self.known, &mut portion, row)?;
            if portion.is_full() {
                self.writer.write(std::mem::take(&mut portion)).await?;
                if self.last_message.elapsed() > PROGRESS {
                    self.last_message = Instant::now();
                    tracing::info!("the takeover goes on: {}", self.writer.summary());
                }
            }
        }
        self.writer.write(portion).await
    }

    async fn all<T: Row>(&mut self, rest: &str) -> Result<Vec<T>, Error> {
        let sql = T::query(self.old.system(), rest);
        Ok(self.old.all(sql).await?)
    }

    /// New rows get numbers above every number that the old database gave,
    /// also when the row is gone. Otherwise an old link could show a new object.
    async fn counters(&mut self) -> Result<(), Error> {
        let mut counters = std::mem::take(&mut self.known.last_numbers);
        for (old, new) in COUNTERS {
            counters.push((new, last_number(&mut self.old, old).await?));
        }
        let last_document = last_number(&mut self.old, "documents_document").await?;
        self.writer
            .change(async |transaction, is_over_others| {
                for (table, last) in counters {
                    match is_over_others {
                        true => transaction.keep_counter_above(table, last).await?,
                        false => transaction.raise_counter(table, last).await?,
                    }
                }
                transaction.raise_document_counter(last_document).await?;
                Ok(())
            })
            .await
    }

    fn report(&self) {
        tracing::info!(
            "the old data is in the new tables: {}",
            self.writer.summary()
        );
        for (what, count) in &self.known.left_out {
            tracing::warn!("not taken over ({count}): {what}");
        }
        for (what, count) in &self.known.changed {
            tracing::warn!("changed by the takeover ({count}): {what}");
        }
        let rules = &self.known.useless_rules;
        if !rules.is_empty() {
            tracing::warn!(
                "rules that find nothing now, because Depaper cannot use their regular expression \
                 ({}): {}. Somebody has to change them",
                rules.len(),
                first(rules)
            );
        }
        let rights = &self.known.rights_to_delete;
        if !rights.is_empty() {
            tracing::warn!(
                "rights to delete one single object stay, and no page of Depaper shows them \
                 ({}): {}. To end such a right, take the right to view the object away from \
                 the user or the group",
                rights.len(),
                first(rights)
            );
        }
        for renamed in &self.known.renamed {
            tracing::warn!(
                "another object with the same owner, or also without one, has the same name, so \
                 the {renamed}"
            );
        }
        if self.known.paused_schedules > 0 {
            tracing::warn!(
                "The export has no run history. Depaper turned off {} scheduled workflows. \
                 Review the number of documents due in Workflows before enabling them.",
                self.known.paused_schedules
            );
        }
        if self.known.enabled_workflows > 0 {
            tracing::warn!(
                "workflows that are turned on: {}.",
                self.known.enabled_workflows
            );
        }
        tracing::info!(
            "Depaper does not use the search index, the trained classifier and the AI index of \
             paperless-ngx. It builds its own, and that can take some time"
        );
    }
}

/// The old and the new name of each table that numbers its rows. The step for
/// workflows adds the last numbers of its tables.
const COUNTERS: [(&str, &str); 21] = [
    ("auth_user", "depaper_users"),
    ("auth_group", "depaper_groups"),
    ("socialaccount_socialaccount", "depaper_social_accounts"),
    ("documents_tag", "depaper_tags"),
    ("documents_correspondent", "depaper_correspondents"),
    ("documents_documenttype", "depaper_document_types"),
    ("documents_storagepath", "depaper_storage_paths"),
    ("documents_customfield", "depaper_custom_fields"),
    ("documents_note", "depaper_notes"),
    ("documents_sharelink", "depaper_share_links"),
    ("documents_sharelinkbundle", "depaper_share_link_bundles"),
    ("documents_savedview", "depaper_saved_views"),
    ("documents_ocrtemplate", "depaper_ocr_templates"),
    ("documents_ocrtemplatezone", "depaper_ocr_zones"),
    ("paperless_mail_mailaccount", "depaper_mail_accounts"),
    ("paperless_mail_mailrule", "depaper_mail_rules"),
    ("paperless_mail_processedmail", "depaper_processed_mails"),
    ("documents_workflow", "depaper_workflows"),
    ("documents_workflowrun", "depaper_workflow_runs"),
    ("documents_paperlesstask", "depaper_tasks"),
    ("auditlog_logentry", "depaper_history_entries"),
];

/// The highest number that the old database gave to a row of the table.
async fn last_number(old: &mut Snapshot, table: &str) -> Result<i64, Error> {
    let given = match old.system() {
        System::Sqlite => format!("SELECT seq FROM sqlite_sequence WHERE name = '{table}'"),
        System::Postgres => {
            let counter = format!("pg_get_serial_sequence('{table}', 'id')");
            format!("SELECT pg_sequence_last_value({counter}::regclass)")
        }
        System::MariaDb => format!(
            "SELECT CAST(auto_increment AS BIGINT) - 1 FROM information_schema.tables \
             WHERE table_schema = DATABASE() AND table_name = '{table}'"
        ),
    };
    let highest = format!("SELECT CAST(max(id) AS BIGINT) FROM {table}");
    let mut last = 0;
    for sql in [given, highest] {
        let numbers: Vec<(Option<i64>,)> = old.all(sql).await?;
        last = numbers
            .into_iter()
            .filter_map(|(n,)| n)
            .fold(last, i64::max);
    }
    Ok(last)
}

/// What earlier steps have written, so that later rows can refer to it.
#[derive(Default)]
struct Known {
    /// The numbers of the objects of each kind.
    objects: HashMap<&'static str, HashSet<i64>>,
    /// The first active superuser. Objects whose owner does not exist get this
    /// one if paperless-ngx cannot repair them.
    superuser: Option<i64>,
    /// The document of each file. The first file has the number of its document.
    files: HashMap<i64, i64>,
    /// When a file came into the trash, alone or with its document.
    trash: HashMap<i64, Trash>,
    /// The tag with each name, or nothing for a name that several tags have.
    tag_names: HashMap<String, Option<i64>>,
    /// The name and the type of each custom field.
    fields: HashMap<i64, (String, String)>,
    /// The links between documents, for each document and field. The new table
    /// has them only when all of them are known.
    links: BTreeMap<(i64, i64), Links>,
    /// The document and the field of each field value, also of deleted ones.
    values: HashMap<i64, (i64, i64)>,
    /// The last number of tables that got more rows than the old ones have.
    last_numbers: Vec<(&'static str, i64)>,
    left_out: BTreeMap<&'static str, usize>,
    changed: BTreeMap<&'static str, usize>,
    /// Who may delete which object, for example "user 3 for tag 5". Only the
    /// administration page of paperless-ngx could give such a right.
    rights_to_delete: Vec<String>,
    /// The labels whose expression cannot be used, each with the reason.
    useless_rules: Vec<String>,
    /// The objects that got another name, each with both names.
    renamed: Vec<String>,
    enabled_workflows: usize,
    paused_schedules: usize,
}

/// The value of a field that links documents.
struct Links {
    added_at: i64,
    /// Empty if the document has the field without a value.
    documents: Option<Vec<i64>>,
}

/// The old database marks each row that a deletion hides.
#[derive(Clone)]
struct Trash {
    deleted_at: i64,
    /// The same for all rows that one action deleted.
    transaction_id: Option<String>,
}

impl Known {
    fn add(&mut self, kind: &'static str, id: i64) {
        self.objects.entry(kind).or_default().insert(id);
    }

    fn has(&self, kind: &str, id: i64) -> bool {
        self.objects.get(kind).is_some_and(|ids| ids.contains(&id))
    }

    /// The number for a column that may be empty. Usually, the old database
    /// refuses a reference to a missing row.
    fn reference(&mut self, kind: &str, id: Option<i64>) -> Option<i64> {
        let known = id.filter(|id| self.has(kind, *id));
        if id != known {
            self.leave_out("references to objects that do not exist");
        }
        known
    }

    /// The document that a number in the old database means, and the file if the
    /// number is the one of a version that was added later.
    fn document(&self, id: i64) -> Option<(i64, Option<i64>)> {
        let document = *self.files.get(&id)?;
        Some((document, (id != document).then_some(id)))
    }

    /// The owner of an object that paperless-ngx v3.6.3 cannot repair when its
    /// owner does not exist. Without an owner, everyone would see it. The check
    /// makes sure that there is a superuser.
    fn owner_or_superuser(&mut self, id: Option<i64>) -> Option<i64> {
        if id.is_none_or(|id| self.has("user", id)) {
            return id;
        }
        self.change("objects whose owner does not exist, which belong to the first superuser now");
        self.superuser
    }

    /// The new tables have no place for the row. `what` must not have data.
    fn leave_out(&mut self, what: &'static str) {
        *self.left_out.entry(what).or_default() += 1;
    }

    /// The new row says something else than the old one. `what` must not have
    /// data.
    fn change(&mut self, what: &'static str) {
        *self.changed.entry(what).or_default() += 1;
    }

    /// Looks at the rule of a label. It stays as it is, and somebody has to change it if
    /// Depaper cannot use its expression.
    fn look_at_rule(&mut self, kind: &str, name: &str, algorithm: i64, pattern: &str) {
        const EXPRESSION: i64 = 4;
        if algorithm != EXPRESSION {
            return;
        }
        if let Err(mistake) = depaper_matching::check(pattern) {
            let label = format!("the {kind} {} ({mistake})", escaped(name));
            self.useless_rules.push(label);
        }
    }

    /// The nearest number that the new column can have. SQLite stores larger ones
    /// in the old table, and nobody could read the new row then. MariaDB has old
    /// columns without a sign, and refuses their largest numbers in the new ones.
    /// `what` must not have data.
    fn in_32_bits(&mut self, number: impl Into<Option<i64>>, what: &'static str) -> Option<i64> {
        let number = number.into()?;
        let near = number.clamp(i32::MIN.into(), i32::MAX.into());
        if near != number {
            self.change(what);
        }
        Some(near)
    }

    /// Whether a part of a document or of a version was deleted for itself. A
    /// part that was deleted together with it comes back with it.
    fn is_deleted_alone(
        &self,
        file: i64,
        deleted_at: Option<i64>,
        transaction_id: Option<&str>,
    ) -> bool {
        match (deleted_at, self.trash.get(&file)) {
            (None, _) => false,
            (Some(_), None) => true,
            (Some(time), Some(trash)) => {
                let same =
                    transaction_id.is_some() && transaction_id == trash.transaction_id.as_deref();
                !same && time < trash.deleted_at
            }
        }
    }
}

/// A row for `Portion::add`, with less noise than a list of pairs.
macro_rules! row {
    ($($column:ident: $value:expr,)*) => {
        [$((stringify!($column), depaper_database::sea_query::Value::from($value))),*]
    };
}
use row;

/// The kind of an object in the tables of Depaper, for its old names.
fn kind(app: &str, model: &str) -> Option<&'static str> {
    Some(match (app, model) {
        ("auth", "user") => "user",
        ("auth", "group") => "group",
        ("documents", "document") => "document",
        ("documents", "tag") => "tag",
        ("documents", "correspondent") => "correspondent",
        ("documents", "documenttype") => "document_type",
        ("documents", "storagepath") => "storage_path",
        ("documents", "savedview") => "saved_view",
        ("documents", "ocrtemplate") => "ocr_template",
        ("documents", "note") => "note",
        ("documents", "customfield") => "custom_field",
        ("documents", "customfieldinstance") => "custom_field_value",
        ("documents", "workflow") => "workflow",
        ("documents", "sharelink") => "share_link",
        ("documents", "sharelinkbundle") => "share_link_bundle",
        ("paperless_mail", "mailaccount") => "mail_account",
        ("paperless_mail", "mailrule") => "mail_rule",
        _ => return None,
    })
}
