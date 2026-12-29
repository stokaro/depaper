//! Workflows for "document updated": they run soon after a user has changed a document.
//!
//! The change writes a row in its own transaction, so a stop of the server loses no event.
//! After the commit, a worker runs the workflows for one document after the other. **What a
//! workflow changes writes no row**, so two workflows cannot start each other for ever. That
//! is why the changes of users call [`start_later`] themselves, and why it is not a part of
//! `touch`.

use std::collections::HashMap;
use std::time::Duration;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query, SelectStatement};
use tokio::time::{sleep, timeout};

use super::stored::{Cause, StoredRuns};
use super::{Event, Workflows};
use crate::persistence::concerns_all;
use crate::{Archive, Error, Imports, Kind, reasons, search};

const TABLE: &str = "depaper_workflow_events";

/// How often the worker looks for documents that it has not heard of: from another server,
/// or after a problem.
const LOOK_AGAIN: Duration = Duration::from_mins(1);

/// How long the worker waits after a problem that no document is the reason of.
const PAUSE: Duration = Duration::from_secs(10);

/// How often the worker tries the workflows for one change. A document with a problem must
/// not hold up the others for ever.
const TRIES: usize = 3;

/// Notes that a user has changed these documents. The query has their IDs in its only
/// column. Call it in the transaction of the change.
pub(crate) async fn start_later(
    connection: &mut Connection,
    documents: SelectStatement,
) -> Result<(), Error> {
    let column = |name| Expr::col(Alias::new(name));
    let of_event = Query::select()
        .column(Alias::new("workflow_id"))
        .from(Alias::new(Kind::WorkflowTrigger.place().table))
        .and_where(column("kind").eq(Event::DocumentUpdated as i32))
        .take();
    let workflow = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(Kind::Workflow.place().table))
        .and_where(column("is_enabled").eq(true))
        .and_where(column("id").in_subquery(of_event))
        .limit(1)
        .take();
    // Most installations have no such workflow, and a change can be one of many documents.
    if connection
        .fetch_optional::<(i64,)>(&workflow)
        .await?
        .is_none()
    {
        return Ok(());
    }
    search::stamp(connection, TABLE, documents).await
}

/// Runs the workflows for changed documents.
#[derive(Clone)]
pub struct WorkflowRuns(pub(super) Imports);

/// A document that waits, and the time of its last change.
struct Waiting {
    document: i64,
    stamp: i64,
}

impl WorkflowRuns {
    /// The program of the imports also runs the templates and the expressions.
    pub fn new(imports: Imports) -> Self {
        Self(imports)
    }

    fn archive(&self) -> &Archive {
        self.0.archive()
    }

    /// Works until somebody stops it. What waits stays in the database.
    pub async fn run(&self) {
        tokio::join!(self.run_changes(), self.run_deliveries());
    }

    async fn run_changes(&self) {
        let bell = self.archive().workflow_bell();
        loop {
            match self.run_waiting().await {
                // The bell keeps a sound that comes during the work.
                Ok(_) => _ = timeout(LOOK_AGAIN, bell.notified()).await,
                Err(error) => {
                    tracing::error!(
                        "the workflows for changed documents have to wait: {}",
                        reasons(&error)
                    );
                    sleep(PAUSE).await;
                }
            }
        }
    }

    /// Runs the workflows for all documents that wait now, and returns how many it were.
    ///
    /// # Errors
    ///
    /// The database does not answer. A problem with one document is only in the log.
    pub async fn run_waiting(&self) -> Result<usize, Error> {
        let mut count = 0;
        let mut failures: HashMap<(i64, i64), usize> = HashMap::new();
        while let Some(waiting) = self.next().await? {
            match self.run_for(&waiting).await {
                Ok(()) => count += 1,
                // Its row has a new stamp, it is in the trash, or another server has done the
                // work.
                Err(Error::ChangedMeanwhile) => {}
                Err(error) if concerns_all(self.archive(), &error).await => return Err(error),
                Err(error) => {
                    // Somebody can have deleted a tag that the action still had. The next try
                    // reads everything again.
                    let failed = failures
                        .entry((waiting.document, waiting.stamp))
                        .or_default();
                    *failed += 1;
                    if *failed < TRIES {
                        continue;
                    }
                    tracing::error!(
                        document = waiting.document,
                        "the workflows for a changed document do not run: {}",
                        reasons(&error)
                    );
                    let mut connection = self.archive().database().connection().await?;
                    waiting.forget(&mut connection).await?;
                }
            }
        }
        Ok(count)
    }

    /// The newest change comes first. Somebody who makes one document private must not wait
    /// behind a change of thousands of documents. The row of a document in the trash waits
    /// until somebody restores the document. Otherwise it would come back as public as it was.
    async fn next(&self) -> Result<Option<Waiting>, Error> {
        let in_trash = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(Kind::Document.place().table))
            .and_where(Expr::col(Alias::new("deleted_at")).is_not_null())
            .take();
        let next = Query::select()
            .columns(["document_id", "stamp"].map(Alias::new))
            .from(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("document_id")).not_in_subquery(in_trash))
            .order_by(Alias::new("stamp"), Order::Desc)
            .order_by(Alias::new("document_id"), Order::Asc)
            .limit(1)
            .take();
        let mut connection = self.archive().database().connection().await?;
        let next: Option<(i64, i64)> = connection.fetch_optional(&next).await?;
        Ok(next.map(|(document, stamp)| Waiting { document, stamp }))
    }

    async fn run_for(&self, waiting: &Waiting) -> Result<(), Error> {
        let runs = StoredRuns(self.0.clone());
        let workflows = Workflows::read(self.archive(), Event::DocumentUpdated).await?;
        let changed = match workflows.is_empty() {
            true => None,
            false => runs.run(&workflows, waiting.document).await?.changed,
        };
        match changed {
            // The row goes in the same transaction. With another change since then, it stays.
            Some(changed) => runs.write(&changed, waiting).await,
            None => {
                let mut connection = self.archive().database().connection().await?;
                waiting.forget(&mut connection).await?;
                Ok(())
            }
        }
    }
}

impl Cause for Waiting {
    const EVENT: Event = Event::DocumentUpdated;

    async fn holds(&self, _: &mut Connection) -> Result<bool, Error> {
        Ok(true)
    }

    async fn ends(&self, connection: &mut Connection) -> Result<bool, Error> {
        self.forget(connection).await
    }
}

impl Waiting {
    /// Whether the row was still there. With another change since then, it stays.
    async fn forget(&self, connection: &mut Connection) -> Result<bool, Error> {
        let delete = Query::delete()
            .from_table(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("document_id")).eq(self.document))
            .and_where(Expr::col(Alias::new("stamp")).eq(self.stamp))
            .take();
        Ok(connection.execute(&delete).await? > 0)
    }
}
