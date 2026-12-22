//! The HTTP interface of the server.

use std::io;
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use depaper_database::Database;
use serde_json::{Value, json};
use tokio::net::TcpListener;

/// How long the database may take before the server calls itself unavailable.
const HEALTH_TIMEOUT: Duration = Duration::from_secs(2);

/// How long running requests get after the signal to stop. Docker ends a
/// container after ten seconds.
const STOP_TIMEOUT: Duration = Duration::from_secs(8);

/// Answers requests until `stop` is ready, and then finishes the running ones.
pub async fn serve(
    listener: TcpListener,
    database: Database,
    stop: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let (stopping, stopped) = tokio::sync::oneshot::channel();
    let server = axum::serve(listener, router(database)).with_graceful_shutdown(async move {
        stop.await;
        tracing::info!("the server stops");
        let _ = stopping.send(());
    });
    let limit = async {
        // An error means that the server ended without a signal.
        if stopped.await.is_err() {
            std::future::pending::<()>().await;
        }
        tokio::time::sleep(STOP_TIMEOUT).await;
    };
    tokio::select! {
        result = server => result,
        () = limit => {
            tracing::warn!("requests were still running and are canceled");
            Ok(())
        }
    }
}

fn router(database: Database) -> Router {
    Router::new()
        .route("/healthz", get(health))
        .with_state(database)
}

/// Tells a container or a load balancer whether the server can do its work.
/// The reason for a failure is in the log, not in the answer.
async fn health(State(database): State<Database>) -> (StatusCode, Json<Value>) {
    let failure = match tokio::time::timeout(HEALTH_TIMEOUT, database.ping()).await {
        Ok(Ok(())) => return (StatusCode::OK, Json(json!({ "status": "ok" }))),
        Ok(Err(error)) => format!("{error:?}"),
        Err(_) => format!("no answer within {HEALTH_TIMEOUT:?}"),
    };
    tracing::error!(failure, "the database is not available");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({ "status": "unavailable" })),
    )
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::Request;
    use depaper_database::DatabaseSettings;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;

    async fn health_of(database: Database) -> (StatusCode, String) {
        let request = Request::get("/healthz").body(Body::empty()).unwrap();
        let response = router(database).oneshot(request).await.unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn the_server_is_unavailable_when_the_database_does_not_answer() {
        let directory = tempfile::tempdir().unwrap();
        let settings = DatabaseSettings::Sqlite {
            file: directory.path().join("secret-name.sqlite3"),
        };
        let database = Database::connect(&settings).await.unwrap();
        assert_eq!(
            health_of(database.clone()).await,
            (StatusCode::OK, r#"{"status":"ok"}"#.into())
        );
        database.close().await;
        let expected = (
            StatusCode::SERVICE_UNAVAILABLE,
            r#"{"status":"unavailable"}"#.into(),
        );
        assert_eq!(health_of(database).await, expected);
    }
}
