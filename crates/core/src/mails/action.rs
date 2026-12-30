//! What happens to a mail on the server after all its files are in the archive.
//!
//! The order is: the documents, then the action, then the record. So a mail goes only
//! when its files are stored, and a server that ends between two steps does the
//! action once more. Deleting, moving and marking twice does no harm.

use std::time::Duration;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Func, Order, Query};
use depaper_database::{FromRow, escaped};
use depaper_mail::{Deleted, Mailbox, MailboxError, is_keyword};

use super::choice::sum_of_choice;
use super::files::owner_of;
use super::known::{letter_of, no_date};
use super::row::{LOST, MailEnd, RECORDS, StoredFile, WORK, about_lost, finish, list};
use super::{Mailroom, NO_LOGIN, Tried, Trouble};
use crate::mail_rule::{APPLE, keywords_of};
use crate::object::repeated;
use crate::{Actor, Error, Kind, MailAccountInput, MailLogin, MailRule, now};

/// How long an action waits for a server that is away. The documents are safe, so
/// nobody has to hurry.
const PATIENCE: Duration = Duration::from_hours(24);

/// What the actions for an account have done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    /// The mails with a record now.
    pub done: u64,
    /// The mails that wait for the server.
    pub later: u64,
    /// The mails that wait for the imports of another rule.
    pub waiting: u64,
    /// For the log.
    pub problems: Vec<String>,
}

/// A mail whose files are all in the archive.
#[derive(Debug, FromRow)]
pub(super) struct Due {
    pub id: i64,
    pub rule_id: i64,
    pub folder: String,
    pub uid: i64,
    pub uid_validity: i64,
    pub letter_key: String,
    pub subject: String,
    pub received_at: i64,
    pub lost_files: Option<String>,
    pub choice: Option<String>,
    pub stored_files: Option<String>,
    pub failing_since: Option<i64>,
}

/// Why nothing happens to a mail, although its rule has an action. This is no
/// failure.
type Untouched = &'static str;

/// How the work with one mail has ended.
enum End {
    Success(Option<Untouched>),
    Failed(String),
    /// Another rule still imports files of this mail.
    Waits,
}

/// What another rule says about the same mail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Other {
    Imports,
    HasProblem,
}

/// The connection of a run, and the folder that is open in it.
struct Session {
    mailbox: Mailbox,
    /// The name and the UIDVALIDITY, which is nothing for a missing folder.
    folder: Option<(String, Option<i64>)>,
}

impl Session {
    /// Opens the folder, and says how its numbers are to be understood. The result is
    /// nothing if there is no such folder.
    async fn validity(&mut self, name: &str) -> Result<Option<i64>, MailboxError> {
        if let Some((open, validity)) = &self.folder
            && open == name
        {
            return Ok(*validity);
        }
        self.folder = None;
        let folder = self.mailbox.open_for_change(name).await?;
        let validity = folder.map(|folder| folder.validity.unwrap_or_default().into());
        self.folder = Some((name.into(), validity));
        Ok(validity)
    }
}

impl Mailroom {
    /// Does the action of the rules for all mails of an account whose files are in the
    /// archive.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub async fn act(&self, account: i64) -> Result<Actions, Error> {
        let mut actions = Actions::default();
        let mut session = None;
        // The next mails would wait as long for a server that is away.
        let mut is_away: Option<String> = None;
        for mail in self.due(account).await? {
            // The row goes with the rule.
            let Some((owner, rule)) = self.rule(mail.rule_id).await? else {
                continue;
            };
            let end = match &is_away {
                Some(reason) => Err(reason.clone()),
                None => match self
                    .act_on(account, (owner, &rule), &mail, &mut session)
                    .await
                {
                    Ok(end) => Ok(end),
                    // With another one, only this mail has to wait.
                    Err(Trouble::Core(error)) if error.trouble().is_some() => return Err(error),
                    Err(trouble) => {
                        let (name, reason) = (escaped(&rule.name), trouble.to_string());
                        actions.problems.push(format!("rule {name}: {reason}"));
                        if !is_open(session.as_ref()) {
                            is_away = Some(reason.clone());
                        }
                        Err(reason)
                    }
                },
            };
            let end = match end {
                Ok(End::Waits) => {
                    actions.waiting += 1;
                    continue;
                }
                Ok(end) => end,
                Err(reason) if self.has_no_patience(&mail).await? => {
                    End::Failed(only_missing(&reason))
                }
                Err(_) => {
                    actions.later += 1;
                    continue;
                }
            };
            self.finish(&mail, end).await?;
            actions.done += 1;
        }
        if let Some(session) = session {
            session.mailbox.close().await;
        }
        Ok(actions)
    }

    async fn due(&self, account: i64) -> Result<Vec<Due>, Error> {
        let columns = [
            "id",
            "rule_id",
            "folder",
            "uid",
            "uid_validity",
            "letter_key",
            "subject",
            "received_at",
            "lost_files",
            "choice",
            "stored_files",
            "failing_since",
        ];
        let rules = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(Kind::MailRule.place().table))
            .and_where(Expr::col(Alias::new("account_id")).eq(account))
            .take();
        let due = Query::select()
            .columns(columns.map(Alias::new))
            .from(Alias::new(WORK))
            .and_where(Expr::col(Alias::new("rule_id")).in_subquery(rules))
            .and_where(Expr::col(Alias::new("due_since")).is_not_null())
            .order_by(Alias::new("folder"), Order::Asc)
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let mut connection = self.archive().database().connection().await?;
        Ok(connection.fetch_all(&due).await?)
    }

    /// The rule as it is now, with its owner. Somebody can have changed it since the mail
    /// came.
    async fn rule(&self, id: i64) -> Result<Option<(Option<i64>, MailRule)>, Error> {
        match self.archive().open::<MailRule>(&Actor::system(), id).await {
            Ok(rule) => {
                let rule = rule.current();
                Ok(Some((owner_of(rule), rule.object.clone())))
            }
            Err(Error::NotFound) => Ok(None),
            Err(error) => Err(error),
        }
    }

    async fn act_on(
        &self,
        account: i64,
        (owner, rule): (Option<i64>, &MailRule),
        mail: &Due,
        session: &mut Option<Session>,
    ) -> Tried<End> {
        if !rule.is_enabled {
            let words = "The rule was switched off meanwhile, so nothing happened to the mail.";
            return Ok(End::Success(Some(words)));
        }
        if let Some(end) = self.keeps(account, owner, rule, mail).await? {
            return Ok(end);
        }
        if !is_open(session.as_ref()) {
            *session = Some(Session {
                mailbox: self.sign_in(account).await?,
                folder: None,
            });
        }
        let session = session.as_mut().expect("it is open");
        let uid = u32::try_from(mail.uid).unwrap_or_default();
        let is_there = session.validity(&mail.folder).await? == Some(mail.uid_validity)
            && self.is_same(&mut session.mailbox, mail, uid).await?;
        if !is_there {
            let words = "The mail is not at its place any more, so nothing happened to it.";
            return Ok(End::Success(Some(words)));
        }
        // Much can have happened during the login.
        match self.keeps(account, owner, rule, mail).await? {
            Some(end) => Ok(end),
            None => {
                self.change(&mut session.mailbox, rule, uid, &mail.folder)
                    .await
            }
        }
    }

    /// Whether the mail must not be deleted, because something of it is not in the archive.
    /// Every other action leaves the mail somewhere.
    async fn keeps(
        &self,
        account: i64,
        owner: Option<i64>,
        rule: &MailRule,
        mail: &Due,
    ) -> Tried<Option<End>> {
        if rule.action != MailRule::DELETE {
            return Ok(None);
        }
        let others = self.others(account, mail).await?;
        if others.contains(&Other::Imports) {
            return Ok(Some(End::Waits));
        }
        let reason = if mail.lost_files.is_some() {
            "it has a file that is not in the archive"
        } else if mail.choice.as_deref() != Some(&sum_of_choice(rule)) {
            "the rule wants other files now than at the import"
        } else if others.contains(&Other::HasProblem) {
            "another rule of this mailbox has a problem with it"
        } else if !self.has_all(owner, mail).await? {
            "the owner of the rule has no document for one of its files, or it is in the trash"
        } else {
            return Ok(None);
        };
        let words = format!("The mail stays on the server, because {reason}.");
        Ok(Some(End::Failed(words)))
    }

    /// Whether the owner of the rule can still see a document for each imported file of the
    /// mail.
    async fn has_all(&self, owner: Option<i64>, mail: &Due) -> Result<bool, Error> {
        let mut connection = self.archive().database().connection().await?;
        // A list that nobody can read must not look like one without files.
        let files = mail.stored_files.as_deref();
        let files = files.and_then(|files| serde_json::from_str::<Vec<StoredFile>>(files).ok());
        let Some(files) = files else {
            return Ok(false);
        };
        for file in &files {
            if !self
                .imports
                .has_stored(&mut connection, owner, file)
                .await?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// What the other rules of this mailbox say about the mail. Two accounts can have the
    /// same mailbox. And the mail can be in several folders: at Gmail, they are labels, and
    /// what happens in one can happen in all.
    async fn others(&self, account: i64, mail: &Due) -> Result<Vec<Other>, Error> {
        let column = |name| Expr::col(Alias::new(name));
        let of_account = |value: Expr| {
            let own = Query::select()
                .expr(value.clone())
                .from(Alias::new(Kind::MailAccount.place().table))
                .and_where(column("id").eq(account))
                .take();
            value.in_subquery(own)
        };
        // The name of a computer has no upper and lower case, but the one of a user can.
        let server = Expr::from(Func::lower(column("imap_server")));
        let accounts = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(Kind::MailAccount.place().table))
            .and_where(of_account(server))
            .and_where(of_account(column("username")))
            .take();
        let rules = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(Kind::MailRule.place().table))
            .and_where(column("account_id").in_subquery(accounts))
            .and_where(column("id").ne(mail.rule_id))
            .take();
        let number = |uid: Expr, validity: Expr| {
            let is_folder = is_in(&mail.folder);
            is_folder
                .and(column("uid").eq(uid))
                .and(column("uid_validity").eq(validity))
        };
        // Another number in the same folder can be the same mail too: somebody has moved it
        // away and back.
        let is_row = number(mail.uid.into(), mail.uid_validity.into())
            .or(column("letter_key").eq(mail.letter_key.as_str()));
        let rows = Query::select()
            .columns(["due_since"].map(Alias::new))
            .expr(column("lost_files").is_not_null())
            .from(Alias::new(WORK))
            .and_where(column("rule_id").in_subquery(rules.clone()))
            .and_where(is_row)
            .take();
        // A record has no key. Without a date, too many mails would be the same.
        let mut is_record = number(
            mail.uid.to_string().into(),
            mail.uid_validity.to_string().into(),
        );
        if mail.received_at != no_date(&self.imports.settings().time_zone) {
            let is_letter = column("subject")
                .eq(mail.subject.as_str())
                .and(column("received_at").eq(mail.received_at));
            is_record = is_record.or(is_letter);
        }
        // A success can have a note that is no problem.
        let is_problem = column("status")
            .eq(MailEnd::Failed.name())
            .or(column("error").like(format!("%{LOST}%")));
        let records = Query::select()
            .expr(Expr::val(1))
            .from(Alias::new(RECORDS))
            .and_where(column("rule_id").in_subquery(rules))
            .and_where(is_record)
            .and_where(is_problem)
            .limit(1)
            .take();
        let mut connection = self.archive().database().connection().await?;
        let mut others = Vec::new();
        for (due, has_lost) in connection.fetch_all::<(Option<i64>, bool)>(&rows).await? {
            others.extend(due.is_none().then_some(Other::Imports));
            others.extend(has_lost.then_some(Other::HasProblem));
        }
        let record: Option<(i32,)> = connection.fetch_optional(&records).await?;
        others.extend(record.map(|_| Other::HasProblem));
        Ok(others)
    }

    /// Whether the server has not done the action for a day. The first time, this notes
    /// when it began.
    async fn has_no_patience(&self, mail: &Due) -> Result<bool, Error> {
        if let Some(since) = mail.failing_since {
            let patience = i64::try_from(PATIENCE.as_micros()).unwrap_or(i64::MAX);
            return Ok(now().saturating_sub(since) > patience);
        }
        let update = Query::update()
            .table(Alias::new(WORK))
            .value(Alias::new("failing_since"), now())
            .and_where(Expr::col(Alias::new("id")).eq(mail.id))
            .take();
        let database = self.archive().database();
        repeated(async || {
            database.writer().await?.execute(&update).await?;
            Ok(())
        })
        .await?;
        Ok(false)
    }

    async fn sign_in(&self, account: i64) -> Tried<Mailbox> {
        let (system, input) = (Actor::system(), MailAccountInput::default());
        let login = self.archive().mail_login(&system, Some(account), input);
        match login.await.and_then(MailLogin::for_server) {
            Ok(login) => Ok(self.mailboxes.open(&login).await?),
            Err(Error::ChangedMeanwhile) => Err(Trouble::Rule(super::LOGIN_CHANGED.into())),
            Err(Error::Invalid(_)) => Err(Trouble::Rule(NO_LOGIN.into())),
            Err(error) => Err(error.into()),
        }
    }

    /// Whether the mail with this number is the one that Depaper has read.
    async fn is_same(&self, mailbox: &mut Mailbox, mail: &Due, uid: u32) -> Tried<bool> {
        let lines = mailbox.header_lines(&[uid]).await?;
        let headers = lines.into_iter().map(|lines| lines.content).collect();
        let zone = &self.imports.settings().time_zone;
        let envelope = self.envelopes(headers).await?.into_iter().next();
        Ok(envelope.is_some_and(|envelope| letter_of(&envelope, zone).key == mail.letter_key))
    }

    /// The action itself.
    async fn change(
        &self,
        mailbox: &mut Mailbox,
        rule: &MailRule,
        uid: u32,
        folder: &str,
    ) -> Tried<End> {
        let parameter = rule.action_parameter.as_deref().unwrap_or_default();
        let marked = "The mail server cannot remove one mail alone, so the mail is only marked as \
                      deleted.";
        let done = match rule.action {
            MailRule::DELETE => mailbox.delete(uid).await,
            MailRule::MOVE if parameter.is_empty() => {
                let words = only_missing("the rule has no folder for its mails");
                return Ok(End::Failed(words));
            }
            // There it would get another number, and the next fetch would take it again.
            MailRule::MOVE if is_same_folder(parameter, folder) => Ok(Deleted::Gone),
            MailRule::MOVE => mailbox.move_to(uid, parameter).await,
            3 => mailbox.mark(uid, &["\\Seen"]).await.map(|()| Deleted::Gone),
            4 => mailbox
                .mark(uid, &["\\Flagged"])
                .await
                .map(|()| Deleted::Gone),
            _ => match self.tag(mailbox, uid, parameter).await {
                Ok(Some(reason)) => return Ok(End::Failed(only_missing(&reason))),
                Ok(None) => Ok(Deleted::Gone),
                Err(error) => Err(error),
            },
        };
        match done {
            Ok(Deleted::Gone) => Ok(End::Success(None)),
            Ok(Deleted::OnlyMarked) => Ok(End::Success(Some(marked))),
            // The same answer would come tomorrow.
            Err(MailboxError::Refused { reason, .. }) if !is_for_now(&reason) => {
                let reason = format!("the mail server refused it: {reason}");
                Ok(End::Failed(only_missing(&reason)))
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Adds a keyword, a label or a color. The result is the reason if there can be no
    /// such keyword or color.
    async fn tag(
        &self,
        mailbox: &mut Mailbox,
        uid: u32,
        keyword: &str,
    ) -> Result<Option<String>, MailboxError> {
        if let Some(color) = keyword.strip_prefix(APPLE) {
            // An old installation can have another one.
            let Some(keywords) = keywords_of(color) else {
                return Ok(Some(format!("Apple Mail has no color {color:?}")));
            };
            let flags = ["\\Flagged"].into_iter().chain(keywords);
            mailbox.mark(uid, &flags.collect::<Vec<_>>()).await?;
        } else if mailbox.has_labels().await? {
            mailbox.add_label(uid, keyword).await?;
        } else if is_keyword(keyword) {
            mailbox.mark(uid, &[keyword]).await?;
        } else {
            return Ok(Some(format!("{keyword:?} cannot be a keyword")));
        }
        Ok(None)
    }

    /// Writes the record, and removes the row.
    async fn finish(&self, mail: &Due, end: End) -> Result<(), Error> {
        let lost = list(mail.lost_files.as_deref());
        let (status, words) = match end {
            End::Success(words) => (MailEnd::Success, words.map(ToOwned::to_owned)),
            End::Failed(words) => (MailEnd::Failed, Some(words)),
            End::Waits => return Ok(()),
        };
        let words = [words, about_lost(&lost)].into_iter().flatten();
        let words = words.collect::<Vec<_>>().join(" ");
        let words = (!words.is_empty()).then_some(words);
        finish(self.archive(), mail.id, status, words.as_deref()).await
    }
}

fn is_open(session: Option<&Session>) -> bool {
    session.is_some_and(|session| session.mailbox.is_open())
}

/// The record of a mail whose documents are complete.
fn only_missing(reason: &str) -> String {
    format!("The documents of this mail are in the archive. Only the action is missing: {reason}.")
}

/// Whether the server says that it can do it later. The codes are those of RFC 5530, and
/// one of Gmail.
fn is_for_now(reason: &str) -> bool {
    let codes = [
        "[UNAVAILABLE]",
        "[INUSE]",
        "[LIMIT]",
        "[OVERQUOTA]",
        "[SERVERBUG]",
        "[THROTTLED]",
    ];
    let reason = reason.to_ascii_uppercase();
    codes.iter().any(|code| reason.contains(code))
}

/// Only the name of the inbox has no upper and lower case.
fn is_inbox(name: &str) -> bool {
    name.eq_ignore_ascii_case("INBOX")
}

fn is_same_folder(one: &str, other: &str) -> bool {
    one == other || is_inbox(one) && is_inbox(other)
}

/// The condition for a row with this folder.
fn is_in(folder: &str) -> Expr {
    let column = || Expr::col(Alias::new("folder"));
    match is_inbox(folder) {
        true => Expr::from(Func::upper(column())).eq("INBOX"),
        false => column().eq(folder),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_can_ask_for_more_time() {
        for reason in ["[INUSE] locked", "[throttled] too much", "NO [LIMIT]"] {
            assert!(is_for_now(reason), "{reason}");
        }
        for reason in ["[TRYCREATE] no folder", "limit", ""] {
            assert!(!is_for_now(reason), "{reason}");
        }
    }
}
