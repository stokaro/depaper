//! The connections of the server: how many there are, and how long each one may
//! be silent.
//!
//! Everybody who reaches the port can open connections, also without an
//! account. Each one needs a descriptor of the process, and the files of the
//! archive and the database need them too.
//!
//! The server speaks only HTTP/1.1. So a connection has one request at a time,
//! and it is clear what it does now.

use std::collections::HashMap;
use std::convert::Infallible;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes, HttpBody};
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use depaper_config::{Connections as Wanted, Rate};
use hyper::body::{Frame, Incoming, SizeHint};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
#[cfg(target_os = "linux")]
use socket2::SockRef;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpListener;
#[cfg(target_os = "linux")]
use tokio::net::TcpStream;
use tokio::sync::{Notify, watch};
use tokio::time::{Instant, sleep, sleep_until};
use tower::ServiceExt;

use crate::limit::{Limit, network};

/// For the complete head of a request.
const HEAD: Duration = Duration::from_secs(30);

/// For the start of the next request. A proxy keeps its connections too, and
/// if this time was shorter, the proxy could send a request at the moment when
/// the server closes. Of the common ones, Caddy waits longest: two minutes.
const IDLE: Duration = Duration::from_mins(3);

/// How long a client can take nothing of an answer. The system of a slow client
/// says only now and then that it has room again, and then for up to 400 KB. So
/// with a shorter time, a client that takes 2 KB in a second would lose its
/// download. Other systems than Linux tell the server too late that a client
/// takes something, so there is no limit.
const UNREAD: Option<Duration> = match cfg!(target_os = "linux") {
    true => Some(Duration::from_mins(5)),
    false => None,
};

/// How many bytes the system keeps ready for a client. Without this number, it
/// would take some MB, and the server would hear of a slow client only when a
/// third of them is gone.
#[cfg(target_os = "linux")]
const READY: u32 = 128 * 1024;

/// For the rest of a content that nobody wants, when the server stops or the
/// content came too slowly. The client can read the answer in this time.
const LAST_REST: Duration = Duration::from_secs(2);

/// The bytes that a client sends or takes in a second, if it is not slow. At a
/// maximum, the slowest one loses its connection first.
const SLOW: u32 = 4096;

/// The most connections without a setting. Each one needs some memory.
const MOST: usize = 4096;

/// With fewer files, the log says that there are few connections.
const FEW_FILES: u64 = 1024;

/// A user with many open pages stays below it.
pub(crate) const MOST_LIVE_OF_USER: usize = 50;

/// How long the server waits after it could not accept a connection, for
/// example because the system has no more descriptors.
const PAUSE_AFTER_FAILURE: Duration = Duration::from_secs(1);

/// For each kind of line in the log.
const LINES: Rate = Rate {
    count: 1,
    period: Duration::from_secs(60),
};

/// How many connections there can be at the same time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Limits {
    all: usize,
    of_address: usize,
}

impl Limits {
    /// Half of the files that the process can open stays for the archive and
    /// the database, whatever the settings say. The second result is a warning.
    fn new(wanted: Wanted, open_files: Option<u64>) -> (Self, Option<String>) {
        let number = |setting: std::num::NonZeroU32| setting.get() as usize;
        let share = open_files.map_or(usize::MAX, |files| {
            usize::try_from(files / 2).unwrap_or(usize::MAX).max(1)
        });
        let all = wanted.most.map_or(MOST, number).min(share);
        let of_address = wanted.most_of_address.map_or(all.div_ceil(2), number);
        let limits = Self {
            all,
            of_address: of_address.min(all),
        };
        let is_cut = wanted.most.is_some_and(|most| number(most) > all);
        let has_few = wanted.most.is_none() && open_files.is_some_and(|files| files < FEW_FILES);
        let warning = open_files.filter(|_| is_cut || has_few).map(|files| {
            let setting = match wanted.most {
                Some(most) => format!("DEPAPER_MAX_CONNECTIONS is {most}, but "),
                None => String::new(),
            };
            format!(
                "{setting}the process can open only {files} files, so the maximum of connections \
                 is {all}; raise the limit for open files if you need \
                 more, for example with `ulimit -n`, or with `ulimits` in a compose file"
            )
        });
        (limits, warning)
    }
}

/// How many files the process can open, if there is a limit.
fn open_files() -> Option<u64> {
    use rustix::process::{Resource, getrlimit};
    getrlimit(Resource::Nofile).current
}

/// All open connections.
pub(crate) struct Connections {
    limits: Limits,
    open: Mutex<Open>,
    /// A connection is gone or has nothing to do, so a new one can have its place.
    has_place: Notify,
    lines: Limit<&'static str>,
}

#[derive(Default)]
struct Open {
    next: u64,
    all: HashMap<u64, Arc<Connection>>,
}

/// One connection, from its start until its socket is closed.
pub(crate) struct Connection {
    number: u64,
    connections: Arc<Connections>,
    state: Mutex<State>,
    has_changed: Notify,
}

#[derive(Clone, Copy, Debug)]
struct State {
    phase: Phase,
    /// The start of the phase. In a request, each byte moves it on, so it shows
    /// how far the client is behind one that is not slow.
    since: Instant,
    /// The address that the connection counts for. A trusted proxy has none.
    address: Option<IpAddr>,
    /// Whose request a trusted proxy has sent.
    visitor: Option<IpAddr>,
    /// The time of the signal to stop.
    stopped: Option<Instant>,
    /// The client has not taken everything of an answer. hyper keeps some 100 KB
    /// of it after the request is over.
    is_sending: bool,
    /// When it has taken something for the last time.
    taken: Instant,
    /// Nobody else gets the place before the request is over.
    is_kept: bool,
}

/// What a connection does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// The head of a request is on its way.
    Head,
    /// A request runs.
    Request,
    /// The request cannot go on without more of its content. It has its own
    /// limits for the time.
    Content,
    /// The answer is on its way.
    Answer,
    /// The client has the answer and still sends the content.
    Rest,
    /// The same after the answer that the content came too slowly.
    LastRest,
    Idle,
    /// It stays open for messages to this user.
    Live(i64),
    /// It is about to be closed, and does not count anymore.
    Over,
}

/// Why a live connection cannot open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Crowd {
    /// The user has too many.
    OfUser,
    /// The server has too many, or the address of the client has.
    OfServer,
}

enum Entry {
    Open(Place),
    Refused,
    /// All connections are in use.
    Wait,
}

impl State {
    /// When the connection has to end, if nothing happens before.
    fn deadline(&self) -> Option<Instant> {
        let unread = UNREAD
            .filter(|_| self.is_sending)
            .map(|time| self.taken + time);
        match self.phase {
            Phase::Head => Some(self.stopped.unwrap_or(self.since + HEAD)),
            Phase::Idle if self.is_sending => unread,
            Phase::Idle => Some(self.since + IDLE),
            Phase::Answer => unread,
            Phase::Rest => match self.stopped {
                Some(stopped) => Some(stopped.max(self.since) + LAST_REST),
                None => unread,
            },
            Phase::LastRest => Some(self.since + LAST_REST),
            Phase::Over => Some(self.since),
            Phase::Request | Phase::Content | Phase::Live(_) => None,
        }
    }

    /// Whether a new connection can have the place of this one. The server must
    /// not work on a request then, but only wait for the client. Otherwise a few
    /// clients without an account could hold all places: with contents that
    /// never come, or with answers that they never take.
    fn can_go(&self) -> bool {
        match self.phase {
            Phase::Content => true,
            Phase::Answer => self.is_sending && !self.is_kept,
            Phase::Idle | Phase::Head | Phase::Rest => !self.is_sending || !self.is_kept,
            Phase::Request | Phase::LastRest | Phase::Live(_) | Phase::Over => false,
        }
    }

    /// Whether the client has everything and asks for nothing.
    fn is_idle(&self) -> bool {
        self.phase == Phase::Idle && !self.is_sending
    }

    /// Who loses a connection first, if this one has many.
    fn owner(&self) -> Option<IpAddr> {
        // A proxy uses an idle connection for the next visitor.
        let visitor = self.visitor.filter(|_| !self.is_idle());
        self.address.or(visitor)
    }

    fn moves(&mut self, bytes: usize) {
        let bytes = u32::try_from(bytes).unwrap_or(u32::MAX);
        let time = Duration::from_secs(1) * bytes / SLOW;
        self.since = (self.since + time).min(Instant::now());
    }
}

impl Connections {
    pub fn new(wanted: Wanted) -> Arc<Self> {
        let (limits, warning) = Limits::new(wanted, open_files());
        if let Some(warning) = warning {
            tracing::warn!("{warning}");
        }
        Self::with(limits)
    }

    fn with(limits: Limits) -> Arc<Self> {
        Arc::new(Self {
            limits,
            open: Mutex::default(),
            has_place: Notify::new(),
            lines: Limit::new(LINES),
        })
    }

    fn open(&self) -> MutexGuard<'_, Open> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for a place. There is none if the address has too many. `address`
    /// is nothing for a trusted proxy, because it speaks for many clients.
    async fn enter(self: &Arc<Self>, address: Option<IpAddr>) -> Option<Place> {
        let address = address.map(network);
        loop {
            match self.try_to_enter(address) {
                Entry::Open(place) => return Some(place),
                Entry::Refused => return None,
                Entry::Wait => self.has_place.notified().await,
            }
        }
    }

    fn try_to_enter(self: &Arc<Self>, address: Option<IpAddr>) -> Entry {
        let mut open = self.open();
        let Limits { all, of_address } = self.limits;
        if let Some(address) = address
            && open.count(|state| state.address == Some(address)) >= of_address
        {
            if self.lines.count("address").is_ok() {
                tracing::warn!(
                    "`{address}` has reached the maximum of connections for one address, which is \
                     {of_address}; if it is your proxy, add it to PAPERLESS_TRUSTED_PROXIES, and otherwise \
                     DEPAPER_MAX_CONNECTIONS_PER_ADDRESS changes the number"
                );
            }
            if !open.make_place(|state| state.address == Some(address)) {
                return Entry::Refused;
            }
        }
        if open.count(|_| true) >= all {
            if self.lines.count("all").is_ok() {
                tracing::warn!(
                    "the server has reached the maximum of connections, which is {all}; for each new one, it closes an idle one or the one of a slow client; \
                     DEPAPER_MAX_CONNECTIONS changes the number"
                );
            }
            if !open.make_place(|_| true) {
                return Entry::Wait;
            }
        }
        let number = open.next;
        open.next += 1;
        let connection = Arc::new(Connection {
            number,
            connections: Arc::clone(self),
            state: Mutex::new(State {
                phase: Phase::Head,
                since: Instant::now(),
                address,
                visitor: None,
                stopped: None,
                is_sending: false,
                taken: Instant::now(),
                is_kept: false,
            }),
            has_changed: Notify::new(),
        });
        open.all.insert(number, Arc::clone(&connection));
        Entry::Open(Place(connection))
    }
}

impl Open {
    fn count(&self, counts: impl Fn(&State) -> bool) -> usize {
        let states = self.all.values().map(|connection| *connection.state());
        states
            .filter(|state| state.phase != Phase::Over && counts(state))
            .count()
    }

    /// Ends a connection that nobody needs now: first an idle one, and then one
    /// that waits for its client. The address with the most of these loses one
    /// first. Behind a trusted proxy, this is the address of the visitor. Of one
    /// address, the client goes that is slow for the longest time.
    ///
    /// Live connections and running requests do not count here. Otherwise an
    /// office with many open pages would lose each new connection to a crowd of
    /// strangers with fewer ones for each address.
    fn make_place(&mut self, counts: impl Fn(&State) -> bool) -> bool {
        let mut of_address: HashMap<IpAddr, usize> = HashMap::new();
        for connection in self.all.values() {
            let state = *connection.state();
            if let Some(address) = state.owner()
                && state.can_go()
            {
                *of_address.entry(address).or_default() += 1;
            }
        }
        loop {
            let states = self
                .all
                .values()
                .map(|connection| (connection, *connection.state()));
            let first = states
                .filter(|(_, state)| state.can_go() && counts(state))
                .max_by_key(|(_, state)| {
                    let others = state.owner().and_then(|address| of_address.get(&address));
                    let age = std::cmp::Reverse(state.since);
                    (state.is_idle(), others.copied(), age)
                });
            let Some((connection, _)) = first else {
                return false;
            };
            // Its request can have arrived in the meantime.
            if connection.end_if(State::can_go) {
                return true;
            }
        }
    }
}

impl Connection {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, phase: Phase) {
        self.change(|state| state.phase = phase);
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.state();
        if matches!(state.phase, Phase::Live(_) | Phase::Over) {
            return;
        }
        change(&mut state);
        state.since = Instant::now();
        let can_go = state.can_go();
        drop(state);
        self.has_changed.notify_one();
        if can_go {
            self.connections.has_place.notify_one();
        }
    }

    /// A handler has asked for more of the content. `bytes` is nothing if it has
    /// to wait. The result says whether the connection is still open.
    fn receives(&self, bytes: Option<usize>) -> bool {
        let mut state = self.state();
        if !matches!(state.phase, Phase::Request | Phase::Content) {
            return state.phase != Phase::Over;
        }
        let could_go = state.can_go();
        state.phase = match bytes {
            None if !state.is_kept => Phase::Content,
            _ => Phase::Request,
        };
        state.moves(bytes.unwrap_or_default());
        let can_go = state.can_go();
        drop(state);
        if can_go && !could_go {
            self.connections.has_place.notify_one();
        }
        true
    }

    /// The request comes from this visitor, perhaps through a proxy.
    pub fn is_for(&self, visitor: Option<IpAddr>) {
        self.state().visitor = visitor.map(network);
    }

    /// The request goes on until it ends by itself, also with a slow client.
    /// Only for clients whose rights are checked.
    pub fn keep(&self) {
        self.state().is_kept = true;
    }

    /// Bytes have arrived.
    fn hears(&self) {
        if self.state().phase == Phase::Idle {
            self.set(Phase::Head);
        }
    }

    fn end_if(&self, condition: impl Fn(&State) -> bool) -> bool {
        let mut state = self.state();
        if !condition(&state) {
            return false;
        }
        state.phase = Phase::Over;
        state.since = Instant::now();
        drop(state);
        self.has_changed.notify_one();
        true
    }

    fn stop(&self) {
        self.state().stopped = Some(Instant::now());
        self.has_changed.notify_one();
    }

    /// Waits until the connection has to end.
    async fn end(&self) {
        loop {
            let deadline = self.state().deadline();
            let time = async {
                match deadline {
                    Some(deadline) => sleep_until(deadline).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = self.has_changed.notified() => {}
                () = time => {
                    let now = Instant::now();
                    if self.end_if(|state| state.deadline().is_some_and(|end| end <= now)) {
                        return;
                    }
                }
            }
        }
    }

    /// Keeps the connection open for messages, if there are not too many. From
    /// now on it counts for the address of the visitor, also behind a proxy.
    pub fn go_live(&self, user: i64, visitor: Option<IpAddr>) -> Result<(), Crowd> {
        let open = self.connections.open();
        let Limits { all, of_address } = self.connections.limits;
        let is_live = |state: &State| matches!(state.phase, Phase::Live(_));
        if open.count(|state| state.phase == Phase::Live(user)) >= MOST_LIVE_OF_USER {
            return Err(Crowd::OfUser);
        }
        // The other half is for requests.
        if open.count(is_live) >= all.div_ceil(2) {
            self.connections.log_crowd();
            return Err(Crowd::OfServer);
        }
        let known = self.state().address;
        let address = known.or(visitor.map(network));
        if known.is_none()
            && address.is_some()
            && open.count(|state| state.address == address) >= of_address
        {
            self.connections.log_crowd();
            return Err(Crowd::OfServer);
        }
        let mut state = self.state();
        state.phase = Phase::Live(user);
        state.address = address;
        drop(state);
        self.has_changed.notify_one();
        Ok(())
    }
}

impl Connections {
    fn log_crowd(&self) {
        if self.lines.count("live").is_ok() {
            tracing::warn!(
                "the server refuses a live connection, because there are too many of them; pages \
                 without one hear of news later; DEPAPER_MAX_CONNECTIONS and \
                 DEPAPER_MAX_CONNECTIONS_PER_ADDRESS change the number"
            );
        }
    }
}

/// The place of a connection. The socket has it until it is closed.
struct Place(Arc<Connection>);

impl Drop for Place {
    fn drop(&mut self) {
        let connections = &self.0.connections;
        connections.open().all.remove(&self.0.number);
        connections.has_place.notify_one();
    }
}

struct Socket<S> {
    stream: S,
    place: Place,
    is_sending: bool,
}

impl<S> Socket<S> {
    fn new(stream: S, place: Place) -> Self {
        Self {
            stream,
            place,
            is_sending: false,
        }
    }

    fn set_sending(&mut self, is_sending: bool) {
        if self.is_sending != is_sending {
            self.is_sending = is_sending;
            self.place.0.change(|state| {
                state.is_sending = is_sending;
                state.taken = Instant::now();
            });
        }
    }

    fn has_written(&mut self, written: &Poll<io::Result<usize>>) {
        match written {
            Poll::Pending => self.set_sending(true),
            Poll::Ready(Ok(bytes)) if self.is_sending => {
                let mut state = self.place.0.state();
                state.moves(*bytes);
                state.taken = Instant::now();
            }
            Poll::Ready(_) => {}
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Socket<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buffer.filled().len();
        ready!(Pin::new(&mut self.stream).poll_read(context, buffer))?;
        if buffer.filled().len() > before {
            self.place.0.hears();
        }
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Socket<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write(context, bytes);
        self.has_written(&written);
        written
    }

    /// hyper calls it when it has written everything.
    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.set_sending(false);
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        pieces: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write_vectored(context, pieces);
        self.has_written(&written);
        written
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }
}

/// One request with its answer. The connection is idle when both are gone.
struct Exchange(Arc<Connection>);

impl Exchange {
    fn start(connection: &Arc<Connection>) -> Arc<Self> {
        connection.change(|state| {
            state.phase = Phase::Request;
            state.visitor = None;
            state.is_kept = false;
        });
        Arc::new(Self(Arc::clone(connection)))
    }
}

impl Drop for Exchange {
    fn drop(&mut self) {
        self.0.set(Phase::Idle);
    }
}

/// The answer of an exchange, until all of it is written.
struct Answer {
    exchange: Arc<Exchange>,
    is_too_late: bool,
}

impl Answer {
    fn start(exchange: Arc<Exchange>, is_too_late: bool) -> Self {
        exchange.0.set(Phase::Answer);
        Self {
            exchange,
            is_too_late,
        }
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        let phase = match self.is_too_late {
            true => Phase::LastRest,
            false => Phase::Rest,
        };
        self.exchange.0.set(phase);
    }
}

/// The content of an answer, which keeps the answer as long as it is there.
struct Sent {
    body: Body,
    _answer: Answer,
}

impl HttpBody for Sent {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        Pin::new(&mut self.body).poll_frame(context)
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

/// The content of a request, which keeps the exchange as long as it is there.
struct Received {
    body: Body,
    exchange: Arc<Exchange>,
}

impl HttpBody for Received {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        let frame = Pin::new(&mut self.body).poll_frame(context);
        let bytes = match &frame {
            Poll::Pending => None,
            Poll::Ready(Some(Ok(frame))) => Some(frame.data_ref().map_or(0, Bytes::len)),
            Poll::Ready(_) => Some(0),
        };
        if !self.exchange.0.receives(bytes) {
            // The connection has lost its place. If the request went on now, it
            // could change something and break off in the middle.
            let error = io::Error::from(io::ErrorKind::ConnectionAborted);
            return Poll::Ready(Some(Err(axum::Error::new(error))));
        }
        frame
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

/// Accepts connections until `stop` is ready. Then it ends the silent ones and
/// waits for the others. `is_proxy` tells the trusted proxies.
pub(crate) async fn serve(
    listener: TcpListener,
    router: Router,
    connections: Arc<Connections>,
    is_proxy: impl Fn(IpAddr) -> bool,
    stop: impl Future<Output = ()>,
) {
    let (stopping, stopped) = watch::channel(false);
    let accepting = async {
        loop {
            let (stream, address) = accept(|| listener.accept()).await;
            let ip = address.ip().to_canonical();
            let Some(place) = connections.enter((!is_proxy(ip)).then_some(ip)).await else {
                continue;
            };
            #[cfg(target_os = "linux")]
            keep_little_ready(&stream);
            let socket = Socket::new(stream, place);
            tokio::spawn(run(socket, address, router.clone(), stopped.clone()));
        }
    };
    tokio::select! {
        () = accepting => {}
        () = stop => {}
    }
    drop(listener);
    let _ = stopping.send(true);
    drop(stopped);
    // Each connection has a receiver.
    stopping.closed().await;
}

/// The next connection. `next` is a function, so that a test can let it fail.
async fn accept<T, F>(mut next: impl FnMut() -> F) -> T
where
    F: Future<Output = io::Result<T>>,
{
    use io::ErrorKind::{ConnectionAborted, ConnectionRefused, ConnectionReset};
    loop {
        match next().await {
            Ok(accepted) => return accepted,
            // The client is gone already.
            Err(error)
                if [ConnectionAborted, ConnectionRefused, ConnectionReset]
                    .contains(&error.kind()) => {}
            Err(error) => {
                tracing::error!("the server cannot accept a connection: {error}");
                sleep(PAUSE_AFTER_FAILURE).await;
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn keep_little_ready(stream: &TcpStream) {
    if let Err(error) = SockRef::from(stream).set_tcp_notsent_lowat(READY) {
        tracing::debug!("the server hears late of what a slow client takes: {error}");
    }
}

async fn run<S>(
    socket: Socket<S>,
    address: SocketAddr,
    router: Router,
    mut stopped: watch::Receiver<bool>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let connection = Arc::clone(&socket.place.0);
    let service = service_fn(|request: Request<Incoming>| {
        let router = router.clone();
        let exchange = Exchange::start(&connection);
        let mut request = request.map(|content| {
            let has_end = content.is_end_stream();
            let body = Body::new(content);
            match has_end {
                true => body,
                false => Body::new(Received {
                    body,
                    exchange: Arc::clone(&exchange),
                }),
            }
        });
        request.extensions_mut().insert(ConnectInfo(address));
        request.extensions_mut().insert(Arc::clone(&connection));
        async move {
            let Ok(response) = router.oneshot(request).await;
            let is_too_late = response.status() == StatusCode::REQUEST_TIMEOUT;
            let answer = Answer::start(exchange, is_too_late);
            Ok::<_, Infallible>(response.map(|body| {
                Body::new(Sent {
                    body,
                    _answer: answer,
                })
            }))
        }
    });
    let server = http1::Builder::new().serve_connection(TokioIo::new(socket), service);
    let mut server = pin!(server.with_upgrades());
    let mut end = pin!(connection.end());
    let mut is_stopping = false;
    loop {
        tokio::select! {
            // A request that arrives at the last moment counts.
            biased;
            // An error says that the client is gone, or that it does not speak
            // HTTP.
            _ = server.as_mut() => return,
            () = end.as_mut() => return,
            _ = stopped.wait_for(|stopped| *stopped), if !is_stopping => {
                is_stopping = true;
                server.as_mut().graceful_shutdown();
                connection.stop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::extract::Extension;
    use axum::routing::{get, post};
    use futures_util::stream;
    use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, duplex, split};
    use tokio::time::timeout;

    use super::*;

    const SECOND: Duration = Duration::from_secs(1);
    const GET: &[u8] = b"GET / HTTP/1.1\r\nhost: a\r\n\r\n";
    const GET_KEPT: &[u8] = b"GET /kept/large HTTP/1.1\r\nhost: a\r\n\r\n";
    /// More than the stream takes, and less than hyper keeps.
    const LARGE: usize = 300_000;

    /// A server whose connections are in the memory. So the clock of a test goes
    /// on only when both sides wait, and it shows when the server did something.
    struct Running {
        router: Router,
        connections: Arc<Connections>,
        stop: watch::Sender<bool>,
        /// The requests to `/whole` whose content has arrived.
        read: Arc<AtomicUsize>,
    }

    fn start() -> Running {
        start_with(100, 100)
    }

    fn start_with(all: usize, of_address: usize) -> Running {
        async fn whole(Extension(read): Extension<Arc<AtomicUsize>>, body: Body) -> String {
            let Ok(content) = axum::body::to_bytes(body, usize::MAX).await else {
                return "broken".to_owned();
            };
            read.fetch_add(1, Ordering::Relaxed);
            content.len().to_string()
        }
        let read = Arc::new(AtomicUsize::new(0));
        let router = Router::new()
            .route("/", get(async || "an answer"))
            .route("/large", get(async || "a".repeat(LARGE)))
            .route(
                "/stream",
                get(async || {
                    let pieces = std::iter::repeat_n(Bytes::from_static(&[b'a'; 65_536]), 100);
                    Body::from_stream(stream::iter(pieces.map(Ok::<_, Infallible>)))
                }),
            )
            .route("/long", get(async || sleep(600 * SECOND).await))
            .route("/short", get(async || sleep(3 * SECOND).await))
            .route("/whole", post(whole))
            .route(
                "/kept/whole",
                post(
                    async |Extension(it): Extension<Arc<Connection>>, read, body: Body| {
                        it.keep();
                        whole(read, body).await
                    },
                ),
            )
            .route(
                "/kept/large",
                get(async |Extension(it): Extension<Arc<Connection>>| {
                    it.keep();
                    "a".repeat(LARGE)
                }),
            )
            .route("/late", post(async || StatusCode::REQUEST_TIMEOUT))
            .route(
                "/live",
                get(async |Extension(it): Extension<Arc<Connection>>| {
                    it.go_live(1, None).unwrap();
                }),
            )
            .layer(Extension(Arc::clone(&read)));
        Running {
            router,
            connections: connections(all, of_address),
            stop: watch::Sender::new(false),
            read,
        }
    }

    /// Opens a connection and sends the bytes.
    async fn open(server: &Running, bytes: &[u8]) -> DuplexStream {
        open_from(server, None, bytes).await
    }

    async fn open_from(server: &Running, address: Option<IpAddr>, bytes: &[u8]) -> DuplexStream {
        let (mut client, stream) = duplex(65_536);
        let place = server.connections.enter(address).await.unwrap();
        let address = SocketAddr::from(([127, 0, 0, 1], 40_000));
        let socket = Socket::new(stream, place);
        let stopped = server.stop.subscribe();
        tokio::spawn(run(socket, address, server.router.clone(), stopped));
        client.write_all(bytes).await.unwrap();
        client
    }

    async fn answer(stream: &mut DuplexStream) -> String {
        let mut bytes = [0; 4096];
        let length = stream.read(&mut bytes).await.unwrap();
        String::from_utf8(bytes[..length].into()).unwrap()
    }

    /// The seconds until the server closes the connection, and what it sent
    /// before.
    async fn end(stream: &mut DuplexStream) -> (u64, String) {
        let (start, mut bytes) = (Instant::now(), Vec::new());
        stream.read_to_end(&mut bytes).await.unwrap();
        let seconds = start.elapsed().as_secs_f64().round();
        (seconds as u64, String::from_utf8(bytes).unwrap())
    }

    #[tokio::test(start_paused = true)]
    async fn a_connection_without_a_complete_head_ends() {
        let server = start();
        for bytes in [&b""[..], b"GET / HT", b"GET / HTTP/1.1\r\nhost: a\r\n"] {
            let mut stream = open(&server, bytes).await;
            assert_eq!(end(&mut stream).await, (30, String::new()), "{bytes:?}");
        }
        // Single bytes do not make the time longer.
        let stream = open(&server, b"GET / HTTP/1.1\r\nx: ").await;
        let (mut reader, mut writer) = split(stream);
        let sending = tokio::spawn(async move {
            while writer.write_all(b"a").await.is_ok() {
                sleep(4 * SECOND).await;
            }
        });
        let start = Instant::now();
        reader.read_to_end(&mut Vec::new()).await.unwrap();
        assert_eq!(start.elapsed().as_secs(), 30);
        sending.abort();
    }

    #[tokio::test(start_paused = true)]
    async fn an_idle_connection_ends_later_than_those_of_proxies() {
        let server = start();
        let mut stream = open(&server, GET).await;
        for _ in 0..3 {
            assert!(answer(&mut stream).await.ends_with("an answer"));
            sleep(170 * SECOND).await;
            stream.write_all(GET).await.unwrap();
        }
        assert!(answer(&mut stream).await.ends_with("an answer"));
        assert_eq!(end(&mut stream).await.0, 180);

        // The next head has its own time, also when the connection was idle.
        let mut stream = open(&server, GET).await;
        answer(&mut stream).await;
        sleep(170 * SECOND).await;
        stream.write_all(&GET[..5]).await.unwrap();
        assert_eq!(end(&mut stream).await.0, 30);
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_reader_gets_the_end_of_its_answer() {
        let server = start();
        let mut stream = open(&server, GET_KEPT).await;
        // 2,000 bytes in a second, and at the end only a few now and then.
        for (count, bytes, pause) in [(100, 2_000, 1), (3, 10_000, 290)] {
            for _ in 0..count {
                sleep(pause * SECOND).await;
                stream.read_exact(&mut vec![0; bytes]).await.unwrap();
            }
        }
        let (seconds, answer) = end(&mut stream).await;
        assert!(answer.len() > LARGE - 230_000, "{} bytes", answer.len());
        // The time without a request begins when the client has the answer.
        assert_eq!(seconds, 180);
    }

    #[tokio::test(start_paused = true)]
    async fn a_client_that_takes_nothing_loses_its_answer() {
        if UNREAD.is_none() {
            return;
        }
        // The end of the first answer waits in hyper, and the second one is a
        // stream.
        for path in ["/kept/large", "/stream"] {
            let server = start();
            let request = format!("GET {path} HTTP/1.1\r\nhost: a\r\n\r\n");
            let mut stream = open(&server, request.as_bytes()).await;
            for _ in 0..200 {
                sleep(SECOND).await;
                stream.read_exact(&mut [0; 1_000]).await.unwrap();
            }
            let start = Instant::now();
            // The server drops its side then.
            timeout(1000 * SECOND, server.stop.closed()).await.unwrap();
            assert_eq!(start.elapsed().as_secs(), 300, "{path}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn clients_that_let_the_server_wait_do_not_fill_it() {
        let attacks: [&[u8]; 5] = [
            b"GET / HTTP/1.1\r\n",
            b"POST /whole HTTP/1.1\r\nhost: a\r\ncontent-length: 1000\r\n\r\na",
            b"GET /large HTTP/1.1\r\nhost: a\r\n\r\n",
            &b"GET /large HTTP/1.1\r\nhost: a\r\n\r\n".repeat(20),
            b"GET /stream HTTP/1.1\r\nhost: a\r\n\r\n",
        ];
        for bytes in attacks {
            let server = start_with(8, 4);
            let crowd = [address("192.0.2.1"), address("192.0.2.2")];
            let mut streams = Vec::new();
            // Each client that loses its connection opens a new one.
            for number in 0..100 {
                let stream = open_from(&server, crowd[number % 2], bytes);
                streams.push(timeout(SECOND, stream).await.expect("no place"));
                sleep(SECOND / 10).await;
                if number % 10 == 9 {
                    let visitor = open_from(&server, address("192.0.2.3"), GET);
                    let mut visitor = timeout(SECOND, visitor).await.expect("no place");
                    let answer = answer(&mut visitor).await;
                    assert!(answer.ends_with("an answer"), "{answer}");
                }
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_kept_request_does_not_lose_its_place() {
        let server = start_with(2, 2);
        let head = b"POST /kept/whole HTTP/1.1\r\nhost: a\r\ncontent-length: 2\r\n\r\na";
        let mut sending = open(&server, head).await;
        let mut reading = open(&server, GET_KEPT).await;
        sleep(200 * SECOND).await;
        let mut new = pin!(open(&server, GET));
        assert!(timeout(SECOND, new.as_mut()).await.is_err());
        sending.write_all(b"a").await.unwrap();
        assert!(answer(&mut sending).await.ends_with("\r\n\r\n2"));
        // Now it is like all others.
        timeout(SECOND, new).await.unwrap();
        assert_eq!(end(&mut sending).await, (0, String::new()));
        assert!(end(&mut reading).await.1.len() > LARGE);

        // The next request of the same connection has to say it again.
        let mut stream = open(&server, GET_KEPT).await;
        let mut bytes = vec![0; LARGE];
        stream.read_exact(&mut bytes).await.unwrap();
        answer(&mut stream).await;
        let next = b"POST /whole HTTP/1.1\r\nhost: a\r\ncontent-length: 2\r\n\r\na";
        stream.write_all(next).await.unwrap();
        sleep(SECOND).await;
        assert!(server.connections.open().make_place(|_| true));
    }

    #[tokio::test(start_paused = true)]
    async fn a_content_that_comes_after_the_end_changes_nothing() {
        let request = b"POST /whole HTTP/1.1\r\nhost: a\r\ncontent-length: 2\r\n\r\na";
        for is_over in [false, true] {
            let server = start();
            let mut stream = open(&server, request).await;
            sleep(SECOND).await;
            stream.write_all(b"a").await.unwrap();
            // The task of the connection has not seen the content yet.
            if is_over {
                assert!(server.connections.open().make_place(|_| true));
            }
            end(&mut stream).await;
            assert_eq!(server.read.load(Ordering::Relaxed), usize::from(!is_over));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_can_take_longer_than_all_limits() {
        let server = start();
        let mut stream = open(&server, b"GET /long HTTP/1.1\r\nhost: a\r\n\r\n").await;
        assert!(answer(&mut stream).await.starts_with("HTTP/1.1 200"));
        let head = b"POST /whole HTTP/1.1\r\nhost: a\r\ncontent-length: 20\r\n\r\n";
        stream.write_all(head).await.unwrap();
        for _ in 0..20 {
            sleep(50 * SECOND).await;
            stream.write_all(b"a").await.unwrap();
        }
        assert!(answer(&mut stream).await.ends_with("\r\n\r\n20"));
        assert_eq!(end(&mut stream).await.0, 180);
    }

    #[tokio::test(start_paused = true)]
    async fn nobody_waits_for_a_content_that_is_too_late() {
        let server = start();
        let request = b"POST /late HTTP/1.1\r\nhost: a\r\ncontent-length: 20\r\n\r\na";
        let (seconds, answer) = end(&mut open(&server, request).await).await;
        assert!(answer.starts_with("HTTP/1.1 408"), "{answer}");
        assert!(seconds <= 2, "{seconds}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_live_connection_has_no_time_limit() {
        let server = start();
        let mut stream = open(&server, b"GET /live HTTP/1.1\r\nhost: a\r\n\r\n").await;
        answer(&mut stream).await;
        let silence = timeout(3600 * SECOND, stream.read(&mut [0])).await;
        assert!(silence.is_err(), "{silence:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn the_end_of_the_server_waits_only_for_requests() {
        let server = start();
        let mut idle = open(&server, GET).await;
        answer(&mut idle).await;
        let silent = open(&server, b"").await;
        let half = open(&server, b"GET / HT").await;
        let mut running = open(&server, b"GET /short HTTP/1.1\r\nhost: a\r\n\r\n").await;
        sleep(SECOND).await;
        server.stop.send(true).unwrap();
        for mut stream in [idle, silent, half] {
            assert_eq!(end(&mut stream).await.0, 0);
        }
        let (seconds, answer) = end(&mut running).await;
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        assert_eq!(seconds, 2);
        // The server waits for this.
        timeout(SECOND, server.stop.closed()).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn the_server_waits_when_it_cannot_accept() {
        use rustix::io::Errno;
        let mut results = vec![
            Ok(1),
            Err(Errno::CONNABORTED),
            Err(Errno::MFILE),
            Err(Errno::MFILE),
        ];
        let start = Instant::now();
        let next = accept(|| {
            let result = results.pop().unwrap();
            std::future::ready(result.map_err(io::Error::from))
        });
        assert_eq!(next.await, 1);
        // A client that is gone already costs no time.
        assert_eq!(start.elapsed().as_secs(), 2);
    }

    /// Without that, the system takes more than 2 MB on Linux.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn the_system_keeps_little_ready_for_a_client() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let _client = TcpStream::connect(listener.local_addr().unwrap()).await;
        let (stream, _) = listener.accept().await.unwrap();
        keep_little_ready(&stream);
        let mut size = 0;
        while timeout(SECOND / 5, stream.writable()).await.is_ok() {
            size += stream.try_write(&[b'a'; 65_536]).unwrap_or_default();
        }
        assert!((65_536..1_048_576).contains(&size), "{size} bytes");
    }

    fn address(text: &str) -> Option<IpAddr> {
        Some(text.parse().unwrap())
    }

    fn connections(all: usize, of_address: usize) -> Arc<Connections> {
        Connections::with(Limits { all, of_address })
    }

    impl Connections {
        /// A new connection, or nothing if it does not get a place at once.
        fn add(self: &Arc<Self>, address: Option<IpAddr>, phase: Phase) -> Option<Place> {
            match self.try_to_enter(address.map(network)) {
                Entry::Open(place) => {
                    place.0.state().phase = phase;
                    Some(place)
                }
                _ => None,
            }
        }
    }

    impl Place {
        fn is_over(&self) -> bool {
            self.0.state().phase == Phase::Over
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_address_has_its_own_maximum() {
        let connections = connections(100, 3);
        let one = address("192.0.2.1");
        let mut running: Vec<_> = (0..3)
            .map(|_| connections.add(one, Phase::Request).unwrap())
            .collect();
        assert!(matches!(connections.try_to_enter(one), Entry::Refused));
        let other = connections.add(address("192.0.2.2"), Phase::Idle).unwrap();
        // An idle one of the same address goes, and none of others.
        running.pop();
        let idle = connections.add(one, Phase::Idle).unwrap();
        assert!(connections.add(one, Phase::Request).is_some());
        assert!(idle.is_over() && !other.is_over());
        // A customer of a provider has a whole network of IPv6.
        let of_network: Vec<_> = (0..4)
            .filter_map(|number| {
                let address = address(&format!("2001:db8::{number}"));
                connections.add(address, Phase::Request)
            })
            .collect();
        assert_eq!(of_network.len(), 3);
        // A trusted proxy speaks for many clients.
        let of_proxy: Vec<_> = (0..20)
            .filter_map(|_| connections.add(None, Phase::Request))
            .collect();
        assert_eq!(of_proxy.len(), 20);
    }

    #[tokio::test(start_paused = true)]
    async fn the_connections_that_nobody_needs_go_first() {
        let connections = connections(8, 8);
        let (busy, calm) = (address("192.0.2.1"), address("192.0.2.2"));
        let mut open = Vec::new();
        for (address, phase) in [
            (calm, Phase::Idle),
            (busy, Phase::Head),
            (busy, Phase::Request),
            (None, Phase::Idle),
            (busy, Phase::Idle),
            (busy, Phase::Idle),
            (calm, Phase::Rest),
            (busy, Phase::Content),
        ] {
            open.push(connections.add(address, phase).unwrap());
            sleep(SECOND).await;
        }
        // The place in the list of each one that has to go. In the end, both
        // addresses have one that can go, and the older one goes first.
        for expected in [4, 5, 0, 3, 1, 6, 7] {
            let new = connections.add(address("192.0.2.3"), Phase::Request);
            let over: Vec<_> = (0..open.len()).filter(|n| open[*n].is_over()).collect();
            assert!(over.contains(&expected), "{expected}: {over:?}");
            open.push(new.unwrap());
        }
        // Now all are running, and nobody loses a request.
        let new = connections.enter(address("192.0.2.4"));
        let mut new = pin!(new);
        assert!(timeout(SECOND, new.as_mut()).await.is_err());
        open.pop();
        assert!(timeout(SECOND, new).await.unwrap().is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn the_visitor_with_the_most_requests_goes_first() {
        let connections = connections(5, 1);
        let add = |visitor: &str, phase| {
            let place = connections.add(None, phase).unwrap();
            place.0.is_for(address(visitor));
            place
        };
        let calm = add("192.0.2.1", Phase::Content);
        let mut busy = Vec::new();
        for _ in 0..3 {
            sleep(SECOND).await;
            busy.push(add("192.0.2.2", Phase::Content));
        }
        // The proxy keeps it, and nobody knows for whom.
        let idle = add("192.0.2.1", Phase::Idle);
        let mut new = Vec::new();
        for over in [&idle, &busy[0], &busy[1]] {
            assert!(!over.is_over());
            new.push(connections.add(None, Phase::Request).unwrap());
            assert!(over.is_over());
        }
        assert!(!calm.is_over());
    }

    #[tokio::test(start_paused = true)]
    async fn a_crowd_does_not_lock_out_an_office_with_many_open_pages() {
        let connections = connections(12, 12);
        let (office, stranger) = (address("192.0.2.1"), address("192.0.2.2"));
        let mut open = Vec::new();
        for user in 0..6 {
            open.push(connections.add(office, Phase::Live(user)).unwrap());
        }
        open.push(connections.add(office, Phase::Request).unwrap());
        // Of two addresses with the same number, the older connection goes.
        let new_in_office = connections.add(office, Phase::Head).unwrap();
        let mut crowd = Vec::new();
        for _ in 0..4 {
            sleep(SECOND).await;
            crowd.push(connections.add(stranger, Phase::Head).unwrap());
        }
        for stranger in &crowd[..3] {
            assert!(!stranger.is_over());
            open.push(connections.add(office, Phase::Request).unwrap());
            assert!(stranger.is_over());
        }
        assert!(!new_in_office.is_over());
    }

    #[tokio::test(start_paused = true)]
    async fn the_slowest_client_goes_first() {
        let connections = connections(3, 3);
        let mut open = Vec::new();
        for _ in 0..3 {
            open.push(connections.add(None, Phase::Content).unwrap());
            sleep(SECOND).await;
        }
        sleep(10 * SECOND).await;
        // The first one is the oldest, but it has sent enough for all the time.
        // The others have sent the same, and the second one had more time.
        for (place, seconds) in open.iter().zip([100, 3, 3]) {
            place.0.receives(Some(SLOW as usize * seconds));
            place.0.receives(None);
        }
        for expected in [1, 2, 0] {
            assert!(!open[expected].is_over());
            open.push(connections.add(None, Phase::Request).unwrap());
            assert!(open[expected].is_over(), "{expected}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_connection_waits_until_another_one_has_its_answer() {
        for phase in [Phase::Idle, Phase::Rest, Phase::Content] {
            let connections = connections(1, 1);
            let first = connections.add(None, Phase::Request).unwrap();
            let mut new = pin!(connections.enter(None));
            assert!(timeout(SECOND, new.as_mut()).await.is_err());
            first.0.set(phase);
            assert!(timeout(SECOND, new).await.unwrap().is_some());
            assert!(first.is_over());
        }
    }

    #[test]
    fn live_connections_leave_room_for_requests() {
        let connections = connections(200, 70);
        let add = |visitor: Option<IpAddr>, user| {
            let place = connections.add(None, Phase::Request).unwrap();
            let result = place.0.go_live(user, visitor);
            result.map(|()| place)
        };
        let mut open = Vec::new();
        for _ in 0..MOST_LIVE_OF_USER {
            open.push(add(address("192.0.2.1"), 1).ok().unwrap());
        }
        let refused = |result: Result<Place, Crowd>| result.err();
        assert_eq!(refused(add(address("192.0.2.2"), 1)), Some(Crowd::OfUser));
        // Behind a proxy, they count for the address of the visitor.
        for _ in 0..20 {
            open.push(add(address("192.0.2.1"), 2).ok().unwrap());
        }
        assert_eq!(refused(add(address("192.0.2.1"), 2)), Some(Crowd::OfServer));
        for user in 3..33 {
            open.push(add(address("192.0.2.2"), user).ok().unwrap());
        }
        assert_eq!(open.len(), 100);
        assert_eq!(
            refused(add(address("192.0.2.3"), 99)),
            Some(Crowd::OfServer)
        );
        assert!(connections.add(None, Phase::Request).is_some());
        open.pop();
        assert!(add(address("192.0.2.3"), 99).is_ok());
    }

    #[test]
    fn half_of_the_files_stay_for_the_archive() {
        let limits = |most, of_address, files| {
            let wanted = Wanted {
                most: NonZeroU32::new(most),
                most_of_address: NonZeroU32::new(of_address),
            };
            let (limits, warning) = Limits::new(wanted, files);
            (limits.all, limits.of_address, warning)
        };
        assert_eq!(limits(0, 0, Some(1024)), (512, 256, None));
        assert_eq!(limits(0, 0, Some(1_048_576)), (4096, 2048, None));
        assert_eq!(limits(0, 0, None), (4096, 2048, None));
        assert_eq!(limits(100, 0, Some(1024)), (100, 50, None));
        assert_eq!(limits(100, 20, Some(1024)), (100, 20, None));
        assert_eq!(limits(100, 200, Some(1024)), (100, 100, None));
        assert_eq!(limits(10_000, 0, Some(1_048_576)), (10_000, 5_000, None));
        let (all, of_address, warning) = limits(0, 0, Some(256));
        assert_eq!((all, of_address), (128, 64));
        let warning = warning.unwrap();
        assert!(
            warning.starts_with("the process can open only 256 files"),
            "{warning}"
        );
        let (all, _, warning) = limits(2000, 0, Some(1024));
        assert_eq!(all, 512);
        let warning = warning.unwrap();
        assert!(
            warning.starts_with("DEPAPER_MAX_CONNECTIONS is 2000, but"),
            "{warning}"
        );
    }
}
