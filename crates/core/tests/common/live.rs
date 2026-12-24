//! Users with an open live connection, and what they hear.

use std::time::Duration;

use depaper_core::{Listener, ListenerEnd, LiveMessage, NewPassword, User, UserInput};
use depaper_database::Connection;
use serde_json::json;

use super::documents::insert;
use super::{Test, random_password};

const HOUR: Duration = Duration::from_secs(60 * 60);
/// A browser of a user, with a live connection.
pub struct Browser {
    pub user: i64,
    pub session: String,
    pub listener: Listener,
}

pub async fn session(test: &Test, user: i64, age: Duration) -> String {
    let actor = test.actor(user).await;
    let session = test.archive.start_session(&actor, age).await;
    session.unwrap().unwrap()
}

pub async fn browser(test: &Test, user: i64) -> Browser {
    let session = session(test, user, HOUR).await;
    let listener = test.archive.listen(&session).await.unwrap();
    Browser {
        user,
        session,
        listener: listener.unwrap(),
    }
}

/// A new user with a browser.
pub async fn reader(test: &Test, name: &str, permissions: &[&str]) -> Browser {
    let (user, _) = test.user(name, permissions).await;
    browser(test, user).await
}

pub async fn superuser(test: &Test) -> Browser {
    let input = UserInput {
        username: Some("root".into()),
        is_superuser: Some(true),
        password: Some(NewPassword::new(random_password())),
        ..Default::default()
    };
    let user = test.create::<User>(input).await.object.id;
    browser(test, user).await
}

/// Writes an event as every server that uses this database does it.
pub async fn write(connection: &mut Connection, event: serde_json::Value) {
    let values = [
        ("created_at", 1_700_000_000_000_000_i64.into()),
        ("event", event.to_string().into()),
    ];
    insert(connection, "depaper_live_events", values).await;
}

pub async fn tell(test: &Test, event: serde_json::Value) {
    write(&mut test.database.connection().await.unwrap(), event).await;
}

/// An event that only this user hears.
pub fn mark(user: i64) -> serde_json::Value {
    let operation = json!({"task_id": "mark", "method": "delete", "end": "success"});
    json!({"kind": "bulk_operation", "user": user, "operation": operation})
}

fn is_mark(message: &LiveMessage) -> bool {
    matches!(message, LiveMessage::BulkOperation(operation) if operation.task_id == "mark")
}

pub async fn next(listener: &mut Listener) -> Result<LiveMessage, ListenerEnd> {
    let next = tokio::time::timeout(Duration::from_secs(20), listener.next());
    next.await.expect("the connection says nothing")
}

impl Browser {
    /// Everything that the user has heard until now. The events have an order,
    /// so nothing comes after the mark that belongs before it.
    pub async fn heard(&mut self, test: &Test) -> Vec<LiveMessage> {
        tell(test, mark(self.user)).await;
        let mut heard = Vec::new();
        loop {
            match next(&mut self.listener).await.unwrap() {
                message if is_mark(&message) => return heard,
                message => heard.push(message),
            }
        }
    }

    pub async fn end(&mut self) -> ListenerEnd {
        next(&mut self.listener).await.unwrap_err()
    }
}
