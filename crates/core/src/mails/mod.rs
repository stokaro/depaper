//! Brings the mails of an account into the archive.
//!
//! For each rule of the account, the server searches, and Depaper takes every mail
//! that it does not know, the oldest first. Its files become imports like all
//! others. `docs/mail.md` has the rules for users, and [`row`] says why no mail is
//! lost or imported twice.
//!
//! After its import, a mail is deleted, moved or marked as its rule says, see
//! [`action`]. [`rounds`] has what the schedule, a request and the command start.

mod action;
mod choice;
mod decrypt;
mod files;
mod known;
mod processed;
mod rounds;
mod row;
mod run;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use depaper_database::escaped;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_mail::{MailboxError, Mailboxes, Password, Security};
use depaper_processing::{Envelope, Stop};

pub(crate) use rounds::count_mailboxes;
pub(crate) use row::{FileEnd, MailPart, PART, StoredFile, forget_validity, part_of, settle};

pub use self::action::Actions;
pub use self::processed::ProcessedMail;
pub use self::rounds::Round;
use self::row::{Letter, MailEnd, Origin, Place, hold_origin, record, waiting};
use self::run::Run;
use crate::import::{Imports, blocking};
use crate::object::{Found, repeated};
use crate::{
    Actor, Archive, Error, Kind, MailAccount, MailAccountInput, MailLogin, MailRule, reasons,
};

/// So many mails of an account wait for their imports at most, and so many bytes. Then
/// the fetch ends, and another one goes on later. So a large mailbox does not fill the
/// disk, and the file of a user does not wait behind thousands of mails.
const MOST_WAITING: u64 = 100;
const MOST_BYTES: u64 = 1 << 30;

/// After this time, the next account has its turn. The imports can be as fast as the mail
/// server, and then the other limits never come.
const TURN: Duration = Duration::from_mins(1);

const NO_LOGIN: &str = "the account has no password that Depaper can read, or no port that a server \
                        can have; enter them again";

const LOGIN_CHANGED: &str = "the mailbox changed during sign-in, so this run skipped it";

/// Fetches mails. Clones share one state.
#[derive(Clone)]
pub struct Mailroom {
    imports: Imports,
    mailboxes: Mailboxes,
    decryptor: Option<decrypt::Decryptor>,
    attempts: Attempts,
    pauses: &'static [Duration],
    turn: Duration,
    /// The accounts whose run is not at its end.
    open: Arc<Mutex<HashMap<i64, Open>>>,
}

/// What the next fetch of an account has to know when this one stops in the middle of a
/// run, because too many mails wait for their import.
#[derive(Debug, Default)]
struct Open {
    taken: Taken,
    /// Whether the run has found a file for the archive.
    has_files: bool,
    /// The rules and the numbers of the mails that had a problem. The next run tries them
    /// again, and not each step of this one.
    failed: HashSet<(i64, u32)>,
}

/// The mails of a rule for which the child process has ended without an answer, with the
/// number of the attempts and the time of the next one. A new server counts from the
/// start.
type Attempts = Arc<Mutex<HashMap<(i64, Place), (usize, Instant)>>>;

/// The pauses before the next attempts. A computer can have too little memory for hours,
/// and a mail that always needs too much must not keep it busy.
const PAUSES: &[Duration] = &[
    Duration::from_mins(10),
    Duration::from_hours(1),
    Duration::from_hours(6),
    Duration::from_hours(24),
];

/// What a fetch of one account has done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fetch {
    /// The mails whose files wait for their import now.
    pub mails: u64,
    pub files: u64,
    /// The mails that have a record and no import.
    pub others: u64,
    /// The mails that were known only by their subject and date.
    pub recognized: u64,
    /// Which rules had a problem, or the account. The text is for the log.
    pub problems: Vec<String>,
    /// Failed messages that will be tried again. These need an error in the mail log.
    pub errors: Vec<String>,
    /// The account has more mails, and the next fetch goes on: the turn of the account is
    /// over, or too many mails wait for their import now.
    pub is_open: bool,
    /// Only its turn is over, so the next fetch can go on at once.
    pub has_room: bool,
}

/// A problem that ends the work with a rule or with a mail.
#[derive(Debug, thiserror::Error)]
enum Trouble {
    #[error(transparent)]
    Mailbox(#[from] MailboxError),
    #[error("{0}")]
    Rule(String),
    #[error("Depaper cannot decrypt this mail. The next fetch will try again.")]
    Decryption,
    #[error("{}", reasons(.0))]
    Core(#[from] Error),
}

impl From<depaper_database::Error> for Trouble {
    fn from(error: depaper_database::Error) -> Self {
        Self::Core(error.into())
    }
}

type Tried<T> = Result<T, Trouble>;

impl Trouble {
    /// Whether the reason has nothing to do with one mail.
    fn is_for_all(&self) -> bool {
        match self {
            Self::Core(Error::ChangedMeanwhile) => true,
            Self::Core(error) => error.trouble().is_some() || error.is_disk_full(),
            Self::Mailbox(_) | Self::Rule(_) | Self::Decryption => false,
        }
    }
}

/// The mails that the rules of this run have taken, by the folder and the number, with
/// the rule.
type Taken = HashMap<String, HashMap<u32, i64>>;

impl Mailroom {
    pub fn new(imports: Imports, mailboxes: Mailboxes) -> Self {
        Self {
            imports,
            mailboxes,
            decryptor: None,
            attempts: Attempts::default(),
            pauses: PAUSES,
            turn: TURN,
            open: Arc::default(),
        }
    }

    /// Other pauses between the attempts with a mail, for tests.
    #[must_use]
    pub fn with_pauses(self, pauses: &'static [Duration]) -> Self {
        Self { pauses, ..self }
    }

    /// Another time for the turn of an account, for tests. At least one mail gets in.
    #[must_use]
    pub fn with_turn(self, turn: Duration) -> Self {
        Self { turn, ..self }
    }

    fn archive(&self) -> &Archive {
        self.imports.archive()
    }

    /// Takes the new mails of an account, or the first ones of many. It returns when their
    /// files wait for the import. A problem with one rule does not stop the others, and is
    /// in the result.
    ///
    /// # Errors
    ///
    /// The database does not answer, or there is no such account.
    pub async fn fetch(&self, account: i64) -> Result<Fetch, Error> {
        let mut fetch = Fetch::default();
        let open = self.open().remove(&account).unwrap_or_default();
        let rules = self.rules(account).await?;
        if rules.is_empty() {
            return Ok(fetch);
        }
        let system = Actor::system();
        let input = MailAccountInput::default();
        let login = self
            .archive()
            .mail_login(&system, Some(account), input)
            .await;
        let login = login.and_then(|login| Ok((login.clone(), login.for_server()?)));
        let (login, for_server) = match login {
            Ok(login) => login,
            Err(Error::ChangedMeanwhile) => {
                fetch.problems.push(LOGIN_CHANGED.into());
                return Ok(fetch);
            }
            Err(Error::Invalid(_)) => {
                fetch.problems.push(NO_LOGIN.into());
                return Ok(fetch);
            }
            Err(error) => return Err(error),
        };
        let mut run = Run {
            room: self,
            origin: Origin {
                account,
                server: login.server,
                user: login.username,
            },
            charset: self.charset(account).await?,
            login: for_server,
            mailbox: None,
            open,
            fetch,
            start: Instant::now(),
            has_begun: false,
            shorter: 0,
        };
        for rule in &rules {
            match run.rule(rule).await {
                Ok(()) => {}
                Err(Trouble::Core(error)) if error.trouble().is_some() => return Err(error),
                Err(trouble) => {
                    let name = escaped(&rule.object.name);
                    run.fetch.problems.push(format!("rule {name}: {trouble}"));
                    // Without a connection, the next rule would wait as long.
                    if run.is_lost() {
                        break;
                    }
                }
            }
            if run.fetch.is_open || rule.object.stop_processing && run.open.has_files {
                break;
            }
        }
        if let Some(mailbox) = run.mailbox.take() {
            mailbox.close().await;
        }
        if run.shorter > 0 {
            tracing::info!(
                account,
                "{} of the mails had fewer bytes than their server said; some servers only \
                 estimate the size",
                run.shorter
            );
        }
        if run.fetch.is_open {
            self.open().insert(account, run.open);
        }
        Ok(run.fetch)
    }

    /// The rules of the account that are switched on, in their order.
    async fn rules(&self, account: i64) -> Result<Vec<Found<MailRule>>, Error> {
        let column = |name| Expr::col(Alias::new(name));
        let ids = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(Kind::MailRule.place().table))
            .and_where(column("account_id").eq(account))
            .and_where(column("is_enabled").eq(true))
            .order_by(Alias::new("position"), Order::Asc)
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let mut connection = self.archive().database().connection().await?;
        let ids: Vec<(i64,)> = connection.fetch_all(&ids).await?;
        drop(connection);
        let system = Actor::system();
        let mut rules = Vec::with_capacity(ids.len());
        for (id,) in ids {
            match self.archive().open::<MailRule>(&system, id).await {
                Ok(rule) => rules.push(rule.current().clone()),
                // Somebody has deleted it in this moment.
                Err(Error::NotFound) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(rules)
    }

    async fn charset(&self, account: i64) -> Result<String, Error> {
        let system = Actor::system();
        let account = self.archive().open::<MailAccount>(&system, account);
        Ok(account.await?.current().object.character_set.clone())
    }

    fn open(&self) -> MutexGuard<'_, HashMap<i64, Open>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether at most this part of the largest number of mails of the account waits for
    /// its import.
    async fn has_room(&self, account: i64, part: u64) -> Result<bool, Error> {
        let mut connection = self.archive().database().connection().await?;
        let (mails, bytes) = waiting(&mut connection, account).await?;
        Ok(mails < MOST_WAITING / part && bytes < MOST_BYTES / part)
    }

    fn attempts(&self) -> MutexGuard<'_, HashMap<(i64, Place), (usize, Instant)>> {
        let attempts = self.attempts.lock();
        attempts.unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the time for the next attempt with this mail has not come.
    fn has_to_wait(&self, rule: i64, place: &Place) -> bool {
        let attempts = self.attempts();
        let next = attempts.get(&(rule, place.clone()));
        next.is_some_and(|(_, next)| *next > Instant::now())
    }

    /// Notes one more failure with this mail. The result says whether it was the last
    /// attempt.
    fn is_last_attempt(&self, rule: i64, place: &Place) -> bool {
        let mut attempts = self.attempts();
        let key = (rule, place.clone());
        let count = attempts.get(&key).map_or(0, |(count, _)| *count);
        match self.pauses.get(count) {
            Some(pause) => {
                attempts.insert(key, (count + 1, Instant::now() + *pause));
                false
            }
            None => {
                attempts.remove(&key);
                true
            }
        }
    }

    async fn write_record(
        &self,
        rule: i64,
        origin: &Origin,
        place: &Place,
        letter: &Letter,
        end: MailEnd,
        error: Option<&str>,
    ) -> Result<(), Error> {
        repeated(async || {
            let mut transaction = self.archive().database().begin().await?;
            hold_origin(&mut transaction, rule, origin).await?;
            record(&mut transaction, rule, place, letter, end, error).await?;
            transaction.commit().await?;
            Ok(())
        })
        .await
    }

    /// Reads the lines of some headers.
    async fn envelopes(&self, headers: Vec<Vec<u8>>) -> Result<Vec<Envelope>, Error> {
        let imports = self.imports.clone();
        let read = blocking(move || {
            let zone = &imports.settings().time_zone;
            imports
                .processing()
                .mail_headers(&headers, zone, &Stop::new())
        });
        read.await.map_err(Error::Processing)
    }
}

impl MailLogin {
    /// The login in the form of the crate that connects.
    ///
    /// # Errors
    ///
    /// An old account can have a port that no server has.
    pub fn for_server(self) -> Result<depaper_mail::MailLogin, Error> {
        let port = u16::try_from(self.port);
        let port =
            port.map_err(|_| crate::Problems::one("imap_port", depaper_texts::Text::NoChoice))?;
        Ok(depaper_mail::MailLogin {
            server: self.server,
            port,
            security: match self.security {
                1 => Security::Off,
                3 => Security::StartTls,
                _ => Security::Tls,
            },
            user: self.username,
            password: Password::new(self.password.expose()),
            is_token: self.is_token,
        })
    }
}
