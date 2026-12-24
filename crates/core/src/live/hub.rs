//! Gives the events to the open connections of this server.

use std::collections::BTreeMap;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use tokio::time::sleep;

use super::journal::Journal;
use super::{Event, LiveMessage, reader};
use crate::{Archive, Error, reasons, session};

/// How often the hub looks for events of other servers, and for sessions that
/// are over.
const LOOK: Duration = Duration::from_millis(500);

/// With many events, one look follows the other. This pause makes them larger,
/// and leaves the database to the others.
const PAUSE: Duration = Duration::from_millis(20);

/// How long the hub waits after a failure of the database.
const PAUSE_AFTER_FAILURE: Duration = Duration::from_secs(2);

/// How many messages can wait for one connection. A client that is slower must
/// connect again. Otherwise it would get messages that were right a while ago,
/// and after a loss of rights they are not.
const WAITING: usize = 200;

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
    /// The hash of the key of the session.
    session: String,
    messages: mpsc::Sender<LiveMessage>,
    end: Option<oneshot::Sender<ListenerEnd>>,
}

/// An open connection of one session.
#[derive(Debug)]
pub struct Listener {
    messages: mpsc::Receiver<LiveMessage>,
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
    /// Waits for the next message. After the end of the session there is none,
    /// also when some were waiting.
    pub async fn next(&mut self) -> Result<LiveMessage, ListenerEnd> {
        tokio::select! {
            biased;
            end = &mut self.end => Err(end.unwrap_or(ListenerEnd::ServerStops)),
            Some(message) = self.messages.recv() => Ok(message),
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
        self.end.is_none() || self.messages.is_closed()
    }

    fn give(&mut self, messages: &[LiveMessage]) {
        for message in messages {
            if self.messages.try_send(message.clone()).is_err() {
                return self.end(ListenerEnd::TooSlow);
            }
        }
    }
}

impl Archive {
    /// Opens a connection for the session with this key, for everything that
    /// happens from now on. The result is nothing without such a session.
    pub async fn listen(&self, key: &str) -> Result<Option<Listener>, Error> {
        let session = self.session_hash(key);
        // The hub takes both in this order too. Otherwise the two could wait for
        // each other.
        let mut connection = self.database().connection().await?;
        let mut hub = self.live().0.hub.lock().await;
        let users = session::users(&mut connection, std::slice::from_ref(&session)).await?;
        if users.is_empty() || hub.is_closed {
            return Ok(None);
        }
        if !hub.is_running {
            let journal = Journal::open(&mut connection).await?;
            hub.is_running = true;
            tokio::spawn(run(self.clone(), journal));
        }
        let (messages, receiver) = mpsc::channel(WAITING);
        let (end, ended) = oneshot::channel();
        hub.places.push(Place {
            session,
            messages,
            end: Some(end),
        });
        Ok(Some(Listener {
            messages: receiver,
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
    let sessions: Vec<_> = {
        // A connection that opens after this moment gets the later events.
        let hub = archive.live().0.hub.lock().await;
        let places = hub.places.iter().filter(|place| !place.is_over());
        places.map(|place| place.session.clone()).collect()
    };
    let users = session::users(&mut connection, &sessions).await?;
    let messages = messages(&mut connection, &users, &page.events).await?;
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
        if let Some(messages) = messages.get(user) {
            place.give(messages);
        }
    }
    drop(hub);
    journal.turn(&page);
    Ok(page.is_full())
}

/// What each user may know about the events.
async fn messages(
    connection: &mut depaper_database::Connection,
    users: &BTreeMap<String, i64>,
    events: &[Event],
) -> Result<BTreeMap<i64, Vec<LiveMessage>>, Error> {
    let mut messages = BTreeMap::new();
    if events.is_empty() {
        return Ok(messages);
    }
    let documents = reader::Documents::of(connection, events).await?;
    for user in users.values() {
        if !messages.contains_key(user) {
            let of_user = documents.messages(connection, *user, events).await?;
            messages.insert(*user, of_user);
        }
    }
    Ok(messages)
}
