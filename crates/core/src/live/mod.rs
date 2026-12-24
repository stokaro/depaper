//! Messages for the browsers that are connected at the moment: the progress of
//! an import, and changes of documents.
//!
//! Whoever changes something writes an [`Event`] in the same transaction, and
//! rings after the commit. The hub of each server reads the new events, decides
//! for each connection what its user may know now, and sends the messages.
//! `docs/live-connection.md` explains the way.

mod event;
mod hub;
mod journal;
mod reader;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use depaper_database::Database;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use tokio::sync::Notify;
use tokio::time::sleep;

pub use event::{Audience, BulkEnd, BulkOperation, ImportProgress, ImportStep};
pub use hub::{Listener, ListenerEnd};

pub(crate) use event::Event;

use crate::{Archive, Error, now, reasons};

const TABLE: &str = "depaper_live_events";

/// How long an event stays in the table. It has names of files, so it goes soon.
/// A server without the database for a longer time misses events, and so do its
/// browsers.
const KEEP: Duration = Duration::from_secs(5 * 60);

/// A message for one user, who may know everything in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveMessage {
    Import(ImportProgress),
    DocumentChanged {
        id: i64,
        /// Microseconds since 1970.
        modified_at: i64,
        audience: Audience,
    },
    /// The documents are in the trash now.
    DocumentsDeleted(Vec<i64>),
    BulkOperation(BulkOperation),
}

/// What the clones of an archive share for the live connections.
#[derive(Clone, Debug, Default)]
pub(crate) struct Live(Arc<Inner>);

#[derive(Debug, Default)]
struct Inner {
    bell: Notify,
    /// Whether somebody waits to remove the events that are old by then.
    is_cleaning: AtomicBool,
    hub: tokio::sync::Mutex<hub::Hub>,
}

impl Archive {
    /// Tells the connections of this server at once about new events. Call it
    /// after the commit. Without it, they get the messages a little later, as on
    /// every other server.
    pub(crate) fn ring(&self) {
        let live = &self.live().0;
        live.bell.notify_one();
        if live.is_cleaning.swap(true, Ordering::Relaxed) {
            return;
        }
        let archive = self.clone();
        tokio::spawn(async move {
            sleep(KEEP).await;
            // An event that comes from now on finds nobody, and starts the next.
            archive.live().0.is_cleaning.store(false, Ordering::Relaxed);
            if let Err(error) = remove_old(archive.database()).await {
                tracing::warn!("cannot remove old live events: {}", reasons(&error));
            }
        });
    }
}

async fn remove_old(database: &Database) -> Result<(), Error> {
    let keep = i64::try_from(KEEP.as_micros()).unwrap_or(i64::MAX);
    let delete = Query::delete()
        .from_table(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("created_at")).lte(now().saturating_sub(keep)))
        .take();
    database.connection().await?.execute(&delete).await?;
    Ok(())
}
