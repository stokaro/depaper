//! What the schedule, a request and the command start: a fetch for several accounts.
//! And the work that follows it as long as the server runs: the actions.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_database::{Connection, Presence, Purpose, escaped};
use depaper_tasks::{Kind as TaskKind, NewTask, Schedule, Trigger, add, is_new_job};
use depaper_texts::Text;
use serde_json::json;
use uuid::Uuid;

use super::row::WORK;
use super::{Fetch, Mailroom};
use crate::{Access, Action, Actor, Archive, Error, Kind, Right, counted, reasons};

/// Only one process does each of these at a moment. A run is what the schedule, a request
/// or the command starts.
const RUN: Purpose = Purpose(1, 0);
const ACTIONS: Purpose = Purpose(2, 0);

/// The next step with a large mailbox, for one account. It is no run, so that it does not
/// keep the other accounts from their turn.
const fn step_of(account: i64) -> Purpose {
    Purpose(3, account)
}

/// How often the server looks for mails whose files are all in the archive.
const LOOK: Duration = Duration::from_secs(10);

/// The pause for an account whose mail server is away, or whose mails wait for the
/// imports of another rule.
const PAUSE: Duration = Duration::from_mins(10);

/// What a fetch of several accounts has done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Round {
    /// How many accounts had their turn.
    pub accounts: usize,
    /// The mails whose files wait for their import now.
    pub mails: u64,
    pub files: u64,
    /// The names of the accounts that had a problem. The log has the reasons.
    pub failed: Vec<String>,
    /// The names of the accounts with more mails, which come when the first ones are
    /// imported.
    pub open: Vec<String>,
    /// The accounts with more mails whose turn is over. They can go on at once.
    pub next: Vec<(i64, String)>,
}

impl Mailroom {
    /// Takes the new mails of these accounts, or of all, one after the other. A problem
    /// with one account does not stop the others. The result is nothing if another run
    /// works at this moment. Then this one does nothing.
    ///
    /// Without a schedule, the server does no action by itself for a mail from before its
    /// start. So this does the open ones first.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub async fn fetch_accounts(
        &self,
        accounts: Option<&[i64]>,
        has_schedule: bool,
    ) -> Result<Option<Round>, Error> {
        let database = self.archive().database();
        let work = async {
            if !has_schedule {
                let mut due = self.accounts_with_actions(0).await?;
                due.retain(|(account, _)| accounts.is_none_or(|only| only.contains(account)));
                self.act_for(due, &mut HashMap::new()).await?;
            }
            self.round(accounts).await
        };
        Presence::alone(database, RUN, work).await?.transpose()
    }

    /// The same for all accounts, and goes on with the large ones as long as they have
    /// room. A command needs this, because no server knows that they have more mails.
    pub async fn fetch_all(&self, has_schedule: bool) -> Result<Option<Round>, Error> {
        let Some(mut all) = self.fetch_accounts(None, has_schedule).await? else {
            return Ok(None);
        };
        while !all.next.is_empty() {
            let next: Vec<_> = all.next.iter().map(|(account, _)| *account).collect();
            let Some(more) = self.fetch_accounts(Some(&next), has_schedule).await? else {
                // The other run takes these mails.
                break;
            };
            all.mails += more.mails;
            all.files += more.files;
            all.open.extend(more.open);
            all.next = more.next;
            for name in more.failed {
                if !all.failed.contains(&name) {
                    all.failed.push(name);
                }
            }
        }
        Ok(Some(all))
    }

    async fn round(&self, only: Option<&[i64]>) -> Result<Round, Error> {
        let mut round = Round::default();
        for (account, name) in self.accounts(only).await? {
            let step = step_of(account);
            if Presence::is_in_work(self.archive().database(), step).await? {
                round.accounts += 1;
                round.open.push(name);
                continue;
            }
            let fetch = match self.fetch_and_say(account, &name).await {
                Ok(fetch) => fetch,
                // Somebody has deleted it in this moment.
                Err(Error::NotFound) => continue,
                Err(error) => return Err(error),
            };
            round.accounts += 1;
            round.mails += fetch.mails;
            round.files += fetch.files;
            if !fetch.problems.is_empty() || !fetch.errors.is_empty() {
                round.failed.push(name.clone());
            }
            match (fetch.is_open, fetch.has_room) {
                (true, true) => round.next.push((account, name)),
                (true, false) => round.open.push(name),
                (false, _) => {}
            }
        }
        Ok(round)
    }

    async fn fetch_and_say(&self, account: i64, name: &str) -> Result<Fetch, Error> {
        // On the stack of a thread, it would need a large part of the space.
        let fetch = Box::pin(self.fetch(account)).await?;
        say(name, &fetch);
        Ok(fetch)
    }

    async fn accounts(&self, only: Option<&[i64]>) -> Result<Vec<(i64, String)>, Error> {
        let mut connection = self.archive().database().connection().await?;
        let mut accounts = Query::select()
            .columns(["id", "name"].map(Alias::new))
            .from(Alias::new(Kind::MailAccount.place().table))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        if let Some(only) = only {
            let id = Expr::col(Alias::new("id"));
            accounts.and_where(connection.system().id_in_set(id, only));
        }
        Ok(connection.fetch_all(&accounts).await?)
    }

    /// Does what follows a fetch, as long as the server runs: the actions of the rules,
    /// each one soon after the last import of its mail, and the other mails of an account
    /// with many of them.
    ///
    /// An account gets its actions only if one of its mails with a higher number than
    /// `after` is ready for it, see [`Mailroom::newest_mail`].
    pub async fn follow_up(self, after: i64) {
        // A slow mailbox must not hold up the actions.
        tokio::join!(self.keep_acting(after), self.keep_going_on());
    }

    async fn keep_acting(&self, after: i64) {
        let mut pauses = HashMap::new();
        let mut is_failing = false;
        loop {
            tokio::time::sleep(LOOK).await;
            let done = self.act_if_due(after, &mut pauses).await;
            is_failing = say_first("do the actions of the mail rules", done, is_failing);
        }
    }

    async fn act_if_due(
        &self,
        after: i64,
        pauses: &mut HashMap<i64, Instant>,
    ) -> Result<(), Error> {
        pauses.retain(|_, end| *end > Instant::now());
        let mut accounts = self.accounts_with_actions(after).await?;
        accounts.retain(|(account, _)| !pauses.contains_key(account));
        self.act_for(accounts, pauses).await
    }

    async fn keep_going_on(&self) {
        let mut is_failing = false;
        loop {
            tokio::time::sleep(LOOK).await;
            is_failing = say_first("go on with the mails", self.go_on().await, is_failing);
        }
    }

    /// Goes on with the accounts that have more mails. Half of the first ones must be
    /// done, because each time costs a connection and a search.
    async fn go_on(&self) -> Result<(), Error> {
        let open: Vec<_> = self.open().keys().copied().collect();
        for account in open {
            let Some((_, name)) = self.accounts(Some(&[account])).await?.pop() else {
                // Somebody has deleted it.
                self.open().remove(&account);
                continue;
            };
            if self.has_room(account, 2).await? {
                let step = self.fetch_and_say(account, &name);
                let database = self.archive().database();
                match Presence::alone(database, step_of(account), step).await? {
                    Some(Err(Error::NotFound)) | None => {}
                    Some(fetch) => _ = fetch?,
                }
            }
        }
        Ok(())
    }

    /// The number of the newest mail that waits for its imports or its action. The next
    /// ones have higher numbers.
    ///
    /// Without a schedule, the server opens no mailbox by itself. The database can be a
    /// copy, and then its old mails belong to the real installation. Only a mail that is
    /// newer than the start shows that somebody fetches the mails of the account here.
    pub async fn newest_mail(&self) -> Result<i64, Error> {
        let newest = Query::select()
            .expr(Expr::col(Alias::new("id")).max())
            .from(Alias::new(WORK))
            .take();
        let mut connection = self.archive().database().connection().await?;
        let (newest,): (Option<i64>,) = connection.fetch_one(&newest).await?;
        Ok(newest.unwrap_or_default())
    }

    async fn act_for(
        &self,
        accounts: Vec<(i64, String)>,
        pauses: &mut HashMap<i64, Instant>,
    ) -> Result<(), Error> {
        if accounts.is_empty() {
            return Ok(());
        }
        let work = async {
            for (account, name) in accounts {
                let actions = Box::pin(self.act(account)).await?;
                for problem in &actions.problems {
                    let name = escaped(&name);
                    tracing::warn!("mail account {name}, after the import: {problem}");
                }
                if actions.waiting > 0 {
                    tracing::info!(
                        "mail account {}: another rule still imports files of {}, so nothing \
                         deletes them on the server yet",
                        escaped(&name),
                        counted(actions.waiting, "mail")
                    );
                }
                if actions.later + actions.waiting > 0 {
                    pauses.insert(account, Instant::now() + PAUSE);
                }
            }
            Ok(())
        };
        let done = Presence::alone(self.archive().database(), ACTIONS, work);
        // Somebody else does the same now.
        done.await?.unwrap_or(Ok(()))
    }

    /// The accounts with an action that is due for a newer mail than this one.
    async fn accounts_with_actions(&self, after: i64) -> Result<Vec<(i64, String)>, Error> {
        let column = |name| Expr::col(Alias::new(name));
        let rules = Query::select()
            .column(Alias::new("rule_id"))
            .from(Alias::new(WORK))
            .and_where(column("due_since").is_not_null())
            .and_where(column("id").gt(after))
            .take();
        let accounts = Query::select()
            .column(Alias::new("account_id"))
            .from(Alias::new(Kind::MailRule.place().table))
            .and_where(column("id").in_subquery(rules))
            .take();
        let accounts = Query::select()
            .columns(["id", "name"].map(Alias::new))
            .from(Alias::new(Kind::MailAccount.place().table))
            .and_where(column("id").in_subquery(accounts))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let mut connection = self.archive().database().connection().await?;
        Ok(connection.fetch_all(&accounts).await?)
    }
}

/// Writes a problem to the log if the last try had none. Returns whether there is one.
fn say_first(what: &str, done: Result<(), Error>, was_failing: bool) -> bool {
    let Err(error) = done else {
        return false;
    };
    if !was_failing {
        tracing::error!("cannot {what}: {}", reasons(&error));
    }
    true
}

fn say(account: &str, fetch: &Fetch) {
    let account = escaped(account);
    for error in &fetch.errors {
        tracing::error!("mail account {account}: {error}");
    }
    for problem in &fetch.problems {
        tracing::warn!("mail account {account}: {problem}");
    }
    let Fetch {
        mails,
        files,
        others,
        is_open,
        ..
    } = fetch;
    let more = match is_open {
        true => "; the other mails of this account follow",
        false => "",
    };
    if mails + others > 0 {
        tracing::info!(
            "mail account {account}: {files} files of {mails} mails wait for their import, and \
             {others} mails have no file for the archive{more}"
        );
    }
}

/// The accounts with a rule that is switched on.
pub(crate) async fn count_mailboxes(connection: &mut Connection) -> Result<u64, Error> {
    let column = |name| Expr::col(Alias::new(name));
    let count = Query::select()
        .expr(column("account_id").count_distinct())
        .from(Alias::new(Kind::MailRule.place().table))
        .and_where(column("is_enabled").eq(true))
        .take();
    let (count,): (i64,) = connection.fetch_one(&count).await?;
    Ok(count.unsigned_abs())
}

impl Archive {
    /// Every ten minutes, in minutes that belong to this installation.
    pub async fn usual_mail_schedule(&self) -> Result<Schedule, Error> {
        let installation = depaper_database::installation(self.database()).await?;
        let id = installation.and_then(|found| Uuid::try_parse(&found.uuid).ok());
        Ok(Schedule::every_ten_minutes(id.unwrap_or_default()))
    }

    /// Whether no server has started with the schedule for mails yet.
    pub async fn has_no_mail_run(&self) -> Result<bool, Error> {
        Ok(is_new_job(self.database(), TaskKind::MailFetch).await?)
    }

    /// How many mail accounts have a rule that is switched on.
    pub async fn count_mailboxes(&self) -> Result<u64, Error> {
        count_mailboxes(&mut self.database().connection().await?).await
    }

    /// Lets the server fetch the mails of one account soon. The result is in the list of
    /// tasks. The actor must be able to add accounts, and be the owner. The right to
    /// change an account that somebody shares is not enough.
    pub async fn request_mail_fetch(&self, actor: &Actor, account: i64) -> Result<(), Error> {
        let kind = Kind::MailAccount;
        actor.require(Right::To(Action::Add, kind))?;
        let mut transaction = self.database().begin().await?;
        let mut found = Vec::new();
        for access in [Access::See, Access::Share] {
            let account = Query::select()
                .expr(Expr::val(1))
                .from(Alias::new(kind.place().table))
                .and_where(kind.column("id").eq(account))
                .cond_where(actor.condition(access, kind))
                .take();
            let account: Option<(i32,)> = transaction.fetch_optional(&account).await?;
            found.push(account.is_some());
        }
        match found[..] {
            [false, _] => return Err(Error::NotFound),
            [_, false] => return Err(Error::Forbidden(Text::ObjectNotAllowed)),
            _ => {}
        }
        let task = NewTask {
            kind: TaskKind::MailFetch,
            trigger: Trigger::Manual,
            owner: actor.user_id(),
            input: [("account_ids".to_owned(), json!([account]))]
                .into_iter()
                .collect(),
            private_input: None,
        };
        add(&mut transaction, &task).await?;
        transaction.commit().await?;
        self.task_bell().ring();
        Ok(())
    }
}
