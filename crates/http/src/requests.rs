//! Changes come to their end, also when their client is gone.
//!
//! The server drops the answer to a request when the client closes the
//! connection. Without this module, that would also drop the work for it, in
//! the middle of a change or between two changes that belong together. So each
//! request has a task of its own, and [`Changes`] tells whether it has begun to
//! change something.
//!
//! Until then, a request ends with its client, because nobody needs its result.
//! It can be a read, or a change that still waits: for the check of a password,
//! for a connection, a lock or a place. This is safe, because the pool checks a
//! connection whose statement was dropped before somebody else gets it.

use std::pin::pin;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use depaper_core::{Changes, escaped};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};
use tower::Layer;

/// When so many changes go on without a client, new ones wait. This protects the
/// memory: a client can send a change, leave and send the next one, so the
/// number of connections does not limit how many are on their way.
const MOST_WITHOUT_CLIENT: usize = 100;

/// More than there can be requests. Each running one has a place, so whoever
/// gets all of them knows that none is left.
const PLACES: u32 = 1 << 28;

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

    /// Waits while too many changes go on without a client. Only a request that
    /// is about to change something asks for this. All others must get their
    /// answer also then, above all the health check and the sign-in.
    pub async fn place_for_change(&self) {
        // Nobody closes the semaphore.
        drop(self.without_client.acquire().await);
    }

    /// A place for work that goes on after the answer. The end of the server
    /// waits for it.
    pub async fn place(&self) -> OwnedSemaphorePermit {
        // Nobody closes the semaphore.
        let place = Arc::clone(&self.running).acquire_owned().await;
        place.expect("the places are open")
    }

    /// Waits until no request runs. The caller has ended the connections.
    pub async fn finished(&self) {
        let _ = self.running.acquire_many(PLACES).await;
    }
}

async fn run(State(requests): State<Requests>, request: Request, next: Next) -> Response {
    let place = requests.place().await;
    // The server drops this function, and the sender with it, when the client
    // leaves.
    let (_client, client_is_gone) = oneshot::channel::<()>();
    let work = tokio::spawn(async move {
        let _place = place;
        let changes = Changes::default();
        let mut work = pin!(changes.watch(next.run(request)));
        tokio::select! {
            biased;
            response = &mut work => return response,
            _ = client_is_gone => {}
        }
        if !changes.have_begun() {
            // Nobody gets this.
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        let _without_client = requests.without_client.try_acquire();
        work.await
    });
    work.await.unwrap_or_else(|error| {
        tracing::error!("a request ended with a defect: {}", escaped(error));
        let text = "The server has a problem. Its log has the reason.";
        (StatusCode::INTERNAL_SERVER_ERROR, text).into_response()
    })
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

    /// The first path begins a change and waits for the signal, and the second
    /// one only waits. One more answers at once, and one has a defect.
    fn server(requests: &Requests, signal: &Arc<Notify>) -> Router {
        let (of_change, of_wait) = (Arc::clone(signal), Arc::clone(signal));
        let change = async move || {
            Changes::begin();
            of_change.notified().await;
        };
        let wait = async move || of_wait.notified().await;
        let defect = async || -> &'static str { panic!("a defect") };
        let server = Router::new()
            .route("/changes", post(change))
            .route("/waits", get(wait.clone()).post(wait))
            .route("/fast", get(async || "an answer"))
            .route("/defect", get(defect));
        requests.around(server)
    }

    async fn status(server: &Router, path: &str) -> StatusCode {
        send(server, Request::get(path)).await
    }

    async fn send(server: &Router, request: request::Builder) -> StatusCode {
        let request = request.body(Body::empty()).unwrap();
        server.clone().oneshot(request).await.unwrap().status()
    }

    async fn send_and_leave(server: &Router, request: request::Builder) {
        let left = timeout(MOMENT, send(server, request)).await;
        assert!(left.is_err(), "the request did not wait");
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_goes_on_without_its_client() {
        let (requests, signal) = (Requests::new(2), Arc::new(Notify::new()));
        let server = server(&requests, &signal);
        send_and_leave(&server, Request::post("/changes")).await;
        assert!(timeout(MOMENT, requests.finished()).await.is_err());
        signal.notify_one();
        timeout(MOMENT, requests.finished()).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_that_has_changed_nothing_ends_with_its_client() {
        let (requests, signal) = (Requests::new(1), Arc::new(Notify::new()));
        let server = server(&requests, &signal);
        for _ in 0..3 {
            send_and_leave(&server, Request::get("/waits")).await;
            send_and_leave(&server, Request::post("/waits")).await;
        }
        timeout(MOMENT, requests.finished()).await.unwrap();
        timeout(MOMENT, requests.place_for_change()).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn only_changes_wait_when_too_many_have_no_client() {
        let (requests, signal) = (Requests::new(2), Arc::new(Notify::new()));
        let server = server(&requests, &signal);
        for _ in 0..2 {
            timeout(MOMENT, requests.place_for_change()).await.unwrap();
            send_and_leave(&server, Request::post("/changes")).await;
            sleep(MOMENT).await;
        }
        assert!(timeout(MOMENT, requests.place_for_change()).await.is_err());
        let read = timeout(MOMENT, status(&server, "/fast")).await;
        assert_eq!(read.unwrap(), StatusCode::OK);
        signal.notify_one();
        timeout(MOMENT, requests.place_for_change()).await.unwrap();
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
