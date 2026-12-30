//! The mails whose files wait for their import, and what Depaper remembers about
//! a mail afterward.
//!
//! The row of a mail comes in the transaction that adds all its imports. Each import
//! takes itself off the row in its own last transaction. When none is left, the
//! action of the rule is due, or the mail has failed. The record for the API comes in
//! the transaction in which the row goes. So at every moment, one of the two keeps
//! the mail out of the next fetch.

use std::collections::BTreeSet;

use depaper_database::sea_query::{
    Alias, Expr, ExprTrait, Func, LockType, Order, Query, SelectStatement,
};
use depaper_database::{Connection, Error as DatabaseError, FromRow};
use depaper_tasks::Task;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::choice::sum_of_choice;
use crate::object::repeated;
use crate::{Archive, Error, Kind, MailRule, now};

pub(super) const WORK: &str = "depaper_mails_in_work";
pub(super) const RECORDS: &str = "depaper_processed_mails";

/// The most characters of a subject in a record.
const LONGEST_SUBJECT: usize = 256;

/// The mailbox that a fetch reads. Its login is from the begin of the fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Origin {
    pub account: i64,
    pub server: String,
    pub user: String,
}

/// Where a mail is in its mailbox.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Place {
    pub folder: String,
    pub uid: u32,
    /// Nothing if the server does not say it.
    pub validity: Option<u32>,
}

/// What a record says about the mail itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Letter {
    pub subject: String,
    /// The message ID, or a sum of other lines.
    pub key: String,
    pub sent_at: i64,
}

/// What became of a mail. The names are a part of the API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MailEnd {
    Success,
    Failed,
    /// It has no file that the rule takes.
    Nothing,
}

impl MailEnd {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Success => "SUCCESS",
            Self::Failed => "FAILED",
            Self::Nothing => "PROCESSED_WO_CONSUMPTION",
        }
    }
}

/// The place of an import among the files of its mail. The import has it in the part
/// of its record that no client sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MailPart {
    /// The row of the mail.
    pub mail: i64,
    pub part: usize,
}

/// The name in the private part of the record of an import.
pub(crate) const PART: &str = "part_of_mail";

pub(crate) fn part_of(task: &Task) -> Option<MailPart> {
    let input: Value = serde_json::from_str(task.private_input.as_deref()?).ok()?;
    serde_json::from_value(input.get(PART)?.clone()).ok()
}

/// The start of the sentence of [`about_lost`].
pub(super) const LOST: &str = "Depaper cannot import ";

/// Says which files of a mail are not in the archive, because Depaper cannot read
/// them. Every record says it, whatever its status is.
pub(super) fn about_lost(files: &[String]) -> Option<String> {
    let names: Vec<_> = files.iter().map(|name| format!("\"{name}\"")).collect();
    (!names.is_empty()).then(|| format!("{LOST}{}.", names.join(", ")))
}

/// How the import of one file has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileEnd<'a> {
    /// The archive has the content, as a new document or as one from before.
    Stored(&'a StoredFile),
    Failed(&'a str),
}

/// What shows later that the archive still has a file of a mail.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum StoredFile {
    /// The checksum. The owner of the rule must see a document that has it.
    Seen(String),
    /// The original of a split attachment belongs to its source task.
    Scan { scan: i64, checksum: String },
    /// The script produced a document and the unchanged input belongs to the task.
    Edited {
        edited: i64,
        supplied: String,
        file: i64,
        checksum: String,
        given_to: Option<i64>,
    },
    /// A workflow of the import has given the new document to this user. The owner of the
    /// rule does not have to see it, as long as nobody has given it to somebody else.
    Given {
        checksum: String,
        document: i64,
        owner: i64,
    },
}

#[derive(FromRow)]
struct Row {
    rule_id: i64,
    folder: String,
    uid: i64,
    uid_validity: i64,
    subject: String,
    received_at: i64,
    imports_left: String,
    lost_files: Option<String>,
    stored_files: Option<String>,
    error: Option<String>,
}

/// Makes certain that the rule still reads this mailbox, until the end of the
/// transaction. After a change, the numbers of its mails would mean other mails, see
/// [`forget_validity`].
pub(super) async fn hold_origin(
    connection: &mut Connection,
    rule: i64,
    origin: &Origin,
) -> Result<(), Error> {
    let column = |name| Expr::col(Alias::new(name));
    let account = Query::select()
        .columns(["imap_server", "username"].map(Alias::new))
        .from(Alias::new(Kind::MailAccount.place().table))
        .and_where(column("id").eq(origin.account))
        .lock(LockType::Update)
        .take();
    let account: Option<(String, String)> = connection.fetch_optional(&account).await?;
    let of_rule = Query::select()
        .column(Alias::new("account_id"))
        .from(Alias::new(Kind::MailRule.place().table))
        .and_where(column("id").eq(rule))
        .lock(LockType::Update)
        .take();
    let of_rule: Option<(i64,)> = connection.fetch_optional(&of_rule).await?;
    let is_same = account.is_some_and(|(server, user)| {
        (server, user) == (origin.server.clone(), origin.user.clone())
    });
    match is_same && of_rule == Some((origin.account,)) {
        true => Ok(()),
        false => Err(Error::ChangedMeanwhile),
    }
}

/// Adds the row of a mail. The result is nothing if another fetch has it, or if a
/// record says that it is done.
pub(super) async fn add(
    connection: &mut Connection,
    rule: &MailRule,
    place: &Place,
    letter: &Letter,
    imports: usize,
    size: u64,
    lost: Option<&str>,
) -> Result<Option<i64>, Error> {
    let left: BTreeSet<_> = (0..imports).collect();
    let insert = Query::insert()
        .into_table(Alias::new(WORK))
        .columns(
            [
                "rule_id",
                "folder",
                "uid",
                "uid_validity",
                "letter_key",
                "subject",
                "received_at",
                "size",
                "imports_left",
                "lost_files",
                "choice",
                "created_at",
            ]
            .map(Alias::new),
        )
        .values_panic([
            rule.id.into(),
            place.folder.as_str().into(),
            i64::from(place.uid).into(),
            i64::from(place.validity.unwrap_or_default()).into(),
            letter.key.as_str().into(),
            short(&letter.subject).into(),
            letter.sent_at.into(),
            i64::try_from(size).unwrap_or(i64::MAX).into(),
            json(&left).into(),
            lost.into(),
            sum_of_choice(rule).into(),
            now().into(),
        ])
        .take();
    let id = match connection.insert(&insert).await {
        Ok(id) => id,
        Err(error) if error.is_unique_violation() => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    // Another fetch can have ended with this mail since the question of this one. The
    // row above waits for the end of its transaction, so this look is new enough.
    match has_record(connection, rule.id, place).await? {
        true => Ok(None),
        false => Ok(Some(id)),
    }
}

async fn has_record(
    connection: &mut Connection,
    rule: i64,
    place: &Place,
) -> Result<bool, DatabaseError> {
    let column = |name| Expr::col(Alias::new(name));
    let mut records = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(RECORDS))
        .and_where(column("rule_id").eq(rule))
        .and_where(column("folder").eq(place.folder.as_str()))
        .and_where(column("uid").eq(place.uid.to_string()))
        .limit(1)
        .take();
    if let Some(validity) = place.validity {
        records.and_where(column("uid_validity").eq(validity.to_string()));
    }
    let record: Option<(i64,)> = connection.fetch_optional(&records).await?;
    Ok(record.is_some())
}

/// The row of a mail. Nobody else changes it until the end of the transaction. The
/// rule can be gone, and the row with it.
async fn hold(connection: &mut Connection, id: i64) -> Result<Option<Row>, DatabaseError> {
    let columns = [
        "rule_id",
        "folder",
        "uid",
        "uid_validity",
        "subject",
        "received_at",
        "imports_left",
        "lost_files",
        "stored_files",
        "error",
    ];
    let row = Query::select()
        .columns(columns.map(Alias::new))
        .from(Alias::new(WORK))
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .lock(LockType::Update)
        .take();
    connection.fetch_optional(&row).await
}

/// Writes the record of a mail in place of its row.
async fn close(
    connection: &mut Connection,
    id: i64,
    row: Row,
    end: MailEnd,
    error: Option<&str>,
) -> Result<(), DatabaseError> {
    let place = Place {
        folder: row.folder,
        uid: u32::try_from(row.uid).unwrap_or_default(),
        validity: match u32::try_from(row.uid_validity) {
            Ok(0) => None,
            Ok(value) => Some(value),
            // The rule reads another mailbox now, see `forget_validity`. Without a value,
            // the record would look like one of an old installation.
            Err(_) => Some(0),
        },
    };
    let letter = Letter {
        subject: row.subject,
        key: String::new(),
        sent_at: row.received_at,
    };
    record(connection, row.rule_id, &place, &letter, end, error).await?;
    remove(connection, id).await
}

/// The same after the action of the rule.
pub(super) async fn finish(
    archive: &Archive,
    id: i64,
    end: MailEnd,
    error: Option<&str>,
) -> Result<(), Error> {
    repeated(async || {
        let mut transaction = archive.database().begin().await?;
        // Another server can have done the same.
        if let Some(row) = hold(&mut transaction, id).await? {
            close(&mut transaction, id, row, end, error).await?;
        }
        transaction.commit().await?;
        Ok(())
    })
    .await
}

/// Notes the end of an import, in the transaction that decides it.
pub(crate) async fn settle(
    connection: &mut Connection,
    part: MailPart,
    end: FileEnd<'_>,
) -> Result<(), DatabaseError> {
    // Two imports of one mail wait for each other here.
    let Some(row) = hold(connection, part.mail).await? else {
        return Ok(());
    };
    let mut left: BTreeSet<usize> = serde_json::from_str(&row.imports_left).unwrap_or_default();
    left.remove(&part.part);
    let error = match (&row.error, end) {
        (Some(first), _) => Some(first.clone()),
        (None, FileEnd::Failed(words)) => Some(words.to_owned()),
        (None, FileEnd::Stored(_)) => None,
    };
    let mut stored: Vec<StoredFile> = list(row.stored_files.as_deref());
    if let FileEnd::Stored(file) = end {
        stored.push(file.clone());
    }
    if left.is_empty()
        && let Some(error) = &error
    {
        let error = match about_lost(&list(row.lost_files.as_deref())) {
            Some(lost) => format!("{error} {lost}"),
            None => error.clone(),
        };
        return close(connection, part.mail, row, MailEnd::Failed, Some(&error)).await;
    }
    let mut update = Query::update()
        .table(Alias::new(WORK))
        .value(Alias::new("imports_left"), json(&left))
        .value(Alias::new("error"), error)
        .value(Alias::new("stored_files"), json(&stored))
        .and_where(Expr::col(Alias::new("id")).eq(part.mail))
        .take();
    if left.is_empty() {
        update.value(Alias::new("due_since"), now());
    }
    connection.execute(&update).await?;
    Ok(())
}

async fn remove(connection: &mut Connection, id: i64) -> Result<(), DatabaseError> {
    let delete = Query::delete()
        .from_table(Alias::new(WORK))
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .take();
    connection.execute(&delete).await?;
    Ok(())
}

/// Writes the record that clients see. It belongs to the owner of the rule.
pub(super) async fn record(
    connection: &mut Connection,
    rule: i64,
    place: &Place,
    letter: &Letter,
    end: MailEnd,
    error: Option<&str>,
) -> Result<(), DatabaseError> {
    let owner = Query::select()
        .column(Alias::new("owner_id"))
        .from(Alias::new("depaper_mail_rules"))
        .and_where(Expr::col(Alias::new("id")).eq(rule))
        .take();
    // Without the rule, there is no place for a record.
    let Some((owner,)) = connection.fetch_optional::<(Option<i64>,)>(&owner).await? else {
        return Ok(());
    };
    let insert = Query::insert()
        .into_table(Alias::new(RECORDS))
        .columns(
            [
                "rule_id",
                "folder",
                "uid",
                "uid_validity",
                "subject",
                "received_at",
                "processed_at",
                "status",
                "error",
                "owner_id",
            ]
            .map(Alias::new),
        )
        .values_panic([
            rule.into(),
            place.folder.as_str().into(),
            place.uid.to_string().into(),
            place.validity.map(|validity| validity.to_string()).into(),
            short(&letter.subject).into(),
            letter.sent_at.into(),
            now().into(),
            end.name().into(),
            error.into(),
            owner.into(),
        ])
        .take();
    connection.execute(&insert).await?;
    Ok(())
}

/// The numbers of the mails are not valid any more, because the rules read another
/// mailbox now. No folder has these values, so the next fetch compares the subjects
/// and dates. Otherwise a new mail with an old number would be skipped, and nobody
/// would notice it.
pub(crate) async fn forget_validity(
    connection: &mut Connection,
    rules: SelectStatement,
) -> Result<(), DatabaseError> {
    // Two rows of one folder must stay different.
    let own = Expr::val(0).sub(Expr::col(Alias::new("id")));
    for (table, value) in [(RECORDS, Expr::val("0")), (WORK, own)] {
        let mut update = Query::update();
        update
            .table(Alias::new(table))
            .value(Alias::new("uid_validity"), value)
            .and_where(Expr::col(Alias::new("rule_id")).in_subquery(rules.clone()));
        connection.execute(&update).await?;
    }
    Ok(())
}

/// How many mails of an account wait for their imports, and the bytes of their files.
pub(super) async fn waiting(
    connection: &mut Connection,
    account: i64,
) -> Result<(u64, u64), DatabaseError> {
    let rules = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(Kind::MailRule.place().table))
        .and_where(Expr::col(Alias::new("account_id")).eq(account))
        .take();
    let size = Expr::col(Alias::new("size"));
    let sum = Expr::expr(Func::coalesce([size.sum(), Expr::val(0)])).cast_as(Alias::new(
        match connection.system() {
            depaper_database::System::MariaDb => "SIGNED",
            _ => "BIGINT",
        },
    ));
    let waiting = Query::select()
        .expr(Expr::col(Alias::new("id")).count())
        .expr(sum)
        .from(Alias::new(WORK))
        .and_where(Expr::col(Alias::new("due_since")).is_null())
        .and_where(Expr::col(Alias::new("rule_id")).in_subquery(rules))
        .take();
    let (count, size): (i64, i64) = connection.fetch_one(&waiting).await?;
    let unsigned = |number: i64| u64::try_from(number).unwrap_or_default();
    Ok((unsigned(count), unsigned(size)))
}

/// The numbers of the mails in this folder that wait for something.
pub(super) async fn in_work(
    connection: &mut Connection,
    rule: i64,
    folder: &str,
    validity: Option<u32>,
) -> Result<BTreeSet<u32>, DatabaseError> {
    let column = |name| Expr::col(Alias::new(name));
    let mut rows = Query::select()
        .column(Alias::new("uid"))
        .from(Alias::new(WORK))
        .and_where(column("rule_id").eq(rule))
        .and_where(column("folder").eq(folder))
        .order_by(Alias::new("uid"), Order::Asc)
        .take();
    if let Some(validity) = validity {
        rows.and_where(column("uid_validity").eq(i64::from(validity)));
    }
    let rows: Vec<(i64,)> = connection.fetch_all(&rows).await?;
    let uids = rows
        .into_iter()
        .filter_map(|(uid,)| u32::try_from(uid).ok());
    Ok(uids.collect())
}

fn json(list: &impl Serialize) -> String {
    serde_json::to_string(list).expect("a list is JSON")
}

/// A list from the database.
pub(super) fn list<T: DeserializeOwned>(json: Option<&str>) -> Vec<T> {
    json.and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default()
}

pub(super) fn short(subject: &str) -> String {
    subject.chars().take(LONGEST_SUBJECT).collect()
}
