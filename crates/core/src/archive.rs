use std::panic::resume_unwind;
use std::sync::Arc;
use std::time::Duration;

use depaper_database::{Connection, Database};
use depaper_tasks::Bell;
use ring::hmac;
use tokio::sync::{Mutex, Notify, Semaphore};
use tokio::time::timeout;

use crate::automatic::AutomaticMatching;
use crate::live::Live;
use crate::moves::Signal;
use crate::object::Change;
use crate::password::Passwords;
use crate::search::SearchIndex;
use crate::secret::{Seal, key_of_model};
use crate::templates::Templates;
use crate::workflow::run::Reported;
use crate::{Actor, Error};

/// How long the database may work on one statement of a list.
const LONGEST_READ: Duration = Duration::from_secs(30);

/// How long a slow read waits for its place.
const LONGEST_WAIT: Duration = Duration::from_secs(5);

/// The archive: everything that a user or the server itself can do with it.
/// Clones share one state.
#[derive(Clone, Debug)]
pub struct Archive {
    database: Database,
    slow_reads: Arc<Semaphore>,
    passwords: Passwords,
    renewals: Arc<Mutex<()>>,
    pub(crate) mail_renewals: Arc<crate::PlacesById>,
    pub(crate) mail_tokens: Option<Arc<dyn crate::MailTokenSource>>,
    secret_key: hmac::Key,
    seal: Option<Seal>,
    key_of_model: Option<hmac::Key>,
    keeps_history: bool,
    needs_confirmation: bool,
    provider_groups: bool,
    search: Option<SearchIndex>,
    automatic: Option<AutomaticMatching>,
    live: Live,
    tasks: Bell,
    moves: Signal,
    templates: Templates,
    left_out: Reported,
    workflow_bell: Arc<Notify>,
    pub(crate) workflow_models: Option<crate::Models>,
    pub(crate) workflow_mail: Option<depaper_mail::Mailer>,
    pub(crate) workflow_address: Option<String>,
    pub(crate) webhooks: Option<Arc<dyn crate::WebhookSender>>,
    document_mail: Arc<Semaphore>,
}

impl Archive {
    pub fn new(database: Database) -> Self {
        // The other connections are for everybody else.
        let slow_reads = (database.most_connections() / 3).max(1);
        Self {
            database,
            slow_reads: Arc::new(Semaphore::new(slow_reads as usize)),
            passwords: Passwords::new(),
            renewals: Arc::default(),
            mail_renewals: Arc::new(crate::PlacesById::new(1)),
            mail_tokens: None,
            secret_key: hmac::Key::new(hmac::HMAC_SHA256, &[]),
            seal: None,
            key_of_model: None,
            keeps_history: true,
            needs_confirmation: false,
            provider_groups: false,
            search: None,
            automatic: None,
            live: Live::default(),
            tasks: Bell::default(),
            moves: Signal::default(),
            templates: Templates::default(),
            left_out: Reported::default(),
            workflow_bell: Arc::default(),
            workflow_models: None,
            workflow_mail: None,
            workflow_address: None,
            webhooks: None,
            document_mail: Arc::new(Semaphore::new(2)),
        }
    }

    /// Use the same token service for scheduled mail, manual fetches and connection tests.
    #[must_use]
    pub fn with_mail_tokens(self, source: Arc<dyn crate::MailTokenSource>) -> Self {
        Self {
            mail_tokens: Some(source),
            ..self
        }
    }

    /// Decides whether changes of documents get into the history. Entries that
    /// exist stay.
    #[must_use]
    pub fn with_history(self, keeps_history: bool) -> Self {
        Self {
            keeps_history,
            ..self
        }
    }

    pub(crate) fn keeps_history(&self) -> bool {
        self.keeps_history
    }

    /// Ties the sessions and the stored secrets to the key of the installation,
    /// so that another key ends the sessions, and nobody can read the secrets
    /// with it. The server needs it. A command that uses neither does not.
    pub fn with_secret_key(mut self, key: &str) -> Self {
        self.secret_key = hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes());
        self.seal = Some(Seal::new(key));
        self.key_of_model = Some(key_of_model(key));
        self
    }

    /// Decides whether somebody who has signed up must confirm the mail address
    /// before the first sign-in with a password.
    #[must_use]
    pub fn with_confirmation(self, needs_confirmation: bool) -> Self {
        Self {
            needs_confirmation,
            ..self
        }
    }

    /// When a provider chooses groups by name, renaming one can grant access.
    #[must_use]
    pub fn with_provider_groups(self, enabled: bool) -> Self {
        Self {
            provider_groups: enabled,
            ..self
        }
    }

    pub(crate) fn needs_confirmation(&self) -> bool {
        self.needs_confirmation
    }

    /// Without this, every search is an error.
    #[must_use]
    pub fn with_search(self, index: SearchIndex) -> Self {
        Self {
            search: Some(index),
            ..self
        }
    }

    pub fn search_index(&self) -> Option<&SearchIndex> {
        self.search.as_ref()
    }

    /// Without this, no document gets labels by the automatic matching.
    #[must_use]
    pub fn with_automatic(self, automatic: AutomaticMatching) -> Self {
        Self {
            automatic: Some(automatic),
            ..self
        }
    }

    /// The automatic matching, with the key for its file. There is none without a secret key.
    pub(crate) fn automatic(&self) -> Option<(&AutomaticMatching, &hmac::Key)> {
        self.automatic.as_ref().zip(self.key_of_model.as_ref())
    }

    /// Asks the database whether it answers.
    pub async fn ping(&self) -> Result<(), Error> {
        Ok(self.database.ping().await?)
    }

    /// Ends all connections. Every later request fails.
    pub async fn close(&self) {
        self.database.close().await;
    }

    pub(crate) fn database(&self) -> &Database {
        &self.database
    }

    /// Runs work that only reads, and that takes longer in a large archive.
    ///
    /// A database goes on with a statement when nobody waits for it anymore,
    /// and the statement keeps its connection. So the work has a task of its
    /// own, which always runs to the end, and the database has a limit of time.
    /// Only a few slow ones run at once, so the others find a connection.
    pub(crate) async fn read<T, F>(
        &self,
        is_slow: bool,
        work: impl FnOnce(Connection) -> F + Send + 'static,
    ) -> Result<T, Error>
    where
        T: Send + 'static,
        F: Future<Output = Result<T, Error>> + Send,
    {
        self.read_within(LONGEST_READ, is_slow, work).await
    }

    /// Like `read`, with another limit for each statement.
    pub(crate) async fn read_within<T, F>(
        &self,
        limit: Duration,
        is_slow: bool,
        work: impl FnOnce(Connection) -> F + Send + 'static,
    ) -> Result<T, Error>
    where
        T: Send + 'static,
        F: Future<Output = Result<T, Error>> + Send,
    {
        let place = match is_slow {
            true => {
                let place = Arc::clone(&self.slow_reads).acquire_owned();
                let place = timeout(LONGEST_WAIT.min(limit), place).await;
                Some(place.map_err(|_| Error::Crowded)?)
            }
            false => None,
        };
        // Until the first statement, the work ends with its client.
        let connection = self.database.reader(limit).await?;
        let task = tokio::spawn(async move {
            let result = work(connection).await;
            drop(place);
            result
        });
        let result = task.await;
        match result.unwrap_or_else(|error| resume_unwind(error.into_panic())) {
            Err(Error::Database(error)) if error.is_out_of_time() => Err(Error::TooSlow(limit)),
            result => result,
        }
    }

    pub(crate) fn change<'a>(
        &'a self,
        connection: &'a mut Connection,
        actor: &'a Actor,
    ) -> Change<'a> {
        Change {
            connection,
            actor,
            keeps_history: self.keeps_history,
            seal: self.seal.as_ref(),
            has_fields_in_names: self.has_fields_in_names(),
            provider_groups: self.provider_groups,
        }
    }

    pub(crate) fn passwords(&self) -> &Passwords {
        &self.passwords
    }

    /// One sign-in at a time stores the new form of an old password. If a lock
    /// stops it, the others leave the connections for other requests.
    pub(crate) fn renewals(&self) -> &Mutex<()> {
        &self.renewals
    }

    /// Tells the queue of this process about a new task.
    pub(crate) fn task_bell(&self) -> &Bell {
        &self.tasks
    }

    pub(crate) fn live(&self) -> &Live {
        &self.live
    }

    pub(crate) fn moves(&self) -> &Signal {
        &self.moves
    }

    /// It rings after each commit, see `ring`.
    pub(crate) fn workflow_bell(&self) -> &Notify {
        &self.workflow_bell
    }

    /// Workflow approvals come from the local configuration of the server.
    #[must_use]
    pub fn with_workflow_suggestions(mut self, models: crate::Models) -> Self {
        self.workflow_models = Some(models);
        self
    }

    /// Only a configured server prepares mail for workflows.
    #[must_use]
    pub fn with_workflow_mail(
        mut self,
        mailer: depaper_mail::Mailer,
        address: Option<String>,
    ) -> Self {
        self.workflow_mail = mailer.is_configured().then_some(mailer);
        self.workflow_address = address;
        self
    }

    #[must_use]
    pub fn with_workflow_webhooks(mut self, sender: impl crate::WebhookSender + 'static) -> Self {
        self.webhooks = Some(Arc::new(sender));
        self
    }

    /// User mail and workflow mail share the memory budget for two attachments.
    pub async fn turn_for_document_mail(&self) -> tokio::sync::OwnedSemaphorePermit {
        Arc::clone(&self.document_mail)
            .acquire_owned()
            .await
            .expect("it stays open")
    }

    /// The actions of workflows that the log has named as missing.
    pub(crate) fn left_out(&self) -> &Reported {
        &self.left_out
    }

    pub(crate) fn templates(&self) -> &Templates {
        &self.templates
    }

    pub(crate) fn secret_key(&self) -> &hmac::Key {
        &self.secret_key
    }

    pub(crate) fn seal(&self) -> Result<&Seal, Error> {
        self.seal.as_ref().ok_or(Error::NoSecretKey)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use depaper_database::DatabaseSettings;
    use depaper_database::sea_query::{Expr, Query};
    use tokio::sync::Notify;
    use tokio::task::yield_now;

    use super::*;

    async fn archive(folder: &tempfile::TempDir) -> Archive {
        let settings = DatabaseSettings::Sqlite {
            file: folder.path().join("test.sqlite3"),
            timeout: Duration::from_secs(1),
        };
        Archive::new(Database::connect(&settings).await.unwrap())
    }

    /// Many clients leave while a list waits.
    #[tokio::test]
    async fn a_slow_read_waits_only_with_its_client() {
        let folder = tempfile::tempdir().unwrap();
        let archive = archive(&folder).await;
        let places = archive.slow_reads.available_permits();
        let mut in_use = Vec::new();
        for _ in 0..archive.database.most_connections() {
            in_use.push(archive.database.connection().await.unwrap());
        }
        let list = archive.read(true, async |_| Ok(()));
        timeout(Duration::from_millis(50), list).await.unwrap_err();
        assert_eq!(archive.slow_reads.available_permits(), places);
    }

    /// It counts for the statement and for the wait before it.
    #[tokio::test]
    async fn a_read_can_have_a_shorter_limit() {
        let folder = tempfile::tempdir().unwrap();
        let archive = archive(&folder).await;
        let limit = Duration::from_millis(50);
        let endless = "(WITH RECURSIVE numbers (number) AS (SELECT 1 UNION ALL \
                       SELECT number + 1 FROM numbers) SELECT COUNT(*) FROM numbers)";
        let endless = Query::select().expr(Expr::cust(endless)).take();
        let work = |mut connection: Connection| async move {
            Ok(connection.fetch_one::<(i64,)>(&endless).await?)
        };
        let result = archive.read_within(limit, false, work).await;
        assert!(matches!(result, Err(Error::TooSlow(found)) if found == limit));

        let places = archive.slow_reads.available_permits();
        let places = u32::try_from(places).unwrap();
        let _all = archive.slow_reads.acquire_many(places).await.unwrap();
        tokio::time::pause();
        let start = tokio::time::Instant::now();
        let result = archive.read_within(limit, true, async |_| Ok(())).await;
        assert!(matches!(result, Err(Error::Crowded)), "{result:?}");
        assert!(start.elapsed() < LONGEST_WAIT);
    }

    #[tokio::test]
    async fn slow_reads_leave_connections_for_the_others() {
        let folder = tempfile::tempdir().unwrap();
        let archive = archive(&folder).await;
        let places = archive.slow_reads.available_permits();
        assert_eq!(places, 3);
        let end = Arc::new(Notify::new());
        let running = Arc::new(AtomicUsize::new(0));
        let slow = || {
            let (archive, end) = (archive.clone(), Arc::clone(&end));
            let running = Arc::clone(&running);
            tokio::spawn(async move {
                let work = |_: Connection| async move {
                    running.fetch_add(1, Ordering::Relaxed);
                    end.notified().await;
                    Ok(())
                };
                archive.read(true, work).await
            })
        };
        let clients: Vec<_> = (0..places).map(|_| slow()).collect();
        while running.load(Ordering::Relaxed) < places {
            yield_now().await;
        }
        // The place belongs to the statement and not to the client.
        for client in &clients {
            client.abort();
        }

        tokio::time::pause();
        let result = archive.read(true, async |_| Ok(())).await;
        assert!(matches!(result, Err(Error::Crowded)), "{result:?}");
        tokio::time::resume();
        archive.read(false, async |_| Ok(())).await.unwrap();

        while archive.slow_reads.available_permits() < places {
            end.notify_waiters();
            yield_now().await;
        }
        archive.read(true, async |_| Ok(())).await.unwrap();
    }
}
