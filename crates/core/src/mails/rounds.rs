//! What the schedule, a request and the command start: a fetch for several accounts.
//! And the work that follows it as long as the server runs: the actions.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_database::{Presence, escaped};
use depaper_tasks::{Kind as TaskKind, NewTask, Schedule, Trigger, add, is_new_job};
use depaper_texts::Text;
use serde_json::json;
use uuid::Uuid;

use super::row::WORK;
use super::{Fetch, Mailroom};
use crate::{Access, Action, Actor, Archive, Error, Kind, Right, counted, reasons};

/// Only one process does each of these at a moment.
const FETCH: u8 = 1;
const ACTIONS: u8 = 2;

/// How often the server looks for mails whose files are all in the archive.
const LOOK: Duration = Duration::from_secs(10);

/// The pause for an account whose mail server is away, or whose mails wait for the
/// imports of another rule.
const PAUSE: Duration = Duration::from_mins(10);

/// What a fetch of several accounts has done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Round {
    /// The mails whose files wait for their import now.
    pub mails: u64,
    pub files: u64,
    /// The names of the accounts that had a problem. The log has the reasons.
    pub failed: Vec<String>,
    /// The names of the accounts with more mails. They come when the first ones are
    /// imported.
    pub open: Vec<String>,
}

impl Mailroom {
    /// Takes the new mails of these accounts, or of all, one after the other. A problem
    /// with one does not stop the others. The result is nothing if another fetch works
    /// at this moment. Then this one does nothing.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub async fn fetch_accounts(&self, accounts: Option<&[i64]>) -> Result<Option<Round>, Error> {
        let database = self.archive().database();
        let round = Presence::alone(database, FETCH, self.round(accounts));
        round.await?.transpose()
    }

    async fn round(&self, accounts: Option<&[i64]>) -> Result<Round, Error> {
        let mut round = Round::default();
        for (account, name) in self.accounts(accounts).await? {
            let fetch = match self.fetch(account).await {
                Ok(fetch) => fetch,
                // Somebody has deleted it in this moment.
                Err(Error::NotFound) => continue,
                Err(error) => return Err(error),
            };
            say(&name, &fetch);
            round.mails += fetch.mails;
            round.files += fetch.files;
            if !fetch.problems.is_empty() {
                round.failed.push(name.clone());
            }
            if fetch.is_open {
                round.open.push(name);
            }
        }
        Ok(round)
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
    pub async fn follow_up(self) {
        let mut pauses = HashMap::new();
        let mut is_failing = false;
        loop {
            tokio::time::sleep(LOOK).await;
            let done = async {
                self.act_for_all(&mut pauses).await?;
                self.go_on().await
            };
            match done.await {
                Ok(()) => is_failing = false,
                Err(error) => {
                    if !std::mem::replace(&mut is_failing, true) {
                        let reasons = reasons(&error);
                        tracing::error!("cannot go on with the mails: {reasons}");
                    }
                }
            }
        }
    }

    /// Goes on with the accounts that have more mails. Half of the first ones must be
    /// done, because each time costs a connection and a search.
    async fn go_on(&self) -> Result<(), Error> {
        let open: Vec<_> = self.open().keys().copied().collect();
        for account in open {
            if self.has_room(account, 2).await? {
                self.fetch_accounts(Some(&[account])).await?;
            }
        }
        Ok(())
    }

    async fn act_for_all(&self, pauses: &mut HashMap<i64, Instant>) -> Result<(), Error> {
        pauses.retain(|_, end| *end > Instant::now());
        let mut accounts = self.accounts_with_actions().await?;
        accounts.retain(|(account, _)| !pauses.contains_key(account));
        if accounts.is_empty() {
            return Ok(());
        }
        let work = async {
            for (account, name) in accounts {
                let actions = self.act(account).await?;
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
        // Another server does the same now.
        done.await?.unwrap_or(Ok(()))
    }

    async fn accounts_with_actions(&self) -> Result<Vec<(i64, String)>, Error> {
        let column = |name| Expr::col(Alias::new(name));
        let rules = Query::select()
            .column(Alias::new("rule_id"))
            .from(Alias::new(WORK))
            .and_where(column("due_since").is_not_null())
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

fn say(account: &str, fetch: &Fetch) {
    let account = escaped(account);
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
        true => "; more mails follow when these are imported",
        false => "",
    };
    if mails + others > 0 {
        tracing::info!(
            "mail account {account}: {files} files of {mails} mails wait for their import, and \
             {others} mails have no file for the archive{more}"
        );
    }
}

impl Archive {
    /// Every ten minutes, in minutes that belong to this installation.
    pub async fn usual_mail_schedule(&self) -> Result<Schedule, Error> {
        let installation = depaper_database::installation(self.database()).await?;
        let id = installation.and_then(|found| Uuid::try_parse(&found.uuid).ok());
        Ok(Schedule::every_ten_minutes(id.unwrap_or_default()))
    }

    /// Whether the schedule has never fetched mails here.
    pub async fn has_no_mail_run(&self) -> Result<bool, Error> {
        Ok(is_new_job(self.database(), TaskKind::MailFetch).await?)
    }

    /// How many mail accounts have a rule that is switched on.
    pub async fn count_mailboxes(&self) -> Result<u64, Error> {
        let column = |name| Expr::col(Alias::new(name));
        let count = Query::select()
            .expr(column("account_id").count_distinct())
            .from(Alias::new(Kind::MailRule.place().table))
            .and_where(column("is_enabled").eq(true))
            .take();
        let mut connection = self.database().connection().await?;
        let (count,): (i64,) = connection.fetch_one(&count).await?;
        Ok(count.unsigned_abs())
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
