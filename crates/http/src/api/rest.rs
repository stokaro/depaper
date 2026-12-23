//! What still arrives after an early answer.
//!
//! Some answers come before the end of the content, for example that a file is
//! too large. If the server closed the connection then, the client would get an
//! error while it still sends. Firefox shows this error and never looks at the
//! answer. So the server goes on reading, and throws the rest away. A client
//! that looks at the answer ends the connection itself.

use std::pin::Pin;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use axum::body::{Body, BodyDataStream, Bytes, HttpBody};
use axum::http::HeaderMap;
use axum::http::header::EXPECT;
use futures_util::{Stream, StreamExt};
use tokio::time::timeout;

/// How long a client can send nothing.
const SILENCE: Duration = Duration::from_mins(1);

/// How long the server reads for nothing.
const LONGEST: Duration = Duration::from_mins(10);

/// A content that is read to its end, also when nobody wants it anymore.
pub(super) fn read_to_its_end(headers: &HeaderMap, content: Body) -> Body {
    // A client with this header waits for a sign before it sends the content.
    if headers.contains_key(EXPECT) || content.is_end_stream() {
        return content;
    }
    Body::from_stream(Watched(Some(content.into_data_stream())))
}

/// Nothing after the end.
struct Watched(Option<BodyDataStream>);

impl Stream for Watched {
    type Item = Result<Bytes, axum::Error>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let Some(content) = &mut self.0 else {
            return Poll::Ready(None);
        };
        let piece = ready!(content.poll_next_unpin(context));
        if !matches!(piece, Some(Ok(_))) {
            self.0 = None;
        }
        Poll::Ready(piece)
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        if let Some(rest) = self.0.take() {
            tokio::spawn(timeout(LONGEST, skip(rest)));
        }
    }
}

async fn skip(mut rest: BodyDataStream) {
    while let Ok(Some(Ok(_))) = timeout(SILENCE, rest.next()).await {}
}
