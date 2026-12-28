//! Gives the events to the open connections of this server.

use std::collections::{BTreeMap, BTreeSet};
use std::future::ready;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use tokio::time::sleep;

use super::journal::Journal;
use super::{Event, LiveMessage, reader};
use crate::{Actor, Archive, Error, reasons, session};

/// How often the hub looks for events of other servers, and for sessions that
/// are over.
const LOOK: Duration = Duration::from_millis(500);

/// With many events, one look follows the other. This pause makes them larger,
/// and leaves the database to the others.
const PAUSE: Duration = Duration::from_millis(20);

/// How long the hub waits after a failure of the database.
const PAUSE_AFTER_FAILURE: Duration = Duration::from_secs(2);

/// How many looks with messages can wait for one connection. A client that is
/// slower must connect again. Otherwise it would get messages that were right a
/// while ago, and after a loss of rights they are not. The messages of one look
/// count once, because a change of a tag can bring thousands of them.
const WAITING: usize = 100;

/// The messages of one look for one user. All connections of the user share
/// them.
type Batch = Arc<[LiveMessage]>;

/// The connections of this server. Nobody looks at the events while there is
/// none.
#[derive(Debug, Default)]
pub(super) struct Hub {
    places: Vec<Place>,
    is_running: bool,
    is_closed: bool,
}

#[derive(Debug)]
struct Place {
    wants_imports: bool,
    /// The hash of the key of the session.
    session: String,
    batches: mpsc::Sender<Batch>,
    end: Option<oneshot::Sender<ListenerEnd>>,
}

/// An open connection of one session.
#[derive(Debug)]
pub struct Listener {
    user: i64,
    panel: Option<(Archive, String)>,
    batches: mpsc::Receiver<Batch>,
    /// The batch that goes out now, and how much of it is out.
    batch: Batch,
    sent: usize,
    end: oneshot::Receiver<ListenerEnd>,
}

/// Why a connection has to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListenerEnd {
    /// The user has signed out, or may not sign in anymore.
    SessionOver,
    /// The client did not take the messages in time.
    TooSlow,
    ServerStops,
}

impl Listener {
    /// The panel can miss the end of an older import while reconnecting.
    /// These IDs select only records that this session may read now.
    pub async fn lookup_imports(&self, ids: Vec<String>) -> Result<Option<LiveMessage>, Error> {
        let Some((archive, session)) = &self.panel else {
            return Ok(None);
        };
        let mut connection = archive.database().connection().await?;
        let Some(actor) = Actor::of_user(&mut connection, self.user).await? else {
            return Ok(None);
        };
        let tasks = super::imports::records(&mut connection, &actor, self.user, Some(ids)).await?;
        let users = session::users(&mut connection, std::slice::from_ref(session)).await?;
        Ok((users.get(session) == Some(&self.user)).then_some(tasks))
    }

    pub fn user(&self) -> i64 {
        self.user
    }

    /// Waits for the next message. After the end of the session there is none,
    /// also when some were waiting.
    pub async fn next(&mut self) -> Result<LiveMessage, ListenerEnd> {
        loop {
            let message = self.batch.get(self.sent).cloned();
            tokio::select! {
                // The end comes first, also when messages are waiting.
                biased;
                end = &mut self.end => return Err(end.unwrap_or(ListenerEnd::ServerStops)),
                Some(message) = ready(message) => {
                    self.sent += 1;
                    return Ok(match (self.panel.is_some(), message) {
                        (false, LiveMessage::ImportTasks(_)) => continue,
                        (false, LiveMessage::OwnImport(import)) => LiveMessage::Import(import),
                        (_, message) => message,
                    });
                }
                Some(batch) = self.batches.recv() => {
                    self.batch = batch;
                    self.sent = 0;
                }
            }
        }
    }
}

impl Place {
    fn end(&mut self, reason: ListenerEnd) {
        if let Some(end) = self.end.take() {
            let _ = end.send(reason);
        }
    }

    fn is_over(&self) -> bool {
        self.end.is_none() || self.batches.is_closed()
    }

    fn give(&mut self, batch: &Batch) {
        if !batch.is_empty() && self.batches.try_send(Arc::clone(batch)).is_err() {
            self.end(ListenerEnd::TooSlow);
        }
    }
}

impl Archive {
    /// Opens a connection for the session with this key, for everything that
    /// happens from now on. The result is nothing without such a session.
    pub async fn listen(&self, key: &str) -> Result<Option<Listener>, Error> {
        self.subscribe(key, false).await
    }

    /// The upload panel also receives the current state of its own imports.
    pub async fn listen_with_imports(&self, key: &str) -> Result<Option<Listener>, Error> {
        self.subscribe(key, true).await
    }

    async fn subscribe(&self, key: &str, wants_imports: bool) -> Result<Option<Listener>, Error> {
        let session = self.session_hash(key);
        // The hub takes both in this order too. Otherwise the two could wait for
        // each other.
        let mut connection = self.database().connection().await?;
        let mut hub = self.live().0.hub.lock().await;
        let users = session::users(&mut connection, std::slice::from_ref(&session)).await?;
        let Some(&user) = users.get(&session).filter(|_| !hub.is_closed) else {
            return Ok(None);
        };
        if !hub.is_running {
            let journal = Journal::open(&mut connection).await?;
            hub.is_running = true;
            tokio::spawn(run(self.clone(), journal));
        }
        let (batches, receiver) = mpsc::channel(WAITING);
        let (end, ended) = oneshot::channel();
        hub.places.push(Place {
            wants_imports,
            session: session.clone(),
            batches,
            end: Some(end),
        });
        drop(hub);
        // Start listening before the first read so a change during it still arrives.
        let mut batch = Batch::default();
        if wants_imports {
            let Some(actor) = Actor::of_user(&mut connection, user).await? else {
                return Ok(None);
            };
            let tasks = super::imports::records(&mut connection, &actor, user, None).await?;
            let users = session::users(&mut connection, std::slice::from_ref(&session)).await?;
            if users.get(&session) != Some(&user) {
                return Ok(None);
            }
            batch = [tasks].into();
        }
        Ok(Some(Listener {
            user,
            panel: wants_imports.then(|| (self.clone(), session)),
            batches: receiver,
            batch,
            sent: 0,
            end: ended,
        }))
    }

    /// Ends all connections of this server for good, because it stops.
    pub async fn stop_listening(&self) {
        let mut hub = self.live().0.hub.lock().await;
        hub.is_closed = true;
        for mut place in hub.places.drain(..) {
            place.end(ListenerEnd::ServerStops);
        }
        self.live().0.bell.notify_one();
    }
}

/// Works as long as there is a connection.
async fn run(archive: Archive, mut journal: Journal) {
    let live = archive.live().clone();
    let mut is_failing = false;
    let mut pause = LOOK;
    loop {
        tokio::select! {
            () = live.0.bell.notified(), if !is_failing => sleep(PAUSE).await,
            () = sleep(pause) => {}
        }
        pause = match look(&archive, &mut journal).await {
            Ok(true) => Duration::ZERO,
            Ok(false) => LOOK,
            Err(error) => {
                if !is_failing {
                    let reason = reasons(&error);
                    tracing::warn!("the live connections wait for the database: {reason}");
                }
                is_failing = true;
                PAUSE_AFTER_FAILURE
            }
        };
        if pause != PAUSE_AFTER_FAILURE && std::mem::take(&mut is_failing) {
            tracing::info!("the live connections work again");
        }
        let mut hub = live.0.hub.lock().await;
        hub.places.retain(|place| !place.is_over());
        if hub.places.is_empty() {
            hub.is_running = false;
            return;
        }
    }
}

/// Gives the new events to the connections, and says whether more are waiting.
///
/// The order matters. The events come first, then the sessions, and then the
/// rights. So nobody gets a message about something that happened after the end
/// of the session or after the loss of a right.
async fn look(archive: &Archive, journal: &mut Journal) -> Result<bool, Error> {
    let mut connection = archive.database().connection().await?;
    let page = journal.read(&mut connection).await?;
    let (sessions, panels): (Vec<_>, BTreeSet<_>) = {
        // A connection that opens after this moment gets the later events.
        let hub = archive.live().0.hub.lock().await;
        let places = hub.places.iter().filter(|place| !place.is_over());
        let panels = places.clone().filter(|place| place.wants_imports);
        (
            places.map(|place| place.session.clone()).collect(),
            panels.map(|place| place.session.clone()).collect(),
        )
    };
    let users = session::users(&mut connection, &sessions).await?;
    let panels = panels
        .iter()
        .filter_map(|session| users.get(session).copied())
        .collect();
    let batches = batches(&mut connection, &users, &panels, &page.events).await?;
    // Nothing fails from here on, so nobody gets a message twice.
    drop(connection);
    let mut hub = archive.live().0.hub.lock().await;
    for place in &mut hub.places {
        let Some(user) = users.get(&place.session) else {
            // It is newer than the list.
            if sessions.contains(&place.session) {
                place.end(ListenerEnd::SessionOver);
            }
            continue;
        };
        if let Some(batch) = batches.get(user) {
            place.give(batch);
        }
    }
    drop(hub);
    journal.turn(&page);
    Ok(page.is_full())
}

/// What each user may know about the events.
async fn batches(
    connection: &mut depaper_database::Connection,
    users: &BTreeMap<String, i64>,
    panels: &BTreeSet<i64>,
    events: &[Event],
) -> Result<BTreeMap<i64, Batch>, Error> {
    let mut batches = BTreeMap::new();
    if events.is_empty() {
        return Ok(batches);
    }
    let documents = reader::Documents::of(connection, events).await?;
    for user in users.values() {
        if !batches.contains_key(user) {
            let of_user = documents
                .messages(connection, *user, events, panels.contains(user))
                .await?;
            batches.insert(*user, of_user.into());
        }
    }
    Ok(batches)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without an order, the message would win half of the time.
    #[tokio::test]
    async fn nothing_that_waits_goes_out_after_the_end() {
        for _ in 0..100 {
            let (batches, receiver) = mpsc::channel(WAITING);
            let (end, ended) = oneshot::channel();
            let message = LiveMessage::DocumentsDeleted(vec![1]);
            let mut listener = Listener {
                user: 1,
                panel: None,
                batches: receiver,
                batch: [message.clone(), message.clone()].into(),
                sent: 0,
                end: ended,
            };
            batches.send([message.clone()].into()).await.unwrap();
            assert_eq!(listener.next().await, Ok(message));
            end.send(ListenerEnd::SessionOver).unwrap();
            assert_eq!(listener.next().await, Err(ListenerEnd::SessionOver));
        }
    }
}
