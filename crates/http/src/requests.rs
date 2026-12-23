//! Changes come to their end, also when their client is gone.
//!
//! The server drops the answer to a request when the client closes the
//! connection. Without this module, that would also drop the work for it, in
//! the middle of a statement of the database or between two steps that belong
//! together. So each request has a task of its own.
//!
//! A request that only reads ends with its client, because nobody needs its
//! result. That is safe: the pool checks a connection whose statement was
//! dropped, before somebody else gets it.

use std::future::pending;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use depaper_core::escaped;
use tokio::runtime::Handle;
use tokio::sync::{Semaphore, watch};
use tokio::task::AbortHandle;
use tower::Layer;

/// How many requests go on without a client. When there are more, new requests
/// wait. Otherwise somebody could fill the memory with work whose answer nobody
/// reads.
const MOST_WITHOUT_CLIENT: usize = 100;

/// More than there can be requests. Each running one has a place, so whoever
/// gets all of them knows that none is left.
const PLACES: u32 = 1 << 28;

tokio::task_local! {
    /// Whether the client of this request is gone.
    static IS_GONE: watch::Receiver<bool>;
}

/// Is ready when the client of the current request is gone. This is for a
/// change that waits for a long time and has not begun yet.
pub(crate) async fn client_is_gone() {
    if let Ok(mut is_gone) = IS_GONE.try_with(Clone::clone)
        && is_gone.wait_for(|is_gone| *is_gone).await.is_ok()
    {
        return;
    }
    pending().await
}

#[derive(Clone)]
pub(crate) struct Requests {
    running: Arc<Semaphore>,
    without_client: Arc<Semaphore>,
}

impl Default for Requests {
    fn default() -> Self {
        Self::new(MOST_WITHOUT_CLIENT)
    }
}

impl Requests {
    fn new(most_without_client: usize) -> Self {
        Self {
            running: Arc::new(Semaphore::new(PLACES as usize)),
            without_client: Arc::new(Semaphore::new(most_without_client)),
        }
    }

    /// Runs the requests to this server in their own tasks.
    pub fn around(&self, server: Router) -> Router {
        let own_task = middleware::from_fn_with_state(self.clone(), run);
        Router::new().fallback_service(own_task.layer(server))
    }

    /// Waits until no request runs. The caller has ended the connections.
    pub async fn finished(&self) {
        // Nobody closes the semaphore.
        let _ = self.running.acquire_many(PLACES).await;
    }
}

async fn run(State(requests): State<Requests>, request: Request, next: Next) -> Response {
    // Nothing has begun yet, so a client can leave here without a trace.
    drop(requests.without_client.acquire().await);
    let place = Arc::clone(&requests.running).acquire_owned().await;
    let only_reads = request.method().is_safe();
    let (sender, is_gone) = watch::channel(false);
    let work = tokio::spawn(IS_GONE.scope(is_gone, async move {
        let _place = place;
        next.run(request).await
    }));
    let _client = Client {
        reads: only_reads.then(|| work.abort_handle()),
        is_gone: sender,
        without_client: requests.without_client,
    };
    work.await.unwrap_or_else(|error| {
        tracing::error!("a request ended with a defect: {}", escaped(error));
        let text = "The server has a problem. Its log has the reason.";
        (StatusCode::INTERNAL_SERVER_ERROR, text).into_response()
    })
}

/// Lives as long as somebody waits for the answer.
struct Client {
    /// The work, if nobody else needs its end.
    reads: Option<AbortHandle>,
    /// The request has the other end until it is done.
    is_gone: watch::Sender<bool>,
    without_client: Arc<Semaphore>,
}

impl Drop for Client {
    fn drop(&mut self) {
        if self.is_gone.is_closed() {
            return;
        }
        if let Some(reads) = &self.reads {
            return reads.abort();
        }
        self.is_gone.send_replace(true);
        // Without a runtime, the server has ended.
        if let Ok(runtime) = Handle::try_current() {
            let (request, places) = (self.is_gone.clone(), self.without_client.clone());
            runtime.spawn(async move {
                let _place = places.acquire_owned().await;
                request.closed().await;
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::body::Body;
    use axum::http::request;
    use axum::routing::{get, post};
    use tokio::sync::Notify;
    use tokio::time::{sleep, timeout};
    use tower::ServiceExt;

    use super::*;

    /// The clock of these tests goes on only when nothing else can. So after a
    /// moment, everything has happened that does not wait for a signal.
    const MOMENT: Duration = Duration::from_secs(1);

    /// A server with a path that waits for the signal, one that answers at
    /// once, and one with a defect. Only the first one takes changes.
    fn server(requests: &Requests, signal: &Arc<Notify>) -> Router {
        let signal = Arc::clone(signal);
        let slow = move || async move { signal.notified().await };
        let server = Router::new()
            .route("/slow", get(slow.clone()).post(slow))
            .route("/fast", get(async || "an answer"))
            .route(
                "/defect",
                get(async || -> &'static str { panic!("a defect") }),
            );
        requests.around(server)
    }

    async fn status(server: &Router, path: &str) -> StatusCode {
        send(server, Request::get(path)).await
    }

    async fn send(server: &Router, request: request::Builder) -> StatusCode {
        let request = request.body(Body::empty()).unwrap();
        server.clone().oneshot(request).await.unwrap().status()
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_goes_on_without_its_client() {
        let (requests, signal) = (Requests::new(2), Arc::new(Notify::new()));
        let server = server(&requests, &signal);
        let left = timeout(MOMENT, send(&server, Request::post("/slow"))).await;
        assert!(left.is_err(), "the request did not wait");
        assert!(timeout(MOMENT, requests.finished()).await.is_err());
        signal.notify_one();
        timeout(MOMENT, requests.finished()).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_read_ends_with_its_client() {
        let (requests, signal) = (Requests::new(1), Arc::new(Notify::new()));
        let server = server(&requests, &signal);
        for _ in 0..3 {
            let left = timeout(MOMENT, status(&server, "/slow")).await;
            assert!(left.is_err(), "the request did not wait");
        }
        timeout(MOMENT, requests.finished()).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_learns_that_its_client_is_gone() {
        let (requests, signal) = (Requests::new(2), Arc::new(Notify::new()));
        let has_left = Arc::clone(&signal);
        let waits = async move || {
            client_is_gone().await;
            has_left.notify_one();
        };
        let server = requests.around(Router::new().route("/waits", post(waits)));
        let left = timeout(MOMENT, send(&server, Request::post("/waits"))).await;
        assert!(left.is_err(), "the client was there");
        timeout(MOMENT, signal.notified()).await.unwrap();
        timeout(MOMENT, requests.finished()).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn new_requests_wait_when_too_many_have_no_client() {
        let (requests, signal) = (Requests::new(2), Arc::new(Notify::new()));
        let server = server(&requests, &signal);
        for _ in 0..2 {
            assert_eq!(status(&server, "/fast").await, StatusCode::OK);
            let left = timeout(MOMENT, send(&server, Request::post("/slow"))).await;
            assert!(left.is_err(), "the request did not wait");
            sleep(MOMENT).await;
        }
        assert!(timeout(MOMENT, status(&server, "/fast")).await.is_err());
        signal.notify_one();
        let next = timeout(MOMENT, status(&server, "/fast")).await;
        assert_eq!(next.unwrap(), StatusCode::OK);
    }

    #[tokio::test(start_paused = true)]
    async fn a_defect_ends_only_its_request() {
        let (requests, signal) = (Requests::new(1), Arc::new(Notify::new()));
        let server = server(&requests, &signal);
        let defect = status(&server, "/defect").await;
        assert_eq!(defect, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(status(&server, "/fast").await, StatusCode::OK);
        timeout(MOMENT, requests.finished()).await.unwrap();
    }
}
